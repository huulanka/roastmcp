# ADR 0024: The autopilot guards against a crash after first crack and aims at a falling rate of rise

## Status
Accepted (2026-12-12), after TZUT-001 to TZUT-003. Amends
[ADR 0020](0020-autopilot-recipe-and-trim.md) §2.

## Context
In TZUT-003 the rate of rise (RoR) was fine up to first crack. After the FC
mark it fell from 9.3 to about 4 °C/min within 80 s and stayed flat; the
autopilot did nothing, because the bean temperature was still near the
plan's curve and it adds no heat close to or after first crack. The person
had to set the burner by hand. Earlier in the same roast the autopilot took
5 % away at 3:28 and gave 5 % back at 6:15; the second correction was not
needed: the RoR was on the plan and the bean temperature a little behind,
which the person prefers to pushing energy in.

TZUT-002 lost the start of the roast because the autopilot was switched on
35 s after CHARGE and nothing said so.

## Decision
1. **Crash guard.** After first crack (marked, or planned time passed) the
   trim looks at the RoR alone: below 4 °C/min, or fallen by 2 °C/min within
   30 s while below 6, it adds 5 burner points at once. It waits 8 s after
   any burner change and 25 s after its own correction (not the 90 s of a
   normal correction), never takes the corrections beyond 10 points from the
   recipe, and goes through the safety layer like every trim step (rate
   limit, lease, presence).
2. **Nothing is taken away near the floor.** After first crack the trim does
   not cut heat while the RoR is below 5.5 °C/min, even if the bean
   temperature is above the plan.
3. **The aim is a falling RoR, not the exact curve.** The trim adds heat to a
   roast behind the plan only when its RoR is also at least 0.5 °C/min below
   the plan's. A bean temperature a little behind with the plan's RoR is left
   alone. Taking heat away is unchanged.
4. **CHARGE without the autopilot is a warning.** When CHARGE is marked or
   detected, a profile is the plan, the autopilot is off and nobody holds a
   lease, the daemon raises a warning alarm.

## Not decided here
The preheat's reaction to an overshoot (TZUT-003: 203.8 °C for a target of
200 °C, burner 35 to 32 %) was looked at and left alone: the controller's
slow, rare corrections are deliberate (ADR 0018) and its tests failed when
the cut was made larger and quicker; it needs the roast's log to tune.

## Consequences
The guard adds heat late in a roast on the autopilot's own judgement, so it
is bounded (5 points per step, 10 in total, rate limit, presence) and covered
by tests. The thresholds are first values from three roasts and need a look
after the next ones. The guard acts on the RoR the daemon reports; a noisy
probe could trigger it, which is why the floor and the fall are both needed
for a step and why it ends at DROP like the rest of the autopilot.
