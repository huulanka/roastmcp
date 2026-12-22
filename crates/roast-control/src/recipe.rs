//! The recipe runner (ADR 0019): follows a profile's recipe through a roast.
//!
//! It tracks every step of the plan's recipe from CHARGE: when its trigger
//! comes (a roast time, a bean temperature after the turning point, or a time
//! after dry end or first crack) it becomes due, and once the machine has its
//! value it is done. While an AI holds the lease the daemon sets due steps
//! with source `Autopilot`, through the safety layer; without one they are
//! cues for the person, as before. The AI adjusts the remaining steps for this
//! roast only: move, change, skip.
//!
//! Like the preheat controller it has no clock and does no I/O: the daemon
//! passes roast times (seconds since CHARGE) and the actuator values.

use std::collections::BTreeMap;
use std::fmt;

use roast_core::{
    ActionTrigger, Actuator, ActuatorValues, EventKind, MAX_EVENT_OFFSET_S, PlannedAction,
    RecipeAnchor,
};
use serde::{Deserialize, Serialize};

/// A due step that nobody set stays due this long, then counts as passed, s.
/// A step the runner started to set is followed until the machine has it.
pub const RECIPE_GRACE_S: f64 = 30.0;
/// A value this close to the step's counts as set, percentage points.
const SET_TOLERANCE: f64 = 1.0;
/// Without a detected turning point, a temperature step may fire from this
/// roast time on, s (the turning point comes within the first 3 min).
const BT_STEP_FALLBACK_S: f64 = 180.0;
/// Roast time a step may be moved to at most, s.
const MAX_STEP_TIME_S: f64 = 1800.0;

/// Where a step is in the roast.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    /// Its trigger has not come yet.
    Waiting,
    /// Its trigger came and the machine does not have the value yet.
    Due,
    /// The machine has the value (set by the runner, the AI or the person).
    Done,
    /// It was due longer than the grace time and nobody set it.
    Passed,
    /// Skipped for this roast.
    Skipped,
    /// A later step, a step tied to first crack or a direct command on the
    /// same actuator took its place.
    Replaced,
}

impl StepState {
    /// Whether the step still has something to do.
    #[must_use]
    pub fn open(self) -> bool {
        matches!(self, StepState::Waiting | StepState::Due)
    }
}

/// One step of the recipe in this roast.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunStep {
    /// Its position in the plan's recipe; the AI names steps by it.
    pub step: usize,
    /// The step as it runs in this roast, adjustments included.
    pub action: PlannedAction,
    /// The step as the plan has it.
    pub planned: PlannedAction,
    pub state: StepState,
    /// Roast time it became due, s since CHARGE.
    pub due_at: Option<f64>,
    /// The runner has sent it to the machine.
    pub sent: bool,
    /// Roast time before which the runner does not try again after a
    /// refusal, s since CHARGE.
    #[serde(skip)]
    retry_after: Option<f64>,
    /// Roast time the runner saw it due, s since CHARGE: the grace time
    /// counts from here. A step tied to an event that is marked after the
    /// fact (a heard first crack placed at its first pop, or the anchor
    /// without a mark) is often already late when it becomes due; it is
    /// still set, not passed at once.
    #[serde(skip)]
    grace_from: Option<f64>,
    /// First crack's own steps took its place: it comes back when the
    /// first crack is taken back.
    #[serde(skip)]
    superseded: bool,
}

impl RunStep {
    /// Whether this roast changed it (moved, new value, skipped).
    #[must_use]
    pub fn adjusted(&self) -> bool {
        self.action != self.planned || self.state == StepState::Skipped
    }

    /// Whether it is tied to the start of first crack.
    fn after_first_crack(&self) -> bool {
        matches!(
            self.action.trigger,
            ActionTrigger::Event {
                event: RecipeAnchor::FirstCrackStart,
                ..
            }
        )
    }

    /// Back to waiting for its trigger, as if it had not come.
    fn wait_again(&mut self) {
        self.state = StepState::Waiting;
        self.due_at = None;
        self.grace_from = None;
        self.sent = false;
        self.retry_after = None;
    }
}

/// What the runner looks at, once per reading.
#[derive(Debug, Clone, Copy)]
pub struct RecipeInput<'a> {
    /// Seconds since CHARGE.
    pub since_charge: f64,
    /// Latest bean temperature, °C.
    pub bt: Option<f64>,
    /// The roast's events (marked or detected), `t` in seconds since CHARGE.
    pub events: &'a [(EventKind, f64)],
    /// The actuator values the machine has.
    pub current: &'a ActuatorValues,
}

/// Where the roast expects what has not happened yet, for the times of
/// steps that are not due: from the projection or the plan.
pub struct Outlook<'a> {
    /// Expected dry end, s since CHARGE.
    pub dry_end: Option<f64>,
    /// Expected first crack start, s since CHARGE.
    pub first_crack: Option<f64>,
    /// When the bean temperature is expected to reach a value after the
    /// turning point, s since CHARGE.
    pub reaches_bt: &'a dyn Fn(f64) -> Option<f64>,
}

/// A change to one step for this roast.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
pub struct StepChange {
    /// The step's position in the plan's recipe.
    pub step: usize,
    /// Move it by this many seconds (later is positive).
    #[serde(default)]
    pub shift_s: Option<f64>,
    /// A new value, percent.
    #[serde(default)]
    pub value: Option<f64>,
    /// Skip it (true) or take it back (false).
    #[serde(default)]
    pub skip: Option<bool>,
}

/// Why a change was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeError(pub String);

impl fmt::Display for RecipeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RecipeError {}

/// A step as the app and the AI see it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepView {
    pub step: usize,
    pub actuator: Actuator,
    pub value: f64,
    /// The plan's value, when this roast changed it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planned_value: Option<f64>,
    pub trigger: ActionTrigger,
    /// "1:30", "FC +0:30", "185 °C".
    pub label: String,
    /// When it is due or became due, s since CHARGE; `None` if not known.
    pub at_s: Option<f64>,
    /// `at_s` is an estimate (the event or temperature has not come yet).
    pub projected: bool,
    pub state: StepState,
    pub adjusted: bool,
}

/// The recipe of one roast.
#[derive(Debug, Clone, PartialEq)]
pub struct RecipeRun {
    steps: Vec<RunStep>,
}

impl RecipeRun {
    /// A run of `actions`, nothing due yet.
    #[must_use]
    pub fn new(actions: &[PlannedAction]) -> Self {
        RecipeRun {
            steps: actions
                .iter()
                .enumerate()
                .map(|(step, a)| RunStep {
                    step,
                    action: *a,
                    planned: *a,
                    state: StepState::Waiting,
                    due_at: None,
                    sent: false,
                    retry_after: None,
                    grace_from: None,
                    superseded: false,
                })
                .collect(),
        }
    }

    /// The steps in plan order.
    #[must_use]
    pub fn steps(&self) -> &[RunStep] {
        &self.steps
    }

    /// Whether any step was changed for this roast.
    #[must_use]
    pub fn adjusted(&self) -> bool {
        self.steps.iter().any(RunStep::adjusted)
    }

    /// Takes in a reading: steps whose trigger came become due, a later due
    /// step replaces an earlier one on the same actuator, steps the machine
    /// has are done, and unset steps pass after the grace time. Once a step
    /// tied to first crack has come, the development runs from first crack:
    /// the open steps on that actuator that follow the clock, a temperature
    /// or dry end are replaced.
    pub fn update(&mut self, input: &RecipeInput<'_>) {
        let since = input.since_charge;
        let event_t = |kind: EventKind| {
            input
                .events
                .iter()
                .filter(|(k, _)| *k == kind)
                .map(|&(_, t)| t)
                .next_back()
        };
        let after_tp = event_t(EventKind::TurningPoint).is_some() || since >= BT_STEP_FALLBACK_S;
        if event_t(EventKind::FirstCrackStart).is_none() {
            self.first_crack_taken_back();
        }
        for s in &mut self.steps {
            if s.state != StepState::Waiting {
                continue;
            }
            let due_at = match s.action.trigger {
                ActionTrigger::Time { roast_time_s } => {
                    (since >= roast_time_s).then_some(roast_time_s)
                }
                ActionTrigger::Bt { bt_c } => {
                    (after_tp && input.bt.is_some_and(|bt| bt >= bt_c)).then_some(since)
                }
                ActionTrigger::Event { event, offset_s } => event_t(event.kind())
                    .map(|t| t + offset_s)
                    .filter(|&at| since >= at),
            };
            if let Some(at) = due_at {
                s.state = StepState::Due;
                s.due_at = Some(at);
                s.grace_from = Some(match s.action.trigger {
                    ActionTrigger::Event { .. } => since,
                    // Held back by a first crack that was none: it is late
                    // through no fault of its own.
                    _ if s.superseded => since,
                    _ => at,
                });
                s.superseded = false;
            }
        }
        self.first_crack_steps_take_over();
        // A due step the machine has is done, whoever set it.
        for s in &mut self.steps {
            if s.state == StepState::Due
                && input
                    .current
                    .get(&s.action.actuator)
                    .is_some_and(|v| (v - s.action.value).abs() < SET_TOLERANCE)
            {
                s.state = StepState::Done;
            }
        }
        // Per actuator only the latest due step counts.
        let mut latest: BTreeMap<Actuator, (f64, usize)> = BTreeMap::new();
        for s in &self.steps {
            if let (StepState::Due, Some(at)) = (s.state, s.due_at) {
                let e = latest.entry(s.action.actuator).or_insert((at, s.step));
                if (at, s.step) > *e {
                    *e = (at, s.step);
                }
            }
        }
        for s in &mut self.steps {
            if s.state != StepState::Due {
                continue;
            }
            if latest.get(&s.action.actuator).map(|l| l.1) != Some(s.step) {
                s.state = StepState::Replaced;
            } else if !s.sent
                && s.grace_from
                    .or(s.due_at)
                    .is_some_and(|at| since - at > RECIPE_GRACE_S)
            {
                s.state = StepState::Passed;
            }
        }
    }

    /// Where a step tied to first crack has come, the open steps on the same
    /// actuator that are not tied to it are out of date: the plan's clock
    /// expected first crack at another time. In TZUT-004 first crack was
    /// marked early, and the clock's 60 % and 55 % came in between first
    /// crack's 50 %, 45 % and 40 %.
    fn first_crack_steps_take_over(&mut self) {
        let taken: Vec<Actuator> = self
            .steps
            .iter()
            .filter(|s| s.after_first_crack() && s.due_at.is_some())
            .filter(|s| s.state != StepState::Skipped)
            .map(|s| s.action.actuator)
            .collect();
        for s in &mut self.steps {
            if s.state.open() && !s.after_first_crack() && taken.contains(&s.action.actuator) {
                s.state = StepState::Replaced;
                s.superseded = true;
            }
        }
    }

    /// There is no first crack (any more): the steps tied to it wait for the
    /// real one, also those set already, and the steps they replaced come
    /// back.
    fn first_crack_taken_back(&mut self) {
        for s in &mut self.steps {
            let came = s.after_first_crack() && s.due_at.is_some();
            if (came && s.state != StepState::Skipped) || (s.superseded && !s.state.open()) {
                s.wait_again();
            }
        }
    }

    /// The steps to set now: due, and not waiting after a refusal.
    #[must_use]
    pub fn to_apply(&self, since_charge: f64) -> Vec<&RunStep> {
        self.steps
            .iter()
            .filter(|s| s.state == StepState::Due)
            .filter(|s| s.retry_after.is_none_or(|r| since_charge >= r))
            .collect()
    }

    /// The runner sent `step` and the safety layer applied `applied` over
    /// `previous`. It is done once the machine has the step's value, or when
    /// the value did not move (the safety layer kept it, e.g. at the range's
    /// end), so it is not sent again and again; otherwise the runner follows
    /// it up while the safety layer paces the raise.
    pub fn sent(&mut self, step: usize, previous: Option<f64>, applied: f64) {
        if let Some(s) = self.steps.get_mut(step) {
            s.sent = true;
            s.retry_after = None;
            let reached = (applied - s.action.value).abs() < SET_TOLERANCE;
            let stuck = previous.is_some_and(|p| (p - applied).abs() < 1e-6);
            if (reached || stuck) && s.state == StepState::Due {
                s.state = StepState::Done;
            }
        }
    }

    /// The safety layer refused `step`: try again from `retry_at` on.
    pub fn refused(&mut self, step: usize, retry_at: f64) {
        if let Some(s) = self.steps.get_mut(step) {
            s.retry_after = Some(retry_at);
        }
    }

    /// A direct command on `actuator` takes the place of the step that is due
    /// for it; later steps still come (ADR 0019).
    pub fn overridden(&mut self, actuator: Actuator) {
        for s in &mut self.steps {
            if s.state == StepState::Due && s.action.actuator == actuator {
                s.state = StepState::Replaced;
            }
        }
    }

    /// Moves the value of every step on `actuator` that is still to come by
    /// `delta` points: the autopilot's correction stays when the recipe's
    /// next step comes (ADR 0020).
    pub fn shift_open(&mut self, actuator: Actuator, delta: f64) {
        self.shift_open_where(actuator, delta, |_| true);
    }

    /// As [`RecipeRun::shift_open`], but only the steps whose trigger `keep`
    /// accepts: the autopilot's corrections stay out of the development
    /// (steps tied to first crack, or due close to it).
    pub fn shift_open_where(
        &mut self,
        actuator: Actuator,
        delta: f64,
        keep: impl Fn(&ActionTrigger) -> bool,
    ) {
        for s in &mut self.steps {
            if s.state == StepState::Waiting
                && s.action.actuator == actuator
                && keep(&s.action.trigger)
            {
                s.action.value = (s.action.value + delta).clamp(0.0, 100.0);
            }
        }
    }

    /// Changes one step for this roast. Only steps that are still to come
    /// (or were due and nobody set them) can change.
    ///
    /// # Errors
    /// The step does not exist, is done, or the change does not fit it.
    pub fn adjust(&mut self, c: &StepChange) -> Result<(), RecipeError> {
        let err = |m: String| Err(RecipeError(m));
        let Some(s) = self.steps.get_mut(c.step) else {
            return err(format!("there is no step {}", c.step));
        };
        let changes = c.shift_s.is_some() || c.value.is_some();
        match (s.state, c.skip) {
            (StepState::Skipped, Some(false)) => s.state = StepState::Waiting,
            (StepState::Skipped, _) if changes => {
                return err(format!("step {} is skipped; take it back first", c.step));
            }
            (StepState::Done | StepState::Replaced, _) => {
                return err(format!(
                    "step {} is {} already",
                    c.step,
                    state_word(s.state)
                ));
            }
            _ => {}
        }
        if let Some(v) = c.value {
            if !(0.0..=100.0).contains(&v) || !v.is_finite() {
                return err("a value must be 0-100 %".to_owned());
            }
        }
        let mut action = s.action;
        if let Some(dt) = c.shift_s.filter(|d| *d != 0.0) {
            if !dt.is_finite() {
                return err("the shift must be a number of seconds".to_owned());
            }
            action.trigger = match action.trigger {
                ActionTrigger::Time { roast_time_s } => {
                    let t = roast_time_s + dt;
                    if !(0.0..=MAX_STEP_TIME_S).contains(&t) {
                        return err(format!("step {} would move outside 0:00-30:00", c.step));
                    }
                    ActionTrigger::Time { roast_time_s: t }
                }
                ActionTrigger::Event { event, offset_s } => {
                    let o = offset_s + dt;
                    if !(0.0..=MAX_EVENT_OFFSET_S).contains(&o) {
                        return err(format!(
                            "step {} would come before {} or more than 15 min after it",
                            c.step,
                            event.short()
                        ));
                    }
                    ActionTrigger::Event { event, offset_s: o }
                }
                ActionTrigger::Bt { .. } => {
                    return err(format!(
                        "step {} follows a bean temperature, not a time: change its value or skip it",
                        c.step
                    ));
                }
            };
        }
        if let Some(v) = c.value {
            action.value = v;
        }
        if action != s.action {
            s.action = action;
            // Looked at afresh with the next reading.
            if matches!(s.state, StepState::Due | StepState::Passed) {
                s.wait_again();
            }
        }
        if c.skip == Some(true) {
            s.state = StepState::Skipped;
        }
        Ok(())
    }

    /// When a step is due or became due, s since CHARGE, and whether that
    /// is an estimate.
    #[must_use]
    pub fn time_of(
        &self,
        s: &RunStep,
        events: &[(EventKind, f64)],
        outlook: &Outlook<'_>,
    ) -> (Option<f64>, bool) {
        if let Some(at) = s.due_at {
            return (Some(at), false);
        }
        match s.action.trigger {
            ActionTrigger::Time { roast_time_s } => (Some(roast_time_s), false),
            ActionTrigger::Bt { bt_c } => ((outlook.reaches_bt)(bt_c), true),
            ActionTrigger::Event { event, offset_s } => {
                let happened = events
                    .iter()
                    .filter(|(k, _)| *k == event.kind())
                    .map(|&(_, t)| t)
                    .next_back();
                if let Some(t) = happened {
                    return (Some(t + offset_s), false);
                }
                let expected = match event {
                    RecipeAnchor::DryEnd => outlook.dry_end,
                    RecipeAnchor::FirstCrackStart => outlook.first_crack,
                };
                (expected.map(|t| t + offset_s), true)
            }
        }
    }

    /// Every step with its time, for the app and the AI.
    #[must_use]
    pub fn view(&self, events: &[(EventKind, f64)], outlook: &Outlook<'_>) -> Vec<StepView> {
        self.steps
            .iter()
            .map(|s| {
                let (at_s, projected) = self.time_of(s, events, outlook);
                StepView {
                    step: s.step,
                    actuator: s.action.actuator,
                    value: s.action.value,
                    planned_value: (s.action.value != s.planned.value).then_some(s.planned.value),
                    trigger: s.action.trigger,
                    label: trigger_label(&s.action.trigger),
                    at_s,
                    projected,
                    state: s.state,
                    adjusted: s.adjusted(),
                }
            })
            .collect()
    }

    /// The next steps to act on: those due whose value the machine does not
    /// have yet, else the earliest steps still to come (together when they
    /// share a time). Steps whose value the machine already has are left out.
    #[must_use]
    pub fn next(
        &self,
        events: &[(EventKind, f64)],
        outlook: &Outlook<'_>,
        current: &ActuatorValues,
    ) -> Vec<StepView> {
        let pending = |v: &StepView| {
            v.state.open()
                && current
                    .get(&v.actuator)
                    .is_none_or(|c| (c - v.value).abs() >= SET_TOLERANCE)
        };
        let views: Vec<StepView> = self
            .view(events, outlook)
            .into_iter()
            .filter(pending)
            .collect();
        let due: Vec<StepView> = views
            .iter()
            .filter(|v| v.state == StepState::Due)
            .cloned()
            .collect();
        if !due.is_empty() {
            return due;
        }
        let key = |v: &StepView| v.at_s.unwrap_or(f64::INFINITY);
        let Some(first) = views.iter().map(key).min_by(f64::total_cmp) else {
            return Vec::new();
        };
        views
            .into_iter()
            .filter(|v| {
                (key(v) - first).abs() < 0.5 || (first.is_infinite() && key(v).is_infinite())
            })
            .collect()
    }
}

fn state_word(s: StepState) -> &'static str {
    match s {
        StepState::Waiting => "waiting",
        StepState::Due => "due",
        StepState::Done => "done",
        StepState::Passed => "passed",
        StepState::Skipped => "skipped",
        StepState::Replaced => "replaced",
    }
}

/// m:ss
#[must_use]
pub fn clock(s: f64) -> String {
    // Roast times are minutes, not years.
    #[allow(clippy::cast_possible_truncation)]
    let s = s.round().max(0.0) as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// A trigger for people: "1:30", "FC +0:30", "185 °C".
#[must_use]
pub fn trigger_label(t: &ActionTrigger) -> String {
    match *t {
        ActionTrigger::Time { roast_time_s } => clock(roast_time_s),
        ActionTrigger::Bt { bt_c } => format!("{bt_c:.0} °C"),
        ActionTrigger::Event { event, offset_s } => {
            format!("{} +{}", event.short(), clock(offset_s))
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn at(t: f64, actuator: Actuator, value: f64) -> PlannedAction {
        PlannedAction {
            trigger: ActionTrigger::Time { roast_time_s: t },
            actuator,
            value,
        }
    }

    fn after_fc(offset_s: f64, value: f64) -> PlannedAction {
        PlannedAction {
            trigger: ActionTrigger::Event {
                event: RecipeAnchor::FirstCrackStart,
                offset_s,
            },
            actuator: Actuator::Burner,
            value,
        }
    }

    fn recipe() -> Vec<PlannedAction> {
        vec![
            at(0.0, Actuator::Burner, 85.0),
            at(0.0, Actuator::Air, 20.0),
            at(90.0, Actuator::Burner, 90.0),
            PlannedAction {
                trigger: ActionTrigger::Bt { bt_c: 170.0 },
                actuator: Actuator::Air,
                value: 40.0,
            },
            after_fc(0.0, 60.0),
            after_fc(45.0, 45.0),
        ]
    }

    fn values(burner: f64, air: f64) -> ActuatorValues {
        ActuatorValues::from([(Actuator::Burner, burner), (Actuator::Air, air)])
    }

    fn update(
        run: &mut RecipeRun,
        since: f64,
        bt: f64,
        events: &[(EventKind, f64)],
        cur: &ActuatorValues,
    ) {
        run.update(&RecipeInput {
            since_charge: since,
            bt: Some(bt),
            events,
            current: cur,
        });
    }

    fn state(run: &RecipeRun, step: usize) -> StepState {
        run.steps()[step].state
    }

    fn no_bt(_: f64) -> Option<f64> {
        None
    }

    fn outlook(first_crack: Option<f64>) -> Outlook<'static> {
        Outlook {
            dry_end: None,
            first_crack,
            reaches_bt: &no_bt,
        }
    }

    #[test]
    fn steps_come_due_at_their_time_and_are_done_once_set() {
        let mut run = RecipeRun::new(&recipe());
        let cur = values(36.0, 20.0);
        update(&mut run, 0.5, 190.0, &[], &cur);
        assert_eq!(state(&run, 0), StepState::Due);
        assert_eq!(state(&run, 1), StepState::Done, "air is at 20 already");
        assert_eq!(state(&run, 2), StepState::Waiting);
        let apply: Vec<usize> = run.to_apply(0.5).iter().map(|s| s.step).collect();
        assert_eq!(apply, [0]);
        run.sent(0, Some(36.0), 46.0);
        // Ramping: still due beyond the grace, because the runner is on it.
        update(&mut run, 40.0, 110.0, &[], &values(66.0, 20.0));
        assert_eq!(state(&run, 0), StepState::Due);
        update(&mut run, 50.0, 105.0, &[], &values(85.0, 20.0));
        assert_eq!(state(&run, 0), StepState::Done);
    }

    #[test]
    fn an_unset_step_passes_after_the_grace_and_a_later_one_replaces_it() {
        let mut run = RecipeRun::new(&recipe());
        update(&mut run, 0.0, 190.0, &[], &values(36.0, 20.0));
        update(&mut run, 31.0, 100.0, &[], &values(36.0, 20.0));
        assert_eq!(state(&run, 0), StepState::Passed);
        // An AI taking over at 2:10 does not apply 0:00 or 1:30 late.
        let mut run = RecipeRun::new(&recipe());
        update(&mut run, 130.0, 130.0, &[], &values(80.0, 20.0));
        assert_eq!(state(&run, 0), StepState::Replaced);
        assert_eq!(state(&run, 2), StepState::Passed);
        assert!(run.to_apply(130.0).is_empty());
    }

    #[test]
    fn a_correction_moves_only_the_steps_it_is_asked_to() {
        let mut run = RecipeRun::new(&[
            at(200.0, Actuator::Burner, 80.0),
            at(480.0, Actuator::Burner, 55.0),
            after_fc(0.0, 45.0),
            at(300.0, Actuator::Air, 30.0),
        ]);
        // As the autopilot does: not the development (from 445 s, or tied
        // to first crack).
        run.shift_open_where(Actuator::Burner, 5.0, |t| match *t {
            ActionTrigger::Time { roast_time_s } => roast_time_s < 445.0,
            _ => false,
        });
        let v: Vec<f64> = run.steps().iter().map(|s| s.action.value).collect();
        assert_eq!(v, vec![85.0, 55.0, 45.0, 30.0]);
        run.shift_open(Actuator::Burner, -5.0);
        let v: Vec<f64> = run.steps().iter().map(|s| s.action.value).collect();
        assert_eq!(v, vec![80.0, 50.0, 40.0, 30.0]);
    }

    #[test]
    fn a_step_tied_to_a_mark_set_after_the_fact_is_still_set() {
        // A heard first crack is placed at its first pop, up to half a minute
        // back; without a mark the steps run from where the beans passed the
        // expected temperature, which lies well back too.
        let mut run = RecipeRun::new(&[after_fc(0.0, 45.0), after_fc(30.0, 40.0)]);
        let cur = values(50.0, 40.0);
        update(&mut run, 500.0, 192.0, &[], &cur);
        assert_eq!(state(&run, 0), StepState::Waiting);
        // First crack becomes known at 540 s, dated 45 s back.
        update(
            &mut run,
            540.0,
            196.0,
            &[(EventKind::FirstCrackStart, 495.0)],
            &cur,
        );
        assert_eq!(state(&run, 0), StepState::Replaced, "the later step counts");
        assert_eq!(state(&run, 1), StepState::Due);
        assert_eq!(run.to_apply(540.0).len(), 1);
        // Not passed before the grace time from when it became due.
        update(
            &mut run,
            565.0,
            197.0,
            &[(EventKind::FirstCrackStart, 495.0)],
            &cur,
        );
        assert_eq!(state(&run, 1), StepState::Due);
        update(
            &mut run,
            575.0,
            198.0,
            &[(EventKind::FirstCrackStart, 495.0)],
            &cur,
        );
        assert_eq!(state(&run, 1), StepState::Passed);
    }

    /// The burner and air steps of TZUT-004 from 6:10 on.
    fn tzut_004() -> Vec<PlannedAction> {
        vec![
            at(370.0, Actuator::Burner, 65.0),
            at(440.0, Actuator::Burner, 60.0),
            at(445.0, Actuator::Air, 35.0),
            at(465.0, Actuator::Burner, 55.0),
            after_fc(0.0, 50.0),
            after_fc(35.0, 45.0),
            after_fc(70.0, 40.0),
            at(530.0, Actuator::Air, 40.0),
        ]
    }

    /// Runs `run` second by second, setting what it asks for; returns every
    /// value the burner was set to.
    fn drive(
        run: &mut RecipeRun,
        seconds: std::ops::Range<u32>,
        cur: &mut ActuatorValues,
        events: impl Fn(f64) -> Vec<(EventKind, f64)>,
    ) -> Vec<f64> {
        let mut burner = Vec::new();
        for t in seconds {
            let t = f64::from(t);
            update(run, t, 180.0, &events(t), cur);
            let todo: Vec<(usize, PlannedAction)> =
                run.to_apply(t).iter().map(|s| (s.step, s.action)).collect();
            for (step, action) in todo {
                let previous = cur.insert(action.actuator, action.value);
                run.sent(step, previous, action.value);
                if action.actuator == Actuator::Burner {
                    burner.push(action.value);
                }
            }
        }
        burner
    }

    #[test]
    fn first_cracks_steps_take_the_place_of_the_clocks() {
        // TZUT-004 (2026-12-22): first crack marked at 7:12, dated 6:50. The
        // burner went 50, 60, 45, 55, 40 %.
        let mut run = RecipeRun::new(&tzut_004());
        let mut cur = values(70.0, 30.0);
        let burner = drive(&mut run, 370..600, &mut cur, |t| {
            if t >= 432.0 {
                vec![(EventKind::FirstCrackStart, 410.0)]
            } else {
                Vec::new()
            }
        });
        assert_eq!(burner, [65.0, 50.0, 45.0, 40.0]);
        assert_eq!(state(&run, 1), StepState::Replaced);
        assert_eq!(state(&run, 3), StepState::Replaced);
        // The air has no step tied to first crack: the clock's still come.
        assert_eq!(state(&run, 2), StepState::Done);
        assert_eq!(state(&run, 7), StepState::Done);
        assert_eq!(cur[&Actuator::Air], 40.0);
    }

    #[test]
    fn a_first_crack_taken_back_brings_the_clocks_steps_back() {
        // Heard at 7:12, undone at 7:50, the real one at 8:20.
        let mut run = RecipeRun::new(&tzut_004());
        let mut cur = values(70.0, 30.0);
        let burner = drive(&mut run, 370..620, &mut cur, |t| {
            if (432.0..470.0).contains(&t) {
                vec![(EventKind::FirstCrackStart, 410.0)]
            } else if t >= 500.0 {
                vec![(EventKind::FirstCrackStart, 500.0)]
            } else {
                Vec::new()
            }
        });
        // Undone, the clock's latest step (55 %) is set, not both; then the
        // real first crack's steps run in full.
        assert_eq!(burner, [65.0, 50.0, 45.0, 55.0, 50.0, 45.0, 40.0]);
    }

    #[test]
    fn a_skipped_first_crack_step_replaces_nothing() {
        let mut run = RecipeRun::new(&[at(440.0, Actuator::Burner, 60.0), after_fc(0.0, 50.0)]);
        run.adjust(&StepChange {
            step: 1,
            skip: Some(true),
            ..StepChange::default()
        })
        .unwrap();
        let mut cur = values(65.0, 30.0);
        let burner = drive(&mut run, 400..450, &mut cur, |_| {
            vec![(EventKind::FirstCrackStart, 410.0)]
        });
        assert_eq!(burner, [60.0]);
    }

    #[test]
    fn a_step_after_first_crack_waits_for_it() {
        let mut run = RecipeRun::new(&recipe());
        let cur = values(90.0, 40.0);
        update(
            &mut run,
            500.0,
            190.0,
            &[(EventKind::TurningPoint, 70.0)],
            &cur,
        );
        assert_eq!(state(&run, 4), StepState::Waiting);
        // Not marked yet: the time is the projection's.
        let next = run.next(&[], &outlook(Some(540.0)), &cur);
        assert_eq!(next[0].step, 4);
        assert_eq!((next[0].at_s, next[0].projected), (Some(540.0), true));
        assert_eq!(next[0].label, "FC +0:00");
        let events = [
            (EventKind::TurningPoint, 70.0),
            (EventKind::FirstCrackStart, 552.0),
        ];
        update(&mut run, 553.0, 194.0, &events, &cur);
        assert_eq!(state(&run, 4), StepState::Due);
        assert_eq!(state(&run, 5), StepState::Waiting);
        let next = run.next(&events, &outlook(Some(540.0)), &cur);
        assert_eq!(next[0].at_s, Some(552.0));
        update(&mut run, 597.0, 200.0, &events, &values(60.0, 40.0));
        assert_eq!(state(&run, 4), StepState::Done);
        assert_eq!(state(&run, 5), StepState::Due);
    }

    #[test]
    fn a_temperature_step_needs_the_turning_point() {
        let mut run = RecipeRun::new(&recipe());
        let cur = values(90.0, 20.0);
        // Right after CHARGE the probe still reads the hot drum.
        update(&mut run, 5.0, 185.0, &[], &cur);
        assert_eq!(state(&run, 3), StepState::Waiting);
        update(
            &mut run,
            300.0,
            171.0,
            &[(EventKind::TurningPoint, 70.0)],
            &cur,
        );
        assert_eq!(state(&run, 3), StepState::Due);
    }

    #[test]
    fn a_direct_command_replaces_the_due_step_but_not_later_ones() {
        let mut run = RecipeRun::new(&recipe());
        update(&mut run, 0.0, 190.0, &[], &values(36.0, 20.0));
        run.sent(0, Some(36.0), 46.0);
        run.overridden(Actuator::Burner);
        assert_eq!(state(&run, 0), StepState::Replaced);
        update(&mut run, 91.0, 120.0, &[], &values(70.0, 20.0));
        assert_eq!(state(&run, 2), StepState::Due);
    }

    #[test]
    fn the_ai_moves_changes_and_skips_steps_for_this_roast() {
        let mut run = RecipeRun::new(&recipe());
        let change = |step, shift_s, value, skip| StepChange {
            step,
            shift_s,
            value,
            skip,
        };
        run.adjust(&change(2, Some(15.0), Some(88.0), None))
            .unwrap();
        assert_eq!(
            run.steps()[2].action.trigger,
            ActionTrigger::Time {
                roast_time_s: 105.0
            }
        );
        assert!(run.steps()[2].adjusted() && run.adjusted());
        run.adjust(&change(5, Some(-15.0), None, None)).unwrap();
        assert_eq!(
            run.steps()[5].action.trigger,
            ActionTrigger::Event {
                event: RecipeAnchor::FirstCrackStart,
                offset_s: 30.0
            }
        );
        assert!(run.adjust(&change(4, Some(-10.0), None, None)).is_err());
        assert!(run.adjust(&change(3, Some(10.0), None, None)).is_err());
        assert!(run.adjust(&change(3, None, Some(120.0), None)).is_err());
        assert!(run.adjust(&change(9, None, None, Some(true))).is_err());
        run.adjust(&change(4, None, None, Some(true))).unwrap();
        assert_eq!(state(&run, 4), StepState::Skipped);
        let events = [
            (EventKind::TurningPoint, 70.0),
            (EventKind::FirstCrackStart, 552.0),
        ];
        update(&mut run, 560.0, 195.0, &events, &values(90.0, 40.0));
        assert_eq!(state(&run, 4), StepState::Skipped);
        // A done step stays as it was.
        update(&mut run, 0.0, 190.0, &[], &values(85.0, 20.0));
        assert!(run.adjust(&change(0, None, Some(80.0), None)).is_err());
    }

    #[test]
    fn a_step_kept_at_its_value_counts_as_done() {
        let mut run = RecipeRun::new(&[at(0.0, Actuator::Burner, 100.0)]);
        update(&mut run, 0.0, 190.0, &[], &values(95.0, 20.0));
        run.sent(0, Some(95.0), 95.0);
        assert_eq!(state(&run, 0), StepState::Done);
    }

    #[test]
    fn a_refused_step_waits_before_the_next_try() {
        let mut run = RecipeRun::new(&recipe());
        update(&mut run, 0.0, 190.0, &[], &values(36.0, 20.0));
        run.refused(0, 5.0);
        assert!(run.to_apply(2.0).is_empty());
        assert_eq!(run.to_apply(5.0).len(), 1);
    }

    #[test]
    fn labels_read_like_the_recipe() {
        assert_eq!(
            trigger_label(&ActionTrigger::Time { roast_time_s: 90.0 }),
            "1:30"
        );
        assert_eq!(trigger_label(&after_fc(45.0, 0.0).trigger), "FC +0:45");
        assert_eq!(trigger_label(&ActionTrigger::Bt { bt_c: 185.0 }), "185 °C");
    }
}
