---
description: Which coffee roasters work with RoastMCP, and how to add a TC4 roaster with a machine profile.
---

# Roasters

| Roaster | Connection | State |
|---|---|---|
| Skywalker Cubean+ | Bluetooth | In use by the author |
| Other roasters that speak the TC4 serial protocol | USB serial or Bluetooth | Need a machine profile; untested |
| Simulator | none | Built in; behaves like a Cubean+ with 200 g |

RoastMCP talks to roasters that speak the serial protocol of the **TC4**, the
temperature board that many home-built and some commercial roasters use with
Artisan. Other protocols need a new driver.

## Add your roaster

A machine profile is a text file that says how to talk to the roaster, what its
limits are and which state is safe. You do not need to program.

1. **Draft it from your Artisan settings.** In Artisan, save the settings as an
   `.aset` file. Then run:

   ```sh
   roastmcp aset import my-roaster.aset --out my-roaster.toml
   ```

   The command lists every guess it made. On macOS, `roastmcp` is
   `/Applications/RoastMCP.app/Contents/MacOS/roastmcp`.

2. **Check the draft**, above all the safe state and the highest bean temperature.
   The [Cubean+ profile](https://github.com/huulanka/roastmcp/blob/main/machines/skywalker-cubean-plus.toml)
   explains each value.
3. **Try it with an empty, cold drum**, while you stand at the machine:

   ```sh
   roastmcp daemon --machine my-roaster.toml --serial /dev/cu.my-roaster
   ```

   Follow [First roast on real hardware](https://github.com/huulanka/roastmcp/blob/main/docs/first-roast.md).
   It includes the test of what your roaster does when the connection drops.
4. **Share it** with a
   [pull request](https://github.com/huulanka/roastmcp/blob/main/CONTRIBUTING.md), so
   that the next person has it easier.

Not sure whether your roaster fits? Ask in the
[discussions](https://github.com/huulanka/roastmcp/discussions).
