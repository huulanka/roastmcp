# ADR 0025: One thermal model for the simulator and the digital twin, which predicts and never commands

## Status
Accepted (2026-12-22). Builds on the fit done for
[ADR 0020](0020-autopilot-recipe-and-trim.md).

## Context
The simulator's heat model was fitted to four real roasts and the empty drum
of the Cubean+ ([research](../research/simulator-calibration.md)). It lived
inside the simulated driver, together with the clock and the probe noise, so
nothing else could use it. The digital twin is to preview a recipe before the
roast and to forecast a running one, and needs a model of the same machine. A
check on the person's own roasts showed that the current constants predict the
bean probe 4 minutes ahead within about 1 to 4 °C from minute 3 on. The model
is good enough to build on as it is.

## Decision
1. **One model.** The thermal model lives in `roast-twin`, and the simulator
   and every prediction use it. A second model for the twin would drift away
   from the one the autopilot is tested on.
2. **Pure.** Parameters, state and inputs go in, the next state comes out. The
   model has no clock, no I/O and no randomness. Clock, speed factor, events
   and noise stay in the simulated driver.
3. **The twin only predicts.** It never commands an actuator and does not
   depend on the driver or the safety layer. If a prediction is ever to
   change a burner value, that goes through the controller and the safety
   layer like any other command, and needs its own decision.
4. **Parameters per machine, small corrections per lot.** The parameters are a
   plain value, with the Cubean+ fit as the default. Next they are fitted per
   machine from its recorded roasts; a green coffee lot gets only small
   corrections on top, because a few roasts of one lot cannot carry a whole
   fit.
5. **Accuracy is measured on held-out roasts.** A fit is judged by roasts it
   has not seen, never by those it was made from. A new set of parameters
   replaces the old one only if it does better there.

## Consequences
Moving the model changes nothing in the simulator: a test in `roast-twin`
holds a fixed recipe to the temperatures the simulator gave before. Changing
the default parameters or the model on purpose means updating that test and
running the simulator's and the autopilot's tests again.

The first such change (2026-12-22): the bean cooling is no longer part of the
model. It used to cool the beans in the drum, but the cooling tray is outside
it. In the recorded roasts whose cooling ran before DROP the probe kept rising,
and since the daemon switches the cooling on up to 30 s before DROP, simulated
roasts turned cold there and ended early.

The model keeps its known limits: the turning point comes about 12 s late and
a few degrees high, and it was fitted only to batches of about 200 g. The
batch weight is an input, but other weights are extrapolation until roasts
confirm them.

## Amendment: calibration and what it achieves (2026-12-22)
- `roast_twin::fit_machine` fits eleven quantities of the model to a machine's
  roasts, starting from the defaults and leaving them only as far as the roasts
  ask for. `fit_lot` then corrects three of them a little per green coffee.
  More free quantities were tried and predicted unseen roasts no better.
- An `Observer` (an extended Kalman filter) follows a running roast from the
  probe: it estimates the drum, the beans and the heat the model does not
  explain, and forecasts from there.
- `roastmcp twin eval` leaves each roast out once and predicts it. The results
  are in [research/twin-accuracy.md](../research/twin-accuracy.md).

The goals set before the measurement were: from dry end on, the temperature
four minutes ahead at most 3 °C RMS off, and the time of DROP within 20 s in
80 % of the forecasts. The first is met (2.1 °C), the second is missed (39 %).
Near DROP the curves rise by about 4 °C/min, so 20 s are only 1.3 °C, which is
less than the model's error. A time of DROP is therefore never shown as one
number without its spread.

The simulator keeps its default parameters: the autopilot is tested on them.

## Amendment: the recipe preview (2026-12-23)
- The daemon fits the model when a preview is first asked for and again after
  the archive changed (`roastd::twin`). Nothing is stored: the roasts are the
  source, and a fit of 31 takes under 3 s.
- The preview follows the recipe with the same `RecipeRun` as a real roast, so
  steps after first crack wait for the predicted one and replace the clock's.
  First crack is where the curve reaches the temperature the plan gives it.
- It says how hot the beans are expected to be at the planned DROP, not when
  DROP would come, and gives the range that held 80 % of the left-out roasts.
  That range was found with recorded controls and machine-wide and per-lot
  fits; a recipe unlike any roast so far can miss it.

## Amendment: the live forecast (2026-12-23)
- From CHARGE on an `Observer` follows the readings (`roastd::engine::forecast`)
  and carries the rest of this roast's recipe forward, as adjusted. Without a
  recipe burner and air stay as they are.
- It is shown from dry end to DROP, because its range was measured there; until
  then, and with under 4 roasts, the straight projection stays.
- DROP is a window, from the earliest to the latest time the range reaches the
  drop temperature, or "not reached". Beyond four minutes the range is at least
  the preview's.
- **It controls nothing.** The autopilot, the recipe runner, the cooling before
  DROP and the safety layer keep the projection they had. Using the forecast
  for control needs a decision of its own.
- The simulator is its own model and would be forecast exactly. It shows the
  range measured on a real Cubean+, so that practice does not teach false
  confidence.
