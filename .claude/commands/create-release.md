---
description: Launch release-manager agent to create a new release (invoked asynchronously)
---

Launch the **release-manager** agent asynchronously to take a version through the release process in `docs/RELEASING.md`.

It runs asynchronously because the process waits on the bump PR's checks and on a release run of about 20 to 40 minutes.

The agent will:
- Show the current version (`scripts/release-version.sh --verbose`) and agree the new one with the user
- Update every file that carries the version, and move the changelog's `[Unreleased]` notes under it
- Commit through `commit-gatekeeper`, open the bump PR and merge it once the checks pass
- Run `scripts/check-release.sh` on `main`
- When the user says so, push the tag `vX.Y.Z` or run the Release workflow
- Follow the run (desktop builds, publish, iOS to TestFlight) and report each job's result with the release URL
