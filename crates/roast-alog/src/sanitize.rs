//! `.alog` → `.alog` without personal traces ([ADR 0011]).
//!
//! It keeps a list of keys known to hold measurements and machine data and
//! drops every other one: a key a future Artisan version adds stays out until
//! somebody has looked at it.
//!
//! [ADR 0011]: https://github.com/huulanka/roastmcp/blob/main/docs/adr/0011-real-logs-as-fixtures.md

use crate::PyValue;

/// Numbers, or lists of them. A text inside one is emptied.
const NUMBERS: [&str; 28] = [
    "ambientTemp",
    "ambient_humidity",
    "ambient_pressure",
    "computed",
    "density",
    "drops",
    "extradevices",
    "extratemp1",
    "extratemp2",
    "extratimex",
    "greens_temp",
    "ground_color",
    "heavyFC",
    "lowFC",
    "moisture_greens",
    "moisture_roasted",
    "oily",
    "phases",
    "roastersize",
    "samplinginterval",
    "specialevents",
    "specialeventstype",
    "specialeventsvalue",
    "temp1",
    "temp2",
    "timeindex",
    "timex",
    "whole_color",
];

/// Texts that say what was measured, and with what.
const TEXTS: [&str; 5] = ["color_system", "etypes", "mode", "roastertype", "version"];

/// Every sanitized roast was roasted on this day (UTC).
const DATE: &str = "2000-01-01";
const EPOCH: i64 = 946_728_000;

/// The roast log without titles, bean names, notes, event texts, dates, batch
/// numbers, ids, people, organisations and paths. Curves, events, weights,
/// ambient readings, colour and machine data stay as Artisan wrote them.
///
/// [`remaining_texts`] lists what is left in words, for a person to check.
#[must_use]
pub fn sanitize(alog: &PyValue) -> PyValue {
    let mut out = PyValue::Dict(Vec::new());
    for (key, value) in alog.as_dict().unwrap_or_default() {
        let Some(key) = key.as_str() else { continue };
        if NUMBERS.contains(&key) {
            out.insert(key, without_texts(value));
        } else if TEXTS.contains(&key) {
            out.insert(key, value.clone());
        } else if key == "weight" {
            // [green, roasted, unit]
            let list = value.as_list().unwrap_or_default().iter().enumerate();
            let kept = list.map(|(i, v)| match (i, v.as_str()) {
                (2, Some("g" | "Kg" | "kg" | "lb" | "lbs" | "oz")) => v.clone(),
                _ => without_texts(v),
            });
            out.insert(key, PyValue::List(kept.collect()));
        } else if key == "extraname1" || key == "extraname2" {
            // `{3}` names an event type; other names are the person's.
            let names = value.as_list().unwrap_or_default().iter().map(|v| {
                let name = v.as_str().unwrap_or_default();
                let inner = name.strip_prefix('{').and_then(|n| n.strip_suffix('}'));
                if inner.is_some_and(|n| n.parse::<u8>().is_ok()) {
                    v.clone()
                } else {
                    PyValue::str("Extra")
                }
            });
            out.insert(key, PyValue::List(names.collect()));
        } else if key == "specialeventsStrings" {
            let empty = value.as_list().unwrap_or_default().iter();
            out.insert(
                key,
                PyValue::List(empty.map(|_| PyValue::str("")).collect()),
            );
        }
    }
    out.insert("title", PyValue::str("Sanitized roast"));
    out.insert("roastisodate", PyValue::str(DATE));
    out.insert("roasttime", PyValue::str("12:00:00"));
    out.insert("roastepoch", PyValue::Int(EPOCH));
    out.insert("roasttzoffset", PyValue::Int(0));
    out
}

/// Numbers stay, texts become empty; keys that hold a moment are left out.
fn without_texts(value: &PyValue) -> PyValue {
    match value {
        PyValue::Str(_) => PyValue::str(""),
        PyValue::List(items) => PyValue::List(items.iter().map(without_texts).collect()),
        PyValue::Dict(items) => PyValue::Dict(
            items
                .iter()
                .filter(|(k, v)| {
                    v.as_str().is_none() && k.as_str().is_some_and(|k| !k.contains("epoch"))
                })
                .map(|(k, v)| (k.clone(), without_texts(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// The texts a [`sanitize`]d log still holds, as `key: text`.
#[must_use]
pub fn remaining_texts(alog: &PyValue) -> Vec<String> {
    fn collect(key: &str, value: &PyValue, out: &mut Vec<String>) {
        match value {
            PyValue::Str(s) if !s.is_empty() => out.push(format!("{key}: {s}")),
            PyValue::List(items) => items.iter().for_each(|v| collect(key, v, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (key, value) in alog.as_dict().unwrap_or_default() {
        collect(key.as_str().unwrap_or_default(), value, &mut out);
    }
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse, read_alog};

    const LOG: &str = "{'version': '4.0.2', 'mode': 'C', 'title': 'SECRET', \
        'beans': 'SECRET', 'operator': 'SECRET', 'organization': 'SECRET', \
        'backgroundpath': '/Users/SECRET/x.alog', 'roastingnotes': 'SECRET', \
        'cuppingnotes': 'SECRET', 'roastUUID': 'SECRET', 'roastbatchprefix': 'SECRET', \
        'roastbatchnr': 7, 'somethingNew': 'SECRET', 'roastertype': 'Cubean', \
        'roastisodate': '2026-11-08', 'roastepoch': 1794130000, \
        'weight': [200.0, 170.0, 'g'], 'etypes': ['Air', 'Drum', 'Damper', 'Burner', '--'], \
        'timeindex': [1, 0, 0, 0, 0, 0, 3, 0], 'timex': [0.0, 2.0, 4.0, 6.0], \
        'temp1': [-1, -1, -1, -1], 'temp2': [200.0, 190.0, 150.0, 205.0], \
        'specialevents': [2], 'specialeventstype': [3], 'specialeventsvalue': [8.0], \
        'specialeventsStrings': ['SECRET'], 'extradevices': [32], \
        'extraname1': ['{3}'], 'extraname2': ['SECRET'], 'extratimex': [[0.0, 2.0, 4.0, 6.0]], \
        'extratemp1': [[50, 50, 80, 80]], 'extratemp2': [[20, 20, 20, 20]], \
        'computed': {'TP_idx': 2, 'note': 'SECRET', 'CHARGE_epoch': 1794130002}}";

    #[test]
    fn nothing_personal_is_left_and_the_roast_is() {
        let clean = sanitize(&parse(LOG).unwrap());
        let text = clean.to_literal();
        for trace in ["SECRET", "17941", "2026", "roastbatchnr", "somethingNew"] {
            assert!(!text.contains(trace), "{trace} in {text}");
        }
        let (before, after) = (read_alog(LOG).unwrap(), read_alog(&text).unwrap());
        assert_eq!(before.samples, after.samples);
        assert_eq!(before.events, after.events);
        assert_eq!(before.batch.green_weight_g, after.batch.green_weight_g);
        assert_eq!(before.machine, after.machine);
        assert!(remaining_texts(&clean).contains(&"roastertype: Cubean".to_owned()));
    }
}
