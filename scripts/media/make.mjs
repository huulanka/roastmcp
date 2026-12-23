// Makes every picture and GIF of the documentation from the demo mode:
// invented coffees, the simulator, no roaster and nobody's data.
//
//   cargo build -p roastmcp && (cd app && npm ci && npm run build)
//   cd scripts/media && npm ci && npx playwright install chromium
//   npm run media            # or: npm run media -- stills roast design mcp
//
// Needs ffmpeg. Writes to docs/images/.

import { spawn, execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const bin = process.env.ROASTMCP_BIN ?? join(root, "target/debug/roastmcp");
const out = join(root, "docs/images");
const PORT = Number(process.env.MEDIA_PORT ?? 7990);
const SIZE = { width: 1280, height: 800 };
const GIF_LIMIT = 5 * 1024 * 1024;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const NEWEST_MESSAGE = ".bottom-gutter.left-gutter.fixed > :not(:last-child) { display: none }";

const work = mkdtempSync(join(tmpdir(), "roastmcp-media-"));
const data = join(work, "demo");
const base = `http://127.0.0.1:${PORT}`;
let daemon, token;

async function startDaemon(speed) {
  daemon = spawn(
    bin,
    ["--data-dir", data, "daemon", "--demo", "--port", String(PORT), "--sim-speed", String(speed)],
    { cwd: root, stdio: ["ignore", "ignore", "inherit"] },
  );
  for (let i = 0; i < 100; i++) {
    await sleep(100);
    if (daemon.exitCode !== null) throw new Error("the daemon ended; is the port free?");
    try {
      token = JSON.parse(readFileSync(join(data, "daemon.json"), "utf8")).token;
      if ((await api("GET", "/status")).connection === "connected") return;
    } catch {
      /* not up yet */
    }
  }
  throw new Error("the daemon did not start");
}

async function stopDaemon() {
  if (!daemon || daemon.exitCode !== null) return;
  const gone = new Promise((r) => daemon.once("exit", r));
  daemon.kill("SIGTERM");
  await gone;
}

async function api(method, path, body) {
  const res = await fetch(`${base}/api${path}`, {
    method,
    headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const text = await res.text();
  if (!res.ok) throw new Error(`${method} ${path}: ${res.status} ${text}`);
  return text ? JSON.parse(text) : null;
}

/** Waits until `ok(status)`; fails after `s` seconds. */
async function until(what, ok, s = 90) {
  const end = Date.now() + s * 1000;
  for (;;) {
    const st = await api("GET", "/status");
    if (ok(st)) return st;
    if (Date.now() > end) throw new Error(`waited too long for: ${what}`);
    await sleep(100);
  }
}

async function openApp(browser, theme, scale = 1) {
  const ctx = await browser.newContext({
    viewport: SIZE,
    deviceScaleFactor: scale,
    colorScheme: theme,
    locale: "en-GB",
    timezoneId: "Europe/Berlin",
  });
  await ctx.addInitScript((t) => {
    localStorage.setItem("roastmcp.lang", "en");
    localStorage.setItem("roastmcp.theme", t);
  }, theme);
  const page = await ctx.newPage();
  await page.goto(`${base}/#token=${token}`);
  // At many times the speed the messages pile up: only the newest is shown.
  await page.addStyleTag({ content: NEWEST_MESSAGE });
  await page.getByRole("button", { name: "Dashboard" }).waitFor();
  await calm(page);
  return page;
}

/** Closes the passing messages: they cover the pictures. */
async function calm(page) {
  const close = page.getByRole("button", { name: "Dismiss", exact: true });
  for (let i = 0; i < 10 && (await close.count()) > 0; i++) {
    await close.first().click({ timeout: 1000 }).catch(() => {});
    await sleep(100);
  }
}

const tab = (page, name) => page.locator("header").getByRole("button", { name, exact: true }).click();

/** `live`: at once, because the roast does not wait for the picture. */
async function shot(page, name, theme, live = false) {
  if (!live) {
    await calm(page);
    await page.mouse.move(640, 799);
    await sleep(500);
  }
  const file = join(out, `${name}-${theme}.png`);
  await page.screenshot({ path: file });
  console.log(`${name}-${theme}.png  ${Math.round(statSync(file).size / 1024)} kB`);
}

/** Collects frames of `page` until `stop()`. */
function film(page, name, everyMs) {
  const dir = join(work, name);
  mkdirSync(dir, { recursive: true });
  let n = 0;
  let on = true;
  const loop = (async () => {
    while (on) {
      const t = Date.now();
      await page.screenshot({ path: join(dir, `${String(n++).padStart(4, "0")}.png`) });
      await sleep(Math.max(0, everyMs - (Date.now() - t)));
    }
  })();
  // When a step fails and the browser closes, its own error is the one to show.
  loop.catch(() => {});
  return async () => {
    on = false;
    await loop;
    return { dir, n };
  };
}

function gif({ dir, n }, name, fps, width = 960) {
  const file = join(out, `${name}.gif`);
  const filter =
    `fps=${fps},scale=${width}:-1:flags=lanczos,tpad=stop_mode=clone:stop_duration=2,split[a][b];` +
    `[a]palettegen=max_colors=128:stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle`;
  execFileSync("ffmpeg", [
    ...["-y", "-loglevel", "error", "-framerate", String(fps), "-i", join(dir, "%04d.png")],
    ...["-vf", filter, "-loop", "0", file],
  ]);
  const size = statSync(file).size;
  console.log(`${name}.gif  ${n} frames, ${(size / 1024 / 1024).toFixed(1)} MB`);
  if (size > GIF_LIMIT) throw new Error(`${name}.gif is larger than 5 MB`);
}

async function stills(browser) {
  for (const theme of ["dark", "light"]) {
    const page = await openApp(browser, theme);
    await tab(page, "Inventory");
    await page.getByText("Ethiopia Morning Kettle").first().click();
    await shot(page, "inventory", theme);
    await tab(page, "Roasts");
    await page.getByText("ETMK-003").first().click();
    await sleep(800);
    await shot(page, "roasts", theme);
    await tab(page, "Dashboard");
    await sleep(800);
    await shot(page, "dashboard", theme);
    await tab(page, "Profiles");
    await page.getByText("Washed, light filter").first().click();
    await sleep(800);
    await shot(page, "profile", theme);
    await tab(page, "Care");
    await shot(page, "care", theme);
    await page.context().close();
  }
}

async function planFor(profile) {
  const all = await api("GET", "/profiles");
  const p = all.find((x) => x.name === profile);
  const detail = await api("GET", `/profiles/${p.id}`);
  return detail.versions[0];
}

/** Starts a recording with the profile and preheats to its charge temperature. */
async function prepareRoast(lotName, profile, autopilot) {
  const lot = (await api("GET", "/lots")).find((l) => l.name === lotName);
  const version = await planFor(profile);
  await api("POST", "/recording/start", {
    title: lotName,
    lot_id: lot.id,
    beans: lotName,
    green_weight_g: 200,
    plan: { goal: "filter", profile_version_id: version.id, drop_bt_c: 205 },
  });
  if (autopilot) await api("POST", "/autopilot");
  await api("POST", "/preheat", { target_c: version.target.points[0].bt_c, air: 20 });
  return version;
}

const holding = (target) => (s) => s.bt !== null && Math.abs(s.bt - target) < 1.5;
const has = (kind) => (s) => (s.events ?? []).some((e) => e.kind === kind);

async function roast(browser) {
  const dark = await openApp(browser, "dark");
  const light = await openApp(browser, "light");
  const version = await prepareRoast("Ethiopia Morning Kettle", "Washed, light filter", true);
  const target = version.target.points[0].bt_c;
  await until("the preheat", holding(target));
  await sleep(1500);
  await calm(dark);
  const stop = film(dark, "roast", 250);
  await sleep(1000);
  await api("POST", "/events", { kind: "charge", origin: "human" });
  await until("the crack's temperature", (s) => s.bt > 194 && has("dry_end")(s), 120);
  await dark.keyboard.press("Enter"); // the person marks first crack
  await until("the development", (s) => s.bt > 199, 60);
  const still = Promise.all([
    shot(light, "roast", "light", true),
    shot(dark, "roast", "dark", true),
  ]);
  await until("the drop", (s) => s.bt > 204.5, 60);
  await dark.keyboard.press("Enter"); // … and the drop
  await still;
  await sleep(2500);
  gif(await stop(), "roast", 8);
}

/** Types a value into a field of the designer, visibly. */
async function put(page, label, value) {
  const field = page.getByLabel(label, { exact: true });
  await field.click();
  await field.press("ControlOrMeta+a");
  await field.pressSequentially(value, { delay: 120 });
  await field.press("Enter");
  await sleep(900);
}

async function design(browser) {
  const page = await openApp(browser, "dark");
  await tab(page, "Profiles");
  await page.getByText("Washed, light filter").first().click();
  await sleep(1000);
  const stop = film(page, "design", 200);
  await sleep(800);
  await put(page, "First crack time", "8:20");
  await put(page, "Drop time", "9:50");
  await put(page, "Drop temperature", "207");
  // Less heat in one step: the expected curve and its figures follow.
  const step = page.getByLabel("Step value", { exact: true }).nth(2);
  await step.click();
  await step.press("ControlOrMeta+a");
  await step.pressSequentially("70", { delay: 120 });
  await step.press("Enter");
  await sleep(2500);
  const note = page.getByPlaceholder("What did you change?");
  await note.click();
  await note.pressSequentially("A little more development", { delay: 60 });
  await sleep(500);
  await page.getByRole("button", { name: /^Save as v/ }).click();
  await sleep(1500);
  gif(await stop(), "design", 5);
}

/** An MCP client: the calls in the GIF are real, over stdio, to the demo. */
function mcpClient() {
  const p = spawn(bin, ["--data-dir", data, "mcp"], { stdio: ["pipe", "pipe", "inherit"] });
  const waiting = new Map();
  createInterface({ input: p.stdout }).on("line", (line) => {
    const m = JSON.parse(line);
    waiting.get(m.id)?.(m);
    waiting.delete(m.id);
  });
  let id = 0;
  const send = (method, params) =>
    new Promise((ok) => {
      waiting.set(++id, ok);
      p.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n");
    });
  return {
    start: () => send("initialize", { clientInfo: { name: "demo", version: "1" } }),
    async call(name, args = {}) {
      const { result, error } = await send("tools/call", { name, arguments: args });
      if (error || result.isError) {
        throw new Error(`${name}: ${error?.message ?? result.content[0].text}`);
      }
      return JSON.parse(result.content[0].text);
    },
    end: () => p.stdin.end(),
  };
}

const CHAT = `<!doctype html><meta charset="utf-8"><style>
  body { margin: 0; display: flex; height: 800px; background: #0d0a08; color: #f3ebe2;
    font: 21px/1.4 -apple-system, "Segoe UI", sans-serif; overflow: hidden }
  iframe { width: 1280px; height: 800px; border: 0 }
  aside { width: 460px; border-left: 1px solid #3a302a; padding: 22px; box-sizing: border-box;
    display: flex; flex-direction: column; background: #16110e }
  h1 { font-size: 17px; font-weight: 500; color: #a89b90; margin: 0 0 14px }
  #log { flex: 1; overflow: hidden; display: flex; flex-direction: column; gap: 12px;
    justify-content: flex-end }
  .you { align-self: flex-end; background: #3a2a1f; border-radius: 14px; padding: 9px 14px;
    max-width: 85% }
  .tool { font: 17px ui-monospace, Menlo, monospace; color: #ff8a3d }
  .tool::before { content: "→ " }
</style><iframe></iframe><aside><h1>AI client, connected over MCP</h1><div id="log"></div></aside>`;

const clock = (s) => `${Math.floor(s / 60)}:${String(Math.round(s % 60)).padStart(2, "0")}`;

async function mcp(browser) {
  // The app in a frame, the talk beside it. The assistant's sentences are
  // written here; their numbers come from the answers of the tools.
  const ctx = await browser.newContext({ viewport: { width: 1740, height: 800 }, locale: "en-GB" });
  await ctx.addInitScript(() => {
    if (location.protocol !== "http:") return;
    localStorage.setItem("roastmcp.lang", "en");
    localStorage.setItem("roastmcp.theme", "dark");
  });
  const page = await ctx.newPage();
  await page.setContent(CHAT);
  await page.evaluate((u) => (document.querySelector("iframe").src = u), `${base}/#token=${token}`);
  const app = page.frameLocator("iframe");
  await app.getByRole("button", { name: "Dashboard" }).waitFor();
  await page.frames()[1].addStyleTag({ content: NEWEST_MESSAGE });
  const say = (kind, text) =>
    page.evaluate(
      ([k, t]) => {
        const e = document.createElement("div");
        e.className = k;
        e.textContent = t;
        document.querySelector("#log").append(e);
      },
      [kind, text],
    );
  const client = mcpClient();
  await client.start();
  const tool = async (name, args, shown = "") => {
    await say("tool", `${name}${shown ? ` ${shown}` : ""}`);
    return client.call(name, args);
  };

  const profile = "Washed, light filter";
  const target = (await planFor(profile)).target.points[0].bt_c;
  // The person preheats in the app before the talk begins.
  await api("POST", "/preheat", { target_c: target, air: 20 });
  await until("the preheat", holding(target));

  const stop = film(page, "mcp", 250);
  await say("you", "Roast the Ethiopia with me, light filter, 200 g.");
  await sleep(1200);
  await tool(
    "start_recording",
    { lot: "Ethiopia Morning Kettle", green_weight_g: 200, goal: "filter", profile, drop_bt_c: 205 },
    "Ethiopia Morning Kettle",
  );
  await tool("request_control");
  await say("ai", `The drum holds ${Math.round(target)} °C and I have control. Charge when you are ready.`);
  await sleep(1500);
  await say("you", "Beans are in.");
  await api("POST", "/events", { kind: "charge", origin: "human" });

  // Follows the roast with `get_status`: `wait` counts real seconds, and
  // here one of them is half a minute of the roast.
  const follow = async (ok) => {
    for (;;) {
      const s = await client.call("get_status");
      if (ok(s)) return s;
      await sleep(100);
    }
  };
  await tool("get_status");
  let s = await follow((x) => x.bt >= 150 && x.t - x.charge_t > 120);
  const off = s.reference.delta_bt;
  await say(
    "ai",
    `Dry end at ${clock(s.t - s.charge_t)}. ` +
      `${Math.abs(off).toFixed(1)} °C ${off >= 0 ? "above" : "below"} the plan, RoR ${s.ror.toFixed(0)}.`,
  );
  await tool("get_status");
  s = await follow((x) => x.bt >= 183);
  const cut = s.recipe?.steps.findLast((x) => x.actuator === "burner" && x.state === "waiting");
  if (!cut) throw new Error(`no burner step left: ${JSON.stringify(s.recipe)}`);
  await say("ai", `${s.bt.toFixed(0)} °C, first crack is close. I take a little more heat off after it.`);
  await tool(
    "adjust_recipe",
    { changes: [{ step: cut.step, value: cut.value - 4 }], reason: "gentler after first crack" },
    `burner ${cut.value} → ${cut.value - 4} %`,
  );
  await follow((x) => x.bt >= 194);
  await say("you", "First crack!");
  s = await tool("mark_event", { kind: "first_crack_start" }, "first crack");
  s = await follow((x) => x.bt >= 199);
  await say("ai", "Get the tray ready: drop at 205 °C.");
  await until("the drop", (x) => x.bt >= 204.8, 60);
  await say("you", "Dropped.");
  await api("POST", "/events", { kind: "drop", origin: "human" });
  await sleep(700);
  await say("ai", "Burner is off, cooling runs, you have control. Tell me in a week how it tastes.");
  await sleep(1500);
  client.end();
  gif(await stop(), "mcp", 3, 1200);
  await ctx.close();
}

const parts = { stills, roast, design, mcp };
const wanted = process.argv.slice(2);
const names = wanted.length ? wanted : Object.keys(parts);
mkdirSync(out, { recursive: true });
const browser = await chromium.launch();
try {
  for (const name of names) {
    if (!parts[name]) throw new Error(`unknown part ${name}; there are: ${Object.keys(parts)}`);
    await startDaemon(name === "stills" || name === "design" ? 1 : 30);
    await parts[name](browser);
    await stopDaemon();
  }
} finally {
  await browser.close();
  await stopDaemon();
  if (process.env.KEEP) console.log(work);
  else rmSync(work, { recursive: true, force: true });
}
