# lol-coach Desktop (Tauri 2 + Rust)

A fast, lightweight native desktop companion for League of Legends built with **Tauri 2** and a **pure Rust** backend — no Electron/Chromium overhead and no Node.js runtime required for end users.

## What's included

- **Native OS webview + pure Rust backend** (~12 MB installer, ~35–50 MB RAM while League is open)
- **Shared config & cache** with the Claude Code plugin (`~/.config/lol-coach/config.json`, `plan.json`, and gzipped `~/.cache/lol-coach/` match/timeline cache)
- **In-app Settings & Onboarding** — enter/rotate your Riot API key, Riot ID, and server directly in the app (no terminal setup needed)
- **Local League Client (LCU) watcher** — reads League's local lockfile on Windows & macOS to auto-detect your Riot ID/server, show live gameflow state, auto-refresh when a match finishes, and send native post-game desktop notifications
- **System tray mode** — closes quietly to tray while you play
- **Visual Game Review + Ward Cadence Inspector** — gold lead charts, Summoner's Rift death map, ward timeline & blind drought detection, OP.GG matchup build checks, and full scoreboards
- **Dual-mode AI Coach Chat** — uses your local Claude Code CLI login *or* an optional Anthropic API key directly in Settings

## Local Development

### Prerequisites
- Rust toolchain (`rustup.rs`)
- Tauri 2 CLI: `cargo install tauri-cli --version "^2"`
- On Linux: `libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev patchelf`

### Run tests
```bash
cargo test --manifest-path desktop/src-tauri/Cargo.toml
```

### Run in dev mode
```bash
cd desktop && cargo tauri dev
```

### Build native installer
```bash
cd desktop && cargo tauri build
```

Or trigger the **Desktop App Build & Tests** GitHub Actions workflow (`.github/workflows/desktop.yml`) to build Windows (`.msi`/`.exe`), macOS (`.dmg`), and Linux installers automatically.
