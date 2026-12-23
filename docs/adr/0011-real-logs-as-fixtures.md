# ADR 0011: Sanitized real roast logs as test fixtures

## Status
Accepted (2026-11-08)

## Context
The `.alog` importer must handle what Artisan really writes, across versions,
and the digital twin must be calibrated against real roasts. Synthetic files
miss real-world quirks. The author's logs contain personal traces (titles,
notes, UUIDs, file paths).

## Decision
- A small set (4–5) of the author's real logs, covering Artisan 4.x and 5.0 and
  different coffees, is committed under `fixtures/alog/` after **sanitizing**:
  curves, events, weights and machine data are kept; titles, notes, UUIDs,
  operator, organisation and paths are replaced.
- Sanitizing is done by a reproducible tool (`roast-alog`), not by hand.
- Further real logs are used only locally and are never committed.

## Consequences
- Import and twin calibration are tested against reality in CI.
- Contributors can add sanitized logs of their machines the same way.

## Amendment (2026-12-22)
The tool exists now: `roastmcp alog sanitize <files> --out <folder>`
(`roast_alog::sanitize`). It keeps a list of keys known to hold measurements
and machine data and drops all others, so a key that a future Artisan version
adds is not passed on unseen. Bean names, dates and batch numbers go, too.
The copies are numbered, because file names often are the title, and the tool
lists the texts left in them for a person to check.

No real logs are committed yet: the tests use small files written for them.
