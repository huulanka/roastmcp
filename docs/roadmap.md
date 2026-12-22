# Roadmap

An order, not dates. Each milestone ends with a criterion for going on.
Releases before 1.0 are `0.x`; from M2 on, RoastMCP can replace Artisan for
roasting by hand.

## Status (2026-12-22)

| Milestone | State |
|---|---|
| M0 foundations | Done; no real logs are committed as fixtures ([ADR 0011](adr/0011-real-logs-as-fixtures.md)) |
| M1 read along | Done |
| M2 control by hand | Done, except alarms and keys the person sets |
| M3 archive and profiles | Done, except entering ambient conditions in the app |
| M4 inventory, cupping, care | Done; open: a restore from a backup shown to work on the author's data |
| M5 digital twin | Built: fitted to the person's roasts, a preview of a recipe, a forecast of the running roast ([ADR 0025](adr/0025-one-thermal-model-for-simulator-and-twin.md)). Its goal for the temperature is met, the one for the time of DROP is missed ([figures](research/twin-accuracy.md)); open: training mode, 3D view |
| M6 hearing first crack | Built; a heard crack is only a question to the person ([ADR 0021](adr/0021-hearing-first-and-second-crack.md)). Its criterion is missed: 1 of 6 marks within ±10 s |
| M7 autopilot | Built and in use; its criterion is not yet judged |
| M8 onboarding and 1.0 | German and English, installers and the Homebrew tap; open: setup wizard, starter profiles, glossary |

Next, in order:

1. **Documentation**: a website, and pictures from the demo mode.
2. **Beginners**: setup wizard, starter profiles, glossary; alarms the person
   sets.

Only with a person at the roaster: what happens when a direct Bluetooth link
drops ([ADR 0013](adr/0013-bluetooth-rfcomm-on-macos.md)).

## M0: foundations

- Workspace with all crates, the desktop app shell, CI on macOS, Windows and
  Linux (fmt, clippy with warnings as errors, tests, frontend build),
  Conventional Commits and automated releases.
- Domain types, `.alog` reader/writer.
- Machine profiles and `.aset` import; the Skywalker Cubean+ profile.
- Simulator v0 (simple thermal model) and the simulated driver.

*Go on when:* CI is green on all three platforms and the simulator produces a
plausible roast curve end to end.

## M1: read along

- TC4 serial driver with serial and mock transports.
- Daemon: session engine, recording, RoR, phases, event detection (CHARGE,
  turning point, DRY END, DROP), storage, roast files, `.alog` export.
- HTTP/WebSocket API; app: connect, live curve, events, recording.
- MCP: `get_status`, `get_curve`, `list_roasts`, `get_roast`.

*Go on when:* three real roasts recorded end to end with RoastMCP reading the
Cubean+, with curves that match what the roaster and Artisan showed.

## M2: control by hand, safely

- Controls (sliders, step buttons, configurable keys), alarms, sound cues.
- Safety layer complete: limits, arbitration, emergency stop with latch,
  overheat guard, link watchdog, audit log as roast events.
- The link-loss test from [safety](safety.md) done for the Cubean+ (2026-11-08).

*Go on when:* five roasts done with RoastMCP alone, no Artisan; safety tests and
simulator fault injection pass.

## M3: archive and profile development

- Import of existing `.alog` archives; archive with search, overlay and
  comparison aligned on CHARGE or FC; consistency statistics.
- Reference curve with live ΔBT/ΔRoR and projection.
- Profiles with versions; experiments; roast degree and ambient conditions.
- MCP: `compare_roasts`, profiles, experiments, notes; prompts
  `debrief_roast` and `plan_next_roast`.

*Go on when:* the author's 23 Artisan roasts are imported and an AI debrief of a
real roast is useful.

## M4: inventory, cupping, care

- Green coffee inventory with automatic debiting (brought forward: lots,
  purchases and debits are in the daemon and MCP since ADR 0014, the
  Inventory tab in the app since 1.9); cupping; rest-time reminders.
- Maintenance log and reminders; pre-roast safety checklist.
- Backups to a chosen folder with rotation and integrity check; tested restore.

*Go on when:* a restore from backup has demonstrably worked.

## M5: digital twin

- Thermal model with calibration from recorded roasts; the Cubean+ calibrated.
- What-if runs and training mode in the simulator.
- 3D view of the drum, live and simulated.

*Go on when:* the calibrated twin predicts bean temperature of held-out real
roasts within a stated error.

## M6: hearing first crack

- Microphone capture, first-crack detector, crack meter in the app,
  first-crack prediction ([ADR 0021](adr/0021-hearing-first-and-second-crack.md)):
  pops in two bands, first and second crack marked with origin `detector`,
  the person's mark wins, a live sound view, calibration per air level,
  opt-in recording, evaluation against marked roasts, a small own model.

*Go on when:* first crack detected within ±10 s of the hand-marked time in most
of a set of recorded roasts.

## M7: autopilot

- Controller following a profile: the recipe runner and a trim on the
  burner (ADR 0020); MCP control tools; AI lease; presence confirmation.
- Proven in the simulator (a weaker and a stronger machine, a colder start,
  a takeover by hand), then in supervised real roasts.

*Go on when:* three supervised roasts driven by the autopilot within the
profile's tolerance, with no safety violation.

## M8: onboarding and 1.0

- Setup wizard, guided roasting with starter profiles, glossary and
  explanations, German translation.
- Homebrew tap, Windows and Linux preview packages, user documentation.

*Go on when:* someone else installs it and roasts with it without help.

## After 1.0

1. In-app AI assistant.
2. Then, order open: enjoyment (brewing, blind cupping per SCA CVA),
   management (costs, blends), community and sensors.

## Open questions

- Behaviour of the Cubean+ when the Bluetooth link drops (test protocol in
  [safety](safety.md)).
- Whether the Cubean+ panel can be used while the computer is connected (M1
  read-along without Artisan).
- Licence of existing first-crack models; otherwise our own detector only.
