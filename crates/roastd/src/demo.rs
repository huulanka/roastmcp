//! Invented data for `roastmcp daemon --demo`: green coffees, profiles,
//! roasts, tastings and care, so that somebody without a roaster (and the
//! pictures in the documentation) can see the app with something in it.
//!
//! The coffees and people are made up. The curves come from the thermal
//! model (`roast-twin`) following a recipe, not from anybody's roasts.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context as _, bail};
use chrono::{DateTime, Duration, Utc};
use roast_core::design;
use roast_core::{
    ActionTrigger, Actuator, Ambient, BatchInfo, ColorScale, CuppingScores, EventKind, EventOrigin,
    Note, PlannedAction, RecipeAnchor, Roast, RoastDegree, RoastEvent, RoastGoal, RoastOrigin,
    RoastPlan, Sample,
};
use roast_store::Store;
use roast_twin::{Inputs, ThermalParams, ThermalState};
use serde_json::json;
use uuid::Uuid;

use crate::cuppings::{Cuppings, NewCupping};
use crate::engine::Fail;
use crate::experiments::{ExperimentPatch, Experiments, NewExperiment};
use crate::files::Archive;
use crate::inventory::{InventoryStore, LotPatch};
use crate::maintenance::{DoneReq, Maintenance, NewTask};
use crate::profiles::{NewProfile, NewVersion, ProfileStore};

/// Marks a folder as a demo's: only such a folder is ever emptied.
const MARKER: &str = ".roastmcp-demo";
const MACHINE: &str = "skywalker-cubean-plus";
const BATCH_G: f64 = 200.0;
const SAMPLING_S: f64 = 1.5;
/// Recording time before CHARGE, s.
const LEAD_S: f64 = 15.0;

/// The demo's own data folder.
#[must_use]
pub fn default_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("roastmcp-demo")
}

/// Empties the demo folder `dir` and fills it afresh.
///
/// # Errors
/// When `dir` holds anything that is not a demo's, or cannot be written.
pub fn prepare(dir: &Path) -> anyhow::Result<()> {
    let marker = dir.join(MARKER);
    if marker.is_file() {
        std::fs::remove_dir_all(dir)
            .with_context(|| format!("cannot empty the demo folder {}", dir.display()))?;
    } else if dir.exists() && std::fs::read_dir(dir)?.next().is_some() {
        bail!(
            "{} is not empty and not a demo's folder; the demo never touches other data",
            dir.display()
        );
    }
    std::fs::create_dir_all(dir)?;
    std::fs::write(
        &marker,
        "Made by `roastmcp daemon --demo`; emptied at its next start.\n",
    )?;
    let store = Arc::new(Store::open(&crate::database_path(dir))?);
    fill(&store, dir, Utc::now()).map_err(|e| anyhow::anyhow!("demo data: {}", e.error))
}

/// A burner or air step of a recipe.
fn step(trigger: ActionTrigger, actuator: Actuator, value: f64) -> PlannedAction {
    PlannedAction {
        trigger,
        actuator,
        value,
    }
}

fn at(roast_time_s: f64) -> ActionTrigger {
    ActionTrigger::Time { roast_time_s }
}

fn after_crack(offset_s: f64) -> ActionTrigger {
    ActionTrigger::Event {
        event: RecipeAnchor::FirstCrackStart,
        offset_s,
    }
}

/// The recipe the demo's profiles are variations of.
fn recipe(start: f64, middle: f64, end: f64) -> Vec<PlannedAction> {
    use Actuator::{Air, Burner};
    vec![
        step(at(0.0), Burner, start),
        step(at(0.0), Air, 20.0),
        step(at(270.0), Burner, middle),
        step(at(270.0), Air, 30.0),
        step(at(420.0), Burner, middle - 10.0),
        step(after_crack(0.0), Burner, end),
        step(after_crack(0.0), Air, 40.0),
        step(after_crack(40.0), Burner, end - 8.0),
    ]
}

/// One roast to make up.
struct Spec<'a> {
    charge_c: f64,
    crack_c: f64,
    drop_c: f64,
    actions: &'a [PlannedAction],
    /// How much better or worse the beans take the heat than the model's.
    transfer: f64,
    /// Noise of the probe, °C; 0 for a plan's curve.
    noise: f64,
}

/// Follows the recipe with the thermal model from CHARGE to DROP.
fn roast(spec: &Spec, roasted_at: DateTime<Utc>) -> Roast {
    let mut params = ThermalParams::default();
    params.bean_transfer_w_per_k *= spec.transfer;
    let mut state = ThermalState::cold(&params);
    state.drum_c = spec.charge_c;
    state.probe_c = spec.charge_c;
    // A tiny generator with a fixed start: the same demo each time.
    let mut seed = roasted_at.timestamp().unsigned_abs() % 977 + 7;
    let mut noise = || {
        seed = (seed * 16_807) % 2_147_483_647;
        (seed as f64 / 2_147_483_647.0 - 0.5) * 2.0 * spec.noise
    };

    let mut samples = Vec::new();
    let mut events: Vec<RoastEvent> = Vec::new();
    let mark = |events: &mut Vec<RoastEvent>, t: f64, kind, bt: f64, origin| {
        events.push(RoastEvent {
            t,
            kind,
            origin,
            bt: Some((bt * 10.0).round() / 10.0),
        });
    };
    let (mut burner, mut air) = (38.0, 20.0);
    let (mut lowest, mut crack) = (f64::INFINITY, None);
    let mut done = vec![false; spec.actions.len()];
    let mut t = 0.0;
    // Twenty minutes at most: a recipe too weak for its DROP still ends.
    while t < LEAD_S + 1200.0 {
        let since = t - LEAD_S;
        if since >= 0.0 && events.is_empty() {
            state = state.charged(&params, BATCH_G / 1000.0);
            mark(
                &mut events,
                t,
                EventKind::Charge,
                state.probe_c,
                EventOrigin::Human,
            );
        }
        if !events.is_empty() {
            for (a, done) in spec.actions.iter().zip(&mut done) {
                let due = match a.trigger {
                    ActionTrigger::Time { roast_time_s } => Some(roast_time_s),
                    ActionTrigger::Event { offset_s, .. } => crack.map(|c: f64| c + offset_s),
                    ActionTrigger::Bt { .. } => None,
                };
                if !*done && due.is_some_and(|d| since >= d) {
                    *done = true;
                    match a.actuator {
                        Actuator::Burner => burner = a.value,
                        Actuator::Air => air = a.value,
                        _ => {}
                    }
                }
            }
        }
        let bt = state.probe_c + noise();
        samples.push(Sample {
            t,
            bt: Some((bt * 10.0).round() / 10.0),
            et: None,
            actuators: [
                (Actuator::Burner, burner),
                (Actuator::Air, air),
                (Actuator::Drum, 80.0),
            ]
            .into_iter()
            .collect(),
        });
        let has = |events: &[RoastEvent], k| events.iter().any(|e| e.kind == k);
        if since > 0.0 {
            if state.probe_c < lowest {
                lowest = state.probe_c;
            } else if !has(&events, EventKind::TurningPoint) {
                mark(
                    &mut events,
                    t,
                    EventKind::TurningPoint,
                    lowest,
                    EventOrigin::Auto,
                );
            } else if state.probe_c >= 150.0 && !has(&events, EventKind::DryEnd) {
                mark(&mut events, t, EventKind::DryEnd, 150.0, EventOrigin::Auto);
            } else if state.probe_c >= spec.crack_c && crack.is_none() {
                crack = Some(since);
                mark(
                    &mut events,
                    t,
                    EventKind::FirstCrackStart,
                    spec.crack_c,
                    EventOrigin::Human,
                );
            } else if state.probe_c >= spec.drop_c {
                mark(
                    &mut events,
                    t,
                    EventKind::Drop,
                    state.probe_c,
                    EventOrigin::Human,
                );
                break;
            }
        }
        let inputs = Inputs {
            burner,
            air,
            batch_kg: if events.is_empty() {
                0.0
            } else {
                BATCH_G / 1000.0
            },
        };
        state = roast_twin::advance(&params, state, &inputs, SAMPLING_S);
        t += SAMPLING_S;
    }
    Roast {
        id: Uuid::new_v4(),
        title: String::new(),
        roasted_at,
        machine: Some(MACHINE.into()),
        sampling_interval_s: SAMPLING_S,
        batch: BatchInfo::default(),
        ambient: None,
        roast_degree: None,
        green_lot_id: None,
        plan: None,
        profile_version_id: None,
        experiment_id: None,
        origin: RoastOrigin::Recorded,
        samples,
        events,
        control_log: Vec::new(),
        notes: Vec::new(),
        sound: None,
    }
}

/// A made-up plan and how the beans behave under it.
#[derive(Clone)]
struct Plan {
    charge_c: f64,
    crack_c: f64,
    drop_c: f64,
    actions: Vec<PlannedAction>,
    goal: RoastGoal,
}

impl Plan {
    fn target(&self, now: DateTime<Utc>) -> Result<roast_core::ProfileTarget, Fail> {
        let ideal = roast(&self.spec(1.0, 0.0), now);
        let (curve, milestones) =
            design::from_roast(&ideal).ok_or_else(|| Fail::internal("the plan has no curve"))?;
        Ok(design::to_target(&curve, &milestones, &self.actions))
    }

    fn spec(&self, transfer: f64, noise: f64) -> Spec<'_> {
        Spec {
            charge_c: self.charge_c,
            crack_c: self.crack_c,
            drop_c: self.drop_c,
            actions: &self.actions,
            transfer,
            noise,
        }
    }
}

struct Tasted {
    after_days: i64,
    scores: [f64; 8],
    total: f64,
    words: &'static [&'static str],
    notes: &'static str,
    brew: &'static str,
}

fn from_json<T: serde::de::DeserializeOwned>(v: serde_json::Value) -> Result<T, Fail> {
    serde_json::from_value(v).map_err(|e| Fail::internal(format!("demo data: {e}")))
}

fn fill(store: &Arc<Store>, dir: &Path, now: DateTime<Utc>) -> Result<(), Fail> {
    let day = |n: i64| now - Duration::days(n);
    // Late morning in Europe, whenever the demo is started.
    let morning = |n: i64| {
        let d = day(n).date_naive().and_hms_opt(9, 30, 0);
        d.map_or_else(|| day(n), |d| d.and_utc())
    };
    let date = |n: i64| day(n).date_naive().to_string();
    let archive = Archive::new(Arc::clone(store), dir.join("roasts"));
    // The old JSON files these two would take over do not exist here.
    let mut inventory = InventoryStore::open(Arc::clone(store), &dir.join("inventory.json"));
    let mut profiles = ProfileStore::open(Arc::clone(store), &dir.join("profiles.json"));

    let ethiopia = inventory
        .add_lot(from_json(json!({
            "name": "Ethiopia Morning Kettle", "batch_code": "ETMK",
            "origin_country": "Ethiopia", "region": "Guji", "producer": "Morning Kettle (demo)",
            "altitude": {"min_m": 1950, "max_m": 2150}, "species": "arabica",
            "varieties": ["Heirloom"], "process": "washed", "drying": "raised_beds",
            "harvest": "2025/26", "grade": "G1", "moisture_pct": 10.8, "density_g_per_l": 745.0,
            "purchase_g": 2000.0, "purchase_date": date(75)
        }))?)?
        .lot
        .id;
    let brazil = inventory
        .add_lot(from_json(json!({
            "name": "Brazil Low Tide", "batch_code": "BRLT",
            "origin_country": "Brazil", "region": "Sul de Minas", "producer": "Low Tide (demo)",
            "altitude": {"min_m": 1100}, "species": "arabica",
            "varieties": ["Yellow Catuai"], "process": "natural", "drying": "patio",
            "harvest": "2025/26", "screen_size": "17/18", "moisture_pct": 11.2,
            "density_g_per_l": 690.0, "purchase_g": 3000.0, "purchase_date": date(70)
        }))?)?
        .lot
        .id;
    let kenya = inventory
        .add_lot(from_json(json!({
            "name": "Kenya Paper Kite", "batch_code": "KEPK",
            "origin_country": "Kenya", "region": "Nyeri", "producer": "Paper Kite (demo)",
            "altitude": {"min_m": 1700, "max_m": 1850}, "species": "arabica",
            "varieties": ["SL28", "SL34"], "process": "washed", "drying": "raised_beds",
            "harvest": "2025/26", "grade": "AA", "moisture_pct": 10.9, "density_g_per_l": 760.0,
            "purchase_g": 1000.0, "purchase_date": date(20)
        }))?)?
        .lot
        .id;
    inventory.add_lot(from_json(json!({
        "name": "Colombia Slow Sunday decaf", "batch_code": "COSS",
        "origin_country": "Colombia", "region": "Huila", "producer": "Slow Sunday (demo)",
        "species": "arabica", "varieties": ["Caturra"], "process": "washed",
        "decaf": "ethyl_acetate", "harvest": "2025/26",
        "purchase_g": 1000.0, "purchase_date": date(9)
    }))?)?;

    let filter_1 = Plan {
        charge_c: 200.0,
        crack_c: 194.0,
        drop_c: 205.0,
        actions: recipe(88.0, 82.0, 48.0),
        goal: RoastGoal::Filter,
    };
    let filter_2 = Plan {
        actions: recipe(92.0, 82.0, 56.0),
        ..filter_1.clone()
    };
    let espresso = Plan {
        charge_c: 195.0,
        crack_c: 191.5,
        drop_c: 206.5,
        actions: recipe(84.0, 80.0, 52.0),
        goal: RoastGoal::Espresso,
    };

    let light = profiles.create(
        NewProfile {
            name: "Washed, light filter".into(),
            description: Some("Quick drying, a calm first crack, short development.".into()),
            intended_beans: Some("Dense washed coffees from high altitude".into()),
            batch_size_g: Some(BATCH_G),
            target: filter_1.target(now)?,
            change_note: Some("First plan".into()),
        },
        Some(MACHINE.into()),
    )?;
    let light_1 = light.versions[0].id;
    let light_2 = profiles
        .add_version(
            light.profile.id,
            NewVersion {
                target: filter_2.target(now)?,
                change_note: Some(
                    "More heat at first crack: the rate of rise fell too fast there".into(),
                ),
                parent_version: None,
            },
        )?
        .versions[0]
        .id;
    let chocolate = profiles
        .create(
            NewProfile {
                name: "Natural, chocolate espresso".into(),
                description: Some("Gentle start, longer development for body.".into()),
                intended_beans: Some("Brazilian naturals".into()),
                batch_size_g: Some(BATCH_G),
                target: espresso.target(now)?,
                change_note: Some("First plan".into()),
            },
            Some(MACHINE.into()),
        )?
        .versions[0]
        .id;

    // Days ago, lot, its name, batch number, plan, version, how the beans
    // take the heat, roasted weight, colour of the ground coffee.
    #[rustfmt::skip]
    let roasts = [
        (66, brazil, "Brazil Low Tide", "BRLT-001", &espresso, chocolate, 0.95, 167.2, 58.0),
        (59, brazil, "Brazil Low Tide", "BRLT-002", &espresso, chocolate, 1.03, 166.1, 56.0),
        (52, ethiopia, "Ethiopia Morning Kettle", "ETMK-001", &filter_1, light_1, 0.97, 172.8, 78.0),
        (45, ethiopia, "Ethiopia Morning Kettle", "ETMK-002", &filter_1, light_1, 1.01, 172.1, 76.0),
        (38, brazil, "Brazil Low Tide", "BRLT-003", &espresso, chocolate, 1.00, 166.6, 57.0),
        (31, ethiopia, "Ethiopia Morning Kettle", "ETMK-003", &filter_2, light_2, 1.00, 172.4, 77.0),
        (24, ethiopia, "Ethiopia Morning Kettle", "ETMK-004", &filter_2, light_2, 1.02, 172.0, 76.0),
        (16, kenya, "Kenya Paper Kite", "KEPK-001", &filter_2, light_2, 0.96, 172.9, 79.0),
        (10, brazil, "Brazil Low Tide", "BRLT-004", &espresso, chocolate, 1.01, 166.4, 57.0),
        (5, ethiopia, "Ethiopia Morning Kettle", "ETMK-005", &filter_2, light_2, 0.99, 172.5, 77.0),
        (2, kenya, "Kenya Paper Kite", "KEPK-002", &filter_2, light_2, 1.00, 172.3, 77.0),
    ];
    let mut ids = std::collections::HashMap::new();
    for (days, lot, name, batch_no, plan, version, transfer, weight, colour) in roasts {
        let mut r = roast(&plan.spec(transfer, 0.12), morning(days));
        r.title = name.into();
        r.green_lot_id = Some(lot);
        r.batch = BatchInfo {
            green_weight_g: Some(BATCH_G),
            roasted_weight_g: Some(weight),
            beans: Some(name.into()),
            batch_no: Some(batch_no.into()),
        };
        r.plan = Some(RoastPlan {
            goal: Some(plan.goal),
            profile_version_id: Some(version),
            ..RoastPlan::default()
        });
        r.profile_version_id = Some(version);
        r.roast_degree = Some(RoastDegree {
            scale: ColorScale::Agtron,
            whole_bean: Some(colour - 6.0),
            ground: Some(colour),
        });
        r.ambient = Some(Ambient {
            temperature_c: Some(19.0 + (days % 4) as f64),
            humidity_pct: Some(44.0 + (days % 7) as f64),
            pressure_hpa: Some(1011.0),
        });
        if batch_no == "ETMK-002" {
            r.notes.push(Note {
                t: None,
                text: "The rate of rise fell from 9 to 4 °C/min after first crack.".into(),
                origin: EventOrigin::Human,
            });
        }
        archive
            .save(&r)
            .map_err(|e| Fail::internal(e.to_string()))?;
        inventory.sync_roast_debit(&r)?;
        ids.insert(batch_no, r.id);
    }
    inventory.update_lot(
        kenya,
        LotPatch {
            next_roast: Some("Drop 1 °C earlier: the last cup was a little dry.".into()),
            ..LotPatch::default()
        },
    )?;

    #[rustfmt::skip]
    let tasted = [
        ("BRLT-001", Tasted { after_days: 10, scores: [7.0, 7.0, 6.5, 5.5, 8.0, 7.5, 7.0, 7.0], total: 82.5,
            words: &["hazelnut", "cocoa"], notes: "Round, a little flat.", brew: "Espresso 18 g / 40 g" }),
        ("BRLT-003", Tasted { after_days: 9, scores: [7.5, 7.5, 7.5, 6.0, 8.0, 8.0, 7.5, 7.5], total: 84.0,
            words: &["milk chocolate", "roasted almond", "caramel"], notes: "The best of the three.", brew: "Espresso 18 g / 40 g" }),
        ("ETMK-002", Tasted { after_days: 11, scores: [8.0, 7.0, 6.5, 7.5, 6.0, 6.5, 6.5, 7.0], total: 83.0,
            words: &["black tea", "lemon", "bread"], notes: "A baked note behind the citrus.", brew: "V60 15 g / 250 g" }),
        ("ETMK-003", Tasted { after_days: 10, scores: [8.5, 8.5, 8.0, 8.5, 6.5, 8.0, 8.0, 8.5], total: 87.0,
            words: &["jasmine", "peach", "bergamot"], notes: "Clean and sweet, nothing baked.", brew: "V60 15 g / 250 g" }),
        ("KEPK-001", Tasted { after_days: 9, scores: [8.0, 8.5, 7.0, 9.0, 7.0, 7.5, 7.5, 8.0], total: 86.0,
            words: &["blackcurrant", "grapefruit"], notes: "Juicy; the finish is a little dry.", brew: "V60 15 g / 250 g" }),
    ];
    let cuppings = Cuppings::new(Arc::clone(store));
    for (batch_no, c) in tasted {
        let roast = store
            .roast(ids[batch_no])
            .map_err(|e| Fail::internal(e.to_string()))?
            .ok_or_else(|| Fail::internal("demo roast missing"))?
            .roast;
        let [
            fragrance,
            flavor,
            aftertaste,
            acidity,
            body,
            sweetness,
            balance,
            overall,
        ] = c.scores;
        cuppings.create(
            roast.id,
            NewCupping {
                cupped_at: Some(roast.roasted_at + Duration::days(c.after_days)),
                scores: CuppingScores {
                    fragrance_aroma: Some(fragrance),
                    flavor: Some(flavor),
                    aftertaste: Some(aftertaste),
                    acidity: Some(acidity),
                    body: Some(body),
                    sweetness: Some(sweetness),
                    balance: Some(balance),
                    overall: Some(overall),
                },
                overall_score: Some(c.total),
                descriptors: c.words.iter().map(|w| (*w).to_owned()).collect(),
                notes: Some(c.notes.into()),
                brew_method: Some(c.brew.into()),
                ..NewCupping::default()
            },
            now,
        )?;
    }

    let experiments = Experiments::new(Arc::clone(store), archive);
    let e = experiments.create(NewExperiment {
        hypothesis: "The baked note comes from the rate of rise falling after first crack".into(),
        change: "Burner 8 points higher from first crack on".into(),
        variable: None,
        expected_outcome: Some("Fruit instead of bread in the cup".into()),
        profile_version_id: Some(light_2),
        roast_ids: vec![ids["ETMK-002"], ids["ETMK-003"]],
    })?;
    let done: ExperimentPatch = from_json(json!({
        "status": "done",
        "conclusion": "Confirmed: no baked note, 87 instead of 83 points. Kept as version 2."
    }))?;
    experiments.update(e.id, done)?;

    let care = Maintenance::new(Arc::clone(store));
    for (name, roasts, days, done_days) in [
        ("Empty the chaff collector", Some(2), None, 3),
        ("Clean the cooling tray and its fan", Some(10), None, 40),
        ("Brush the exhaust pipe", None, Some(60), 35),
    ] {
        let task = care.create(
            NewTask {
                name: name.into(),
                interval_roasts: roasts,
                interval_days: days,
                ..NewTask::default()
            },
            day(75),
        )?;
        let done = DoneReq {
            done_at: Some(day(done_days)),
            note: None,
        };
        care.done(task.task.id, done, now)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_fills_its_own_folder_and_touches_no_other() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("demo");
        prepare(&dir).unwrap();
        // A second start begins afresh.
        prepare(&dir).unwrap();
        let store = Store::open(&crate::database_path(&dir)).unwrap();
        assert_eq!(store.roast_summaries().unwrap().len(), 11);
        assert_eq!(store.cuppings(None).unwrap().len(), 5);

        let other = tmp.path().join("other");
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("roastmcp.sqlite"), "mine").unwrap();
        assert!(prepare(&other).is_err());
        assert_eq!(
            std::fs::read_to_string(other.join("roastmcp.sqlite")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn the_made_up_roasts_look_like_roasts() {
        let tmp = tempfile::tempdir().unwrap();
        prepare(tmp.path()).unwrap();
        let store = Store::open(&crate::database_path(tmp.path())).unwrap();
        for r in store.roasts_since(DateTime::UNIX_EPOCH).unwrap() {
            let t = |k| r.roast_time(r.event(k).unwrap_or_else(|| panic!("{k} missing")).t);
            let (dry, crack, drop) = (
                t(EventKind::DryEnd),
                t(EventKind::FirstCrackStart),
                t(EventKind::Drop),
            );
            let dtr = (drop - crack) / drop * 100.0;
            println!(
                "{:?} dry {dry} crack {crack} drop {drop} dtr {dtr:.1}",
                r.batch.batch_no
            );
            // The burner went down at first crack, as the recipe says.
            let burner = |at: f64| {
                let s = r.samples.iter().find(|s| r.roast_time(s.t) >= at);
                s.unwrap().actuators[&Actuator::Burner]
            };
            assert!(burner(crack + 5.0) < burner(crack - 5.0) - 10.0);
            assert!((200.0..360.0).contains(&dry), "dry end at {dry}");
            assert!((400.0..640.0).contains(&crack), "first crack at {crack}");
            assert!((10.0..25.0).contains(&dtr), "development {dtr} %");
        }
    }
}
