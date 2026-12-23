---
description: Install RoastMCP on macOS with Homebrew, or on Windows and Linux from the release page.
---

# Install

You do not need a roaster to try RoastMCP: a simulator is built in.

## macOS

RoastMCP needs a Mac with Apple Silicon and macOS 14 or newer. With
[Homebrew](https://brew.sh):

```sh
brew tap huulanka/roastmcp https://github.com/huulanka/roastmcp
brew install --cask huulanka/roastmcp/roastmcp
xattr -dr com.apple.quarantine /Applications/RoastMCP.app
```

The app is not notarised by Apple, so macOS refuses to open it until the last
line has run. Run that line again after each upgrade.

Without Homebrew, take the `.dmg` from the
[latest release](https://github.com/huulanka/roastmcp/releases/latest), move the
app into Applications and run the last line.

## Windows and Linux

The [latest release](https://github.com/huulanka/roastmcp/releases/latest) has an
installer for Windows (`.exe`) and an AppImage and a `.deb` package for Linux.
They are a preview: nobody has confirmed them with a real roaster yet. If you
try one, please
[tell us how it went](https://github.com/huulanka/roastmcp/discussions).

## Look around with the demo

The demo starts with invented coffees, roasts and tastings, and the simulator. On
macOS, run this in the Terminal:

```sh
/Applications/RoastMCP.app/Contents/MacOS/roastmcp daemon --demo --sim-speed 10
```

It prints a link. Open it in your browser. The demo runs ten times as fast as a
real roast. It has its own data folder, never touches your data and never
connects to a roaster. Press Ctrl+C in the Terminal to end it.

Next: [your first roast in the simulator](/simulator).

## Your data

Roasts, coffees and settings are in a local database, with an open file per roast
beside it:

| System | Folder |
|---|---|
| macOS | `~/Library/Application Support/com.andreasbauer.roastmcp` |
| Windows | `%APPDATA%\com.andreasbauer.roastmcp` |
| Linux | `~/.local/share/com.andreasbauer.roastmcp` |

Choose a backup folder in the settings, for example on a network drive. RoastMCP
then makes a checked backup after every roast and once a day.
