# RoastMCP

Open-source coffee roasting software for home and small-batch roasters, with an
AI interface. Run the roast, keep every roast, manage your green coffee, develop
profiles and write down how they taste. An assistant such as Claude can read all
of it over the [Model Context Protocol](https://modelcontextprotocol.io) and,
with you standing at the roaster, run a roast.

![A roast in the simulator at 30 times the speed: the autopilot follows the profile's recipe, first crack is marked, the beans are dropped](docs/images/roast.gif)

> **Status: beta.** The author roasts with it on a Skywalker Cubean+, the only
> roaster it has been tested on. You can try everything without a roaster.

## Install

**macOS** (Apple Silicon, macOS 14 or newer):

```sh
brew tap huulanka/roastmcp https://github.com/huulanka/roastmcp
brew install --cask huulanka/roastmcp/roastmcp
xattr -dr com.apple.quarantine /Applications/RoastMCP.app
```

The app is not notarised by Apple. The last line allows it to start; run it
again after each upgrade.

**Windows and Linux**: installers are attached to the
[latest release](https://github.com/huulanka/roastmcp/releases/latest). They are
a preview: nobody has confirmed them with a real roaster yet.

Then open RoastMCP and connect to the **simulator**, or look around with invented
coffees and roasts first (macOS):

```sh
/Applications/RoastMCP.app/Contents/MacOS/roastmcp daemon --demo
```

It prints a link to open in the browser. The demo has a data folder of its own
and never connects to a roaster.

## Safety first

A coffee roaster is a heat source that can start a fire. RoastMCP is built
around one rule: **a person supervises every roast and can always take over.**

- What you do by hand wins over the AI, immediately.
- The AI acts only within limits (step size, rate, range), and may raise the
  heat only while you keep confirming that you are there.
- The emergency stop depends neither on the AI nor on the window you see.
- The software adds guardrails; it does not replace you. Never leave a roast
  unattended.

Read [docs/safety.md](docs/safety.md), and [docs/first-roast.md](docs/first-roast.md)
before you connect a roaster. RoastMCP comes under the Apache License 2.0
**without warranty of any kind**. You use it at your own risk.

## What it does today

### Run the roast

Bean temperature, rate of rise and phases live, next to the roast or profile you
follow. Charge, turning point, dry end and drop are detected; you can mark every
event yourself. Preheat to a target, set burner, air and drum by hand, or let the
autopilot run the profile's recipe and keep the roast on its curve. From dry end
on, a forecast shows the next four minutes and when to expect the drop. A
microphone listens for first crack and asks you before it counts.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/roast-dark.png">
  <img alt="The roast screen shortly after first crack" src="docs/images/roast-light.png">
</picture>

### Develop profiles

Shape a curve by its milestones, add the burner and air steps, and keep each
change as a new version. Experiments tie one change to the roasts that test it.

Try a recipe before you roast it: a model of your roaster, a *digital twin*
learned from your own roasts, draws the curve to expect. It always gives a range,
because it is a forecast: measured on 31 real roasts it had not seen, 8 in 10
stayed within about 3 °C. It needs at least 4 roasts, and it controls nothing.

![Changing a burner step in the profile designer: the expected curve moves at once](docs/images/design.gif)

### Keep everything

Every roast with its curve, weights and colour; tastings, rest times, comparisons
and consistency; green coffee with its stock; care of the roaster. Artisan
`.alog` files can be imported, and every roast is also saved as one.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/roasts-dark.png">
  <img alt="The archive with a roast's curve and figures" src="docs/images/roasts-light.png">
</picture>

Your data stays on your computer: a local database, an open file per roast, and
backups to a folder you choose. There is no account and no telemetry. If you
connect an AI client, it sends what it reads to its provider.

### Roast with an AI

![An AI client starts the recording, takes control, reports dry end and changes the recipe before first crack](docs/images/mcp.gif)

*A demo in the simulator: the tool calls are real, the conversation is scripted.*

RoastMCP must be running. For Claude Code:

```sh
claude mcp add roastmcp -- /Applications/RoastMCP.app/Contents/MacOS/roastmcp mcp
```

For Claude Desktop and other clients, add this under `mcpServers`:

```json
"roastmcp": {
  "command": "/Applications/RoastMCP.app/Contents/MacOS/roastmcp",
  "args": ["mcp"]
}
```

Then ask, for example:

- "Compare my last two roasts of the Ethiopia and tell me what differs."
- "Which roasts are ready to drink?"
- "Plan the next roast of this coffee. The last one tasted a little dry."
- "What happens if I cut the burner to 50 % at five minutes?"
- "Come along on this roast and warn me before first crack."

Before an AI can control anything, you confirm in the app that you are at the
roaster.

## What is still to come

- **Training mode and a 3D view** of the drum, on the digital twin.
- **For beginners**: a setup assistant, starter profiles, a glossary.
- **Your own alarms** by time, temperature or rate of rise.

The [roadmap](docs/roadmap.md) has the details.

## Roasters

| Roaster | Connection | State |
|---|---|---|
| Skywalker Cubean+ | Bluetooth | In use |
| Other roasters that speak the TC4 serial protocol | USB serial or Bluetooth | Need a [machine profile](machines/); untested |
| Simulator | none | Built in |

If you use Artisan with a TC4 roaster, `roastmcp aset import <file.aset>` turns
its settings into a draft profile. [CONTRIBUTING.md](CONTRIBUTING.md) says how to
add yours.

## Build it yourself

You need Rust (stable) and Node.js 22.22 or newer.

```sh
cd app && npm ci && npm run build && cd ..
cargo run --release -p roastmcp -- daemon --demo     # or --simulator
```

The desktop app starts the daemon itself and adds a system-wide emergency stop
(⌘⇧⎋ on macOS, Ctrl+Alt+Esc elsewhere):

```sh
cd app && npx tauri build --bundles app
```

## Documentation

The [website](https://huulanka.github.io/roastmcp/) has the guide for people who
roast. The technical documents are here:

- [First roast on real hardware](docs/first-roast.md) · [Safety](docs/safety.md)
- [Architecture](docs/architecture.md) · [API](docs/api.md) ·
  [Decisions](docs/adr/)
- [Product scope](docs/product.md) · [Roadmap](docs/roadmap.md)
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

## License

[Apache License 2.0](LICENSE). RoastMCP is not affiliated with the Artisan
project and contains no Artisan code; it reads and writes Artisan's `.alog`
format for compatibility.
