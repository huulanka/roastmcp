# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

RoastMCP is open-source coffee roasting software: a Rust daemon that owns the
roaster connection, the safety layer and the database; a Tauri v2 desktop app
(React + TypeScript); and an MCP server so AI clients can read, coach and —
under guardrails — control a roast. Start with `docs/architecture.md` and
`docs/safety.md`.

## Safety invariants — never break these

- Every actuator change goes through `roast-safety`. No code path may call a
  driver's `apply` for an actuator except the safety layer, and `safe_state`
  except the safety layer and the emergency stop.
- `Human` and `Safety` commands always win over `Ai` and `Autopilot`. A human
  command on burner, air or drum (the machine profile's
  `limits.takeover_actuators`) suspends AI control; filter and cooling do not
  (ADR 0019).
- The safe state is burner 0, air high, drum running — never "everything off".
- The emergency stop must not depend on the AI, MCP or the web view.
- AI/autopilot control requires a valid lease. Taking control needs a recent
  presence confirmation, and without a fresh one an AI may not raise heat; a
  missed confirmation is a loud alarm, never the end of a roast (ADR 0023).
  Only the app UI can confirm presence or switch the questions off, never an
  AI tool.
- **Never send commands to a real roaster** from tests, scripts or agents.
  Hardware is only touched with a person present who confirmed it explicitly.
  Use the simulator, the mock transport or recorded transcripts.

## Licence hygiene

Apache-2.0. Do not copy, translate or closely paraphrase code from Artisan
(AGPLv3). Reading it for protocol or file-format facts is fine; document facts
in your own words with sources in `docs/research/`.

## Layout

Cargo workspace in `crates/` (see `docs/architecture.md` for each crate), the
desktop app in `app/` (`app/src-tauri` is its own Cargo package, excluded from
the workspace: it needs the built UI and the sidecar binary to compile), machine profiles
in `machines/`. Never commit unsanitized personal roast logs
(`roastmcp alog sanitize` makes copies to share).

## Commands

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app && npm ci && npm run build      # frontend
cd app && npm run tauri dev             # desktop app in development (builds UI + sidecar)
cargo clippy --manifest-path app/src-tauri/Cargo.toml -- -D warnings   # desktop shell
cd site && npm ci && npm run dev        # website (guide for people who roast)
cargo run -p roastmcp -- daemon --simulator   # daemon with the simulator
cargo run -p roastmcp -- daemon --demo        # … with invented data, in a folder of its own
```

The app's TypeScript API types are written by hand in `app/src/api/types.ts`;
change them together with the daemon's.

The pictures in `docs/images/` come from the demo mode: `cd scripts/media &&
npm run media` makes them again after a visible change.

## Conventions

- English for code, comments, docs and UI strings (German via i18n).
- Pull requests are squash-merged; the PR title becomes the commit on `main` and
  follows Conventional Commits (`feat:`, `fix:`, `docs:`, `chore:` …).
  `feat` → minor, `fix` → patch, `BREAKING CHANGE:` → major; releases are
  automated. Commit subjects read as descriptive prose.
- Significant decisions get an ADR in `docs/adr/`; keep `docs/` in step with
  the code.
- Warnings are errors in CI (`clippy -D warnings`). No `unwrap()` in the daemon
  outside tests; errors are typed (`thiserror`) in libraries and contextual
  (`anyhow`) in binaries.
