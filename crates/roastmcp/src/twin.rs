//! `roastmcp twin`: how well the digital twin predicts the person's roasts.

use std::path::Path;

use anyhow::Context as _;
use roast_core::{Roast, RoastOrigin};
use roast_twin::evaluation::{Case, DROP_HIT_S, HORIZONS_S, leave_one_out, rms, within};
use roast_twin::{Calibration, Recording};

/// The temperature four minutes ahead may be this far off, °C (RMS).
const GOAL_C: f64 = 3.0;
/// This share of the drop forecasts should be hits, percent.
const GOAL_HITS_PCT: f64 = 80.0;
/// With fewer roasts the figures say little.
const FEWEST_ROASTS: usize = 4;

/// Leaves out each roast on a real machine once, fits the twin to the others
/// and prints how well it predicts the one left out. Changes nothing.
pub fn eval(data_dir: &Path, machine: Option<&str>) -> anyhow::Result<()> {
    let store = crate::open_store(data_dir)?;
    let mut roasts = store
        .roasts_since(chrono::DateTime::UNIX_EPOCH)
        .context("cannot read the roasts")?;
    roasts.reverse();
    let (names, cases) = cases(&roasts, machine);
    anyhow::ensure!(
        cases.len() >= FEWEST_ROASTS,
        "only {} roasts can be used; it takes at least {FEWEST_ROASTS}",
        cases.len()
    );

    let outcomes = leave_one_out(&Calibration::default(), &cases);
    println!(
        "\n{:<34} {:>6} {:>5}  {:>15}  {:>10}  {:>12}",
        "roast", "green", "lot+", "before: curve", "at DROP", "4 min ahead"
    );
    for ((name, case), o) in names.iter().zip(&cases).zip(&outcomes) {
        println!(
            "{name:<34} {:>4.0} g {:>5}  {:>12.1} °C  {:>+7.1} °C  {:>9.1} °C",
            case.recording.batch_kg * 1000.0,
            o.lot_roasts,
            o.preview_rms_c,
            o.preview_drop_c,
            rms(&o.ahead_c[HORIZONS_S.len() - 1]),
        );
    }

    let curves: Vec<f64> = outcomes.iter().map(|o| o.preview_rms_c).collect();
    let ends: Vec<f64> = outcomes.iter().map(|o| o.preview_drop_c).collect();
    println!(
        "\nBefore the roast, from its recipe alone ({} roasts):",
        cases.len()
    );
    println!(
        "  curve: half of the roasts within {:.1} °C RMS, 80 % within {:.1} °C",
        within(&curves, 0.5),
        within(&curves, 0.8)
    );
    println!(
        "  at DROP: half within {:.1} °C, 80 % within {:.1} °C",
        within(&ends, 0.5),
        within(&ends, 0.8)
    );

    println!("\nDuring the roast, from dry end on, with the later burner and air known:");
    let mut four_minutes = f64::NAN;
    for (i, ahead) in HORIZONS_S.iter().enumerate() {
        let errors: Vec<f64> = outcomes.iter().flat_map(|o| o.ahead_c[i].clone()).collect();
        four_minutes = rms(&errors);
        println!(
            "  {} min ahead: {four_minutes:.1} °C RMS, 80 % within {:.1} °C",
            ahead / 60,
            within(&errors, 0.8)
        );
    }
    let drops: Vec<f64> = outcomes.iter().flat_map(|o| o.drop_s.clone()).collect();
    let hits = drops.iter().filter(|e| e.abs() <= DROP_HIT_S).count() as f64
        / drops.len().max(1) as f64
        * 100.0;
    let never =
        drops.iter().filter(|e| e.is_infinite()).count() as f64 / drops.len().max(1) as f64 * 100.0;
    println!(
        "  time of the DROP temperature: {hits:.0} % within {DROP_HIT_S:.0} s, half within {:.0} s; {never:.0} % of the forecasts never reach it",
        within(&drops, 0.5)
    );
    println!(
        "\nGoals (ADR 0025): 4 min ahead at most {GOAL_C:.0} °C RMS: {}; DROP within {DROP_HIT_S:.0} s in {GOAL_HITS_PCT:.0} %: {}",
        verdict(four_minutes <= GOAL_C),
        verdict(hits >= GOAL_HITS_PCT)
    );
    Ok(())
}

fn verdict(met: bool) -> &'static str {
    if met { "met" } else { "missed" }
}

/// The usable roasts with a name each; says which are left out and why.
fn cases(roasts: &[Roast], machine: Option<&str>) -> (Vec<String>, Vec<Case>) {
    let (mut names, mut cases) = (Vec::new(), Vec::new());
    for roast in roasts {
        if roast.origin == RoastOrigin::Simulated
            || machine.is_some_and(|m| roast.machine.as_deref() != Some(m))
        {
            continue;
        }
        let date = roast.roasted_at.with_timezone(&chrono::Local);
        let title = roast.batch.batch_no.as_ref().unwrap_or(&roast.title);
        let name: String = format!("{} {title}", date.format("%Y-%m-%d"))
            .chars()
            .take(34)
            .collect();
        match Recording::from_roast(roast) {
            Ok(recording) => {
                names.push(name);
                cases.push(Case {
                    recording,
                    lot: lot(roast),
                });
            }
            Err(why) => println!("left out: {name}: {why}"),
        }
    }
    (names, cases)
}

/// The green coffee: its lot in the inventory, else the first line of the
/// beans as they were typed.
fn lot(roast: &Roast) -> Option<String> {
    roast.green_lot_id.map(|id| id.to_string()).or_else(|| {
        let line = roast.batch.beans.as_deref()?.lines().next()?.trim();
        (!line.is_empty()).then(|| line.to_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lot_is_its_id_or_the_first_line_of_the_beans() {
        let mut roast: Roast = serde_json::from_value(serde_json::json!({
            "id": "00000000-0000-0000-0000-000000000001",
            "title": "test",
            "roasted_at": "2026-01-01T10:00:00Z",
            "sampling_interval_s": 1.0,
            "batch": { "beans": " Kenya AA \nwashed" },
            "origin": { "kind": "recorded" },
            "samples": [],
        }))
        .unwrap();
        assert_eq!(lot(&roast).as_deref(), Some("kenya aa"));
        roast.green_lot_id = Some(uuid::Uuid::nil());
        assert_eq!(lot(&roast), Some(uuid::Uuid::nil().to_string()));
        roast.green_lot_id = None;
        roast.batch.beans = Some(" ".into());
        assert_eq!(lot(&roast), None);
    }

    #[test]
    fn simulated_and_unusable_roasts_are_left_out() {
        let roast: Roast = serde_json::from_value(serde_json::json!({
            "id": "00000000-0000-0000-0000-000000000001",
            "title": "test",
            "roasted_at": "2026-01-01T10:00:00Z",
            "sampling_interval_s": 1.0,
            "origin": { "kind": "simulated" },
            "samples": [],
        }))
        .unwrap();
        let recorded = Roast {
            origin: RoastOrigin::Recorded,
            ..roast.clone()
        };
        assert!(cases(&[roast, recorded], None).1.is_empty());
    }
}
