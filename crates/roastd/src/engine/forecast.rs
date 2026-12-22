//! Where the running roast is heading (ADR 0025): the digital twin follows
//! the readings from CHARGE on and carries the rest of the recipe forward.
//!
//! Display only. Nothing here reaches an actuator, and neither the autopilot
//! nor the recipe runner, the cooling before DROP or the safety layer reads
//! it: they keep their own projection.

use roast_control::RecipeRun;
use roast_core::{Actuator, ActuatorValues, EventKind, Roast};
use roast_twin::{Observer, Trust};
use serde::Serialize;

use super::{Engine, Msg, Point, RoastState};
use crate::twin::{DEFAULT_BATCH_G, LiveModel, RecipeAhead, round1};

/// How far the curve is shown, s.
const SHOWN_S: usize = 240;
/// Seconds between two of its points.
const POINT_EVERY_S: usize = 10;
/// How far ahead the drop temperature is looked for, s.
const DROP_WITHIN_S: usize = 600;

/// The forecast in the snapshot. Times are seconds since CHARGE.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Forecast {
    /// The next four minutes; the first point is now.
    points: Vec<ForecastPoint>,
    /// The plan's drop temperature and when it comes.
    drop: Option<DropWindow>,
    /// The recipe's coming steps are in it; otherwise burner and air stay.
    with_recipe: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
struct ForecastPoint {
    t: f64,
    bt: f64,
    low: f64,
    high: f64,
}

/// When the drop temperature is reached: in 8 of 10 roasts between the two.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
struct DropWindow {
    bt: f64,
    /// `None`: not within ten minutes.
    from_s: Option<f64>,
    /// `None`: perhaps not at all.
    to_s: Option<f64>,
}

/// The twin beside the running roast.
#[derive(Debug, Default)]
pub(super) struct Forecasting {
    model: Option<LiveModel>,
    following: Option<Following>,
    pub(super) current: Option<Forecast>,
}

/// An observer and how far it has come.
#[derive(Debug)]
struct Following {
    charge_t: f64,
    batch_kg: f64,
    observer: Observer,
    /// The last reading it knows.
    t: f64,
    burner: f64,
    air: f64,
}

/// What a forecast starts from.
struct Now<'a> {
    points: &'a [Point],
    /// CHARGE on the clock of the points.
    charge_t: f64,
    batch_kg: f64,
    recipe: Option<&'a RecipeRun>,
    /// The roast's events, s since CHARGE.
    events: Vec<(EventKind, f64)>,
    first_crack_bt: Option<f64>,
    drop_bt: Option<f64>,
}

fn controls(values: &ActuatorValues) -> (f64, f64) {
    let v = |a| values.get(&a).copied().unwrap_or(0.0);
    (v(Actuator::Burner), v(Actuator::Air))
}

impl Forecasting {
    fn use_model(&mut self, model: Option<LiveModel>) {
        self.model = model;
        self.following = None;
        self.current = None;
    }

    /// Takes in the new readings and looks ahead. Another CHARGE or weight
    /// starts over from the points since CHARGE.
    fn update(&mut self, now: &Now<'_>) {
        self.current = None;
        let Some(model) = &self.model else {
            return;
        };
        if self
            .following
            .as_ref()
            .is_some_and(|f| f.charge_t != now.charge_t || f.batch_kg != now.batch_kg)
        {
            self.following = None;
        }
        let from = self.following.as_ref().map_or(now.charge_t, |f| f.t);
        let first = now.points.partition_point(|p| p.t < from);
        for p in &now.points[first..] {
            let (burner, air) = controls(&p.actuators);
            match &mut self.following {
                Some(f) => {
                    f.observer.update(p.t - f.t, f.burner, f.air, p.bt);
                    (f.t, f.burner, f.air) = (p.t, burner, air);
                }
                None => {
                    let Some(bt) = p.bt else { continue };
                    self.following = Some(Following {
                        charge_t: now.charge_t,
                        batch_kg: now.batch_kg,
                        observer: Observer::at_charge(
                            model.calibration,
                            Trust::default(),
                            bt,
                            now.batch_kg,
                        ),
                        t: p.t,
                        burner,
                        air,
                    });
                }
            }
        }
        // The range was measured from dry end on; before it none is claimed.
        if !now.events.iter().any(|(k, _)| *k == EventKind::DryEnd) {
            return;
        }
        let (Some(f), Some(last)) = (&self.following, now.points.last()) else {
            return;
        };
        self.current = Some(look_ahead(model, f, now, &last.actuators));
    }
}

fn look_ahead(
    model: &LiveModel,
    f: &Following,
    now: &Now<'_>,
    current: &ActuatorValues,
) -> Forecast {
    let since = f.t - now.charge_t;
    let mut ahead = RecipeAhead::new(
        now.recipe.cloned(),
        current.clone(),
        now.events.clone(),
        now.first_crack_bt
            .map(|bt| (EventKind::FirstCrackStart, bt))
            .into_iter()
            .collect(),
    );
    let mut curve = vec![f.observer.state().probe_c];
    curve.extend(
        f.observer
            .forecast(DROP_WITHIN_S, |s, bt| ahead.controls(since + s as f64, bt)),
    );
    let spread = |s: usize| model.spread(s, since);
    let points = (0..=SHOWN_S)
        .step_by(POINT_EVERY_S)
        .map(|s| ForecastPoint {
            t: round1(since + s as f64),
            bt: round1(curve[s]),
            low: round1(curve[s] - spread(s)),
            high: round1(curve[s] + spread(s)),
        })
        .collect();
    let reached = |sign: f64, bt: f64| {
        curve
            .iter()
            .enumerate()
            .position(|(s, v)| v + sign * spread(s) >= bt)
            .map(|s| round1(since + s as f64))
    };
    Forecast {
        points,
        drop: now.drop_bt.map(|bt| DropWindow {
            bt,
            from_s: reached(1.0, bt),
            to_s: reached(-1.0, bt),
        }),
        with_recipe: now.recipe.is_some(),
    }
}

impl Engine {
    /// Gets the model for the running recording, in the background: the
    /// first time after a new roast it is fitted, which takes seconds.
    pub(super) fn prepare_forecast(&mut self) {
        self.forecast.use_model(None);
        let Some(roast) = &self.roast else {
            return;
        };
        let (id, lot) = (roast.id, roast.green_lot_id);
        let Some(machine) = self.machine_id() else {
            return;
        };
        let (twin, tx) = (std::sync::Arc::clone(&self.twin), self.tx.clone());
        tokio::task::spawn_blocking(move || {
            let model = twin.live(&machine, lot).unwrap_or_else(|e| {
                tracing::warn!("no forecast for this roast: {}", e.error);
                None
            });
            let _ = tx.send(Msg::Job(Box::new(move |e| {
                let same = |r: &Roast| r.id == id && r.green_lot_id == lot;
                if e.roast.as_ref().is_some_and(same) {
                    e.forecast.use_model(model);
                }
            })));
        });
    }

    /// After each reading.
    pub(super) fn update_forecast(&mut self) {
        let Some((roast, charge_t)) = self
            .roast
            .as_ref()
            .filter(|_| self.state == RoastState::Charged)
            .and_then(|r| Some((r, r.charge_t()?)))
        else {
            self.forecast.current = None;
            return;
        };
        let reference = self.reference.as_ref();
        let now = Now {
            points: &self.points,
            charge_t,
            batch_kg: roast.batch.green_weight_g.unwrap_or(DEFAULT_BATCH_G) / 1000.0,
            recipe: self.recipe.as_ref(),
            events: self.recipe_events(),
            first_crack_bt: self.first_crack.map(|c| c.bt),
            drop_bt: roast.plan.as_ref().and_then(|p| p.drop_bt_c).or_else(|| {
                reference
                    .and_then(|r| r.event(EventKind::Drop))
                    .and_then(|e| e.bt)
            }),
        };
        self.forecast.update(&now);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use roast_core::{ActionTrigger, PlannedAction, RecipeAnchor};
    use roast_twin::{Calibration, Inputs, advance};

    fn recipe() -> Vec<PlannedAction> {
        let step = |trigger, value| PlannedAction {
            trigger,
            actuator: Actuator::Burner,
            value,
        };
        vec![
            step(ActionTrigger::Time { roast_time_s: 0.0 }, 85.0),
            step(
                ActionTrigger::Time {
                    roast_time_s: 380.0,
                },
                65.0,
            ),
            step(
                ActionTrigger::Event {
                    event: RecipeAnchor::FirstCrackStart,
                    offset_s: 0.0,
                },
                45.0,
            ),
        ]
    }

    /// A roast in a machine that heats a little better than the model thinks,
    /// recorded once a second from 100 s before CHARGE on.
    fn roast(first_crack_bt: f64) -> Vec<Point> {
        let mut real = Calibration::default();
        real.params.heater_w *= 1.04;
        let mut current = ActuatorValues::new();
        current.insert(Actuator::Burner, 85.0);
        current.insert(Actuator::Air, 20.0);
        let point = |t: f64, bt: f64, actuators: &ActuatorValues| Point {
            t,
            bt: Some(bt),
            et: None,
            ror: None,
            actuators: actuators.clone(),
        };
        let mut points: Vec<Point> = (0..100).map(|t| point(t as f64, 200.0, &current)).collect();
        let mut state = real.at_charge(200.0, 0.2);
        let mut ahead = RecipeAhead::new(
            Some(RecipeRun::new(&recipe())),
            current.clone(),
            vec![(EventKind::TurningPoint, 75.0)],
            vec![(EventKind::FirstCrackStart, first_crack_bt)],
        );
        for s in 0..=700 {
            // Before the turning point nothing crosses an event's temperature.
            let seen = if s < 100 { 100.0 } else { state.probe_c };
            let (burner, air) = ahead.controls(s as f64, seen);
            current.insert(Actuator::Burner, burner);
            points.push(point(100.0 + s as f64, state.probe_c, &current));
            let inputs = Inputs {
                burner,
                air,
                batch_kg: 0.2,
            };
            state = advance(&real.params, state, &inputs, 1.0);
        }
        points
    }

    fn at<'a>(points: &'a [Point], run: &'a RecipeRun, dry: bool) -> Now<'a> {
        let mut events = vec![(EventKind::Charge, 0.0), (EventKind::TurningPoint, 75.0)];
        if dry {
            events.push((EventKind::DryEnd, 260.0));
        }
        Now {
            points,
            charge_t: 100.0,
            batch_kg: 0.2,
            recipe: Some(run),
            events,
            first_crack_bt: Some(192.0),
            drop_bt: Some(200.0),
        }
    }

    fn ready() -> Forecasting {
        let mut f = Forecasting::default();
        f.use_model(Some(LiveModel::simulator()));
        f
    }

    #[test]
    fn it_carries_the_recipe_forward() {
        let points = roast(192.0);
        let mut run = RecipeRun::new(&recipe());
        run.update(&roast_control::RecipeInput {
            since_charge: 340.0,
            bt: None,
            events: &[],
            current: &points[440].actuators,
        });
        let mut f = ready();
        f.update(&at(&points[..=440], &run, true));
        let now = f.current.unwrap();
        assert!(now.with_recipe);
        assert_eq!(now.points.len(), 25);
        assert_eq!(now.points[0].t, 340.0);
        for p in &now.points[1..] {
            let real = points[100 + p.t as usize].bt.unwrap();
            assert!(p.low <= real && real <= p.high, "{p:?} but {real}");
        }
        let real_drop = points[200..]
            .iter()
            .find(|p| p.bt.unwrap() >= 200.0)
            .unwrap()
            .t
            - 100.0;
        let drop = now.drop.unwrap();
        assert!(drop.from_s.unwrap() <= real_drop && real_drop <= drop.to_s.unwrap());
    }

    #[test]
    fn reading_by_reading_or_all_at_once_is_the_same() {
        let points = roast(192.0);
        let run = RecipeRun::new(&recipe());
        let mut late = ready();
        late.update(&at(&points[..=400], &run, true));
        let mut along = ready();
        for n in 0..=400 {
            along.update(&at(&points[..=n], &run, true));
        }
        assert!(late.current.is_some());
        assert_eq!(late.current, along.current);
    }

    #[test]
    fn it_stays_silent_without_a_model_and_before_dry_end() {
        let points = roast(192.0);
        let run = RecipeRun::new(&recipe());
        let mut none = Forecasting::default();
        none.update(&at(&points[..=400], &run, true));
        assert!(none.current.is_none());
        let mut early = ready();
        early.update(&at(&points[..=300], &run, false));
        assert!(early.current.is_none());
        early.update(&at(&points[..=400], &run, true));
        assert!(early.current.is_some());
    }

    #[test]
    fn a_drop_out_of_reach_has_no_time() {
        let points = roast(192.0);
        let run = RecipeRun::new(&recipe());
        let mut now = at(&points[..=400], &run, true);
        now.drop_bt = Some(290.0);
        let mut f = ready();
        f.update(&now);
        let drop = f.current.unwrap().drop.unwrap();
        assert_eq!((drop.from_s, drop.to_s), (None, None));
    }

    #[test]
    fn another_charge_starts_over() {
        let points = roast(192.0);
        let run = RecipeRun::new(&recipe());
        let mut moved = ready();
        let mut wrong = at(&points[..=350], &run, true);
        wrong.charge_t = 60.0;
        moved.update(&wrong);
        moved.update(&at(&points[..=400], &run, true));
        let mut fresh = ready();
        fresh.update(&at(&points[..=400], &run, true));
        assert_eq!(moved.current, fresh.current);
    }
}
