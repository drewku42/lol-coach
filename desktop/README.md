# Tact Desktop (Tauri 2 + Rust)

**Tact** is a fast, free, ad-free native League of Legends companion built with **Tauri 2** and a **pure Rust** backend — no Overwolf, no Electron/Chromium overhead, and 100% deterministic (zero LLM costs).

## What's included in v0.6

- **Native OS webview + pure Rust backend** (~8–10 MB installer, ~35–50 MB RAM while League is open)
- **5-Factor Draft Pick Engine** — auto-detects Champ Select via the League Client (LCU), combines Riot Champion Mastery v4 + Bayesian-shrunk personal WR/GD@15 + parallel OP.GG matchup counters + bot-lane/comp synergy + AD/AP balance + blind-pick safety into a calibrated **Predicted Win %** with itemized `+X.X%` factor chips
- **1-Click Rune & Summoner Spell Import** — pushes OP.GG runes and spells straight into the League Client (respecting your Flash-on-D vs F preference)
- **Archetype-Aware Comp Build Pivots** — flags enemy healing, armor-stacking tanks, pick CC, heavy AP, and dive threats with clean Last Whisper exclusivity (never recommending both LDR and Mortal Reminder) and archetype-aware pivots (Crit vs On-Hit ADCs, AP, Bruisers)
- **Single-Monitor Transparent In-Game HUD Overlay + Live Next Buy Adapter** — powered by Riot's official Live Client Data API (`127.0.0.1:2999`) for live CS/min, lane & team item-gold diff, real-time **Next Buy** build pivots based on who is actually fed or stacking armor (clearing once purchased), active focus progress, and timing cues (`Ctrl+Shift+H` show/hide, `Ctrl+Shift+O` unlock drag / lock click-through; use Borderless video mode in League), plus a **3-Scenario Mock Switcher** for instant testing
- **Visual Game Review + Ward Cadence Inspector** — gold lead charts, Summoner's Rift death map, ward timeline & blind drought detection, OP.GG matchup build checks, and full scoreboards
- **Signed Auto-Updates** — checks GitHub Releases (`latest.json`) automatically with Ed25519 signature verification and 1-click install & restart
- **System tray & post-game notifications** — closes quietly to tray and notifies you with your match summary when a game finishes

## Local Development

### Prerequisites
- Rust toolchain (`rustup.rs`)
- Tauri 2 CLI: `cargo install tauri-cli --version "^2"`
- On Linux: `libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev patchelf`

### Run tests
```bash
cargo test --manifest-path desktop/src-tauri/Cargo.toml
```

### Run in dev mode (hot-reload UI + instant Rust rebuilds)
```bash
cd desktop && cargo tauri dev
```

### Build native installer
```bash
cd desktop && cargo tauri build
```

### Cut a signed release (triggers auto-updates)
```bash
git tag v0.6.0 && git push origin v0.6.0
```
GitHub Actions (`.github/workflows/desktop.yml`) runs all tests, signs installers with `TAURI_SIGNING_PRIVATE_KEY`, publishes Windows (`.msi`/`.exe`), macOS Universal (`.dmg`), and Linux (`.AppImage`/`.deb`) bundles plus `latest.json` to GitHub Releases.

---

*Tact isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.*
