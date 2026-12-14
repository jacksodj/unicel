# Releasing Unicel

One GitHub Actions run releases a version. It builds the Windows and macOS installers into a GitHub release and the iOS app (iPhone and iPad) into TestFlight. The workflow is `.github/workflows/release.yml`; its source is `release/workflows/release.yml` (see "Workflow files" below). Decision D60 in `docs/DECISIONS.md` records why the pipeline is built this way.

## One-time set-up (owner)

The owner does these once. Each list is also an interactive terminal script (a wizard) that opens the right page, says what to click and stores what it captures. The wizards are throwaway: they are handed to the owner when needed and are not kept in this repository.

**Apple set-up** (stages A1 to A10):
1. Accept the Apple Developer Program License Agreement (Account Holder) and check that App Store Connect → Business shows the Free Apps agreement as Active.
2. Create one Team App Store Connect API key with the Admin role (Users and Access → Integrations) and download the `.p8` file.
3. Store it as the repository secrets `APPLE_API_KEY_ID`, `APPLE_API_ISSUER` and `APPLE_API_PRIVATE_KEY` (the `.p8` text).
4. Confirm that `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD` and `APPLE_SIGNING_IDENTITY` exist and that the Developer ID Application certificate has not expired.
5. Register the iCloud container `iCloud.com.unicel.app`.
6. Register the App ID `com.unicel.app` with iCloud turned on and that container assigned.
7. Create the iOS app record in App Store Connect with bundle ID `com.unicel.app`.
8. Create a TestFlight internal testing group with automatic distribution.
9. Check that every secret exists; on a Mac, `xcrun notarytool history` with the key shows that the key and the agreement work.
10. After the first green release, delete the unused secrets `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID` and revoke the old app-specific password.

**Install the workflows and release** (stages W1 to W8), from a clone with `gh` signed in with the `workflow` scope:
1. Copy `release/workflows/*.yml` over `.github/workflows/` on a branch, push it, open a PR and merge it once the checks pass.
2. Delete any old draft release for the version.
3. Run `scripts/check-release.sh`, then start the release (see below) and watch the run.

## Releasing a version

1. **Bump the version and the changelog in a PR.** Set the same `X.Y.Z` in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml` (`[workspace.package]`), plus `CFBundleShortVersionString`/`CFBundleVersion` in `src-tauri/gen/apple/unicel_iOS/Info.plist` and `project.yml`. `cargo test` checks that they all agree. Move the `[Unreleased]` notes in `docs/CHANGELOG.md` under `## [X.Y.Z] - date`: that section becomes the release notes. Merge the PR.
2. **Preflight:** `scripts/check-release.sh` on an up-to-date `main`. It is read-only and checks that the versions agree, that the changelog has the section, that the tree is clean, that the installed workflows match `release/workflows`, and that `vX.Y.Z` is not already published. It also lists the drafts.
3. **Start the release**, in one of two ways:
   - push the tag: `git tag vX.Y.Z && git push origin vX.Y.Z` (the tag must equal the version, or the run stops at once); or
   - Actions → Release → Run workflow (`gh workflow run release.yml -f ref=main`). This builds the ref given and creates the tag `vX.Y.Z` at the commit built when the release is published. Untick "ios" to skip TestFlight.
4. **Watch it:** `gh run watch`. The run's summary has a results table.

## What each job does

| Job | Runs on | What it does |
|---|---|---|
| `prepare` | Ubuntu | Reads the version (`scripts/release-version.sh` fails unless the three files agree). Fails if a pushed tag is not `v<version>`, if the tag already exists at another commit, or if the version is already published. Writes the notes from the changelog (`scripts/release-notes.sh`). Reuses the newest draft release for the tag, deleting its assets and pointing it at the commit, or creates one. A re-run therefore never makes a second release. |
| `build-frontend` | Ubuntu | `npm ci` and `npm run build` (lint, Vitest, tsc, vite). Uploads `dist/` as an artifact. The only job that runs npm install scripts, and it has no secrets. |
| `desktop` (×3) | macOS 26 (Apple Silicon and Intel targets), Windows | Builds with `tauri-action` on the prebuilt `dist/` and uploads the installers to the draft. macOS: signs with the Developer ID certificate, then notarizes with the App Store Connect key. Windows: unsigned unless the Azure Artifact Signing secrets and variables exist (below). |
| `ios` | macOS 26 | Runs `npm run tauri:ios:build:appstore` (`tauri ios build --export-method app-store-connect`), signing through Xcode's automatic signing with the API key, and sets the build number to `<run number>.<attempt>`. Checks the IPA's version and build number, keeps it as a workflow artifact (30 days), and uploads it to TestFlight with `xcrun altool`. |
| `publish` | Ubuntu | Once all three desktop builds pass, publishes the draft, which creates the tag at the commit built. It does not wait for `ios`. |
| `report` | Ubuntu | Writes a table of every job's result to the run summary. |

## Where things land

- **Desktop installers:** the GitHub release `vX.Y.Z`, with `Unicel_X.Y.Z_aarch64.dmg`, `Unicel_X.Y.Z_x64.dmg`, `Unicel_X.Y.Z_x64_en-US.msi` and `Unicel_X.Y.Z_x64-setup.exe`. There is no `latest.json`, because the app has no auto-updater. The `.app.tar.gz` files that v0.5.1 shipped are Tauri updater artifacts, so expect them only if updater artifacts are turned on.
- **iOS:** TestFlight (App Store Connect → Unicel → TestFlight). Processing takes a few minutes, after which the internal group gets the build. The `.ipa` is also a workflow artifact on the run (`unicel-ios-X.Y.Z-<build>`). It is not a release asset.
- **Build numbers:** iOS `CFBundleVersion` is `<run number>.<run attempt>` (for example `57.1`), so it is unique and grows with every run without changing the version.

## Recovering from a failure

Re-running is safe: use "Re-run failed jobs" on the run, or start a new run for the same version. The draft is reused and its assets cleared.

| Symptom | Cause | Fix |
|---|---|---|
| "Found version mismatched Tauri packages" (all platforms, before compiling) | An npm `@tauri-apps/*` package and its Rust crate differ in minor version (14 December 2026: `@tauri-apps/api` 2.13 against `tauri` 2.8). | `cargo test` now catches this first (`tauri_crates_and_npm_packages_share_their_minor_versions`). Move both halves of the pair to one minor: `package.json` and `src-tauri/Cargo.toml` `[workspace.dependencies]`. |
| macOS: "HTTP status code: 403. A required agreement is missing or has expired" | The Apple Developer Program License Agreement (or an App Store Connect agreement) is not accepted. | The Account Holder accepts it: Apple set-up, step 1 above. Then re-run the failed jobs. |
| macOS or iOS: "Missing repository secrets: …" | The App Store Connect key (or the certificate) is not stored. | Apple set-up, steps 2 to 4 above. |
| Several drafts for one version; a release named after `package.json` while the tag said otherwise; the tag created from `main`'s head | Behaviour of the old workflow (before D60). | The new `prepare` job refuses a tag that does not match, reuses one draft and pins it to the commit built. Delete the old drafts (stage W6 of the workflow install wizard). |
| `prepare`: "already published" | The version was released. | Bump the version. A published release is never rebuilt. |
| `prepare`: "the tag … already exists at …" | The tag points at another commit than the ref being built. | Build the tag itself (push it again, or run with `ref` = the tag), or bump the version. Tags are not moved. |
| `ios` fails | See "Not verified before the first run" below. | The desktop release is published anyway. Fix the cause, then use "Re-run failed jobs": the build number becomes `<run>.2`. |
| TestFlight upload refused for a duplicate build number | A build with that number exists for this version. | Re-run (the attempt number changes) or start a new run. |

## Windows signing (off until the owner turns it on)

Windows builds are unsigned, so SmartScreen warns on download. To sign with Azure Artifact Signing (Tauri documents it; `artifact-signing-cli` 0.12.0 runs as Tauri's `signCommand`), add these and change nothing else:

- secrets `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_TENANT_ID`: an Entra ID app registration with the signing role on the Artifact Signing account;
- variables `AZURE_ARTIFACT_SIGNING_ENDPOINT` (for example `https://wus2.codesigning.azure.net`), `AZURE_ARTIFACT_SIGNING_ACCOUNT`, `AZURE_ARTIFACT_SIGNING_PROFILE` (the certificate profile).

When all six are set, the Windows job installs the tool and signs the app and both installers. If any is missing, it builds unsigned and leaves a notice. No set-up list covers this yet. The signing path has not run (UNVERIFIED): check the first signed run's log for "Successfully signed".

## Developer ID certificate

`APPLE_CERTIFICATE` is a base64 `.p12` export of the Developer ID Application certificate and its private key, `APPLE_CERTIFICATE_PASSWORD` is its export password, and `APPLE_SIGNING_IDENTITY` is its full name ("Developer ID Application: Name (TEAMID)"). If it expires, create a new one (developer.apple.com → Certificates → +), export it from Keychain Access as `.p12`, then `base64 -i cert.p12 | gh secret set APPLE_CERTIFICATE` and set the other two the same way.

## Workflow files

This repository's agents cannot push changes under `.github/workflows/` (GitHub requires the `workflow` scope). The workflows are therefore edited in `release/workflows/` and installed by the owner ("Install the workflows and release" above). `scripts/check-release.sh` reports any file that differs. `src/test/release-workflows.test.ts` (part of `npm run build`) parses both copies. It checks the required job names (`tests`, `secrets` and `vulnerabilities` are the merge gate), checks that actions are pinned to commits and that `pull_request_target` is absent, and checks that the release workflow's secrets are the ones the owner's set-up stores.

## Verified, and not verified before the first run

Checked against the sources on 14 December 2026:
- **iOS signing in CI.** With `APPLE_API_KEY`, `APPLE_API_ISSUER` and `APPLE_API_KEY_PATH` set, `tauri ios build` (CLI 2.8.4) builds and archives unsigned, then exports with `-allowProvisioningUpdates` and the key. That is Xcode's automatic signing. Sources: tauri `crates/tauri-cli/src/mobile/ios/build.rs`; cargo-mobile2 0.20.6 `src/apple/target.rs`; tauri-docs `distribute/Sign/ios.mdx`.
- **The build number.** `--build-number N` would make `CFBundleVersion` `X.Y.Z.N` (four parts). The workflow sets `bundle.iOS.bundleVersion` instead, which the CLI passes to `agvtool new-version -all`. Sources: `build.rs`; `mobile/ios/mod.rs`; tauri-docs `distribute/app-store.mdx`.
- **Notarization.** It uses the API key when `APPLE_ID`/`APPLE_PASSWORD` are not set; `APPLE_ID` takes precedence when present, so the workflow no longer passes it. Source: tauri `crates/tauri-bundler/src/bundle/macos/sign.rs`.
- **The upload command.** `xcrun altool --upload-app --type ios --file … --apiKey … --apiIssuer …`, with the key at `~/.appstoreconnect/private_keys/AuthKey_<id>.p8`. Source: tauri-docs `distribute/app-store.mdx`.
- **The runner.** `macos-26` (Arm64) has Xcode 26.6 by default and Node 24. Source: actions/runner-images `images/macos/macos-26-arm64-Readme.md`.
- **tauri-action.** v0.6.2 (`84b9d35`, the version run 2 used) has the `releaseId` and `includeUpdaterJson` inputs (its `action.yml`). v1.0.0 exists, with breaking renames; it was not adopted.

UNVERIFIED (the first run's `ios` job, or Apple set-up step 9, will show):
- The minimum App Store Connect role. Tauri's documentation says Admin for automatic signing in CI; the set-up uses Admin.
- That `agvtool` accepts this project, which has no `VERSIONING_SYSTEM` setting. The "Check the IPA" step fails if the build number did not reach the app.
- That `altool --upload-app` is still accepted with Xcode 26.6. The `ios` job checks `xcrun --find altool` first.
- That automatic signing provisions the iCloud entitlements without help. The set-up registers the container and App ID by hand to be sure.
- That the asset catalog meets App Store icon rules (1024-pixel icon without alpha). Only an upload shows.
- Windows signing with Azure Artifact Signing (not run until the secrets exist).
