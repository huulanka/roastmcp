//! Fitting the model to recorded roasts.
//!
//! The fit starts from what is known (the default parameters) and moves away
//! from it only as far as the roasts ask for: with few roasts it stays close,
//! with many they decide. The method is least squares after
//! Levenberg and Marquardt, with the distance from the start as further
//! residuals.

use crate::model::{Inputs, ThermalParams, ThermalState, step};
use crate::recording::Recording;

/// Step of the simulations in a fit, s. The fastest time constant is the
/// probe's, tens of seconds.
const FIT_STEP_S: f64 = 0.5;
/// The model is compared with the probe this often, s.
const COMPARE_EVERY_S: f64 = 10.0;
/// How far a good model is off, °C.
const ERROR_C: f64 = 2.0;
/// Errors of one roast go together: however long, it counts as this many
/// independent readings.
const READINGS_PER_ROAST: f64 = 12.0;

/// What a machine's roasts say about it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Calibration {
    pub params: ThermalParams,
    /// The drum is this much hotter than the probe at CHARGE, K.
    pub drum_above_probe_k: f64,
}

impl Default for Calibration {
    fn default() -> Self {
        Calibration {
            params: ThermalParams::default(),
            drum_above_probe_k: 0.0,
        }
    }
}

impl Calibration {
    /// The state right after the beans went in, from what the probe read then.
    #[must_use]
    pub fn at_charge(&self, probe_c: f64, batch_kg: f64) -> ThermalState {
        ThermalState {
            drum_c: probe_c + self.drum_above_probe_k,
            probe_c,
            ..ThermalState::cold(&self.params)
        }
        .charged(&self.params, batch_kg)
    }

    /// What the probe would have read at the recording's readings, from
    /// CHARGE on with its burner and air.
    #[must_use]
    pub fn replay(&self, recording: &Recording) -> Vec<f64> {
        let mut state = self.at_charge(recording.charge_bt(), recording.batch_kg);
        let mut out = Vec::with_capacity(recording.readings.len());
        for (i, r) in recording.readings.iter().enumerate() {
            out.push(state.probe_c);
            if let Some(next) = recording.readings.get(i + 1) {
                let inputs = Inputs {
                    burner: r.burner,
                    air: r.air,
                    batch_kg: recording.batch_kg,
                };
                let span = next.t - r.t;
                let n = (span / FIT_STEP_S).ceil().max(1.0);
                for _ in 0..n as usize {
                    state = step(&self.params, state, &inputs, span / n);
                }
            }
        }
        out
    }
}

/// A quantity the fit may change.
struct Knob {
    /// How far it may lie from the start (one standard deviation): of the
    /// logarithm when `log`, else in its own unit.
    spread: f64,
    log: bool,
    at: fn(&mut Calibration) -> &mut f64,
}

const fn factor(spread: f64, at: fn(&mut Calibration) -> &mut f64) -> Knob {
    Knob {
        spread,
        log: true,
        at,
    }
}

const fn offset(spread: f64, at: fn(&mut Calibration) -> &mut f64) -> Knob {
    Knob {
        spread,
        log: false,
        at,
    }
}

/// What differs from machine to machine. The heater's power is left out: the
/// other heat flows are only known in proportion to it.
const MACHINE: &[Knob] = &[
    factor(0.3, |c| &mut c.params.drum_j_per_k),
    factor(0.15, |c| &mut c.params.loss_w),
    factor(0.5, |c| &mut c.params.air_loss),
    factor(0.3, |c| &mut c.params.bean_transfer_w_per_k),
    factor(0.5, |c| &mut c.params.air_transfer),
    factor(0.3, |c| &mut c.params.bean_j_per_kg_k),
    factor(0.5, |c| &mut c.params.evaporation_w_per_k),
    offset(40.0, |c| &mut c.params.exotherm_w),
    offset(0.05, |c| &mut c.params.probe_bean_share),
    factor(0.3, |c| &mut c.params.probe_tau_s),
    offset(15.0, |c| &mut c.drum_above_probe_k),
];

/// What differs from coffee to coffee: only little, because a few roasts of a
/// lot cannot carry more (ADR 0025).
const LOT: &[Knob] = &[
    factor(0.05, |c| &mut c.params.bean_j_per_kg_k),
    factor(0.05, |c| &mut c.params.bean_transfer_w_per_k),
    offset(15.0, |c| &mut c.params.exotherm_w),
];

/// Fits the machine's parameters to its roasts, starting from `start`.
#[must_use]
pub fn fit_machine(start: &Calibration, roasts: &[&Recording]) -> Calibration {
    fit(start, MACHINE, roasts)
}

/// Adds the small corrections of one green coffee to a machine's fit.
#[must_use]
pub fn fit_lot(machine: &Calibration, roasts: &[&Recording]) -> Calibration {
    fit(machine, LOT, roasts)
}

fn turned(start: &Calibration, knobs: &[Knob], x: &[f64]) -> Calibration {
    let mut c = *start;
    for (k, x) in knobs.iter().zip(x) {
        let v = (k.at)(&mut c);
        if k.log {
            *v *= (x * k.spread).exp();
        } else {
            *v += x * k.spread;
        }
    }
    c.params.probe_bean_share = c.params.probe_bean_share.clamp(0.5, 1.0);
    c
}

/// How far the calibration is off, in standard deviations.
fn residuals(c: &Calibration, x: &[f64], roasts: &[&Recording]) -> Vec<f64> {
    let mut out = x.to_vec();
    for r in roasts {
        let sim = c.replay(r);
        let mut next = 0.0;
        let from = out.len();
        for (reading, sim) in r.readings.iter().zip(sim) {
            if reading.t >= next {
                next = reading.t + COMPARE_EVERY_S;
                let e = sim - reading.bt;
                out.push(if e.is_finite() { e / ERROR_C } else { 1e3 });
            }
        }
        let weight = (READINGS_PER_ROAST / (out.len() - from).max(1) as f64).sqrt();
        out[from..].iter_mut().for_each(|e| *e *= weight);
    }
    out
}

fn fit(start: &Calibration, knobs: &[Knob], roasts: &[&Recording]) -> Calibration {
    const ROUNDS: usize = 40;
    const NUDGE: f64 = 1e-3;
    let n = knobs.len();
    let square = |r: &[f64]| r.iter().map(|e| e * e).sum::<f64>();

    let mut x = vec![0.0; n];
    if roasts.is_empty() {
        return *start;
    }
    let mut r = residuals(&turned(start, knobs, &x), &x, roasts);
    let mut cost = square(&r);
    let mut damping = 1e-2;
    for _ in 0..ROUNDS {
        let columns: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                let mut y = x.clone();
                y[i] += NUDGE;
                residuals(&turned(start, knobs, &y), &y, roasts)
                    .iter()
                    .zip(&r)
                    .map(|(a, b)| (a - b) / NUDGE)
                    .collect()
            })
            .collect();
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let mut better = false;
        while damping < 1e8 {
            let mut a: Vec<Vec<f64>> = columns
                .iter()
                .map(|ci| columns.iter().map(|cj| dot(ci, cj)).collect())
                .collect();
            for (i, row) in a.iter_mut().enumerate() {
                row[i] *= 1.0 + damping;
            }
            let b = columns.iter().map(|c| -dot(c, &r)).collect();
            let y: Vec<f64> = match solve(a, b) {
                Some(d) => x.iter().zip(d).map(|(x, d)| x + d).collect(),
                None => break,
            };
            let ry = residuals(&turned(start, knobs, &y), &y, roasts);
            let cy = square(&ry);
            if cy < cost {
                better = cost - cy > 1e-4 * cost;
                (x, r, cost) = (y, ry, cy);
                damping = (damping * 0.2).max(1e-7);
                break;
            }
            damping *= 5.0;
        }
        if !better {
            break;
        }
    }
    turned(start, knobs, &x)
}

/// Solves `a x = b` (Gauss, with pivoting); `None` if `a` is singular.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for i in 0..n {
        let p = (i..n).max_by(|&p, &q| a[p][i].abs().total_cmp(&a[q][i].abs()))?;
        a.swap(i, p);
        b.swap(i, p);
        if a[i][i].abs() < 1e-12 {
            return None;
        }
        for j in i + 1..n {
            let f = a[j][i] / a[i][i];
            let (upper, lower) = a.split_at_mut(j);
            for (l, u) in lower[0][i..].iter_mut().zip(&upper[i][i..]) {
                *l -= f * u;
            }
            b[j] -= f * b[i];
        }
    }
    for i in (0..n).rev() {
        let known: f64 = (i + 1..n).map(|j| a[i][j] * b[j]).sum();
        b[i] = (b[i] - known) / a[i][i];
    }
    Some(b)
}
