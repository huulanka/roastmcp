//! Following a running roast: where the drum and the beans are, estimated from
//! the readings of the probe, and from there a forecast.
//!
//! An extended Kalman filter over the drum, the beans, the probe and one more
//! quantity: the heat the beans take up or give off beyond what the model
//! knows. That one catches what is different about this coffee and this day.

use crate::calibration::Calibration;
use crate::model::{Inputs, STEP_S, ThermalState, step};

type Vector = [f64; 4];
type Matrix = [Vector; 4];

/// How uncertain the filter is and how it forgets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trust {
    /// Uncertainty at CHARGE: drum °C, beans °C, probe °C, extra heat W.
    pub start: Vector,
    /// Growth of the uncertainty per square root of a second, same order.
    pub drift: Vector,
    /// Noise of a reading, °C.
    pub reading_c: f64,
    /// In a forecast the extra heat fades with this time constant, s.
    pub extra_fades_s: f64,
}

impl Default for Trust {
    fn default() -> Self {
        Trust {
            start: [15.0, 3.0, 1.0, 20.0],
            drift: [0.1, 0.3, 0.05, 1.0],
            reading_c: 0.5,
            extra_fades_s: 300.0,
        }
    }
}

/// Follows one roast from CHARGE on.
#[derive(Debug, Clone)]
pub struct Observer {
    calibration: Calibration,
    trust: Trust,
    batch_kg: f64,
    state: ThermalState,
    extra_w: f64,
    spread: Matrix,
}

impl Observer {
    /// Starts at CHARGE, with what the probe read then.
    #[must_use]
    pub fn at_charge(calibration: Calibration, trust: Trust, probe_c: f64, batch_kg: f64) -> Self {
        let mut spread = [[0.0; 4]; 4];
        for (i, row) in spread.iter_mut().enumerate() {
            row[i] = trust.start[i].powi(2);
        }
        Observer {
            state: calibration.at_charge(probe_c, batch_kg),
            calibration,
            trust,
            batch_kg,
            extra_w: 0.0,
            spread,
        }
    }

    /// The estimated state.
    #[must_use]
    pub fn state(&self) -> ThermalState {
        self.state
    }

    /// Heat the beans take up beyond what the model knows, W.
    #[must_use]
    pub fn extra_w(&self) -> f64 {
        self.extra_w
    }

    fn moved(
        &self,
        mut s: ThermalState,
        extra_w: f64,
        burner: f64,
        air: f64,
        dt: f64,
    ) -> ThermalState {
        let inputs = Inputs {
            burner,
            air,
            batch_kg: self.batch_kg,
        };
        let capacity = self.batch_kg * self.calibration.params.bean_j_per_kg_k;
        let n = (dt / STEP_S / 5.0).ceil().max(1.0);
        for _ in 0..n as usize {
            s = step(&self.calibration.params, s, &inputs, dt / n);
            s.bean_c += extra_w * dt / n / capacity;
        }
        s
    }

    /// `dt` seconds passed with this burner and air, and the probe now reads
    /// `probe_c` (`None`: the reading failed).
    pub fn update(&mut self, dt: f64, burner: f64, air: f64, probe_c: Option<f64>) {
        const NUDGE: f64 = 0.01;
        if dt <= 0.0 {
            return;
        }
        let vector = |s: ThermalState, extra: f64| [s.drum_c, s.bean_c, s.probe_c, extra];
        let next = self.moved(self.state, self.extra_w, burner, air, dt);
        let base = vector(next, self.extra_w);
        // How each quantity now moves each quantity later.
        // `effect[i]` belongs to a nudge of quantity i.
        let effect: Matrix = std::array::from_fn(|i| {
            let (mut s, mut extra) = (self.state, self.extra_w);
            match i {
                0 => s.drum_c += NUDGE,
                1 => s.bean_c += NUDGE,
                2 => s.probe_c += NUDGE,
                _ => extra += NUDGE,
            }
            let v = vector(self.moved(s, extra, burner, air, dt), extra);
            std::array::from_fn(|j| (v[j] - base[j]) / NUDGE)
        });
        let mut spread = [[0.0; 4]; 4];
        for (i, row) in spread.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                for k in 0..4 {
                    for l in 0..4 {
                        *cell += effect[k][i] * self.spread[k][l] * effect[l][j];
                    }
                }
            }
            row[i] += self.trust.drift[i].powi(2) * dt;
        }
        self.state = next;
        self.spread = spread;

        let Some(read) = probe_c.filter(|p| p.is_finite()) else {
            return;
        };
        let miss = read - self.state.probe_c;
        let total = spread[2][2] + self.trust.reading_c.powi(2);
        let gain: Vector = std::array::from_fn(|i| spread[i][2] / total);
        self.state.drum_c += gain[0] * miss;
        self.state.bean_c += gain[1] * miss;
        self.state.probe_c += gain[2] * miss;
        self.extra_w += gain[3] * miss;
        for (i, row) in self.spread.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell -= gain[i] * spread[2][j];
            }
        }
    }

    /// The probe over the next `seconds`, one value per second starting one
    /// second from now. `controls` gives burner and air for each second, asked
    /// with the seconds from now and what the probe reads then.
    #[must_use]
    pub fn forecast(
        &self,
        seconds: usize,
        mut controls: impl FnMut(usize, f64) -> (f64, f64),
    ) -> Vec<f64> {
        let mut state = self.state;
        let mut extra = self.extra_w;
        (0..seconds)
            .map(|s| {
                let (burner, air) = controls(s, state.probe_c);
                state = self.moved(state, extra, burner, air, 1.0);
                extra *= (-1.0 / self.trust.extra_fades_s).exp();
                state.probe_c
            })
            .collect()
    }
}
