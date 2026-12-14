# Release wizards: stages and values

Two interactive scripts walk the owner through every step of the release set-up that only the owner can do (Apple and GitHub accounts, pushing workflow files). Each one opens the right page, says what to click, captures what is needed and writes it where it belongs. Run them from the repository root on a Mac with `gh` signed in. Neither one prints a secret.

Run them in this order:

1. `scripts/wizard-apple-release.sh`: the Apple side and the GitHub secrets (stages A1 to A9). Run it once now. Run it again with `--cleanup` after the first green release to remove the old Apple ID secrets (stage A10).
2. `scripts/wizard-install-workflows.sh`: installs the workflows from `release/workflows/` into `.github/workflows/` through a pull request, tidies the old drafts, then starts the first release and watches it (stages W1 to W8).

Values the wizards keep for a re-run go in `.env` at the repository root. Git ignores that file. It never holds the private key, only the path to the key file.

## `scripts/wizard-apple-release.sh`

| # | Stage | What the owner does | Value captured | Where the human gets it | Where it is written | Secret? |
|---|---|---|---|---|---|---|
| A1 | Apple Developer Program License Agreement | Accept the updated agreement (Account Holder only), then check that App Store Connect → Business shows the Free Apps agreement as Active. Without this step, notarization fails with HTTP 403 "A required agreement is missing or has expired". | none | developer.apple.com/account (banner at the top); appstoreconnect.apple.com/business | nowhere | n/a |
| A2 | App Store Connect API key | Create one **Team** key with the **Admin** role (Users and Access → Integrations → App Store Connect API → Team Keys), then download the `.p8` file. The file can be downloaded only once. | Key ID | the Key ID column of the keys table | `.env` (`APPLE_API_KEY_ID`) | no (an identifier) |
| | | | Issuer ID | shown above the keys table | `.env` (`APPLE_API_ISSUER`) | no (an identifier) |
| | | | path of the downloaded `AuthKey_<KeyID>.p8` | the browser's download folder | `.env` (`APPLE_API_KEY_P8_PATH`, the path only) | the path is not secret; the file is |
| A3 | GitHub secrets for the key | The wizard writes three repository secrets. The key's contents are read from the file and piped to `gh secret set`, never shown. | none (from A2) | n/a | GitHub secrets `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`, `APPLE_API_PRIVATE_KEY` | stored as secrets |
| A4 | Developer ID certificate secrets | The wizard lists the secret names with `gh secret list` (names only; GitHub never shows values) and opens Settings → Secrets and variables → Actions. The owner confirms that `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD` and `APPLE_SIGNING_IDENTITY` are there, and that the Developer ID Application certificate has not expired (Certificates page). | none | github.com/<repo>/settings/secrets/actions; developer.apple.com/account/resources/certificates/list | nowhere | n/a |
| A5 | iCloud container | Register the container `iCloud.com.unicel.app` (Identifiers → + → iCloud Containers), if it does not exist yet. | none | developer.apple.com/account/resources/identifiers/list/cloudContainer | nowhere | n/a |
| A6 | App ID `com.unicel.app` | Register the App ID, if it does not exist yet, and turn on iCloud with the container from A5 assigned. The wizard first lists exactly what the entitlements file asks for. | none | developer.apple.com/account/resources/identifiers/list | nowhere | n/a |
| A7 | App Store Connect app record | Create the iOS app (Apps → + → New App) with bundle ID `com.unicel.app`, if it does not exist yet. | none | appstoreconnect.apple.com/apps | nowhere | n/a |
| A8 | TestFlight internal testers | Create an internal testing group and add the testers, with automatic distribution turned on so that each upload reaches them. | none | App Store Connect → the app → TestFlight → Internal Testing | nowhere | n/a |
| A9 | Live check | The wizard checks that every secret the release workflow reads exists (by name). On a Mac it also signs in to Apple's notary service with the key (`xcrun notarytool history`), which shows that the key, the Issuer ID and the accepted agreement all work. | none | n/a | nowhere | n/a |
| A10 | Remove the old Apple ID secrets (only with `--cleanup`, after the first green release) | The wizard confirms that a Release run has succeeded, then offers to delete `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID`, asking before each one. It then opens the Apple Account page so the owner can revoke the old app-specific password. | none | account.apple.com → Sign-In and Security → App-Specific Passwords | deletes the GitHub secrets | n/a |

## `scripts/wizard-install-workflows.sh`

| # | Stage | What happens | Value captured | Where it is written |
|---|---|---|---|---|
| W1 | Preflight | Checks that `gh` is signed in with the `workflow` scope (if not, it offers `gh auth refresh -s workflow`) and that the working tree is clean, then fetches `origin`. | none | nowhere |
| W2 | Review the changes | Shows `git diff` between `.github/workflows/` and `release/workflows/` as they are on `origin/main`. | none | nowhere |
| W3 | Branch and commit | Creates the branch `install-release-workflows` from `origin/main`, copies the three files over and commits. Pushes after a confirmation. | none | git branch, then `origin` |
| W4 | Pull request | Opens a PR with `gh pr create` and offers to turn on auto-merge (squash) once the checks pass. | PR URL (shown) | nowhere |
| W5 | Wait for the merge | Checks the PR's state again each time the owner presses Enter, until it is merged. Then updates the local `main`. | none | nowhere |
| W6 | Old draft releases | Lists the releases with `gh release list`, then offers to delete each draft (both v0.6.0 drafts and the older ones), asking before each one. | none | deletes draft releases |
| W7 | Start the release | Runs `scripts/check-release.sh`, asks whether the Apple wizard is done, then runs `gh workflow run release.yml -f ref=main`. | none | starts a workflow run |
| W8 | Watch the run (live check) | Follows the run until it ends, then prints each job's result and the release URL. A failure in the ios job shows that one of the facts listed as UNVERIFIED in `docs/RELEASING.md` is wrong; the wizard points to the job's log. | none | nowhere |

## Secrets and variables: workflow against wizards

Traced by hand and checked by `src/test/release-workflows.test.ts`. That test fails if `release/workflows/release.yml` reads a secret that no wizard writes or confirms, or if a wizard writes a secret the workflow does not read.

| Name | Kind | What it is | Read by (release.yml) | Created by |
|---|---|---|---|---|
| `APPLE_API_KEY_ID` | secret | App Store Connect API key ID | desktop (macOS) as `APPLE_API_KEY`; ios | A3 (`set_secret`) |
| `APPLE_API_ISSUER` | secret | App Store Connect Issuer ID | desktop (macOS); ios | A3 (`set_secret`) |
| `APPLE_API_PRIVATE_KEY` | secret | the `.p8` file's text | desktop (macOS), written to a 0600 temp file as `APPLE_API_KEY_PATH`; ios, written to `~/.appstoreconnect/private_keys/AuthKey_<id>.p8` | A3 (`set_secret`, read from the file) |
| `APPLE_CERTIFICATE` | secret | Developer ID Application `.p12`, base64 | desktop (macOS) | already set; confirmed in A4 |
| `APPLE_CERTIFICATE_PASSWORD` | secret | the `.p12` password | desktop (macOS) | already set; confirmed in A4 |
| `APPLE_SIGNING_IDENTITY` | secret | the certificate's name ("Developer ID Application: …") | desktop (macOS) | already set; confirmed in A4 |
| `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET`, `AZURE_TENANT_ID` | secrets (optional) | Azure app registration for Azure Artifact Signing | desktop (Windows), only when all six Windows values are set | not by a wizard yet: Windows stays unsigned (owner decision). `docs/RELEASING.md` lists the steps to turn signing on. |
| `AZURE_ARTIFACT_SIGNING_ENDPOINT`, `AZURE_ARTIFACT_SIGNING_ACCOUNT`, `AZURE_ARTIFACT_SIGNING_PROFILE` | variables (optional) | the signing account's endpoint URL, account name and certificate profile | desktop (Windows) | as above |
| `GITHUB_TOKEN` | automatic | the run's own token | prepare, desktop, publish | GitHub |
| `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | secrets (old) | Apple ID notarization, replaced by the API key | not read any more | deleted in A10 (optional) |
