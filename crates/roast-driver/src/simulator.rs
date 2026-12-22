//! A simulated drum roaster for trying RoastMCP without hardware.
//!
//! It runs on the thermal model of `roast-twin` with its default constants,
//! fitted to the Skywalker Cubean+ (`docs/research/simulator-calibration.md`):
//! to four real roasts of about 200 g from CHARGE to DROP (the bean probe
//! within 4 °C RMS) and to the empty drum (holds 200 °C at 38 % burner and 150 °C at
//! 21 %, air 20 %; rises about 25 °C/min at 90 %). So a whole roast can be
//! practised, and automatic control tried, with the real machine's sluggishness.
//! This driver adds what a machine has around the model: a clock with a speed
//! factor, actuators, events and a little noise on the probe.

use std::time::Instant;

use roast_core::{Actuator, ActuatorCommand, ActuatorValues, EventKind};
use roast_machine::MachineProfile;
use roast_twin::{Inputs, ThermalParams, ThermalState};

use crate::{DriverError, Reading, RoasterDriver};

/// The batch the simulator roasts.
const BATCH_KG: f64 = 0.2;

/// The profile the simulator presents: the Cubean+ actuator set without a
/// port, named as a simulator.
#[must_use]
pub fn simulator_profile(base: &MachineProfile) -> MachineProfile {
    let mut p = base.clone();
    p.id = "simulator".into();
    p.name = format!("Simulator ({})", base.name);
    p.vendor = "RoastMCP".into();
    p.model = "Simulator".into();
    p.link_loss.tested = true;
    p.link_loss.link_lost = "Simulator: no real machine is affected.".into();
    p.link_loss.software_killed = "Simulator: no real machine is affected.".into();
    p
}

/// The simulated machine.
#[derive(Debug, Clone)]
pub struct SimulatedMachine {
    speed: f64,
    last: Option<Instant>,
    params: ThermalParams,
    state: ThermalState,
    beans: bool,
    actuators: ActuatorValues,
    noise: u64,
}

impl SimulatedMachine {
    /// A cold machine; `speed` > 1 runs the physics faster than real time.
    #[must_use]
    pub fn new(speed: f64) -> Self {
        let params = ThermalParams::default();
        SimulatedMachine {
            speed: if speed.is_finite() && speed > 0.0 {
                speed
            } else {
                1.0
            },
            last: None,
            params,
            state: ThermalState::cold(&params),
            beans: false,
            actuators: ActuatorValues::from([
                (Actuator::Burner, 0.0),
                (Actuator::Air, 30.0),
                (Actuator::Drum, 100.0),
                (Actuator::Cooling, 0.0),
                (Actuator::Filter, 0.0),
            ]),
            noise: 0x2545_f491_4f6c_dd1d,
        }
    }

    /// Advances the model by `seconds` of machine time.
    pub fn advance(&mut self, seconds: f64) {
        let inputs = Inputs {
            burner: self.get(Actuator::Burner),
            air: self.get(Actuator::Air),
            batch_kg: if self.beans { BATCH_KG } else { 0.0 },
        };
        self.state = roast_twin::advance(&self.params, self.state, &inputs, seconds);
    }

    /// Current probe temperature without noise, °C.
    #[must_use]
    pub fn probe(&self) -> f64 {
        self.state.probe_c
    }

    /// Sets an actuator directly (tests and the twin).
    pub fn set(&mut self, actuator: Actuator, value: f64) {
        self.actuators.insert(actuator, value);
    }

    fn get(&self, a: Actuator) -> f64 {
        self.actuators.get(&a).copied().unwrap_or(0.0)
    }

    fn jitter(&mut self) -> f64 {
        // xorshift64: deterministic, no dependency.
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 7;
        self.noise ^= self.noise << 17;
        #[allow(clippy::cast_precision_loss)]
        let unit = (self.noise % 1000) as f64 / 1000.0;
        (unit - 0.5) * 0.2
    }
}

impl RoasterDriver for SimulatedMachine {
    fn connect(&mut self) -> Result<Vec<String>, DriverError> {
        self.last = Some(Instant::now());
        Ok(Vec::new())
    }

    fn read(&mut self) -> Result<Reading, DriverError> {
        let now = Instant::now();
        if let Some(last) = self.last {
            self.advance((now - last).as_secs_f64() * self.speed);
        }
        self.last = Some(now);
        let bt = self.state.probe_c + self.jitter();
        Ok(Reading {
            ambient_c: Some(self.params.ambient_c),
            bt: Some((bt * 10.0).round() / 10.0),
            et: None,
            actuators: ActuatorValues::from([
                (Actuator::Burner, self.get(Actuator::Burner)),
                (Actuator::Air, self.get(Actuator::Air)),
            ]),
        })
    }

    fn apply(&mut self, cmd: &ActuatorCommand) -> Result<(), DriverError> {
        self.actuators.insert(cmd.actuator, cmd.value);
        Ok(())
    }

    fn on_event(&mut self, kind: EventKind) {
        match kind {
            EventKind::Charge if !self.beans => {
                self.beans = true;
                self.state = self.state.charged(&self.params, BATCH_KG);
            }
            EventKind::Drop => self.beans = false,
            _ => {}
        }
    }

    fn close(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Heats the empty drum and lets it settle near 200 °C at air 20 %.
    fn preheated() -> SimulatedMachine {
        let mut m = SimulatedMachine::new(1.0);
        m.set(Actuator::Air, 20.0);
        m.set(Actuator::Burner, 90.0);
        while m.probe() < 192.0 {
            m.advance(1.0);
        }
        m.set(Actuator::Burner, 38.0);
        m.advance(600.0);
        m
    }

    #[test]
    fn the_empty_drum_heats_and_holds_like_the_cubean() {
        let mut m = SimulatedMachine::new(1.0);
        m.set(Actuator::Air, 20.0);
        m.set(Actuator::Burner, 90.0);
        m.advance(180.0);
        let (from, at) = (m.probe(), 180.0);
        m.advance(60.0);
        let rise = m.probe() - from;
        assert!(
            (18.0..30.0).contains(&rise),
            "{rise} °C/min from {from} °C after {at} s"
        );

        // 38 % holds about 200 °C.
        let m = preheated();
        assert!((194.0..206.0).contains(&m.probe()), "holds {}", m.probe());
    }

    /// The daemon switches the bean cooling on up to 30 s before DROP. Its
    /// tray is outside the drum: on the Cubean+ the beans went on heating.
    #[test]
    fn the_bean_cooling_leaves_the_beans_in_the_drum_alone() {
        let roast = |cooling: f64| {
            let mut m = preheated();
            m.on_event(EventKind::Charge);
            m.set(Actuator::Burner, 80.0);
            m.advance(300.0);
            m.set(Actuator::Cooling, cooling);
            m.advance(30.0);
            m.probe()
        };
        assert!((roast(100.0) - roast(0.0)).abs() < 1e-9);
    }

    #[test]
    fn a_roast_with_a_real_recipe_has_the_real_milestones() {
        let mut m = preheated();
        m.on_event(EventKind::Charge);
        // The recipe of a real 200 g roast (seconds after CHARGE, burner, air).
        let recipe = [
            (0.0, 29.0, 20.0),
            (50.0, 85.0, 20.0),
            (150.0, 90.0, 20.0),
            (260.0, 85.0, 20.0),
            (290.0, 85.0, 30.0),
            (320.0, 80.0, 30.0),
            (410.0, 75.0, 30.0),
            (445.0, 70.0, 30.0),
            (458.0, 70.0, 35.0),
            (485.0, 60.0, 35.0),
            (508.0, 50.0, 35.0),
            (538.0, 45.0, 35.0),
            (551.0, 40.0, 35.0),
            (566.0, 40.0, 40.0),
        ];
        let probes: Vec<f64> = (0..=660)
            .map(|t| {
                for &(at, burner, air) in &recipe {
                    if (at - f64::from(t)).abs() < 0.5 {
                        m.set(Actuator::Burner, burner);
                        m.set(Actuator::Air, air);
                    }
                }
                m.advance(1.0);
                m.probe()
            })
            .collect();
        let (tp_i, tp_c) = probes
            .iter()
            .copied()
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let after = |c: f64| {
            probes
                .iter()
                .skip(tp_i)
                .position(|&p| p >= c)
                .map(|i| (i + tp_i) as f64)
        };
        // The real roast: TP 94 °C at 1:13, 160 °C at 5:21, 191 °C at 8:28,
        // 203 °C at 10:30.
        assert!((60.0..100.0).contains(&(tp_i as f64)), "TP at {tp_i} s");
        assert!((88.0..106.0).contains(&tp_c), "TP at {tp_c} °C");
        let dry = after(160.0).unwrap();
        assert!((280.0..360.0).contains(&dry), "160 °C at {dry} s");
        let fc = after(191.0).unwrap();
        assert!((470.0..550.0).contains(&fc), "191 °C at {fc} s");
        let end = after(203.0).unwrap();
        assert!((580.0..670.0).contains(&end), "203 °C at {end} s");
    }
}
