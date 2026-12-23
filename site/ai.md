---
description: Connect Claude or another MCP client to RoastMCP to compare roasts, plan the next one and run a roast under supervision.
---

# Roast with an AI

RoastMCP has a server for the
[Model Context Protocol](https://modelcontextprotocol.io) (MCP). An AI client
that supports it can read your roasts, plan with you and run a roast while you
stand at the roaster.

![An AI client starts the recording, takes control, reports dry end and changes the recipe](/images/mcp.gif)

*A demo in the simulator: the tool calls are real, the conversation is scripted.*

## Connect a client

RoastMCP must be running. The paths below are for macOS.

**Claude Code**

```sh
claude mcp add roastmcp -- /Applications/RoastMCP.app/Contents/MacOS/roastmcp mcp
```

**Claude Desktop and other clients**: add this to the client's configuration.

```json
{
  "mcpServers": {
    "roastmcp": {
      "command": "/Applications/RoastMCP.app/Contents/MacOS/roastmcp",
      "args": ["mcp"]
    }
  }
}
```

**To try it with the demo**, use the command the demo prints when it starts. It
points the server at the demo's data.

## What to ask

After a roast:

- "Compare my last two roasts of the Ethiopia and tell me what differs."
- "How consistent are my roasts with this profile?"
- "Write down: tastes of peach and jasmine, clean, 87 points."

Before the next one:

- "Plan the next roast of this coffee. The last one tasted a little dry."
- "What happens if I cut the burner to 50 % at five minutes?" The AI tries the
  recipe on the model of your roaster; nothing is heated or saved.
- "Make a new version of the profile with a longer development."
- "Which roasts are ready to drink? Is any maintenance due?"

During a roast:

- "Come along and warn me before first crack."
- "Take control before I charge, and follow the profile."

## Who is in control

Reading is always allowed. To control the roaster, an AI has to ask, and you have
to press **I'm at the roaster** in the app. Then:

- It can raise the burner by at most 10 points at a time, and at most every 10
  seconds. Cutting heat and adding air are always possible.
- The app keeps asking whether you are there. Until you answer, the AI may not
  raise the heat.
- If you touch burner, air or drum, the AI is out until you let it back in.
- If the AI goes silent, its control runs out after 60 seconds and an alarm calls
  you.
- You charge and drop the beans. No AI can confirm that you are there.

All of this is enforced by RoastMCP, whatever the AI says or tries. See
[Safety](/safety).

## Privacy

RoastMCP sends nothing by itself. An AI client sends what it reads through these
tools to its provider, under that provider's terms.
