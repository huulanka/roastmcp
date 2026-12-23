//! How good the predictions are, measured on roasts the fit has not seen
//! (ADR 0025): each roast is left out once, the model is fitted to the others,
//! and then predicts the one left out.

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::calibration::{Calibration, fit_lot, fit_machine};
use crate::observer::{Observer, Trust};
use crate::recording::{Reading, Recording};

/// How far ahead the temperature forecast is judged, s.
pub const HORIZONS_S: [usize; 4] = [60, 120, 180, 240];
/// A drop forecast counts as a hit within this, s.
pub const DROP_HIT_S: f64 = 20.0;
/// A forecast looks at most this far ahead for DROP, s.
const LONGEST_S: usize = 900;
/// A new forecast this often, s.
const EVERY_S: f64 = 15.0;
/// Where to begin when dry end was not marked, s.
const USUAL_DRY_END_S: f64 = 270.0;

/// A roast and the coffee it was made with.
#[derive(Debug, Clone, PartialEq)]
pub struct Case {
    pub recording: Recording,
    /// Same text, same green coffee; `None` if unknown.
    pub lot: Option<String>,
}

/// The prediction of one left-out roast against what happened.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// Other roasts of the same coffee the fit could use.
    pub lot_roasts: usize,
    /// Before the roast, from its burner and air alone: RMS error of the
    /// curve from two minutes after CHARGE on, °C.
    pub preview_rms_c: f64,
    /// Before the roast: the error at each reading, (s since CHARGE, °C).
    pub preview_c: Vec<(f64, f64)>,
    /// Before the roast: error at DROP, °C (positive: predicted too hot).
    pub preview_drop_c: f64,
    /// During the roast, from dry end on: errors per [`HORIZONS_S`], °C.
    pub ahead_c: [Vec<f64>; HORIZONS_S.len()],
    /// During the roast, from dry end on: when the DROP temperature was
    /// forecast against when it came, s (positive: forecast too late;
    /// infinite: not to be reached).
    pub drop_s: Vec<f64>,
}

/// Leaves each roast out once and predicts it. The burner and the air of the
/// roast are taken as known, as they are when a recipe is followed.
#[must_use]
pub fn leave_one_out(start: &Calibration, cases: &[Case]) -> Vec<Outcome> {
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get().div_ceil(2))
        .min(cases.len().max(1));
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, Outcome)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= cases.len() {
                            return mine;
                        }
                        mine.push((i, left_out(start, cases, i)));
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| match h.join() {
                Ok(mine) => mine,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, o)| o).collect()
}

fn left_out(start: &Calibration, cases: &[Case], i: usize) -> Outcome {
    let others = || {
        cases
            .iter()
            .enumerate()
            .filter(move |(j, _)| *j != i)
            .map(|(_, c)| c)
    };
    let all: Vec<&Recording> = others().map(|c| &c.recording).collect();
    let lot: Vec<&Recording> = others()
        .filter(|c| c.lot.is_some() && c.lot == cases[i].lot)
        .map(|c| &c.recording)
        .collect();
    let calibration = fit_lot(&fit_machine(start, &all), &lot);
    Outcome {
        lot_roasts: lot.len(),
        ..predict(&calibration, &cases[i].recording)
    }
}

/// Predicts a recorded roast, before it and while it runs.
#[must_use]
pub fn predict(calibration: &Calibration, roast: &Recording) -> Outcome {
    let readings = &roast.readings;
    let mut outcome = Outcome {
        lot_roasts: 0,
        preview_rms_c: f64::NAN,
        preview_c: Vec::new(),
        preview_drop_c: f64::NAN,
        ahead_c: Default::default(),
        drop_s: Vec::new(),
    };
    let Some(drop) = roast.drop() else {
        return outcome;
    };

    let replay = calibration.replay(roast);
    outcome.preview_c = replay
        .iter()
        .zip(readings)
        .map(|(sim, r)| (r.t, sim - r.bt))
        .collect();
    let late: Vec<f64> = outcome
        .preview_c
        .iter()
        .filter(|(t, _)| *t >= 120.0)
        .map(|(_, e)| *e)
        .collect();
    outcome.preview_rms_c = rms(&late);
    outcome.preview_drop_c = late.last().copied().unwrap_or(f64::NAN);

    let mut observer = Observer::at_charge(
        *calibration,
        Trust::default(),
        roast.charge_bt(),
        roast.batch_kg,
    );
    let mut next = roast.dry_end.unwrap_or(USUAL_DRY_END_S);
    for pair in readings.windows(2) {
        let [before, now] = [pair[0], pair[1]];
        observer.update(now.t - before.t, before.burner, before.air, Some(now.bt));
        if now.t < next || now.t >= drop.t - EVERY_S {
            continue;
        }
        next = now.t + EVERY_S;
        let forecast = observer.forecast(LONGEST_S, |s, _| {
            let r = reading_at(readings, now.t + s as f64);
            (r.burner, r.air)
        });
        for (errors, ahead) in outcome.ahead_c.iter_mut().zip(HORIZONS_S) {
            let t = now.t + ahead as f64;
            if t <= drop.t {
                errors.push(forecast[ahead - 1] - reading_at(readings, t).bt);
            }
        }
        outcome.drop_s.push(
            forecast
                .iter()
                .position(|bt| *bt >= drop.bt)
                .map_or(f64::INFINITY, |s| now.t + s as f64 + 1.0 - drop.t),
        );
    }
    outcome
}

/// The last reading at or before `t` (the first one before that).
fn reading_at(readings: &[Reading], t: f64) -> Reading {
    readings[readings.partition_point(|r| r.t <= t).max(1) - 1]
}

/// Root of the mean square; NaN without values.
#[must_use]
pub fn rms(errors: &[f64]) -> f64 {
    (errors.iter().map(|e| e * e).sum::<f64>() / errors.len() as f64).sqrt()
}

/// The size of the error that `share` (0 to 1) of the values stay within; NaN
/// without values.
#[must_use]
pub fn within(errors: &[f64], share: f64) -> f64 {
    let mut sizes: Vec<f64> = errors.iter().map(|e| e.abs()).collect();
    sizes.sort_by(f64::total_cmp);
    let i = (sizes.len() as f64 * share).ceil().max(1.0) as usize - 1;
    sizes.get(i).copied().unwrap_or(f64::NAN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Inputs, ThermalParams, advance};

    /// A machine unlike the default, with roasts that differ in charge
    /// temperature, burner and batch.
    fn other_machine() -> Calibration {
        let p = ThermalParams::default();
        Calibration {
            params: ThermalParams {
                drum_j_per_k: p.drum_j_per_k * 1.3,
                bean_transfer_w_per_k: p.bean_transfer_w_per_k * 1.15,
                bean_j_per_kg_k: p.bean_j_per_kg_k * 0.95,
                ..p
            },
            drum_above_probe_k: 6.0,
        }
    }

    fn roast(machine: &Calibration, i: usize) -> Case {
        let k = i as f64;
        let batch_kg = 0.2 + 0.005 * (k % 3.0);
        let charge = 185.0 + 4.0 * (k % 5.0);
        let mut state = machine.at_charge(charge, batch_kg);
        let mut readings = Vec::new();
        for s in 0..=580 {
            let burner = match s {
                0..180 => 85.0 + k % 4.0,
                180..400 => 78.0 - k % 3.0,
                _ => 52.0 + 2.0 * (k % 2.0),
            };
            let air = if s < 300 { 20.0 } else { 35.0 };
            // A little noise that repeats, so that the test does, too.
            let noise = 0.2 * (s as f64 * 1.7 + k).sin();
            readings.push(Reading {
                t: s as f64,
                bt: state.probe_c + noise,
                burner,
                air,
            });
            let inputs = Inputs {
                burner,
                air,
                batch_kg,
            };
            state = advance(&machine.params, state, &inputs, 1.0);
        }
        Case {
            recording: Recording {
                batch_kg,
                readings,
                dry_end: Some(270.0),
                first_crack: None,
            },
            lot: Some(format!("lot {}", i % 2)),
        }
    }

    #[test]
    fn a_fit_predicts_roasts_it_has_not_seen_better_than_the_default() {
        let cases: Vec<Case> = (0..6).map(|i| roast(&other_machine(), i)).collect();
        let outcomes = leave_one_out(&Calibration::default(), &cases);
        assert_eq!(outcomes.len(), cases.len());
        for (case, fitted) in cases.iter().zip(&outcomes) {
            let default = predict(&Calibration::default(), &case.recording);
            assert_eq!(fitted.lot_roasts, 2);
            assert!(default.preview_rms_c > 4.0, "{}", default.preview_rms_c);
            assert!(fitted.preview_rms_c < 1.0, "{}", fitted.preview_rms_c);
            let four_minutes = rms(&fitted.ahead_c[3]);
            assert!(four_minutes < 1.0, "{four_minutes}");
        }
    }

    #[test]
    fn following_the_roast_corrects_a_wrong_model() {
        let case = roast(&other_machine(), 1);
        let wrong = predict(&Calibration::default(), &case.recording);
        let ahead = rms(&wrong.ahead_c[1]);
        assert!(ahead < wrong.preview_rms_c / 2.0, "{ahead}");
    }

    #[test]
    fn without_roasts_the_start_stays() {
        assert_eq!(
            fit_machine(&Calibration::default(), &[]),
            Calibration::default()
        );
        assert!(leave_one_out(&Calibration::default(), &[]).is_empty());
    }

    #[test]
    fn the_spread_counts_what_was_never_reached() {
        assert_eq!(within(&[-3.0, 1.0, 2.0, f64::INFINITY], 0.75), 3.0);
        assert_eq!(within(&[1.0, f64::INFINITY], 1.0), f64::INFINITY);
        assert!(within(&[], 0.5).is_nan());
        assert_eq!(rms(&[3.0, -3.0]), 3.0);
    }
}
