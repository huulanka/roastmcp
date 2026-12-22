---
description: Answers to common questions about RoastMCP - roasters, AI, data, cost and platforms.
---

# Questions

## Do I need an AI?

No. Everything works without one, and nothing in the app calls an AI by itself.

## What does it cost?

Nothing. RoastMCP is open source under the Apache License 2.0. An AI client may
cost something at its provider.

## Can the AI roast alone?

No. You put the beans in, take them out and stay at the roaster. The app keeps
asking whether you are there, and until you answer an AI cannot raise the heat.

## Does it work with my roaster?

If it speaks the TC4 serial protocol, probably, with a machine profile. See
[Roasters](/roasters). Only the Skywalker Cubean+ has been tested.

## Where is my data?

On your computer. There is no account, no cloud and no telemetry. See
[Your data](/install#your-data).

## Why does macOS refuse to open the app?

It is not notarised by Apple. The `xattr` line on the
[install page](/install#macos) allows it to start, and you need it again after each
upgrade.

## Can I use it on my phone?

No. RoastMCP runs on the computer that is connected to the roaster.

## How do I report a problem?

Open an [issue](https://github.com/huulanka/roastmcp/issues). For anything that lets
a command get past the safety rules, please
[report it privately](https://github.com/huulanka/roastmcp/security).
