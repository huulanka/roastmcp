---
description: How RoastMCP keeps a person in charge of the roaster, and what it cannot do for you.
---

# Safety

::: danger Never leave a roast unattended
A coffee roaster is a heat source that can start a fire. Chaff burns, and beans
that stop moving in a hot drum can ignite. Stay at the roaster, with its power
switch in reach and a fire extinguisher or fire blanket at hand.
:::

RoastMCP adds guardrails. It does not replace you, and it comes without warranty.

## What always holds

1. **You win.** What you do by hand comes before the AI and the autopilot, at
   once.
2. **Emergency stop.** Burner off, air up, drum keeps turning. It works from any
   app with ⌘⇧⎋ on macOS or Ctrl+Alt+Esc elsewhere, and with Esc in the window. It
   needs neither the AI nor the window.
3. **Small steps.** An AI or the autopilot can raise the heat only in small steps
   and at a limited rate.
4. **Presence.** An AI gets control only after you confirmed that you are there,
   and the app keeps asking.
5. **Everything is logged** with the roast: who changed what, and why.

## Why "everything off" is not safe

Hot beans in a drum that stands still, without air, can ignite. That is why the
safe state is burner off, **air high and drum running**.

## When something goes wrong

| What happens | What RoastMCP does |
|---|---|
| The connection to the roaster drops | Alarm, and it keeps trying to reconnect. What the roaster does by itself depends on the machine; a Cubean+ goes to standby |
| The roaster connects again | Safe state first; you set the heat again |
| The beans get too hot | Burner off and alarm |
| The roast runs far above its plan | Under an AI or the autopilot: safe state and alarm. By hand: alarm |
| The app's window crashes | The roast goes on in the background process with all its rules |
| The background process itself crashes | Alarm in the app. Use the roaster's own controls |

The complete list, with every limit, is in the
[technical safety document](https://github.com/huulanka/roastmcp/blob/main/docs/safety.md).
Found a way around one of these rules? Please
[report it privately](https://github.com/huulanka/roastmcp/security).
