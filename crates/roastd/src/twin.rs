//! The digital twin in the daemon (ADR 0025): what a recipe is expected to do
//! on this roaster, before anyone roasts it. It reads the archive and
//! computes; it commands nothing.
//!
//! The model is fitted to the machine's roasts when a preview is first asked
//! for, and again after a roast was added or changed. How far predictions are
//! off is measured on the way, by leaving each roast out once.

use std::sync::{Arc, Mutex, PoisonError};

use roast_control::{RecipeInput, RecipeRun};
use roast_core::{
    Actuator, ActuatorValues, EventKind, PlannedAction, ProfileTarget, Roast, RoastOrigin, design,
};
use roast_store::Store;
use roast_twin::evaluation::{Case, leave_one_out, within};
use roast_twin::{Calibration, Inputs, Recording, advance, fit_lot, fit_machine};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::engine::Fail;

/// The machine whose parameters the model starts from.
const HOME_MACHINE: &str = "skywalker-cubean-plus";
/// With fewer roasts neither a fit nor its spread says much.
const FEWEST_ROASTS: usize = 4;
/// The newest roasts count; more would only take longer.
const MOST_ROASTS: usize = 40;
/// The spread holds this share of the roasts.
const SPREAD_SHARE: f64 = 0.8;
/// The spread is kept for every so many seconds of a roast.
const SPREAD_EVERY_S: usize = 30;
/// Seconds between two points of the answer.
const POINT_EVERY_S: usize = 5;
/// The longest roast a preview computes, s.
const LONGEST_S: f64 = 1800.0;
/// Before this the probe still falls from the preheat to the beans, s.
const TURNING_BY_S: f64 = 60.0;
pub(crate) const DEFAULT_BATCH_G: f64 = 200.0;
const DEFAULT_AIR_PCT: f64 = 20.0;
/// How far 80 % of the live forecasts were off after 1, 2, 3 and 4 minutes on
/// a real Cubean+ (docs/research/twin-accuracy.md). The simulator shows them
/// too: it is its own model, and an exact forecast would teach the wrong
/// thing.
const MEASURED_SPREAD_C: [f64; 4] = [1.3, 2.1, 2.5, 2.6];

/// `POST /api/twin/preview`.
#[derive(Debug, Clone, Deserialize)]
pub struct PreviewReq {
    /// The plan: its first point is the charge temperature, its recipe is
    /// followed, its last point is DROP.
    pub target: ProfileTarget,
    /// Green weight, g (default 200).
    #[serde(default)]
    pub batch_g: Option<f64>,
    /// Machine profile id (default: the Cubean+).
    #[serde(default)]
    pub machine: Option<String>,
    /// The green coffee, to use what its roasts showed.
    #[serde(default)]
    pub lot_id: Option<Uuid>,
}

/// What to expect of a recipe.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Preview {
    /// Fitted to this machine's roasts; otherwise the built-in values of a
    /// Cubean+ were used and the spread is not known.
    pub calibrated: bool,
    /// Roasts the fit is based on.
    pub roasts: usize,
    /// How many of them are of the lot asked for.
    pub lot_roasts: usize,
    /// From CHARGE to the planned DROP.
    pub points: Vec<PreviewPoint>,
    /// When the plan's dry end temperature is expected, s since CHARGE.
    pub dry_end_s: Option<f64>,
    /// When the plan's first crack temperature is expected, s since CHARGE.
    pub first_crack_s: Option<f64>,
    /// At the time the plan drops.
    pub drop: PreviewPoint,
}

/// One moment of a preview.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PreviewPoint {
    /// Seconds since CHARGE.
    pub t: f64,
    pub bt: f64,
    /// 80 % of the roasts were between `low` and `high`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub high: Option<f64>,
}

/// A machine's fit and the roasts it came from.
#[derive(Debug, Clone)]
struct Fitted {
    machine: String,
    /// The state of the archive it was made from.
    archive: (u32, String),
    calibration: Calibration,
    cases: Vec<Case>,
    /// ± °C per [`SPREAD_EVERY_S`]; empty without a fit.
    spread: Vec<f64>,
    /// ± °C of a live forecast after 1, 2, 3 and 4 minutes.
    live: [f64; 4],
}

/// What a live forecast needs: the model, and how far to trust it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LiveModel {
    pub(crate) calibration: Calibration,
    ahead: [f64; 4],
    spread: Vec<f64>,
}

impl LiveModel {
    /// The simulator runs on the default parameters.
    pub(crate) fn simulator() -> Self {
        LiveModel {
            calibration: Calibration::default(),
            ahead: MEASURED_SPREAD_C,
            spread: Vec::new(),
        }
    }

    /// ± °C, `ahead` seconds from now, at `since` seconds after CHARGE.
    /// Beyond four minutes nothing was measured: there it is at least as wide
    /// as the preview's, which knows nothing of the roast.
    pub(crate) fn spread(&self, ahead: usize, since: f64) -> f64 {
        let minutes = ahead as f64 / 60.0;
        let known = |i: usize| {
            if i == 0 {
                0.0
            } else {
                self.ahead[i.min(4) - 1]
            }
        };
        let i = minutes as usize;
        let near = known(i) + (known(i + 1) - known(i)) * minutes.fract();
        if i < 4 {
            return near;
        }
        spread_at(&self.spread, since as usize + ahead).map_or(near, |s| s.max(near))
    }
}

impl Fitted {
    fn of_lot(&self, lot: Option<Uuid>) -> Vec<&Recording> {
        let lot = lot.map(|id| id.to_string());
        self.cases
            .iter()
            .filter(|c| lot.is_some() && c.lot == lot)
            .map(|c| &c.recording)
            .collect()
    }
}

/// Fits the model when needed and keeps the last fit.
#[derive(Debug)]
pub struct Twin {
    store: Arc<Store>,
    fitted: Mutex<Option<Fitted>>,
}

impl Twin {
    #[must_use]
    pub fn new(store: Arc<Store>) -> Self {
        Twin {
            store,
            fitted: Mutex::new(None),
        }
    }

    /// What the plan's recipe is expected to do. Slow (seconds) the first
    /// time and after a roast was saved: call it where blocking is allowed.
    ///
    /// # Errors
    ///
    /// Fails when the plan cannot be computed, when the machine has too few
    /// roasts, or on a database error.
    pub fn preview(&self, req: &PreviewReq) -> Result<Preview, Fail> {
        let machine = match req.machine.as_deref() {
            None | Some("simulator") => HOME_MACHINE,
            Some(m) => m,
        };
        let batch_kg = req.batch_g.unwrap_or(DEFAULT_BATCH_G) / 1000.0;
        if !(0.02..=5.0).contains(&batch_kg) {
            return Err(Fail::bad("batch_g must be between 20 and 5000"));
        }
        let fitted = self.fitted(machine)?;
        let of_lot = fitted.of_lot(req.lot_id);
        let calibrated = !fitted.spread.is_empty();
        let calibration = if calibrated {
            fit_lot(&fitted.calibration, &of_lot)
        } else {
            fitted.calibration
        };
        let run = simulate(&calibration, &req.target, batch_kg)?;
        let point = |t: usize| {
            let bt = run.bt[t];
            let spread = spread_at(&fitted.spread, t);
            PreviewPoint {
                t: t as f64,
                bt: round1(bt),
                low: spread.map(|s| round1(bt - s)),
                high: spread.map(|s| round1(bt + s)),
            }
        };
        let last = run.bt.len() - 1;
        let mut points: Vec<PreviewPoint> = (0..last).step_by(POINT_EVERY_S).map(point).collect();
        points.push(point(last));
        Ok(Preview {
            calibrated,
            roasts: if calibrated { fitted.cases.len() } else { 0 },
            lot_roasts: if calibrated { of_lot.len() } else { 0 },
            points,
            dry_end_s: run.dry_end_s,
            first_crack_s: run.first_crack_s,
            drop: point(last),
        })
    }

    /// The model for a roast on `machine`; `None` while the machine has too
    /// few roasts to say how far a forecast is off. Slow like `preview`.
    pub(crate) fn live(&self, machine: &str, lot: Option<Uuid>) -> Result<Option<LiveModel>, Fail> {
        if machine == "simulator" {
            return Ok(Some(LiveModel::simulator()));
        }
        let fitted = self.fitted(machine)?;
        if fitted.spread.is_empty() {
            return Ok(None);
        }
        let of_lot = fitted.of_lot(lot);
        Ok(Some(LiveModel {
            calibration: fit_lot(&fitted.calibration, &of_lot),
            ahead: fitted.live,
            spread: fitted.spread.clone(),
        }))
    }

    fn fitted(&self, machine: &str) -> Result<Fitted, Fail> {
        // Held while fitting: a second question waits for the same answer
        // instead of computing it again.
        let mut kept = self.fitted.lock().unwrap_or_else(PoisonError::into_inner);
        let db = |e: roast_store::Error| Fail::internal(e.to_string());
        let archive = self.store.roasts_stamp().map_err(db)?;
        if let Some(f) = kept.as_ref()
            && f.machine == machine
            && f.archive == archive
        {
            return Ok(f.clone());
        }
        let roasts = self
            .store
            .roasts_since(chrono::DateTime::UNIX_EPOCH)
            .map_err(db)?;
        let cases: Vec<Case> = roasts
            .iter()
            .filter(|r| r.origin != RoastOrigin::Simulated && is_on(r, machine))
            .filter_map(|r| {
                Some(Case {
                    recording: Recording::from_roast(r).ok()?,
                    lot: r.green_lot_id.map(|id| id.to_string()),
                })
            })
            .take(MOST_ROASTS)
            .collect();
        let start = Calibration::default();
        let (calibration, (spread, live)) = if cases.len() >= FEWEST_ROASTS {
            let all: Vec<&Recording> = cases.iter().map(|c| &c.recording).collect();
            (fit_machine(&start, &all), spreads(&start, &cases))
        } else if machine == HOME_MACHINE {
            (start, (Vec::new(), MEASURED_SPREAD_C))
        } else {
            return Err(Fail::conflict(
                format!(
                    "the forecast needs at least {FEWEST_ROASTS} finished roasts on this roaster; there are {}",
                    cases.len()
                ),
                None,
            ));
        };
        let fitted = Fitted {
            machine: machine.to_owned(),
            archive,
            calibration,
            cases,
            spread,
            live,
        };
        *kept = Some(fitted.clone());
        Ok(fitted)
    }
}

/// Whether a roast was made on this machine. Artisan writes the machine in
/// its own words ("Skywalker Series - Cubean +"): it counts when all words of
/// the id are among them.
fn is_on(roast: &Roast, machine: &str) -> bool {
    let Some(name) = roast.machine.as_deref() else {
        return false;
    };
    if name == machine {
        return true;
    }
    let name = name.to_lowercase().replace('+', " plus ");
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
    matches!(roast.origin, RoastOrigin::ImportedAlog { .. })
        && machine.split('-').all(|w| words.contains(&w))
}

/// How far the roasts strayed from what was predicted for them: before the
/// roast per [`SPREAD_EVERY_S`] (few roasts last long: the last known value
/// goes on), and live after 1, 2, 3 and 4 minutes.
fn spreads(start: &Calibration, cases: &[Case]) -> (Vec<f64>, [f64; 4]) {
    let outcomes = leave_one_out(start, cases);
    let mut out: Vec<f64> = Vec::new();
    for i in 0..=(LONGEST_S as usize / SPREAD_EVERY_S) {
        let t = (i * SPREAD_EVERY_S) as f64;
        let errors: Vec<f64> = outcomes
            .iter()
            .filter_map(|o| {
                let (at, e) = o.preview_c.iter().find(|(at, _)| *at >= t)?;
                (at - t < SPREAD_EVERY_S as f64).then_some(*e)
            })
            .collect();
        let s = if errors.len() >= FEWEST_ROASTS {
            within(&errors, SPREAD_SHARE)
        } else {
            out.last().copied().unwrap_or(0.0)
        };
        out.push(s);
    }
    let mut live = MEASURED_SPREAD_C;
    for (i, l) in live.iter_mut().enumerate() {
        let errors: Vec<f64> = outcomes.iter().flat_map(|o| o.ahead_c[i].clone()).collect();
        if errors.len() >= FEWEST_ROASTS {
            *l = within(&errors, SPREAD_SHARE);
        }
    }
    (out, live)
}

fn spread_at(spread: &[f64], t: usize) -> Option<f64> {
    let i = t / SPREAD_EVERY_S;
    let a = *spread.get(i).or(spread.last())?;
    let b = spread.get(i + 1).copied().unwrap_or(a);
    let f = (t % SPREAD_EVERY_S) as f64 / SPREAD_EVERY_S as f64;
    Some(a + (b - a) * f)
}

/// Follows a recipe through a predicted curve with the same runner as a real
/// roast. An event comes where the curve reaches its temperature.
pub(crate) struct RecipeAhead {
    recipe: Option<RecipeRun>,
    current: ActuatorValues,
    events: Vec<(EventKind, f64)>,
    marks: Vec<(EventKind, f64)>,
    last_bt: Option<f64>,
}

impl RecipeAhead {
    /// `events` happened already (s since CHARGE); `marks` are the
    /// temperatures of those to come. Without a recipe `current` stays.
    pub(crate) fn new(
        recipe: Option<RecipeRun>,
        current: ActuatorValues,
        events: Vec<(EventKind, f64)>,
        marks: Vec<(EventKind, f64)>,
    ) -> Self {
        RecipeAhead {
            recipe,
            current,
            events,
            marks,
            last_bt: None,
        }
    }

    fn time_of(&self, kind: EventKind) -> Option<f64> {
        self.events
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, t)| *t)
    }

    /// Burner and air from `t` on, when the probe reads `bt`. Asked in the
    /// order of time.
    pub(crate) fn controls(&mut self, t: f64, bt: f64) -> (f64, f64) {
        let rising = self.last_bt.replace(bt).is_some_and(|last| bt > last);
        if self.time_of(EventKind::TurningPoint).is_none() {
            if t >= TURNING_BY_S && rising {
                self.events.push((EventKind::TurningPoint, t));
            }
        } else {
            for i in 0..self.marks.len() {
                let (kind, at) = self.marks[i];
                if bt >= at && self.time_of(kind).is_none() {
                    self.events.push((kind, t));
                }
            }
        }
        if let Some(run) = &mut self.recipe {
            run.update(&RecipeInput {
                since_charge: t,
                bt: Some(bt),
                events: &self.events,
                current: &self.current,
            });
            let due: Vec<(usize, PlannedAction)> = run
                .to_apply(t)
                .iter()
                .map(|step| (step.step, step.action))
                .collect();
            for (step, action) in due {
                let before = self.current.insert(action.actuator, action.value);
                run.sent(step, before, action.value);
            }
        }
        let value = |a| self.current.get(&a).copied().unwrap_or(0.0);
        (value(Actuator::Burner), value(Actuator::Air))
    }
}

/// A roast that only took place in the model.
struct Run {
    /// Probe, one value per second from CHARGE to the planned DROP.
    bt: Vec<f64>,
    dry_end_s: Option<f64>,
    first_crack_s: Option<f64>,
}

/// Follows the plan's recipe with the same runner as a real roast.
fn simulate(c: &Calibration, target: &ProfileTarget, batch_kg: f64) -> Result<Run, Fail> {
    if target.points.len() < 2 {
        return Err(Fail::bad("the plan has no curve"));
    }
    let charge = target.points[0].bt_c;
    let (_, m) = design::from_target(target);
    let drop_s = m.drop.t;
    if !(60.0..=LONGEST_S).contains(&drop_s) || !(50.0..=300.0).contains(&charge) {
        return Err(Fail::bad(
            "the plan's times or temperatures are not a roast",
        ));
    }
    if !target
        .actions
        .iter()
        .any(|a| a.actuator == Actuator::Burner)
    {
        return Err(Fail::bad("the recipe has no burner step"));
    }

    // Until the first step the burner holds what the preheat left.
    let air = at_start(&target.actions, Actuator::Air).unwrap_or(DEFAULT_AIR_PCT);
    let mut current = ActuatorValues::new();
    current.insert(Actuator::Air, air);
    current.insert(Actuator::Burner, c.params.holding_burner(charge, air));

    let mut ahead = RecipeAhead::new(
        Some(RecipeRun::new(&target.actions)),
        current,
        Vec::new(),
        vec![
            (EventKind::DryEnd, m.dry_end.bt),
            (EventKind::FirstCrackStart, m.first_crack.bt),
        ],
    );
    let mut state = c.at_charge(charge, batch_kg);
    let mut bt = Vec::new();
    for s in 0..=drop_s.round() as usize {
        bt.push(state.probe_c);
        let (burner, air) = ahead.controls(s as f64, state.probe_c);
        let inputs = Inputs {
            burner,
            air,
            batch_kg,
        };
        state = advance(&c.params, state, &inputs, 1.0);
    }
    Ok(Run {
        bt,
        dry_end_s: ahead.time_of(EventKind::DryEnd),
        first_crack_s: ahead.time_of(EventKind::FirstCrackStart),
    })
}

/// The value the recipe sets at CHARGE.
fn at_start(actions: &[PlannedAction], actuator: Actuator) -> Option<f64> {
    actions
        .iter()
        .find(|a| {
            a.actuator == actuator
                && matches!(a.trigger, roast_core::ActionTrigger::Time { roast_time_s } if roast_time_s <= 0.0)
        })
        .map(|a| a.value)
}

pub(crate) fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use roast_core::{ActionTrigger, RecipeAnchor};

    fn step(trigger: ActionTrigger, actuator: Actuator, value: f64) -> PlannedAction {
        PlannedAction {
            trigger,
            actuator,
            value,
        }
    }

    fn plan(development_burner: f64) -> ProfileTarget {
        let m = design::Milestones {
            charge: 200.0,
            dry_end: design::CurvePoint {
                t: 270.0,
                bt: 150.0,
            },
            first_crack: design::CurvePoint {
                t: 480.0,
                bt: 190.0,
            },
            drop: design::CurvePoint {
                t: 590.0,
                bt: 203.0,
            },
        };
        let at = |s| ActionTrigger::Time { roast_time_s: s };
        design::to_target(
            &design::template_curve(&m),
            &m,
            &[
                step(at(0.0), Actuator::Burner, 88.0),
                step(at(0.0), Actuator::Air, 20.0),
                step(at(290.0), Actuator::Burner, 80.0),
                step(
                    ActionTrigger::Event {
                        event: RecipeAnchor::FirstCrackStart,
                        offset_s: 0.0,
                    },
                    Actuator::Burner,
                    development_burner,
                ),
            ],
        )
    }

    fn twin() -> (tempfile::TempDir, Twin) {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&dir.path().join("t.sqlite")).unwrap());
        (dir, Twin::new(store))
    }

    fn req(target: ProfileTarget) -> PreviewReq {
        PreviewReq {
            target,
            batch_g: None,
            machine: None,
            lot_id: None,
        }
    }

    #[test]
    fn without_roasts_it_uses_the_built_in_machine_and_claims_no_spread() {
        let (_dir, twin) = twin();
        let p = twin.preview(&req(plan(50.0))).unwrap();
        assert!(!p.calibrated);
        assert_eq!((p.roasts, p.lot_roasts), (0, 0));
        assert_eq!(p.points[0].bt, 200.0);
        assert_eq!(p.drop.t, 590.0);
        assert!(p.points.iter().all(|x| x.low.is_none()));
        assert!(p.dry_end_s.unwrap() < p.first_crack_s.unwrap());
    }

    #[test]
    fn a_step_after_first_crack_comes_with_the_simulated_one() {
        let (_dir, twin) = twin();
        let low = twin.preview(&req(plan(20.0))).unwrap();
        let high = twin.preview(&req(plan(80.0))).unwrap();
        assert_eq!(low.first_crack_s, high.first_crack_s);
        let crack = low.first_crack_s.unwrap();
        for (a, b) in low.points.iter().zip(&high.points) {
            if a.t <= crack {
                assert_eq!(a.bt, b.bt);
            }
        }
        assert!(low.drop.bt < high.drop.bt - 1.0);
    }

    #[test]
    fn a_strange_machine_needs_roasts_of_its_own() {
        let (_dir, twin) = twin();
        let mut r = req(plan(50.0));
        r.machine = Some("other-roaster".into());
        assert_eq!(twin.preview(&r).unwrap_err().status, 409);
        // The simulator behaves like the Cubean+.
        r.machine = Some("simulator".into());
        assert!(twin.preview(&r).is_ok());
    }

    #[test]
    fn refuses_what_is_no_roast() {
        let (_dir, twin) = twin();
        assert_eq!(
            twin.preview(&req(ProfileTarget::default()))
                .unwrap_err()
                .status,
            400
        );
        let mut no_heat = plan(50.0);
        no_heat.actions.clear();
        assert_eq!(twin.preview(&req(no_heat)).unwrap_err().status, 400);
        let mut heavy = req(plan(50.0));
        heavy.batch_g = Some(0.0);
        assert_eq!(twin.preview(&heavy).unwrap_err().status, 400);
    }

    fn roast(machine: Option<&str>, origin: RoastOrigin) -> Roast {
        let mut r: Roast = serde_json::from_value(serde_json::json!({
            "id": Uuid::new_v4(),
            "title": "test",
            "roasted_at": "2026-01-01T10:00:00Z",
            "sampling_interval_s": 5.0,
            "batch": { "green_weight_g": 200.0 },
            "origin": { "kind": "recorded" },
            "samples": [],
        }))
        .unwrap();
        r.machine = machine.map(str::to_owned);
        r.origin = origin;
        r
    }

    #[test]
    fn knows_the_machine_in_artisans_words() {
        let artisan = || RoastOrigin::ImportedAlog {
            file_name: "a.alog".into(),
            artisan_version: None,
        };
        let on = |m: Option<&str>, o| is_on(&roast(m, o), HOME_MACHINE);
        assert!(on(Some(HOME_MACHINE), RoastOrigin::Recorded));
        assert!(on(Some("Skywalker Series - Cubean +"), artisan()));
        assert!(!on(Some("Skywalker V1"), artisan()));
        assert!(!on(Some("other"), RoastOrigin::Recorded));
        assert!(!on(None, artisan()));
    }

    #[test]
    fn learns_from_the_roasts_and_again_when_one_is_added() {
        let (_dir, twin) = twin();
        // A roaster with a stronger heater than the built-in one.
        let mut real = Calibration::default();
        real.params.heater_w *= 1.15;
        let save = |k: usize| {
            let mut r = roast(Some(HOME_MACHINE), RoastOrigin::Recorded);
            let mut target = plan(45.0 + k as f64);
            target.points[0].bt_c = 195.0 + k as f64;
            let run = simulate(&real, &target, 0.2).unwrap();
            for (s, bt) in run.bt.iter().enumerate().step_by(5) {
                let mut x = roast_core::Sample::bt(s as f64, *bt);
                let burner = if s < 290 {
                    88.0
                } else if (s as f64) < run.first_crack_s.unwrap() {
                    80.0
                } else {
                    45.0 + k as f64
                };
                x.actuators.insert(Actuator::Burner, burner);
                x.actuators.insert(Actuator::Air, 20.0);
                r.samples.push(x);
            }
            for (kind, t) in [(EventKind::Charge, 0.0), (EventKind::Drop, 590.0)] {
                r.events.push(roast_core::RoastEvent {
                    t,
                    kind,
                    origin: roast_core::EventOrigin::Human,
                    bt: None,
                });
            }
            twin.store
                .save_roast(&r, &serde_json::json!({}), None)
                .unwrap();
        };
        for k in 0..3 {
            save(k);
        }
        let target = plan(55.0);
        assert!(!twin.preview(&req(target.clone())).unwrap().calibrated);
        save(3);
        let p = twin.preview(&req(target.clone())).unwrap();
        assert!(p.calibrated);
        assert_eq!(p.roasts, 4);
        let truth = simulate(&real, &target, 0.2).unwrap();
        let off = p.drop.bt - truth.bt.last().unwrap();
        assert!(off.abs() < 1.5, "{off}");
        let untaught = simulate(&Calibration::default(), &target, 0.2).unwrap();
        let untaught_off = untaught.bt.last().unwrap() - truth.bt.last().unwrap();
        assert!(untaught_off.abs() > 3.0, "{untaught_off}");
        assert!(p.drop.low.unwrap() <= p.drop.bt && p.drop.bt <= p.drop.high.unwrap());
    }
}
