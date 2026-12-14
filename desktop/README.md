# lol-coach Desktop (Tauri 2 + Rust)

A fast, lightweight native desktop companion for League of Legends built with **Tauri 2** and a **pure Rust** backend — no Electron/Chromium overhead and no Node.js runtime required for end users.

## What's included

- **Native OS webview + pure Rust backend** (~8–10 MB installer, ~35–50 MB RAM while League is open)
- **Live Champ Select Helper** — auto-detects Champ Select via the League Client (LCU), scores picks from *your* champion pool against enemy threats and team AP/AD balance, plus an offline Draft Simulator
- **1-Click Rune & Summoner Spell Import** — pushes OP.GG matchup/champion runes and spells straight into the League Client (respecting your Flash-on-D vs F preference)
- **Comp-Aware Build Pivots & "Challenger Earpiece" Pre-Game Plan** — flags enemy healing, armor-stacking tanks, pick CC, heavy AP, and dive threats with concrete item pivots + 1-click AI Challenger pre-game brief
- **Single-Monitor Transparent In-Game Overlay HUD** — powered by Riot's official Live Client Data API (`127.0.0.1:2999`) for live CS/min, lane & team item-gold diff, active focus progress, and timing-aware coaching nudges (`Ctrl+Shift+H` show/hide, `Ctrl+Shift+O` unlock drag / lock click-through; use Borderless video mode in League)
- **Shared config & cache** with the Claude Code plugin (`~/.config/lol-coach/config.json`, `plan.json`, and gzipped `~/.cache/lol-coach/` match/timeline cache)
- **In-app Settings & Onboarding** — enter/rotate your Riot API key, Riot ID, and server directly in the app (no terminal setup needed)
- **System tray & post-game notifications** — closes quietly to tray and notifies you with your match summary when a game finishes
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
