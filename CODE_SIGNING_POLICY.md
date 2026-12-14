# Code Signing Policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

> **Status:** Application submitted / onboarding in progress for Tact Windows releases (`Tact_<version>_x64-setup.exe` and `Tact_<version>_x64_en-US.msi`). Releases prior to certificate activation are unsigned and clearly distributed via [GitHub Releases](https://github.com/drewku42/tact/releases).

## Scope & Build Provenance

- **Signed artifacts:** Official Windows installers (`Tact_<version>_x64-setup.exe` and `Tact_<version>_x64_en-US.msi`) built exclusively from tagged commits on `main` in [drewku42/tact](https://github.com/drewku42/tact).
- **Automated verifiable builds:** All release binaries are built exclusively by GitHub Actions ([`.github/workflows/desktop.yml`](.github/workflows/desktop.yml)) from this repository's own open-source code and pinned lockfiles (`desktop/src-tauri/Cargo.lock`). Developer-machine builds are never signed.
- **Manual approval:** Every signing request requires explicit manual approval from an Approver before SignPath signs the artifact.
- **Auto-update verification:** In addition to Windows Authenticode signatures, Tact's built-in updater verifies Ed25519 minisign signatures (`*.sig` / `latest.json`) before installing any update.

## Team Roles & Members

All team members use multi-factor authentication (MFA) on both GitHub and SignPath.io.

- **Committers and reviewers:** [`@drewku42`](https://github.com/drewku42)
- **Approvers:** [`@drewku42`](https://github.com/drewku42)

External contributions via pull request require review and approval by a team reviewer before merge.

## Privacy Policy

This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

Specifically, Tact includes **zero telemetry, zero analytics, zero ads, and zero tracking**. Network requests occur only for the features explicitly operated by the user:

1. **Riot Games API (`*.api.riotgames.com`) & Data Dragon CDN (`ddragon.leagueoflegends.com`)** — fetches the user's configured Riot account profile, match history, timelines, champion mastery, and static champion/item art. Subject to [Riot Games Privacy Notice](https://www.riotgames.com/en/privacy-notice).
2. **Local League Client (LCU) & Live Client Data API (`127.0.0.1`)** — local loopback communication on the user's own machine only; no data leaves the computer.
3. **OP.GG public champion data (`op.gg`)** — optional lookup of public champion builds, runes, and matchup win rates during Champ Select and Match Review. Subject to [OP.GG Privacy Policy](https://www.op.gg/policies/privacy).
4. **GitHub Releases (`github.com/drewku42/tact/releases`)** — checks `latest.json` for signed app updates and downloads an update only when the user clicks to install it. Subject to [GitHub Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

All configuration and match caches are stored locally on the user's device (`~/.config/lol-coach/` and `~/.cache/lol-coach/`).

## Uninstallation

Tact installs standard Windows Add/Remove Programs entries and can be cleanly uninstalled at any time via **Windows Settings → Apps → Installed apps → Tact → Uninstall**.
