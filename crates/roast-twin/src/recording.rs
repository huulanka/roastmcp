//! A finished roast as the model sees it: probe, burner and air since CHARGE.

use roast_core::{Actuator, EventKind, Roast};

/// One reading of a recorded roast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// Seconds since CHARGE.
    pub t: f64,
    /// Bean probe, °C.
    pub bt: f64,
    /// Percent, as it was from this reading on.
    pub burner: f64,
    /// Percent, as it was from this reading on.
    pub air: f64,
}

/// A roast from CHARGE to DROP, ready to be compared with the model.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// Green weight, kg.
    pub batch_kg: f64,
    /// In order of time; the first at CHARGE, the last at DROP.
    pub readings: Vec<Reading>,
    /// Seconds since CHARGE.
    pub dry_end: Option<f64>,
    /// Seconds since CHARGE.
    pub first_crack: Option<f64>,
}

/// Why a roast says nothing about the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Unusable {
    #[error("CHARGE or DROP is not marked")]
    NoMarks,
    #[error("the green weight is missing")]
    NoWeight,
    #[error("the burner or the air was not recorded")]
    NoControls,
    #[error("it is too short or has gaps")]
    Gaps,
}

/// Shorter roasts were stopped or only tried out.
const SHORTEST_S: f64 = 240.0;
/// A longer silence hides too much of the curve.
const LONGEST_GAP_S: f64 = 20.0;

impl Recording {
    /// Takes the part from CHARGE to DROP out of a roast.
    ///
    /// # Errors
    ///
    /// Says what the roast lacks.
    pub fn from_roast(roast: &Roast) -> Result<Self, Unusable> {
        let charge = roast.charge_t().ok_or(Unusable::NoMarks)?;
        let drop = roast.event(EventKind::Drop).ok_or(Unusable::NoMarks)?.t;
        let batch_kg = roast
            .batch
            .green_weight_g
            .filter(|g| *g > 0.0)
            .ok_or(Unusable::NoWeight)?
            / 1000.0;

        let (mut burner, mut air) = (None, None);
        let mut readings: Vec<Reading> = Vec::new();
        for s in roast.samples.iter().filter(|s| s.t <= drop) {
            burner = s.actuators.get(&Actuator::Burner).copied().or(burner);
            air = s.actuators.get(&Actuator::Air).copied().or(air);
            let Some(bt) = s.bt.filter(|bt| bt.is_finite() && s.t >= charge) else {
                continue;
            };
            let t = s.t - charge;
            if readings.last().is_some_and(|r| r.t >= t) {
                continue;
            }
            readings.push(Reading {
                t,
                bt,
                burner: burner.ok_or(Unusable::NoControls)?,
                air: air.ok_or(Unusable::NoControls)?,
            });
        }
        let first = readings.first().ok_or(Unusable::Gaps)?.t;
        let last = readings.last().ok_or(Unusable::Gaps)?.t;
        if first > LONGEST_GAP_S
            || last < SHORTEST_S
            || readings.windows(2).any(|w| w[1].t - w[0].t > LONGEST_GAP_S)
        {
            return Err(Unusable::Gaps);
        }
        let since_charge = |kind| roast.event(kind).map(|e| e.t - charge);
        Ok(Recording {
            batch_kg,
            readings,
            dry_end: since_charge(EventKind::DryEnd),
            first_crack: since_charge(EventKind::FirstCrackStart),
        })
    }

    /// Probe temperature at CHARGE, °C.
    #[must_use]
    pub fn charge_bt(&self) -> f64 {
        self.readings.first().map_or(0.0, |r| r.bt)
    }

    /// The last reading: DROP.
    #[must_use]
    pub fn drop(&self) -> Option<Reading> {
        self.readings.last().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use roast_core::{EventOrigin, RoastEvent, Sample};

    fn roast() -> Roast {
        let mut roast: Roast = serde_json::from_value(serde_json::json!({
            "id": "00000000-0000-0000-0000-000000000001",
            "title": "test",
            "roasted_at": "2026-01-01T10:00:00Z",
            "sampling_interval_s": 1.0,
            "batch": { "green_weight_g": 200.0 },
            "origin": { "kind": "recorded" },
            "samples": [],
        }))
        .unwrap();
        for t in 0..700 {
            let mut s = Sample::bt(f64::from(t), 100.0 + f64::from(t) / 10.0);
            // Reported only when it changes.
            if t == 50 {
                s.actuators.insert(Actuator::Burner, 80.0);
                s.actuators.insert(Actuator::Air, 20.0);
            }
            if t == 300 {
                s.actuators.insert(Actuator::Burner, 60.0);
            }
            roast.samples.push(s);
        }
        roast
    }

    fn mark(roast: &mut Roast, kind: EventKind, t: f64) {
        roast.events.push(RoastEvent {
            kind,
            t,
            bt: None,
            origin: EventOrigin::Human,
        });
    }

    #[test]
    fn takes_charge_to_drop_with_the_controls_carried_on() {
        let mut roast = roast();
        mark(&mut roast, EventKind::Charge, 100.0);
        mark(&mut roast, EventKind::DryEnd, 350.0);
        mark(&mut roast, EventKind::Drop, 600.0);
        let r = Recording::from_roast(&roast).unwrap();
        assert_eq!(r.batch_kg, 0.2);
        assert_eq!(r.charge_bt(), 110.0);
        assert_eq!(r.dry_end, Some(250.0));
        assert_eq!(r.first_crack, None);
        assert_eq!(r.readings[0].burner, 80.0);
        let drop = r.drop().unwrap();
        assert_eq!((drop.t, drop.burner, drop.air), (500.0, 60.0, 20.0));
    }

    #[test]
    fn says_what_is_missing() {
        let mut roast = roast();
        assert_eq!(Recording::from_roast(&roast), Err(Unusable::NoMarks));
        mark(&mut roast, EventKind::Charge, 100.0);
        mark(&mut roast, EventKind::Drop, 200.0);
        assert_eq!(Recording::from_roast(&roast), Err(Unusable::Gaps));
        roast.events[1].t = 600.0;
        roast.samples.drain(200..260);
        assert_eq!(Recording::from_roast(&roast), Err(Unusable::Gaps));
        roast.events[0].t = 10.0;
        assert_eq!(Recording::from_roast(&roast), Err(Unusable::NoControls));
        roast.batch.green_weight_g = None;
        assert_eq!(Recording::from_roast(&roast), Err(Unusable::NoWeight));
    }
}
