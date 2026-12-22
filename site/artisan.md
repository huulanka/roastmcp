---
description: How RoastMCP differs from Artisan, when Artisan is the better choice, and how to bring your roasts along.
---

# RoastMCP and Artisan

[Artisan](https://artisan-scope.org) is the established free roasting software. It
supports a long list of roasters and has been refined for many years. RoastMCP is
young and does fewer things.

**Take Artisan** if your roaster does not speak the TC4 protocol, if you need your
own alarms, or if you want software that many people have proven.

**Try RoastMCP** if you have a TC4 roaster and want:

- an AI that can read your roasts and help to run one, within fixed limits;
- green coffee, tastings, rest times and maintenance in the same app as the roast;
- profiles with versions and experiments;
- a simulator that is as sluggish as a real roaster, for practice.

## Bring your roasts along

In **Roasts**, import your `.alog` files, or do a whole folder at once. Your files
are only read. Close RoastMCP first:

```sh
roastmcp import ~/my-roasts
```

Every roast you make in RoastMCP is also saved as an `.alog` file, so you can open
it in Artisan and go back at any time.

Only one program can talk to the roaster at a time. Close Artisan before you
connect RoastMCP.

## Independent

RoastMCP is not affiliated with the Artisan project and contains no code from it.
