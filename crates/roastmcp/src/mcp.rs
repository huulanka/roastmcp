//! A Model Context Protocol server on stdio (newline-delimited JSON-RPC 2.0).
//! It forwards every tool to the daemon's HTTP API, so all rules of the
//! safety layer apply; it cannot confirm presence or reset an emergency stop.

use std::cell::RefCell;
use std::io::{BufRead as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context as _;
use roast_core::design::{self, CurvePoint, Milestones};
use roast_core::{
    ActionTrigger, Actuator, MAX_EVENT_OFFSET_S, PlannedAction, ProfileTarget, RecipeAnchor, Roast,
};
use serde_json::{Value, json};

const PROTOCOL_VERSION: &str = "2025-06-18";

const INSTRUCTIONS: &str = "RoastMCP connects you to a coffee roaster. Temperatures are °C, \
times seconds, actuator values percent. Read with get_status and get_curve; use wait to follow \
a roast. get_status also shows the reference (an earlier roast, or a profile's plan): its BT and \
RoR at the same time since CHARGE and the difference to now, and for a profile the next recipe \
step and when it is due; plus a projection (BT in 60 s, the next milestone and when it is \
reached) and, from dry end on, a forecast by the digital twin (BT for the next minutes and when the \
drop temperature comes, with the recipe's coming steps; low to high and from_s to to_s hold 80 % of \
the roasts, so tell the person the range). set_reference picks a roast or a profile. Profiles are the roaster's plans: read them \
with list_profiles and get_profile, develop them with the person through create_profile and \
add_profile_version (every change is a new version they see at once in the app's Profile tab), \
and roast one with start_recording(profile). Before you propose a recipe, try it with \
simulate_recipe: it predicts the curve from this roaster's own roasts. A recipe step comes at a roast time, at a bean \
temperature, or a time after dry end or first crack (after, offset_s): those wait for the event, \
marked or detected, so they follow the beans. \
Take control before CHARGE: call request_control while the preheat holds; the app gongs and asks \
the person to confirm presence, then the preheat keeps holding under your lease until CHARGE. \
While you hold control and the plan is a profile, the daemon runs the recipe itself: it sets each \
step on time (at CHARGE the first step at once), logs it and reports it as a new alarm. Your job \
is judgement: watch the deviation from the plan and the projection, and change the rest of the \
recipe for this roast with adjust_recipe (move steps, change values, skip them; steps are \
numbered as in get_status recipe.steps). A direct set_burner or set_air replaces only the step \
that is due on that actuator; later steps still come, so skip those you do not want. After the \
roast you may propose your changes as a new profile version with add_profile_version; they are \
not saved on their own. Mark first_crack_start as soon as the person reports it. \
The person does CHARGE and DROP by hand; announce them. A CHARGE the person marks in the app \
also confirms their presence. At DROP the daemon turns the burner off, switches the bean \
cooling on (already 30 s before the planned DROP) and gives control back to the person. \
set_filter turns up the smoke filter, set_cooling switches the bean cooling. wait returns a \
compact status with only new events and alarms. \
The person can switch on the app's autopilot (status: autopilot): the daemon then runs the \
recipe and trims the burner by a few points to keep the roast on the profile's curve, without \
you. You cannot switch it on or off. If you take control while it is on, it goes on under your \
lease: watch, mark events and use adjust_recipe, and leave the burner to it; to steer the burner \
yourself, ask the person to switch the autopilot off. \
After a roast, look back with the person: compare_roasts puts two roasts side by side (lined up \
on CHARGE or on first crack), get_consistency shows how alike the roasts of a lot or a profile \
are, add_roast_note keeps an observation with a saved roast, set_roast_weight writes the roasted weight \
the person weighed into its field (the weight loss follows). Develop a coffee one change at a \
time: record_experiment writes down the hypothesis and the change, update_experiment adds the \
roasts that test it and the conclusion. \
Taste closes the loop: record_cupping writes down how a roast tasted as the person tells you, \
get_cuppings reads the tastings back, get_rest_status says which roasts are ready to drink. \
Before a roast, go through get_checklist with the person; get_maintenance shows what care the \
roaster is due, log_maintenance writes down what the person did. \
To control the roaster, a person must confirm presence in the RoastMCP app, then call \
request_control. While you are in control the app asks again every 3 min (the person can switch \
that off); a missed confirmation ends nothing, but until the person confirms you may only cut \
heat or add air. Tell the person in the chat when a confirmation is due: they watch the roaster, \
not the screen. Your commands pass a safety layer: cutting the \
burner or adding air is never limited; raising the burner is limited to 10 points per command \
and one raise per 10 s, lowering the air to 20 points per 5 s. Act like an experienced roaster: \
anticipate the thermal lag, make few deliberate moves (for example cut heat well before first \
crack) instead of many small corrections. The person may turn the filter and the cooling while \
you are in control; their command on burner, air or drum overrides you and suspends your \
control. Keep calling wait or get_status at least every 60 s while in control, or control \
returns to the person. Always give a short reason with each command; it is logged with the \
roast. Use emergency_stop if anything looks unsafe.";

struct Daemon {
    /// Where `daemon.json` is: read again when the daemon restarted (new
    /// port and token).
    data_dir: PathBuf,
    /// Base URL and token from `daemon.json`.
    conn: RefCell<(String, String)>,
    agent: ureq::Agent,
    holder: String,
    holding: bool,
    seen: Seen,
}

/// Alarms (by id) and events already reported, for the compact `wait`.
#[derive(Default)]
struct Seen {
    alarm: u64,
    events: Vec<Value>,
}

impl Daemon {
    fn connect(data_dir: &Path) -> anyhow::Result<Self> {
        let conn = read_conn(data_dir)?;
        Ok(Daemon {
            data_dir: data_dir.to_owned(),
            conn: RefCell::new(conn),
            // Error statuses are read like any answer: their body says what went wrong.
            agent: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(40)))
                .http_status_as_error(false)
                .build()
                .into(),
            holder: "mcp".into(),
            holding: false,
            seen: Seen::default(),
        })
    }

    /// One request to the daemon. When the daemon was restarted since this
    /// bridge read `daemon.json` (it answers 401 to the old token, or the old
    /// port is gone), the file is read again and the request sent once more;
    /// a request that may have reached the daemon is never sent twice.
    fn call(&self, method: &str, path: &str, body: Option<Value>) -> anyhow::Result<Value> {
        match self.send(method, path, body.clone()) {
            Sent::Answer(status, text) if status == 401 => {
                if self.reload() {
                    return self.answer(self.send(method, path, body));
                }
                self.answer(Sent::Answer(status, text))
            }
            Sent::Unreachable(e) => {
                // Nothing reached the old address; a new one is worth a try.
                if self.reload() {
                    return self.answer(self.send(method, path, body));
                }
                self.answer(Sent::Unreachable(e))
            }
            sent => self.answer(sent),
        }
    }

    /// Reads `daemon.json` again; whether the address or the token changed.
    fn reload(&self) -> bool {
        match read_conn(&self.data_dir) {
            Ok(fresh) if fresh != *self.conn.borrow() => {
                *self.conn.borrow_mut() = fresh;
                true
            }
            _ => false,
        }
    }

    fn answer(&self, sent: Sent) -> anyhow::Result<Value> {
        let (status, text) = match sent {
            Sent::Answer(status, text) => (status, text),
            Sent::Unreachable(e) => {
                return Err(anyhow::Error::new(e).context("the RoastMCP daemon is not reachable"));
            }
            Sent::Failed(e) => return Err(e),
        };
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if (200..300).contains(&status) {
            Ok(v)
        } else {
            // Our errors are `{"error": …}`; a body the router rejected
            // (malformed field) is plain text: pass that on, the AI can fix it.
            let msg = v
                .get("error")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if text.trim().is_empty() {
                        format!("request failed ({status})")
                    } else {
                        text.trim().to_owned()
                    }
                });
            anyhow::bail!("{msg}")
        }
    }

    fn send(&self, method: &str, path: &str, body: Option<Value>) -> Sent {
        let (base, token) = self.conn.borrow().clone();
        let url = format!("{base}{path}");
        let auth = format!("Bearer {token}");
        let res = match (method, body) {
            ("GET", _) => self.agent.get(&url).header("Authorization", &auth).call(),
            ("DELETE", _) => self
                .agent
                .delete(&url)
                .header("Authorization", &auth)
                .call(),
            ("POST", Some(b)) => self
                .agent
                .post(&url)
                .header("Authorization", &auth)
                .send_json(b),
            ("POST", None) => self
                .agent
                .post(&url)
                .header("Authorization", &auth)
                .send_empty(),
            ("PUT", Some(b)) => self
                .agent
                .put(&url)
                .header("Authorization", &auth)
                .send_json(b),
            ("PATCH", Some(b)) => self
                .agent
                .patch(&url)
                .header("Authorization", &auth)
                .send_json(b),
            (m, _) => return Sent::Failed(anyhow::anyhow!("unsupported request method {m}")),
        };
        match res {
            Ok(mut r) => {
                let status = r.status().as_u16();
                let text = r.body_mut().read_to_string().unwrap_or_default();
                Sent::Answer(status, text)
            }
            Err(e) if never_arrived(&e) => Sent::Unreachable(e),
            Err(e) => {
                Sent::Failed(anyhow::Error::new(e).context("the RoastMCP daemon did not answer"))
            }
        }
    }

    fn renew(&mut self) {
        if self.holding {
            let r = self.call("POST", "/ai/lease", Some(json!({ "holder": self.holder })));
            if r.is_err() {
                self.holding = false;
            }
        }
    }
}

/// A roasted weight must be positive and below the green weight: beans lose
/// water and mass when roasted.
fn check_weights(roasted: f64, green: Option<f64>) -> anyhow::Result<()> {
    if !(roasted.is_finite() && roasted > 0.0) {
        anyhow::bail!("roasted_weight_g must be more than 0");
    }
    if let Some(g) = green {
        if !(g.is_finite() && g > 0.0) {
            anyhow::bail!("green_weight_g must be more than 0");
        }
        if roasted >= g {
            anyhow::bail!(
                "the roasted weight ({roasted} g) must be below the green weight ({g} g)"
            );
        }
    }
    Ok(())
}

/// What became of a request.
enum Sent {
    /// The daemon answered: status and body.
    Answer(u16, String),
    /// Nothing reached the daemon (no connection).
    Unreachable(ureq::Error),
    /// Anything else; the request may have arrived.
    Failed(anyhow::Error),
}

/// Whether the request cannot have reached the daemon: the connection was
/// never made.
fn never_arrived(e: &ureq::Error) -> bool {
    match e {
        ureq::Error::ConnectionFailed | ureq::Error::HostNotFound => true,
        ureq::Error::Io(io) => io.kind() == std::io::ErrorKind::ConnectionRefused,
        _ => false,
    }
}

/// The daemon's base URL and token from `daemon.json`.
fn read_conn(data_dir: &Path) -> anyhow::Result<(String, String)> {
    let info = roastd::read_daemon_info(data_dir)?;
    Ok((format!("http://127.0.0.1:{}/api", info.port), info.token))
}

/// Input of `add_lot`: the fields of an importer's offer sheet (ADR 0014).
fn add_lot_schema() -> Value {
    let num = |desc: &str| json!({"type": "number", "description": desc});
    json!({"type": "object", "properties": {
            "name": {"type": "string", "description": "Short name used everywhere, e.g. \"GL-BR-001 Brasilien Amarelo\"."},
            "grams": num("Grams bought."),
            "date": {"type": "string", "description": "Purchase day, YYYY-MM-DD (default today)."},
            "origin_country": {"type": "string"}, "region": {"type": "string"},
            "producer": {"type": "string", "description": "Producer, farm, cooperative or washing station."},
            "altitude_min_m": num("Altitude, metres (or the lower bound)."), "altitude_max_m": num("Upper bound of the altitude, metres."),
            "species": {"type": "string", "enum": ["arabica", "robusta", "liberica", "excelsa"]},
            "varieties": {"type": "array", "items": {"type": "string"}},
            "process": {"type": "string", "enum": ["washed", "natural", "honey", "pulped_natural", "semi_washed", "wet_hulled", "other"], "description": "Base method; fermentation techniques go in fermentation."},
            "honey": {"type": "string", "enum": ["white", "yellow", "red", "black"], "description": "Only for process honey."},
            "fermentation": {"type": "array", "items": {"type": "string", "enum": ["anaerobic", "carbonic_maceration", "thermal_shock", "extended", "inoculated", "infused"]}},
            "fermentation_hours": num("Fermentation time, hours."),
            "drying": {"type": "string", "enum": ["raised_beds", "patio", "greenhouse", "mechanical"]},
            "decaf": {"type": "string", "enum": ["swiss_water", "mountain_water", "ethyl_acetate", "co2", "methylene_chloride"]},
            "process_detail": {"type": "string", "description": "Processing as on the offer sheet, free text."},
            "harvest": {"type": "string", "description": "Crop year, e.g. 2025/26."},
            "arrival_date": {"type": "string", "description": "YYYY-MM-DD."},
            "grade": {"type": "string", "description": "E.g. Excelso EP, SHB, AA, G1, NY2/3."},
            "screen_size": {"type": "string", "description": "E.g. 15+, 17/18."},
            "moisture_pct": num("Moisture, percent."), "water_activity": num("Water activity, aw (0-1)."),
            "density_g_per_l": num("Bulk density, g/l."), "cupping_score": num("The supplier's SCA score."),
            "flavor_notes": {"type": "string", "description": "The supplier's tasting notes."},
            "supplier": {"type": "string", "description": "Importer or shop."},
            "supplier_lot": {"type": "string", "description": "The supplier's lot number or code."},
            "price_per_kg": num("Price per kg in EUR."),
            "packaging": {"type": "string", "enum": ["grainpro", "vacuum", "jute", "ecotact", "other"]},
            "storage_location": {"type": "string"},
            "certifications": {"type": "array", "items": {"type": "string", "enum": ["organic", "fairtrade", "rainforest_alliance"]}},
            "notes": {"type": "string"}},
          "required": ["name"]})
}

/// Input of the profile tools: where the roast should be when.
fn milestones_schema() -> Value {
    let point = |what: &str| {
        json!({"type": "object", "description": what, "properties": {
            "time_s": {"type": "number", "description": "Roast time, seconds since CHARGE."},
            "bt_c": {"type": "number", "description": "Bean temperature, °C."}}})
    };
    json!({"type": "object", "description": "Any of these; the rest stay as in the starting curve.", "properties": {
        "charge_bt_c": {"type": "number", "description": "Bean temperature at CHARGE, °C (also the preheat target)."},
        "dry_end": point("Dry end."),
        "first_crack": point("First crack start."),
        "drop": point("Drop.")}})
}

/// Input of the profile tools: burner and air steps.
fn recipe_schema() -> Value {
    json!({"type": "array", "description": "The whole recipe: burner and air steps by roast time, by bean temperature after the turning point, or a time after dry end or first crack (development steps belong to first crack, not the clock). Include the settings at CHARGE (at_s 0); air at 0 is also the preheat air.",
        "items": {"type": "object", "properties": {
            "actuator": {"type": "string", "enum": ["burner", "air"]},
            "value": {"type": "number", "description": "Percent, 0-100."},
            "at_s": {"type": "number", "description": "Roast time, seconds since CHARGE."},
            "at_bt_c": {"type": "number", "description": "Or: when BT first reaches this after the turning point, °C."},
            "after": {"type": "string", "enum": ["dry_end", "first_crack_start"], "description": "Or: after this event, marked or detected; the step waits for it."},
            "offset_s": {"type": "number", "description": "With after: seconds after the event, 0-900 (default 0)."}},
          "required": ["actuator", "value"]}})
}

/// m:ss for people.
fn clock(s: f64) -> String {
    // Roast times are minutes, not years.
    #[allow(clippy::cast_possible_truncation)]
    let s = s.round().max(0.0) as i64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// The milestones as an AI reads them.
fn milestones_json(m: &Milestones) -> Value {
    let p = |c: CurvePoint| json!({"time_s": c.t.round(), "clock": clock(c.t), "bt_c": (c.bt * 10.0).round() / 10.0});
    let total = m.drop.t.max(1.0);
    let pct = |v: f64| (v / total * 1000.0).round() / 10.0;
    json!({
        "charge_bt_c": (m.charge * 10.0).round() / 10.0,
        "dry_end": p(m.dry_end),
        "first_crack": p(m.first_crack),
        "drop": p(m.drop),
        "phases_pct": {
            "drying": pct(m.dry_end.t),
            "maillard": pct(m.first_crack.t - m.dry_end.t),
            "development": pct(m.drop.t - m.first_crack.t),
        },
    })
}

/// A recipe as an AI reads and writes it.
fn recipe_json(actions: &[PlannedAction]) -> Value {
    actions
        .iter()
        .map(|a| {
            let mut v = json!({"actuator": a.actuator, "value": a.value});
            match a.trigger {
                ActionTrigger::Time { roast_time_s } => {
                    v["at_s"] = json!(roast_time_s);
                    v["clock"] = json!(clock(roast_time_s));
                }
                ActionTrigger::Bt { bt_c } => v["at_bt_c"] = json!(bt_c),
                ActionTrigger::Event { event, offset_s } => {
                    v["after"] = json!(event);
                    v["offset_s"] = json!(offset_s);
                    v["clock"] = json!(format!("{} +{}", event.short(), clock(offset_s)));
                }
            }
            v
        })
        .collect()
}

fn parse_recipe(v: &Value) -> anyhow::Result<Vec<PlannedAction>> {
    let items = v.as_array().context("recipe must be a list of steps")?;
    items
        .iter()
        .map(|i| {
            let actuator = match i.get("actuator").and_then(Value::as_str) {
                Some("burner") => Actuator::Burner,
                Some("air") => Actuator::Air,
                other => {
                    anyhow::bail!("recipe step: actuator must be burner or air, not {other:?}")
                }
            };
            let value = i
                .get("value")
                .and_then(Value::as_f64)
                .filter(|v| (0.0..=100.0).contains(v))
                .context("recipe step: value must be 0-100 %")?;
            let after = match i.get("after").and_then(Value::as_str) {
                None => None,
                Some("dry_end") => Some(RecipeAnchor::DryEnd),
                Some("first_crack_start") => Some(RecipeAnchor::FirstCrackStart),
                Some(other) => anyhow::bail!(
                    "recipe step: after must be dry_end or first_crack_start, not {other:?}"
                ),
            };
            let trigger = match (
                i.get("at_s").and_then(Value::as_f64),
                i.get("at_bt_c").and_then(Value::as_f64),
                after,
            ) {
                (Some(t), None, None) if (0.0..=1800.0).contains(&t) => ActionTrigger::Time {
                    roast_time_s: t.round(),
                },
                (None, Some(bt), None) if (50.0..=300.0).contains(&bt) => {
                    ActionTrigger::Bt { bt_c: bt }
                }
                (None, None, Some(event)) => {
                    let offset_s = i.get("offset_s").and_then(Value::as_f64).unwrap_or(0.0);
                    if !(0.0..=MAX_EVENT_OFFSET_S).contains(&offset_s) {
                        anyhow::bail!("recipe step: offset_s must be 0-900 s after the event");
                    }
                    ActionTrigger::Event {
                        event,
                        offset_s: offset_s.round(),
                    }
                }
                _ => anyhow::bail!(
                    "recipe step: give one of at_s (0-1800 s since CHARGE), at_bt_c (50-300 °C) or after (dry_end, first_crack_start) with offset_s"
                ),
            };
            Ok(PlannedAction {
                trigger,
                actuator,
                value,
            })
        })
        .collect()
}

/// Milestones changed by what the AI passed.
fn apply_milestones(mut m: Milestones, v: Option<&Value>) -> anyhow::Result<Milestones> {
    let Some(v) = v.filter(|v| !v.is_null()) else {
        return Ok(m);
    };
    if let Some(c) = v.get("charge_bt_c").and_then(Value::as_f64) {
        m.charge = c;
    }
    for (key, point) in [
        ("dry_end", &mut m.dry_end),
        ("first_crack", &mut m.first_crack),
        ("drop", &mut m.drop),
    ] {
        if let Some(p) = v.get(key) {
            if let Some(t) = p.get("time_s").and_then(Value::as_f64) {
                point.t = t;
            }
            if let Some(bt) = p.get("bt_c").and_then(Value::as_f64) {
                point.bt = bt;
            }
        }
    }
    if let Some(problem) = design::milestones_problem(&m) {
        anyhow::bail!("{problem}");
    }
    Ok(m)
}

/// A saved roast's curve, milestones and recipe.
fn roast_plan(
    d: &Daemon,
    id: &str,
) -> anyhow::Result<(Vec<CurvePoint>, Milestones, Vec<PlannedAction>)> {
    let v = d.call("GET", &format!("/roasts/{}", id.trim()), None)?;
    let roast: Roast = serde_json::from_value(v).context("the roast could not be read")?;
    let (curve, m) = design::from_roast(&roast)
        .with_context(|| format!("roast {id} has no CHARGE or too few readings to start from"))?;
    Ok((curve, m, design::recipe_from_roast(&roast, 8.0)))
}

/// The plan to save: a starting curve moved to the milestones, and the recipe.
fn build_plan(
    d: &Daemon,
    base: Option<&ProfileTarget>,
    args: &Value,
) -> anyhow::Result<ProfileTarget> {
    let from_roast = args.get("from_roast").and_then(Value::as_str);
    let (curve, m, actions) = match (from_roast, base) {
        (Some(id), _) => roast_plan(d, id)?,
        (None, Some(t)) => {
            let (curve, m) = design::from_target(t);
            (curve, m, t.actions.clone())
        }
        (None, None) => {
            let m = design::TEMPLATE_MILESTONES;
            (design::template_curve(&m), m, Vec::new())
        }
    };
    let to = apply_milestones(m, args.get("milestones"))?;
    let curve = if to == m {
        curve
    } else {
        design::warp(&curve, &m, &to)
    };
    let actions = match args.get("recipe").filter(|v| !v.is_null()) {
        Some(r) => parse_recipe(r)?,
        None => actions,
    };
    let mut target = design::to_target(&curve, &to, &actions);
    if let Some(b) = base.filter(|_| from_roast.is_none()) {
        target.tolerance = b.tolerance;
    }
    Ok(target)
}

/// The live forecast without its curve: in 2 and in 4 minutes, and DROP.
fn forecast_compact(forecast: Option<&Value>) -> Value {
    let Some(f) = forecast.filter(|f| f.is_object()) else {
        return Value::Null;
    };
    json!({
        "in_2_min": f.pointer("/points/12"),
        "in_4_min": f.pointer("/points/24"),
        "drop": f.get("drop"),
        "with_recipe": f.get("with_recipe"),
    })
}

/// A twin's preview beside the plan it was made for.
fn preview_json(preview: &Value, target: &ProfileTarget) -> Value {
    let (curve, m) = design::from_target(target);
    let empty = Vec::new();
    let points = preview["points"].as_array().unwrap_or(&empty);
    let rows: Vec<Value> = points
        .iter()
        .enumerate()
        .filter(|(i, p)| p["t"].as_f64().is_some_and(|t| t % 30.0 == 0.0) || i + 1 == points.len())
        .map(|(_, p)| {
            let mut row = p.clone();
            if let Some(t) = p["t"].as_f64() {
                row["plan_bt"] = json!((design::bt_at(&curve, t) * 10.0).round() / 10.0);
            }
            row
        })
        .collect();
    let mut drop = preview["drop"].clone();
    drop["plan_bt"] = json!(m.drop.bt);
    json!({
        "calibrated": preview["calibrated"],
        "roasts": preview["roasts"],
        "lot_roasts": preview["lot_roasts"],
        "dry_end": {"bt": m.dry_end.bt, "t": preview["dry_end_s"], "plan_t": m.dry_end.t},
        "first_crack": {"bt": m.first_crack.bt, "t": preview["first_crack_s"], "plan_t": m.first_crack.t},
        "drop": drop,
        "curve": rows,
    })
}

/// A profile as an AI reads it: milestones, recipe and a coarse curve per version.
fn profile_json(detail: &Value, versions: usize) -> anyhow::Result<Value> {
    let mut out = detail.clone();
    let list = detail
        .get("versions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let compact: Vec<Value> = list
        .iter()
        .take(versions)
        .map(|v| {
            let target: ProfileTarget = serde_json::from_value(v["target"].clone())
                .context("a profile version could not be read")?;
            let (_, m) = design::from_target(&target);
            let mut next = f64::MIN;
            let curve: Vec<Value> = target
                .points
                .iter()
                .filter(|p| {
                    let keep = p.roast_time_s >= next
                        || Some(p.roast_time_s) == target.points.last().map(|l| l.roast_time_s);
                    if keep {
                        next = p.roast_time_s + 15.0;
                    }
                    keep
                })
                .map(|p| json!({"t": p.roast_time_s, "bt": p.bt_c, "ror": p.ror_c_per_min}))
                .collect();
            Ok(json!({
                "id": v["id"],
                "version": v["version"],
                "parent_version": v["parent_version"],
                "created_at": v["created_at"],
                "change_note": v["change_note"],
                "milestones": milestones_json(&m),
                "recipe": recipe_json(&target.actions),
                "curve_every_15s": curve,
            }))
        })
        .collect::<anyhow::Result<_>>()?;
    out["versions_total"] = json!(list.len());
    out["versions"] = Value::Array(compact);
    Ok(out)
}

fn tools() -> Value {
    let num = |desc: &str| json!({"type": "number", "description": desc});
    let reason = json!({"type": "string", "description": "Why - logged with the roast."});
    let set = |what: &str, range: &str| {
        json!({
            "type": "object",
            "properties": { "value": num(&format!("{what}, percent ({range}).")), "reason": reason.clone() },
            "required": ["value", "reason"]
        })
    };
    let kinds = json!([
        "charge",
        "turning_point",
        "dry_end",
        "first_crack_start",
        "first_crack_end",
        "second_crack_start",
        "second_crack_end",
        "drop",
        "cool_end"
    ]);
    let mut tools = json!([
        {"name": "get_status", "description": "Current state: connection, roast state, BT, rate of rise (°C/min), actuators, events, phases, safety (lease, presence, emergency stop), recent alarms; first_crack (the BT where first crack usually comes for this lot, and the window a heard crack is believed in) and audio (whether the daemon listens, crack-band pops in the last 20 s, high-band pops in the last 10 s). Events with origin detector were heard by the microphone; a person's mark replaces them. With audio.mode ask, a heard crack (audio.heard, alarm crack_asked) is only a question to the person: nothing follows it until they say yes in the app or mark first crack, so ask them; do not mark it on the microphone's word alone.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "get_curve", "description": "The curve of the running roast (or the preview), downsampled. Times are recording seconds; subtract charge_t for roast time.",
         "inputSchema": {"type": "object", "properties": {
            "every_s": num("Spacing between points, seconds (default 10)."),
            "last_s": num("Only the last N seconds (default: all).")}}},
        {"name": "wait", "description": "Waits up to 30 s, then returns a compact status: time, BT, RoR, actuators, the plan's deviation and next recipe step, the recipe's open steps (and whether the daemon sets them), the projection, the forecast, lease and presence, and only the events and alarms that are new since your last get_status or wait. full: true returns the whole get_status instead. Keeps your control lease alive.",
         "inputSchema": {"type": "object", "properties": {
            "seconds": num("1-30"),
            "full": {"type": "boolean", "description": "Return the whole status (default false)."}}, "required": ["seconds"]}},
        {"name": "mark_event", "description": "Marks a roast event at the current time (e.g. first_crack_start when you hear it reported). charge needs a running recording: call start_recording first.",
         "inputSchema": {"type": "object", "properties": {"kind": {"type": "string", "enum": kinds}}, "required": ["kind"]}},
        {"name": "add_note", "description": "Adds a note to the running roast.",
         "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
        {"name": "request_control", "description": "Asks for control of the roaster. Needs a recent presence confirmation by a person in the app: without one the app gongs and asks them, then call again. Ask while the preheat holds, before CHARGE: the preheat keeps holding under your control until CHARGE, then the daemon runs the profile's recipe.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "release_control", "description": "Gives control back to the person; actuators hold.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "set_burner", "description": "Sets the burner (heater). Cuts are unlimited; raises at most 10 points per command, one raise per 10 s. Replaces the recipe step due on the burner, not later ones.", "inputSchema": set("Burner", "0-100")},
        {"name": "set_air", "description": "Sets the airflow (fan). More air is unlimited; less air at most 20 points per 5 s. Replaces the recipe step due on the air, not later ones.", "inputSchema": set("Air", "0-100")},
        {"name": "adjust_recipe", "description": "Changes the rest of the running roast's recipe, for this roast only: move steps in time, change their value, skip them (or take a skip back). Steps are numbered as in get_status recipe.steps (step). A step at a bean temperature cannot move in time. All changes apply or none; the change is noted with the roast. Propose lasting changes after the roast with add_profile_version.",
         "inputSchema": {"type": "object", "properties": {
            "changes": {"type": "array", "items": {"type": "object", "properties": {
                "step": {"type": "integer", "description": "The step's number."},
                "shift_s": num("Move by this many seconds (later is positive)."),
                "value": num("New value, percent 0-100."),
                "skip": {"type": "boolean", "description": "true skips it, false takes a skip back."}},
              "required": ["step"]}},
            "reason": {"type": "string", "description": "Why - noted with the roast."}},
          "required": ["changes", "reason"]}},
        {"name": "set_filter", "description": "Sets the smoke filter fan, percent (the Cubean+ steps by 20: 0, 20, 40, 60, 80, 100). Turn it up when the person reports smoke.", "inputSchema": set("Filter", "0-100")},
        {"name": "set_cooling", "description": "Switches the bean cooling (cooling tray stirrer and fan) on or off. The daemon switches it on by itself 30 s before the planned DROP and at DROP.",
         "inputSchema": {"type": "object", "properties": {
            "on": {"type": "boolean"},
            "reason": {"type": "string", "description": "Why, in one short sentence (shown to the person)."}}, "required": ["on", "reason"]}},
        {"name": "set_drum", "description": "Sets the drum speed, in percent of the machine's range. People think in rpm: get_status lists machine.actuators[].display where the machine knows it (rpm = percent × scale + offset; Cubean+: 80 % ≈ 55 rpm, 100 % ≈ 68 rpm), so convert before calling and speak rpm to the person.", "inputSchema": set("Drum", "machine range")},
        {"name": "emergency_stop", "description": "Emergency stop: burner off, air high, drum running; latched until a person resets it in the app.",
         "inputSchema": {"type": "object", "properties": {"reason": {"type": "string"}}, "required": ["reason"]}},
        {"name": "list_roasts", "description": "Saved roasts, newest first.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "list_profiles", "description": "Roast profiles the roaster developed: name, intended beans, batch size and the newest version (id, number, change note). A version's curve, milestones and recipe come with get_profile.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "get_profile", "description": "One profile with its versions, newest first: each with its milestones (charge BT; dry end, first crack and drop as roast time and BT), phase shares, recipe (burner and air steps) and target curve every 15 s (roast time, BT, RoR).",
         "inputSchema": {"type": "object", "properties": {
            "id": {"type": "string", "description": "Profile id or exact name (see list_profiles)."},
            "all_versions": {"type": "boolean", "description": "All versions instead of the newest three."}}, "required": ["id"]}},
        {"name": "create_profile", "description": "Creates a profile (version 1) with the person: a target curve shaped by milestones, and a recipe. The curve starts from a saved roast (from_roast: its curve and recipe) or from a typical 200 g Cubean+ espresso roast, then moves to the milestones you give (the curve between them is stretched, keeping its natural shape). Agree name, milestones and recipe with the person first; it appears at once in the app's Profile tab.",
         "inputSchema": {"type": "object", "properties": {
            "name": {"type": "string"},
            "description": {"type": "string"},
            "intended_beans": {"type": "string", "description": "The coffee it is for, e.g. a lot name."},
            "batch_size_g": num("Green weight it is made for, grams."),
            "from_roast": {"type": "string", "description": "Id of a saved roast to start from (see list_roasts)."},
            "milestones": milestones_schema(),
            "recipe": recipe_schema(),
            "change_note": {"type": "string", "description": "Why it looks like this; shown with version 1."}},
          "required": ["name"]}},
        {"name": "add_profile_version", "description": "Saves a changed plan as the profile's next version: it starts from the newest version (or from_roast) and changes only what you pass. Milestones you leave out stay where they are; a recipe you pass replaces the whole recipe. Always give the reason as change_note.",
         "inputSchema": {"type": "object", "properties": {
            "profile": {"type": "string", "description": "Profile id or exact name (see list_profiles)."},
            "from_roast": {"type": "string", "description": "Start from this saved roast's curve and recipe instead of the newest version."},
            "milestones": milestones_schema(),
            "recipe": recipe_schema(),
            "change_note": {"type": "string", "description": "What changed and why, e.g. \"FC 15 s later: BR011 developed too fast\"."}},
          "required": ["profile", "change_note"]}},
        {"name": "simulate_recipe", "description": "What a plan is expected to do on this roaster, before anyone roasts it: the digital twin, fitted to the roaster's own roasts, follows the recipe. Saves and commands nothing. Starts from a profile's newest version (or from_roast) and changes only what you pass, like add_profile_version; without a change it previews the plan as it is. Returns the expected curve every 30 s, when the plan's dry end and first crack temperatures are reached, and the BT at the planned drop time, each beside the plan's own value; with a change also the same for the plan before it. low and high hold 80 % of the roasts: tell the person the range, not only the middle. calibrated false: too few roasts yet, built-in values of a Cubean+ and no range. The first call after a roast takes a few seconds.",
         "inputSchema": {"type": "object", "properties": {
            "profile": {"type": "string", "description": "Profile id or exact name (see list_profiles)."},
            "from_roast": {"type": "string", "description": "Start from this saved roast's curve and recipe instead of the newest version."},
            "milestones": milestones_schema(),
            "recipe": recipe_schema(),
            "batch_size_g": num("Green weight, grams (default: the profile's, else 200)."),
            "lot": {"type": "string", "description": "Lot id or exact name (see list_lots): uses what this coffee's roasts showed."}},
          "required": ["profile"]}},
        {"name": "get_roast", "description": "A saved roast with its curve downsampled to every 10 s.",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}},
        {"name": "compare_roasts", "description": "Two saved roasts side by side: the figures of each (charge BT, turning point, dry end, first crack, drop, total and development time, DTR, weight loss, colour), the differences a − b, both curves on one clock (BT and RoR of each, and a_bt − b_bt) and the largest BT difference after the turning points. align: charge (default) starts both clocks at CHARGE; first_crack puts zero at the start of first crack, so the developments lie on top of each other (times before it are negative).",
         "inputSchema": {"type": "object", "properties": {
            "a": {"type": "string", "description": "Id of the roast looked at (see list_roasts)."},
            "b": {"type": "string", "description": "Id of the roast it is compared with, e.g. its reference."},
            "align": {"type": "string", "enum": ["charge", "first_crack"]},
            "every_s": num("Seconds between the rows of the curve (default 30).")},
          "required": ["a", "b"]}},
        {"name": "get_consistency", "description": "How alike the roasts of one green coffee lot, of one profile or of a chosen set are: for each figure (charge BT, dry end, first crack time and BT, total time, drop BT, development time, DTR, weight loss) the number of roasts, mean, standard deviation, minimum and maximum; curve_sd_c, how far the curves lie apart on average between turning point and DROP (°C); and each roast's own figures, oldest first. Give exactly one of lot, profile or roasts. Simulator roasts are left out unless asked for.",
         "inputSchema": {"type": "object", "properties": {
            "lot": {"type": "string", "description": "Lot id or exact name (see list_lots)."},
            "profile": {"type": "string", "description": "Profile id or exact name (see list_profiles): the roasts that followed any of its versions."},
            "roasts": {"type": "array", "items": {"type": "string"}, "description": "Roast ids (see list_roasts)."},
            "include_simulated": {"type": "boolean"}}}},
        {"name": "add_roast_note", "description": "Adds a note to a saved roast (an observation, a tasting impression, the result of a debrief). Notes of the running roast go through add_note.",
         "inputSchema": {"type": "object", "properties": {
            "id": {"type": "string", "description": "The saved roast's id (see list_roasts)."},
            "text": {"type": "string"}},
          "required": ["id", "text"]}},
        {"name": "set_roast_weight", "description": "Writes the roasted weight (and, if it was recorded wrong, the green weight) into a saved roast's fields, as the person weighed it; the weight loss follows from them. A corrected green weight also corrects the stock debit. Only weights the person tells you.",
         "inputSchema": {"type": "object", "properties": {
            "id": {"type": "string", "description": "The saved roast's id (see list_roasts)."},
            "roasted_weight_g": {"type": "number", "description": "Roasted weight, grams."},
            "green_weight_g": {"type": "number", "description": "Green weight, grams; only to correct it."}},
          "required": ["id", "roasted_weight_g"]}},
        {"name": "list_experiments", "description": "The roaster's experiments, newest first: hypothesis, the one thing changed, the expected outcome, status (planned, running, done), the roasts that belong to it and the conclusion.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "record_experiment", "description": "Writes an experiment down with the person: one hypothesis, one deliberate change, what is expected. Change one variable at a time. Roasts given belong to it from the start; add later ones with update_experiment.",
         "inputSchema": {"type": "object", "properties": {
            "hypothesis": {"type": "string", "description": "What is believed, e.g. \"A hotter charge shortens drying without scorching\"."},
            "change": {"type": "string", "description": "The one thing changed, in words, e.g. \"charge 10 °C hotter\"."},
            "variable": {"type": "string", "description": "The variable's name, e.g. charge_bt_c (with from and to)."},
            "from": {"type": "string", "description": "Its value before."},
            "to": {"type": "string", "description": "Its value in the experiment."},
            "expected_outcome": {"type": "string"},
            "profile": {"type": "string", "description": "The profile the change was applied to (its newest version): id or exact name."},
            "roasts": {"type": "array", "items": {"type": "string"}, "description": "Ids of roasts that belong to it."}},
          "required": ["hypothesis", "change"]}},
        {"name": "update_experiment", "description": "Changes an experiment: adds or removes roasts, rewrites its words, or concludes it. A conclusion sets the status to done; the first roast sets it to running.",
         "inputSchema": {"type": "object", "properties": {
            "id": {"type": "string", "description": "The experiment's id (see list_experiments)."},
            "conclusion": {"type": "string", "description": "What came of it, agreed with the person."},
            "status": {"type": "string", "enum": ["planned", "running", "done"]},
            "add_roasts": {"type": "array", "items": {"type": "string"}},
            "remove_roasts": {"type": "array", "items": {"type": "string"}},
            "hypothesis": {"type": "string"},
            "change": {"type": "string"},
            "expected_outcome": {"type": "string"}},
          "required": ["id"]}}
    ]);
    // A second list: one `json!` holds only so many tools.
    let more = json!([
        {"name": "get_cuppings", "description": "The tastings written down, newest first: of one roast, of the roasts of one lot, or all. Each has rest_days (days between roast and tasting), attribute scores 0-10 as far as given, their mean_score, the overall_score on the person's own scale, flavour descriptors, notes and the brew method.",
         "inputSchema": {"type": "object", "properties": {
            "roast": {"type": "string", "description": "A saved roast's id (see list_roasts)."},
            "lot": {"type": "string", "description": "Lot id or exact name (see list_lots), instead of a roast."}}}},
        {"name": "record_cupping", "description": "Writes down how a roast tasted, as the person tells you. Never score from the curve: ask. Score only what the person paid attention to; everything but the roast is optional.",
         "inputSchema": {"type": "object", "properties": {
            "roast": {"type": "string", "description": "The saved roast's id (see list_roasts)."},
            "cupped_at": {"type": "string", "description": "When it was tasted, RFC 3339 (default now)."},
            "fragrance_aroma": num("0-10."),
            "flavor": num("0-10."),
            "aftertaste": num("0-10."),
            "acidity": num("0-10."),
            "body": num("0-10."),
            "sweetness": num("0-10."),
            "balance": num("0-10."),
            "overall": num("The overall impression as an attribute, 0-10."),
            "overall_score": num("The total on the person's own scale, e.g. SCA 0-100."),
            "descriptors": {"type": "array", "items": {"type": "string"}, "description": "Flavour descriptors, e.g. jasmine, bergamot, black tea."},
            "notes": {"type": "string"},
            "brew_method": {"type": "string", "description": "E.g. cupping bowl, V60 15 g / 250 g, espresso 18 g in / 40 g out."}},
          "required": ["roast"]}},
        {"name": "get_rest_status", "description": "Where the recent roasts are in their rest: resting (not ready to drink yet), ready (in their window) or past_best, with ready_from and best_until, the days rested and how often each was cupped. The window follows the roast level (light, medium, dark) from the measured colour, medium without one (level_from: default); the person can set their own windows in the app. Use it to say which roast to drink or cup now.",
         "inputSchema": {"type": "object", "properties": {"include_simulated": {"type": "boolean"}}}},
        {"name": "get_maintenance", "description": "The roaster's maintenance tasks (empty the chaff collector, clean the drum, check the probe ...): when each was last done, the roasts and days since, its intervals, and due (why it is due, or null).",
         "inputSchema": {"type": "object", "properties": {"include_archived": {"type": "boolean"}}}},
        {"name": "add_maintenance_task", "description": "Adds a recurring maintenance task, agreed with the person. It is due after interval_roasts roasts or interval_days days since it was last done, whichever comes first; without an interval it is only logged.",
         "inputSchema": {"type": "object", "properties": {
            "name": {"type": "string", "description": "E.g. \"Empty the chaff collector\"."},
            "description": {"type": "string"},
            "interval_roasts": num("Due after this many roasts."),
            "interval_days": num("Due after this many days.")},
          "required": ["name"]}},
        {"name": "log_maintenance", "description": "Writes down that a maintenance task was done; its intervals count from now. Only when the person says they did it: you cannot see the roaster.",
         "inputSchema": {"type": "object", "properties": {
            "task": {"type": "string", "description": "Task id or exact name (see get_maintenance)."},
            "note": {"type": "string"}},
          "required": ["task"]}},
        {"name": "get_checklist", "description": "The checklist before a roast: the things the person checks every time (items) and the maintenance that is due (due). Go through it with the person before preheating; only they can check the roaster, and nothing is ticked off for them.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "list_lots", "description": "The green coffee in stock: lots with name, origin, process, supplier, purchase date and stock_g (grams; negative if more was roasted than recorded as bought). Archived lots only when asked.",
         "inputSchema": {"type": "object", "properties": {"include_archived": {"type": "boolean"}}}},
        {"name": "add_lot", "description": "Records a new green coffee lot (a coffee not in the inventory yet) with the grams bought and, as far as known, the details of the importer's offer sheet. Use add_purchase for more of a lot that exists. Only name is required; leave out what you do not know.",
         "inputSchema": add_lot_schema()},
        {"name": "add_purchase", "description": "Records a purchase of more of an existing lot.",
         "inputSchema": {"type": "object", "properties": {
            "lot": {"type": "string", "description": "Lot id or exact name (see list_lots)."},
            "grams": num("Grams bought."),
            "date": {"type": "string", "description": "Purchase day, YYYY-MM-DD (default today)."},
            "note": {"type": "string"}},
          "required": ["lot", "grams"]}},
        {"name": "start_recording", "description": "Prepares a roast exactly like the app's start dialog and starts the recording: the lot (its stock is debited by the green weight when the roast is saved after CHARGE), green weight, goal, the reference roast as plan line, and the targets. Moves no actuator; the person charges the beans (CHARGE is detected or marked). Ask the person for anything you are unsure of.",
         "inputSchema": {"type": "object", "properties": {
            "lot": {"type": "string", "description": "Lot id or exact name (see list_lots)."},
            "green_weight_g": num("Green weight, grams."),
            "goal": {"type": "string", "enum": ["espresso", "filter", "omni", "other"]},
            "reference": {"type": "string", "description": "Id of a saved roast to follow (see list_roasts); its curve becomes the plan line."},
            "profile": {"type": "string", "description": "A profile to follow instead of a roast: profile id or exact name (its newest version; see list_profiles). Its curve becomes the plan line and its recipe is announced to the person."},
            "drop_bt_c": num("Bean temperature to drop at, °C."),
            "dtr_pct": num("Development time ratio to drop at, percent."),
            "drop_by": {"type": "string", "enum": ["earlier", "later", "bt", "dtr"], "description": "With both targets: which one ends the roast when they disagree from first crack on (default earlier: never darker than planned)."},
            "batch_no": {"type": "string", "description": "Batch number for the bag's label, the lot's code and its next running number, e.g. BRYB-002 (list_roasts shows the numbers used). Ignored in the simulator."},
            "title": {"type": "string", "description": "Default: the lot's name."}}}},
        {"name": "set_reference", "description": "Shows a saved roast (id from list_roasts) or a profile (its newest version) as the reference behind the live roast, or clears it (both omitted). A profile brings its recipe: get_status then names the next step. The person sees it in the app.",
         "inputSchema": {"type": "object", "properties": {
            "id": {"type": "string", "description": "A saved roast's id."},
            "profile": {"type": "string", "description": "Profile id or exact name, instead of a roast."}}}}
    ]);
    if let (Some(all), Some(more)) = (tools.as_array_mut(), more.as_array()) {
        all.extend(more.iter().cloned());
    }
    tools
}

fn downsample(points: &[Value], every_s: f64, last_s: Option<f64>) -> Vec<Value> {
    let t_of = |p: &Value| p.get("t").and_then(Value::as_f64).unwrap_or(0.0);
    let end = points.last().map_or(0.0, t_of);
    let from = last_s.map_or(f64::MIN, |l| end - l);
    let mut out = Vec::new();
    let mut next = f64::MIN;
    for p in points {
        let t = t_of(p);
        if t < from || t < next {
            continue;
        }
        next = t + every_s;
        let round = |k: &str| {
            p.get(k)
                .and_then(Value::as_f64)
                .map(|v| (v * 10.0).round() / 10.0)
        };
        out.push(json!({"t": t.round(), "bt": round("bt"), "ror": round("ror"), "actuators": p.get("actuators")}));
    }
    out
}

/// Remembers the alarms and events `status` shows as reported.
fn mark_seen(seen: &mut Seen, status: &Value) {
    let _ = new_alarms(seen, status);
    let _ = new_events(seen, status);
}

/// Alarms newer than the last reported one.
fn new_alarms(seen: &mut Seen, status: &Value) -> Vec<Value> {
    let alarms = status
        .get("alarms")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let new: Vec<Value> = alarms
        .into_iter()
        .filter(|a| a.get("id").and_then(Value::as_u64).unwrap_or(0) > seen.alarm)
        .collect();
    if let Some(max) = new
        .iter()
        .filter_map(|a| a.get("id").and_then(Value::as_u64))
        .max()
    {
        seen.alarm = max;
    }
    new
}

/// Events not reported before (a new roast starts afresh).
fn new_events(seen: &mut Seen, status: &Value) -> Vec<Value> {
    let events = status
        .get("events")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let new: Vec<Value> = events
        .iter()
        .filter(|e| !seen.events.contains(e))
        .cloned()
        .collect();
    seen.events = events;
    new
}

/// The recipe as a controlling AI follows it: whether the daemon sets the
/// steps, and the steps still to come.
fn recipe_compact(recipe: Option<&Value>) -> Value {
    let Some(r) = recipe.filter(|r| !r.is_null()) else {
        return Value::Null;
    };
    let open: Vec<Value> = r
        .get("steps")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| {
            matches!(
                s.get("state").and_then(Value::as_str),
                Some("waiting" | "due")
            )
        })
        .map(|s| {
            let at = s.get("at_s").and_then(Value::as_f64);
            json!({
                "step": s.get("step"),
                "label": s.get("label"),
                "actuator": s.get("actuator"),
                "value": s.get("value"),
                "at_s": at.map(f64::round),
                "projected": s.get("projected"),
                "state": s.get("state"),
            })
        })
        .collect();
    json!({
        "automatic": r.get("automatic"),
        "adjusted": r.get("adjusted"),
        "open_steps": open,
    })
}

/// The status a controlling AI needs every few seconds, without the parts
/// that rarely change (machine, events and alarms already reported).
fn compact_status(seen: &mut Seen, s: &Value) -> Value {
    let alarms = new_alarms(seen, s);
    let events = new_events(seen, s);
    let t = s.get("t").and_then(Value::as_f64);
    let charge_t = s.get("charge_t").and_then(Value::as_f64);
    let round = |v: Option<&Value>| v.and_then(Value::as_f64).map(|x| (x * 10.0).round() / 10.0);
    let safety = s.get("safety").cloned().unwrap_or(Value::Null);
    let reference = s.get("reference").filter(|r| !r.is_null()).map(|r| {
        json!({
            "kind": r.get("kind"),
            "bt_now": round(r.get("bt_now")),
            "delta_bt": round(r.get("delta_bt")),
            "ror_now": round(r.get("ror_now")),
            "delta_ror": round(r.get("delta_ror")),
            "next_step": r.get("next_step"),
        })
    });
    let mut out = json!({
        "state": s.get("state"),
        "roast_time_s": t.zip(charge_t).map(|(t, c)| (t - c).round()),
        "bt": round(s.get("bt")),
        "ror": round(s.get("ror")),
        "actuators": safety.get("actuators"),
        "reference": reference,
        "projection": s.get("projection"),
        "forecast": forecast_compact(s.get("forecast")),
        "recipe": recipe_compact(s.get("recipe")),
        "preheat": s.get("preheat"),
        "autopilot": s.get("autopilot"),
        "hearing": s.get("audio").filter(|a| !a.is_null()).map(|a| json!({
            "state": a.get("state"),
            "mode": a.get("mode"),
            "crack_pops_20s": a.get("crack_20s"),
            "high_pops_10s": a.get("high_10s"),
            "first_crack_listening": a.get("fc_listening"),
            "first_crack_pops_20s": a.get("fc_pops_20s"),
        })),
        "first_crack_expected": s.get("first_crack"),
        "safety": {
            "lease_holder": safety.get("lease_holder"),
            "lease_remaining_s": round(safety.get("lease_remaining_s")),
            "presence_due_in_s": round(safety.get("presence_due_in_s")),
            "ai_suspended": safety.get("ai_suspended"),
            "emergency_stop": safety.get("emergency_stop"),
            "overheat": safety.get("overheat"),
        },
        "new_events": events,
        "new_alarms": alarms,
    });
    if let Some(e) = s.get("connection_error").filter(|e| !e.is_null()) {
        out["connection_error"] = e.clone();
    }
    if let Some(r) = s.get("control_request").filter(|r| !r.is_null()) {
        out["control_request"] = r.clone();
    }
    out
}

fn call_tool(d: &mut Daemon, name: &str, args: &Value) -> anyhow::Result<Value> {
    let arg_f = |k: &str| args.get(k).and_then(Value::as_f64);
    let arg_s = |k: &str| args.get(k).and_then(Value::as_str).map(str::to_owned);
    match name {
        "get_status" => {
            d.renew();
            let s = d.call("GET", "/status", None)?;
            mark_seen(&mut d.seen, &s);
            Ok(s)
        }
        "get_curve" => {
            d.renew();
            let live = d.call("GET", "/live", None)?;
            let points = live
                .get("points")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let every = arg_f("every_s").unwrap_or(10.0).max(1.0);
            Ok(json!({
                "points": downsample(&points, every, arg_f("last_s")),
                "events": live.get("events"),
                "notes": live.get("notes"),
            }))
        }
        "wait" => {
            let s = arg_f("seconds").unwrap_or(10.0).clamp(1.0, 30.0);
            std::thread::sleep(Duration::from_secs_f64(s));
            d.renew();
            let s = d.call("GET", "/status", None)?;
            if args.get("full").and_then(Value::as_bool) == Some(true) {
                mark_seen(&mut d.seen, &s);
                return Ok(s);
            }
            Ok(compact_status(&mut d.seen, &s))
        }
        "mark_event" => d.call(
            "POST",
            "/events",
            Some(json!({"kind": arg_s("kind"), "origin": "ai"})),
        ),
        "add_note" => d.call(
            "POST",
            "/notes",
            Some(json!({"text": arg_s("text"), "origin": "ai"})),
        ),
        "request_control" => {
            let r = d.call("POST", "/ai/lease", Some(json!({"holder": d.holder})))?;
            d.holding = true;
            Ok(r)
        }
        "release_control" => {
            d.holding = false;
            d.call("DELETE", "/ai/lease", None)
        }
        "set_cooling" => {
            let on = args
                .get("on")
                .and_then(Value::as_bool)
                .context("on is required")?;
            d.call(
                "POST",
                "/command",
                Some(json!({"actuator": "cooling", "value": if on { 100.0 } else { 0.0 }, "source": "ai", "reason": arg_s("reason")})),
            )
        }
        "adjust_recipe" => {
            let changes = args
                .get("changes")
                .filter(|c| c.is_array())
                .cloned()
                .context("changes is required: a list of {step, shift_s, value, skip}")?;
            d.renew();
            let s = d.call(
                "POST",
                "/recipe/adjust",
                Some(json!({"changes": changes, "reason": arg_s("reason"), "origin": "ai"})),
            )?;
            Ok(json!({"recipe": recipe_compact(s.get("recipe"))}))
        }
        "set_burner" | "set_air" | "set_drum" | "set_filter" => {
            let actuator = name.trim_start_matches("set_");
            let value = arg_f("value").context("value is required")?;
            d.call(
                "POST",
                "/command",
                Some(json!({"actuator": actuator, "value": value, "source": "ai", "reason": arg_s("reason")})),
            )
        }
        "emergency_stop" => {
            d.holding = false;
            let reason = arg_s("reason").unwrap_or_else(|| "AI".into());
            d.call(
                "POST",
                "/emergency-stop",
                Some(json!({"reason": format!("AI: {reason}")})),
            )
        }
        "list_roasts" => d.call("GET", "/roasts", None),
        "list_profiles" => d.call("GET", "/profiles", None),
        "get_profile" => {
            let id = resolve_profile(d, &arg_s("id").context("id is required")?)?;
            let detail = d.call("GET", &format!("/profiles/{id}"), None)?;
            let all = args.get("all_versions").and_then(Value::as_bool) == Some(true);
            profile_json(&detail, if all { usize::MAX } else { 3 })
        }
        "create_profile" => {
            let target = build_plan(d, None, args)?;
            let detail = d.call(
                "POST",
                "/profiles",
                Some(json!({
                    "name": arg_s("name").context("name is required")?,
                    "description": arg_s("description"),
                    "intended_beans": arg_s("intended_beans"),
                    "batch_size_g": arg_f("batch_size_g"),
                    "change_note": arg_s("change_note"),
                    "target": target,
                })),
            )?;
            profile_json(&detail, 1)
        }
        "simulate_recipe" => {
            let id = resolve_profile(d, &arg_s("profile").context("profile is required")?)?;
            let detail = d.call("GET", &format!("/profiles/{id}"), None)?;
            let newest: ProfileTarget = serde_json::from_value(
                detail
                    .pointer("/versions/0/target")
                    .cloned()
                    .context("the profile has no version")?,
            )?;
            let lot = arg_s("lot").map(|l| resolve_lot(d, &l)).transpose()?;
            let batch_g = arg_f("batch_size_g").or_else(|| detail["batch_size_g"].as_f64());
            let target = build_plan(d, Some(&newest), args)?;
            let expected = |target: &ProfileTarget| -> anyhow::Result<Value> {
                let preview = d.call(
                    "POST",
                    "/twin/preview",
                    Some(json!({
                        "target": target,
                        "batch_g": batch_g,
                        "machine": detail["machine_id"],
                        "lot_id": lot,
                    })),
                )?;
                Ok(preview_json(&preview, target))
            };
            let mut out = expected(&target)?;
            let changed = ["from_roast", "milestones", "recipe"]
                .iter()
                .any(|k| args.get(*k).is_some_and(|v| !v.is_null()));
            if changed {
                let mut before = expected(&newest)?;
                if let Some(o) = before.as_object_mut() {
                    o.remove("curve");
                }
                out["before_the_change"] = before;
            }
            Ok(out)
        }
        "add_profile_version" => {
            let id = resolve_profile(d, &arg_s("profile").context("profile is required")?)?;
            let detail = d.call("GET", &format!("/profiles/{id}"), None)?;
            let newest: Option<ProfileTarget> = detail
                .pointer("/versions/0/target")
                .map(|t| serde_json::from_value(t.clone()))
                .transpose()
                .context("the newest version could not be read")?;
            let target = build_plan(d, newest.as_ref(), args)?;
            let detail = d.call(
                "POST",
                &format!("/profiles/{id}/versions"),
                Some(json!({
                    "target": target,
                    "change_note": arg_s("change_note").context("change_note is required")?,
                })),
            )?;
            profile_json(&detail, 2)
        }
        "list_lots" => {
            let all = args.get("include_archived").and_then(Value::as_bool) == Some(true);
            d.call(
                "GET",
                if all { "/lots?archived=true" } else { "/lots" },
                None,
            )
        }
        "add_lot" => {
            let mut body = json!({
                "name": arg_s("name").context("name is required")?,
                "purchase_g": arg_f("grams"),
                "purchase_date": arg_s("date"),
            });
            // Offer-sheet details pass through as the API takes them.
            for k in [
                "origin_country",
                "region",
                "producer",
                "species",
                "varieties",
                "process",
                "honey",
                "fermentation",
                "fermentation_hours",
                "drying",
                "decaf",
                "process_detail",
                "harvest",
                "arrival_date",
                "grade",
                "screen_size",
                "moisture_pct",
                "water_activity",
                "density_g_per_l",
                "cupping_score",
                "flavor_notes",
                "supplier",
                "supplier_lot",
                "packaging",
                "storage_location",
                "certifications",
                "notes",
            ] {
                if let Some(v) = args.get(k).filter(|v| !v.is_null()) {
                    body[k] = v.clone();
                }
            }
            if let Some(min) = arg_f("altitude_min_m") {
                // Whole metres: the API takes integers.
                let metres = |v: f64| v.round().clamp(0.0, 10_000.0) as u32;
                body["altitude"] =
                    json!({"min_m": metres(min), "max_m": arg_f("altitude_max_m").map(metres)});
            }
            if let Some(p) = arg_f("price_per_kg") {
                body["price_per_kg"] = json!({"amount": p, "currency": "EUR"});
            }
            d.call("POST", "/lots", Some(body))
        }
        "add_purchase" => {
            let lot = resolve_lot(d, &arg_s("lot").context("lot is required")?)?;
            d.call(
                "POST",
                &format!("/lots/{lot}/purchases"),
                Some(json!({"grams": arg_f("grams").context("grams is required")?, "date": arg_s("date"), "note": arg_s("note")})),
            )
        }
        "start_recording" => {
            let lot = match arg_s("lot") {
                Some(l) => Some(resolve_lot(d, &l)?),
                None => None,
            };
            let profile_version = match arg_s("profile") {
                Some(p) => {
                    let id = resolve_profile(d, &p)?;
                    let detail = d.call("GET", &format!("/profiles/{id}"), None)?;
                    detail
                        .pointer("/versions/0/id")
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                }
                None => None,
            };
            let plan = json!({
                "goal": arg_s("goal"),
                "reference_id": arg_s("reference"),
                "profile_version_id": profile_version,
                "drop_bt_c": arg_f("drop_bt_c"),
                "dtr_pct": arg_f("dtr_pct"),
                "drop_by": arg_s("drop_by"),
            });
            d.call(
                "POST",
                "/recording/start",
                Some(json!({
                    "title": arg_s("title"),
                    "lot_id": lot,
                    "green_weight_g": arg_f("green_weight_g"),
                    "batch_no": arg_s("batch_no"),
                    "plan": plan,
                })),
            )
        }
        "set_reference" => {
            let body = match arg_s("profile") {
                Some(p) => {
                    let id = resolve_profile(d, &p)?;
                    let detail = d.call("GET", &format!("/profiles/{id}"), None)?;
                    let version = detail
                        .pointer("/versions/0/id")
                        .and_then(Value::as_str)
                        .context("the profile has no version")?
                        .to_owned();
                    json!({ "profile_version_id": version })
                }
                None => json!({ "id": arg_s("id") }),
            };
            d.call("PUT", "/reference", Some(body))
        }
        "get_roast" => {
            let id = arg_s("id").context("id is required")?;
            let mut r = d.call("GET", &format!("/roasts/{id}"), None)?;
            if let Some(samples) = r.get("samples").and_then(Value::as_array).cloned() {
                r["samples"] = Value::Array(downsample(&samples, 10.0, None));
            }
            if let Some(obj) = r.as_object_mut() {
                obj.remove("control_log");
            }
            Ok(r)
        }
        "compare_roasts" => {
            let a = arg_s("a").context("a is required")?;
            let b = arg_s("b").context("b is required")?;
            let align = arg_s("align").unwrap_or_else(|| "charge".to_owned());
            anyhow::ensure!(
                align == "charge" || align == "first_crack",
                "align is charge or first_crack"
            );
            let step = arg_f("every_s").unwrap_or(30.0).clamp(1.0, 600.0);
            let mut c = d.call(
                "GET",
                &format!("/roasts/compare?a={a}&b={b}&align={align}&step_s={step}"),
                None,
            )?;
            round_numbers(&mut c);
            Ok(c)
        }
        "get_consistency" => {
            let ids: Vec<String> = args
                .get("roasts")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            let group = match (arg_s("lot"), arg_s("profile"), ids.is_empty()) {
                (Some(lot), None, true) => format!("lot_id={}", resolve_lot(d, &lot)?),
                (None, Some(profile), true) => {
                    format!("profile_id={}", resolve_profile(d, &profile)?)
                }
                (None, None, false) => format!("ids={}", ids.join(",")),
                _ => anyhow::bail!("give exactly one of lot, profile or roasts"),
            };
            let simulated = args.get("include_simulated").and_then(Value::as_bool) == Some(true);
            let mut c = d.call(
                "GET",
                &format!("/consistency?{group}&simulated={simulated}"),
                None,
            )?;
            round_numbers(&mut c);
            Ok(c)
        }
        "add_roast_note" => {
            let id = arg_s("id").context("id is required")?;
            let text = arg_s("text").context("text is required")?;
            let r = d.call(
                "PATCH",
                &format!("/roasts/{id}"),
                Some(json!({"notes": text, "note_origin": "ai"})),
            )?;
            Ok(json!({"id": r.get("id"), "title": r.get("title"), "notes": r.get("notes")}))
        }
        "set_roast_weight" => {
            let id = arg_s("id").context("id is required")?;
            let roasted = arg_f("roasted_weight_g").context("roasted_weight_g is required")?;
            let green = arg_f("green_weight_g");
            let r = d.call("GET", &format!("/roasts/{id}"), None)?;
            let green_known =
                green.or_else(|| r.pointer("/batch/green_weight_g").and_then(Value::as_f64));
            check_weights(roasted, green_known)?;
            let mut body = json!({"roasted_weight_g": roasted});
            if let Some(g) = green {
                body["green_weight_g"] = json!(g);
            }
            let r = d.call("PATCH", &format!("/roasts/{id}"), Some(body))?;
            let green = r.pointer("/batch/green_weight_g").and_then(Value::as_f64);
            let roasted = r.pointer("/batch/roasted_weight_g").and_then(Value::as_f64);
            let loss = green
                .zip(roasted)
                .map(|(g, r)| ((g - r) / g * 1000.0).round() / 10.0);
            Ok(json!({"id": r.get("id"), "title": r.get("title"),
                "green_weight_g": green, "roasted_weight_g": roasted, "weight_loss_pct": loss}))
        }
        "list_experiments" => d.call("GET", "/experiments", None),
        "record_experiment" => {
            let variable = match (arg_s("variable"), arg_s("from"), arg_s("to")) {
                (Some(name), Some(from), Some(to)) => {
                    json!({"name": name, "from": from, "to": to})
                }
                (None, None, None) => Value::Null,
                _ => anyhow::bail!("variable, from and to go together"),
            };
            let profile_version_id = match arg_s("profile") {
                Some(p) => {
                    let id = resolve_profile(d, &p)?;
                    let detail = d.call("GET", &format!("/profiles/{id}"), None)?;
                    detail.pointer("/versions/0/id").cloned()
                }
                None => None,
            };
            d.call(
                "POST",
                "/experiments",
                Some(json!({
                    "hypothesis": arg_s("hypothesis"),
                    "change": arg_s("change"),
                    "variable": variable,
                    "expected_outcome": arg_s("expected_outcome"),
                    "profile_version_id": profile_version_id,
                    "roast_ids": args.get("roasts").cloned().unwrap_or_else(|| json!([])),
                })),
            )
        }
        "update_experiment" => {
            let id = arg_s("id").context("id is required")?;
            let mut body = serde_json::Map::new();
            for key in [
                "conclusion",
                "status",
                "add_roasts",
                "remove_roasts",
                "hypothesis",
                "change",
                "expected_outcome",
            ] {
                if let Some(v) = args.get(key).filter(|v| !v.is_null()) {
                    body.insert(key.to_owned(), v.clone());
                }
            }
            d.call(
                "PATCH",
                &format!("/experiments/{id}"),
                Some(Value::Object(body)),
            )
        }
        "get_cuppings" => {
            let path = match (arg_s("roast"), arg_s("lot")) {
                (Some(roast), None) => format!("/cuppings?roast={}", roast.trim()),
                (None, Some(lot)) => format!("/cuppings?lot={}", resolve_lot(d, &lot)?),
                (None, None) => "/cuppings".to_owned(),
                _ => anyhow::bail!("give a roast or a lot, not both"),
            };
            let mut c = d.call("GET", &path, None)?;
            round_numbers(&mut c);
            Ok(c)
        }
        "record_cupping" => {
            let roast = arg_s("roast").context("roast is required")?;
            let mut scores = serde_json::Map::new();
            for key in CUPPING_ATTRIBUTES {
                if let Some(v) = args.get(*key).filter(|v| !v.is_null()) {
                    scores.insert((*key).to_owned(), v.clone());
                }
            }
            let mut body = serde_json::Map::new();
            body.insert("scores".to_owned(), Value::Object(scores));
            for key in [
                "cupped_at",
                "overall_score",
                "descriptors",
                "notes",
                "brew_method",
            ] {
                if let Some(v) = args.get(key).filter(|v| !v.is_null()) {
                    body.insert(key.to_owned(), v.clone());
                }
            }
            d.call(
                "POST",
                &format!("/roasts/{}/cuppings", roast.trim()),
                Some(Value::Object(body)),
            )
        }
        "get_rest_status" => {
            let simulated = args.get("include_simulated").and_then(Value::as_bool) == Some(true);
            d.call("GET", &format!("/rest?simulated={simulated}"), None)
        }
        "get_maintenance" => {
            let archived = args.get("include_archived").and_then(Value::as_bool) == Some(true);
            d.call("GET", &format!("/maintenance?archived={archived}"), None)
        }
        "add_maintenance_task" => d.call(
            "POST",
            "/maintenance/tasks",
            Some(json!({
                "name": arg_s("name").context("name is required")?,
                "description": arg_s("description"),
                "interval_roasts": args.get("interval_roasts"),
                "interval_days": args.get("interval_days"),
            })),
        ),
        "log_maintenance" => {
            let task = arg_s("task").context("task is required")?;
            let id = resolve_task(d, &task)?;
            d.call(
                "POST",
                &format!("/maintenance/tasks/{id}/done"),
                Some(json!({"note": arg_s("note")})),
            )
        }
        "get_checklist" => d.call("GET", "/checklist", None),
        _ => anyhow::bail!("unknown tool {name}"),
    }
}

/// The attribute scores of a cupping, as `record_cupping` takes them.
const CUPPING_ATTRIBUTES: &[&str] = &[
    "fragrance_aroma",
    "flavor",
    "aftertaste",
    "acidity",
    "body",
    "sweetness",
    "balance",
    "overall",
];

/// A maintenance task's id from an id or an exact (case-insensitive) name.
fn resolve_task(d: &mut Daemon, task: &str) -> anyhow::Result<String> {
    if uuid::Uuid::parse_str(task.trim()).is_ok() {
        return Ok(task.trim().to_owned());
    }
    let tasks = d.call("GET", "/maintenance", None)?;
    let wanted = task.trim().to_lowercase();
    tasks
        .as_array()
        .into_iter()
        .flatten()
        .find(|t| {
            t.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| n.to_lowercase() == wanted)
        })
        .and_then(|t| t.get("id").and_then(Value::as_str).map(str::to_owned))
        .with_context(|| format!("no maintenance task named {task:?}; see get_maintenance"))
}

/// Rounds every number in `v` to two decimals: an AI reads figures, not
/// floating-point tails.
fn round_numbers(v: &mut Value) {
    match v {
        Value::Number(n) if n.is_f64() => {
            if let Some(r) = n
                .as_f64()
                .and_then(|f| serde_json::Number::from_f64((f * 100.0).round() / 100.0))
            {
                *n = r;
            }
        }
        Value::Array(a) => a.iter_mut().for_each(round_numbers),
        Value::Object(o) => o.values_mut().for_each(round_numbers),
        _ => {}
    }
}

/// The prompts a client can offer the person: a debrief of a roast, and the
/// plan for the next one.
fn prompts() -> Value {
    json!([
        {"name": "debrief_roast", "title": "Debrief a roast",
         "description": "Goes through a saved roast with you: what happened, how it compares with its plan and with the other roasts of the coffee, and what to change next time.",
         "arguments": [
            {"name": "roast", "description": "The roast's id or batch number; the newest roast without it.", "required": false}]},
        {"name": "plan_next_roast", "title": "Plan the next roast",
         "description": "Plans the next roast of a coffee with you from its earlier roasts, its profile and the open experiments, and prepares the recording.",
         "arguments": [
            {"name": "coffee", "description": "The green coffee lot (name); asked for without it.", "required": false}]}
    ])
}

fn prompt(name: &str, args: &Value) -> Option<Value> {
    let arg = |k: &str| {
        args.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let (description, text) = match name {
        "debrief_roast" => {
            let which = arg("roast").map_or_else(
                || {
                    "the newest saved roast (list_roasts, the first that is not simulated)"
                        .to_owned()
                },
                |r| format!("the roast {r:?} (find it in list_roasts by id or batch number)"),
            );
            (
                "Debrief a roast",
                format!(
                    "Debrief {which} with me.\n\n\
1. Read it with get_roast: its curve, events, weights, plan and notes.\n\
2. If it followed a profile or a reference roast (its plan), compare it with that through \
compare_roasts, also lined up on first crack. Otherwise compare it with the roast before it of \
the same coffee.\n\
3. Look at the coffee's other roasts with get_consistency (its lot, or its profile): is this \
roast inside the usual spread, or an outlier, and in which figure?\n\
4. Tell me in plain words what happened: charge and turning point, how long drying, Maillard \
and development took, where the rate of rise crashed or flicked, when first crack came, drop \
temperature, development time ratio, weight loss and colour if measured. Name what went well.\n\
5. Read its tastings (get_cuppings). Without one, ask me how it tasted and how many days it \
rested, and write it down with record_cupping. Do not guess taste from the curve; say what \
the curve makes likely and let me confirm.\n\
6. Propose one change for the next roast, the smallest that addresses the main finding, with \
the reason. If I agree, write it down with record_experiment (or update_experiment if this \
roast belongs to one, with the conclusion), and save a changed plan with add_profile_version \
if the roast followed a profile.\n\
7. Keep the result with the roast: add_roast_note, three sentences at most.\n\n\
Times as m:ss, temperatures in °C. Be brief; ask before you assume."
                ),
            )
        }
        "plan_next_roast" => {
            let coffee = arg("coffee").map_or_else(
                || "Ask me which coffee (list_lots shows what is in stock).".to_owned(),
                |c| format!("The coffee is {c:?} (find the lot with list_lots)."),
            );
            (
                "Plan the next roast",
                format!(
                    "Plan my next roast with me. {coffee}\n\n\
1. Read the lot (stock, process, density, moisture, and `next_roast`: my own note for the next \
roast of it, which comes first) and its earlier roasts: list_roasts, the last two or three \
with get_roast, their notes, and get_consistency for the lot.\n\
2. Read the profile it is roasted with (list_profiles, get_profile) and the open experiments \
(list_experiments): a running experiment says what this roast is to test.\n\
3. Read how the earlier roasts tasted (get_cuppings for the lot). Ask me what the roast is \
for (espresso, filter) and how the last one tasted, if neither tastings nor notes say.\n\
4. Propose the plan: the profile and version or the reference roast, green weight, charge \
temperature, the targets for first crack, drop temperature and development time ratio, and \
one deliberate change against the last roast with its reason. One change, not several.\n\
5. When I agree: save a changed plan as a new version (add_profile_version), write the change \
down (record_experiment) if it is a test, and prepare the recording with start_recording \
(lot, green weight, goal, profile or reference, batch number). I preheat and charge.\n\
6. Before I preheat, go through the checklist with me (get_checklist), the maintenance that \
is due included.\n\n\
Check the stock before you propose a weight. Be brief; ask before you assume."
                ),
            )
        }
        _ => return None,
    };
    Some(json!({
        "description": description,
        "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
    }))
}

/// A lot id from an id or a name: exact name first (ignoring case), then a
/// name that contains the text, if only one does.
/// A profile id from an id or an exact (case-insensitive) name.
fn resolve_profile(d: &mut Daemon, profile: &str) -> anyhow::Result<String> {
    if uuid::Uuid::parse_str(profile.trim()).is_ok() {
        return Ok(profile.trim().to_owned());
    }
    let list = d.call("GET", "/profiles?archived=true", None)?;
    let wanted = profile.trim().to_lowercase();
    list.as_array()
        .into_iter()
        .flatten()
        .find(|p| {
            p.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| n.to_lowercase() == wanted)
        })
        .and_then(|p| p.get("id").and_then(Value::as_str).map(str::to_owned))
        .with_context(|| format!("no profile named {profile:?}; see list_profiles"))
}

fn resolve_lot(d: &mut Daemon, lot: &str) -> anyhow::Result<String> {
    if uuid::Uuid::parse_str(lot.trim()).is_ok() {
        return Ok(lot.trim().to_owned());
    }
    let lots = d.call("GET", "/lots?archived=true", None)?;
    let lots = lots.as_array().cloned().unwrap_or_default();
    let name_of = |l: &Value| {
        l.get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let id_of = |l: &Value| l.get("id").and_then(Value::as_str).map(str::to_owned);
    let wanted = lot.trim().to_lowercase();
    if let Some(id) = lots
        .iter()
        .find(|l| name_of(l).to_lowercase() == wanted)
        .and_then(id_of)
    {
        return Ok(id);
    }
    let partial: Vec<&Value> = lots
        .iter()
        .filter(|l| name_of(l).to_lowercase().contains(&wanted))
        .collect();
    match partial.as_slice() {
        [one] => id_of(one).context("lot without id"),
        [] => anyhow::bail!(
            "no lot named {lot:?}; lots: {}",
            lots.iter().map(name_of).collect::<Vec<_>>().join(", ")
        ),
        many => anyhow::bail!(
            "{lot:?} matches several lots: {}",
            many.iter()
                .map(|l| name_of(l))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// Runs the MCP server until stdin closes.
pub fn serve(data_dir: &Path) -> anyhow::Result<()> {
    let mut daemon: Option<Daemon> = None;
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            let err = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "parse error"}});
            writeln!(stdout, "{err}")?;
            stdout.flush()?;
            continue;
        };
        let Some(id) = msg.get("id").cloned() else {
            continue; // a notification
        };
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let result: Result<Value, (i64, String)> = match method {
            "initialize" => {
                if let Some(name) = params.pointer("/clientInfo/name").and_then(Value::as_str) {
                    let holder = format!("mcp:{name}");
                    if let Some(d) = &mut daemon {
                        d.holder = holder;
                    } else if let Ok(mut d) = Daemon::connect(data_dir) {
                        d.holder = holder;
                        daemon = Some(d);
                    }
                }
                let version = params
                    .get("protocolVersion")
                    .and_then(Value::as_str)
                    .unwrap_or(PROTOCOL_VERSION);
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {}, "prompts": {}},
                    "serverInfo": {"name": "roastmcp", "version": env!("CARGO_PKG_VERSION")},
                    "instructions": INSTRUCTIONS,
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "prompts/list" => Ok(json!({"prompts": prompts()})),
            "prompts/get" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                prompt(name, &args).ok_or((-32602, format!("unknown prompt {name}")))
            }
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                if daemon.is_none() {
                    daemon = Daemon::connect(data_dir).ok();
                }
                let out = match &mut daemon {
                    Some(d) => call_tool(d, name, &args),
                    None => Err(anyhow::anyhow!(
                        "the RoastMCP daemon is not running - start it with `roastmcp daemon`"
                    )),
                };
                Ok(match out {
                    Ok(v) => json!({"content": [{"type": "text", "text": v.to_string()}]}),
                    Err(e) => {
                        json!({"content": [{"type": "text", "text": format!("Error: {e:#}")}], "isError": true})
                    }
                })
            }
            _ => Err((-32601, format!("method not found: {method}"))),
        };
        let reply = match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err((code, message)) => {
                json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
            }
        };
        writeln!(stdout, "{reply}")?;
        stdout.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_have_schemas() {
        let t = tools();
        let list = t.as_array().unwrap();
        assert!(list.len() >= 10);
        assert!(list.iter().all(|t| t["inputSchema"]["type"] == "object"));
        assert!(!list.iter().any(|t| t["name"] == "confirm_presence"));
        // record_cupping takes every attribute score the daemon knows.
        let cupping = list.iter().find(|t| t["name"] == "record_cupping").unwrap();
        for attribute in CUPPING_ATTRIBUTES {
            assert!(
                cupping["inputSchema"]["properties"][attribute].is_object(),
                "{attribute}"
            );
        }
        // Starting a preheat confirms presence: only a person may (ADR 0018).
        assert!(
            !list
                .iter()
                .any(|t| t["name"].as_str().unwrap().contains("preheat"))
        );
    }

    #[test]
    fn prompts_are_listed_and_filled_in() {
        let list = prompts();
        let names: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["debrief_roast", "plan_next_roast"]);
        for name in names {
            let p = prompt(name, &json!({})).unwrap();
            assert_eq!(p["messages"][0]["role"], "user");
            assert!(p["messages"][0]["content"]["text"].as_str().unwrap().len() > 200);
        }
        let named = prompt("debrief_roast", &json!({"roast": "BRYB-002"})).unwrap();
        let text = named["messages"][0]["content"]["text"].as_str().unwrap();
        assert!(text.contains("\"BRYB-002\""), "{text}");
        assert!(prompt("plan_next_roast", &json!({"coffee": " "})).unwrap()["messages"][0]
            ["content"]["text"]
            .as_str()
            .unwrap()
            .contains("Ask me which coffee"));
        assert!(prompt("nope", &json!({})).is_none());
        // Every tool a prompt names exists.
        let tools = tools();
        let known: Vec<&str> = tools
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        for tool in [
            "get_roast",
            "compare_roasts",
            "get_consistency",
            "record_experiment",
            "update_experiment",
            "add_profile_version",
            "add_roast_note",
            "list_lots",
            "list_roasts",
            "list_profiles",
            "get_profile",
            "list_experiments",
            "start_recording",
            "get_cuppings",
            "record_cupping",
            "get_checklist",
        ] {
            assert!(known.contains(&tool), "{tool}");
        }
    }

    /// A daemon stand-in: answers `{"ok": true}` to `Bearer <token>` and 401
    /// to anything else, for `n` connections.
    fn fake_daemon(token: &'static str, n: usize) -> u16 {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(n) {
                let mut stream = stream.unwrap();
                let mut buf = [0u8; 4096];
                let len = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..len]).to_lowercase();
                let (status, body) = if req.contains(&format!("bearer {token}")) {
                    ("200 OK", r#"{"ok":true}"#)
                } else {
                    (
                        "401 Unauthorized",
                        r#"{"error":"missing or invalid token"}"#,
                    )
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        port
    }

    fn write_info(dir: &Path, port: u16, token: &str) {
        let info = json!({"port": port, "token": token, "pid": 1, "version": "test"});
        std::fs::write(roastd::daemon_json(dir), info.to_string()).unwrap();
    }

    #[test]
    fn a_restarted_daemon_is_found_again_by_its_new_token() {
        let dir = tempfile::tempdir().unwrap();
        let port = fake_daemon("new", 3);
        write_info(dir.path(), port, "old");
        let d = Daemon::connect(dir.path()).unwrap();
        // The daemon restarted with a new token.
        write_info(dir.path(), port, "new");
        assert_eq!(d.call("GET", "/status", None).unwrap(), json!({"ok": true}));
        // A token that is simply wrong stays an error, without a loop.
        write_info(dir.path(), port, "other");
        let d = Daemon::connect(dir.path()).unwrap();
        let e = d.call("GET", "/status", None).unwrap_err().to_string();
        assert!(e.contains("invalid token"), "{e}");
    }

    #[test]
    fn a_restarted_daemon_is_found_again_on_its_new_port() {
        let dir = tempfile::tempdir().unwrap();
        // A port nobody listens on: the old daemon is gone.
        let dead = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        write_info(dir.path(), dead, "t");
        let d = Daemon::connect(dir.path()).unwrap();
        assert!(d.call("GET", "/status", None).is_err());
        let port = fake_daemon("t", 1);
        write_info(dir.path(), port, "t");
        assert_eq!(d.call("GET", "/status", None).unwrap(), json!({"ok": true}));
    }

    #[test]
    fn roasted_weights_must_be_below_the_green_weight() {
        assert!(check_weights(170.8, Some(200.0)).is_ok());
        assert!(check_weights(170.8, None).is_ok());
        assert!(check_weights(200.0, Some(200.0)).is_err());
        assert!(check_weights(0.0, Some(200.0)).is_err());
        assert!(check_weights(170.0, Some(-1.0)).is_err());
    }

    #[test]
    fn figures_for_an_ai_are_rounded() {
        let mut v = json!({"a": 1.23456, "b": [2.0, 3.999], "n": 4, "s": "x", "c": {"d": -0.004}});
        round_numbers(&mut v);
        assert_eq!(
            v,
            json!({"a": 1.23, "b": [2.0, 4.0], "n": 4, "s": "x", "c": {"d": -0.0}})
        );
    }

    #[test]
    fn a_recipe_is_read_and_written_back_alike() {
        let input = json!([
            {"actuator": "burner", "value": 80, "at_s": 0},
            {"actuator": "air", "value": 20, "at_s": 0},
            {"actuator": "burner", "value": 60, "at_bt_c": 185}
        ]);
        let recipe = parse_recipe(&input).unwrap();
        assert_eq!(recipe.len(), 3);
        let back = recipe_json(&recipe);
        assert_eq!(back[2]["at_bt_c"], 185.0);
        assert_eq!(back[0]["clock"], "0:00");
        assert!(parse_recipe(&json!([{"actuator": "drum", "value": 80, "at_s": 0}])).is_err());
        assert!(parse_recipe(&json!([{"actuator": "burner", "value": 120, "at_s": 0}])).is_err());
        assert!(parse_recipe(&json!([{"actuator": "burner", "value": 50}])).is_err());

        let fc = parse_recipe(&json!([{"actuator": "burner", "value": 55, "after": "first_crack_start", "offset_s": 30}])).unwrap();
        assert_eq!(
            fc[0].trigger,
            ActionTrigger::Event {
                event: RecipeAnchor::FirstCrackStart,
                offset_s: 30.0
            }
        );
        let back = recipe_json(&fc);
        assert_eq!(back[0]["after"], "first_crack_start");
        assert_eq!(back[0]["clock"], "FC +0:30");
        assert!(
            parse_recipe(&json!([{"actuator": "burner", "value": 55, "after": "drop"}])).is_err()
        );
        assert!(
            parse_recipe(
                &json!([{"actuator": "burner", "value": 55, "after": "dry_end", "offset_s": -5}])
            )
            .is_err()
        );
        assert!(
            parse_recipe(
                &json!([{"actuator": "burner", "value": 55, "at_s": 30, "after": "dry_end"}])
            )
            .is_err()
        );
    }

    #[test]
    fn the_compact_recipe_shows_only_open_steps() {
        let r = json!({"automatic": true, "adjusted": false, "steps": [
            {"step": 0, "label": "0:00", "actuator": "burner", "value": 85.0, "at_s": 0.0, "projected": false, "state": "done"},
            {"step": 1, "label": "FC +0:30", "actuator": "burner", "value": 60.0, "at_s": 551.6, "projected": true, "state": "waiting"}
        ]});
        let c = recipe_compact(Some(&r));
        assert_eq!(c["automatic"], true);
        let open = c["open_steps"].as_array().unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0]["at_s"], 552.0);
        assert!(recipe_compact(None).is_null());
    }

    #[test]
    fn milestones_change_only_what_is_given_and_are_checked() {
        let m = design::TEMPLATE_MILESTONES;
        let moved = apply_milestones(m, Some(&json!({"first_crack": {"time_s": 540}}))).unwrap();
        assert_eq!(moved.first_crack.t, 540.0);
        assert_eq!(moved.first_crack.bt, m.first_crack.bt);
        assert_eq!(moved.drop, m.drop);
        let err = apply_milestones(m, Some(&json!({"drop": {"time_s": 500}}))).unwrap_err();
        assert!(err.to_string().contains("30 s"), "{err}");
        let shown = milestones_json(&m);
        assert_eq!(shown["first_crack"]["clock"], "8:45");
    }

    #[test]
    fn downsampling_keeps_spacing() {
        let points: Vec<Value> = (0..100)
            .map(|i| json!({"t": f64::from(i), "bt": 100.0}))
            .collect();
        let d = downsample(&points, 10.0, None);
        assert_eq!(d.len(), 10);
        let d = downsample(&points, 10.0, Some(30.0));
        assert_eq!(d.len(), 4);
    }

    #[test]
    fn the_compact_status_reports_events_and_alarms_once() {
        let status = json!({
            "state": "charged", "t": 130.0, "charge_t": 10.0, "bt": 151.23, "ror": 12.04,
            "events": [{"t": 10.0, "kind": "charge"}],
            "alarms": [{"id": 3, "message": "CHARGE detected."}],
            "safety": {"actuators": {"burner": 80.0}, "lease_holder": "mcp", "presence_due_in_s": 120.4},
            "reference": {"kind": "profile", "delta_bt": -1.26, "events": [1, 2, 3], "next_step": null},
            "machine": {"id": "skywalker-cubean-plus"}
        });
        let mut seen = Seen::default();
        let c = compact_status(&mut seen, &status);
        assert_eq!(c["roast_time_s"], json!(120.0));
        assert_eq!(c["bt"], json!(151.2));
        assert_eq!(c["reference"]["delta_bt"], json!(-1.3));
        assert!(c.get("machine").is_none() && c["reference"].get("events").is_none());
        assert_eq!(c["new_events"].as_array().unwrap().len(), 1);
        assert_eq!(c["new_alarms"].as_array().unwrap().len(), 1);
        // The same status again: nothing new.
        let again = compact_status(&mut seen, &status);
        assert!(again["new_events"].as_array().unwrap().is_empty());
        assert!(again["new_alarms"].as_array().unwrap().is_empty());
    }
}
