# ADR 0009: Homebrew tap with an ad-hoc signed app

## Status
Accepted (2026-11-08), amended 2026-12-22: how releases get their files, see
"Amendment" below.

## Context
Installation should be quick on the Mac, ideally `brew install`. Since
1 September 2026 Homebrew no longer supports casks that fail Gatekeeper and has
removed `--no-quarantine`; passing Gatekeeper requires signing and notarisation
with a paid Apple Developer account. The author's Hippocampus project already
ships an ad-hoc signed app through its own tap without that account.

## Decision
- The repository is its own **Homebrew tap** (`Casks/roastmcp.rb`), like
  Hippocampus.
- The macOS app is **ad-hoc signed, not notarised**. The cask's caveats tell the
  user to run `xattr -dr com.apple.quarantine /Applications/RoastMCP.app` after
  every install or upgrade.
- Releases are built by CI and attached to GitHub Releases; Windows and Linux
  packages are attached as previews.

## Consequences
- No yearly fee; one manual command per install/upgrade.
- Not eligible for the official Homebrew cask repository.
- Permissions granted by macOS (for example microphone) may be requested again
  after an upgrade because the ad-hoc signature changes; this is documented.

## Amendment (2026-12-22)
Up to v1.33.x no release had any files and the cask was never written. The
workflow that builds them listened for `on: release`, but semantic-release
creates the release with the workflow's own token, and GitHub starts no
workflows for events caused by that token.

- `ci.yml` now **calls** `release-app.yml` after the release job, with the new
  tag, and only when semantic-release published one. No personal access token
  is needed. `workflow_dispatch` stays for building a tag by hand; it moves the
  cask only for the latest release.
- The app is signed ad hoc **as a whole bundle** (`signingIdentity: "-"`), and
  the build checks it with `codesign --verify --deep`. The hardened runtime is
  off: only notarisation needs it, and without an entitlement it would silently
  keep the microphone from first-crack detection.
- After the cask is committed to `main`, a fresh macOS runner installs it from
  the tap, runs the command from the cask's caveats and starts the bundled
  `roastmcp --help`.
- The cask commit moves `main`. semantic-release publishes nothing from a branch
  that is behind, so the release job first takes in changes under `Casks/`.
- A failed Windows or Linux preview does not hold back the macOS cask.

The repository is not named `homebrew-…`, so the tap needs its URL. Homebrew
asks for trust in taps that are not its own; installing by the full name trusts
this one cask:

```sh
brew tap huulanka/roastmcp https://github.com/huulanka/roastmcp
brew install --cask huulanka/roastmcp/roastmcp
xattr -dr com.apple.quarantine /Applications/RoastMCP.app
```
