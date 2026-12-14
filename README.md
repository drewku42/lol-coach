# Tact

**Free, open-source, ad-free League of Legends companion & single-monitor HUD.**

- **Website & Downloads:** <https://drewku42.github.io/tact/>
- **Releases (Windows / macOS / Linux):** <https://github.com/drewku42/tact/releases>
- **License:** MIT ([`LICENSE`](LICENSE))

Tact is a lightweight native desktop companion (`desktop/`, Tauri 2 + pure Rust) alongside a local web dashboard and Claude Code MCP plugin (`server/`, `app/`, `skills/`).

## Desktop App (`desktop/`)

- **5-Factor Draft Pick Engine:** Auto-detects Champ Select via the League Client (LCU), combining Riot Champion Mastery v4, personal match history, OP.GG matchups, comp synergy, and AD/AP balance.
- **1-Click Rune & Summoner Spell Import:** Pushes OP.GG runes and spells directly into the League Client (respecting Flash on D or F).
- **Single-Monitor Transparent HUD Overlay:** Uses Riot's official local Live Client Data API (`127.0.0.1:2999`) for live CS/min, lane & team gold diffs, adaptive Next Buy build pivots, and active focus progress — zero memory reading, zero DirectX hooking, zero Overwolf.
- **Visual Match Review & Habits:** Gold lead curves, Summoner's Rift death maps, ward blind-window drought detection, and automated 3-focus rank goal scorecards.
- **Signed Auto-Updates:** Ed25519 minisign-verified updates via GitHub Releases (`latest.json`).

See [`desktop/README.md`](desktop/README.md) for local build and development instructions.

## Claude Code Plugin (`lol-coach`)

This repository also includes the original `lol-coach` plugin for [Claude Code](https://claude.com/claude-code), sharing `~/.config/lol-coach/` and `~/.cache/lol-coach/` with Tact.

- `/lol-coach:coach why do I keep losing lane as Ahri?`
- `/lol-coach:review` reviews your most recent game (or `last loss`, a champion, or a match id)
- `/lol-coach:habits 30 ranked_solo` reports on habits across your last 30 solo queue games

## Web app

A local dashboard and visual game review, with no AI required:

```bash
npm run setup
```

```bash
npm run app
```

Then open <http://localhost:4173>. It shows your rank goal, focuses and scorecards, a trend chart
per metric, and your recent games. Click a game for its review: gold lead through the game with
deaths and objectives marked, a map of where you died, automatically picked key moments, and your
runes, spells, skill order and items next to the most common ones for that matchup from OP.GG.

### Chat with the coach

The **Coach** button opens a chat panel. It runs the Claude Code command-line tool that is already
installed and logged in on your computer, with this plugin loaded, so it uses your own Claude
login (for example a Claude subscription) and needs no API key. The chat can only call the
plugin's Riot and OP.GG tools: it has no shell, file or web access. It knows which page you are on,
and when it sets a goal or focus the dashboard updates.

This is for personal use on your own machine. Anthropic does not allow apps to route other
people's requests through a subscription login, so a hosted or shared version would need to call
the Claude API with an API key instead. Chat messages count against your plan's usage limits; the
model defaults to Sonnet and can be changed with the `LOL_COACH_CHAT_MODEL` environment variable.

Champion, item, rune and summoner spell images are loaded from Riot's Data Dragon CDN.

The app only listens on your own machine. It uses the same key and settings as the plugin when you
configured them with the setup script.

## Install

Requires Claude Code and Node.js 18 or newer. No npm install needed.

```bash
claude plugin marketplace add drewku42/tact
```

```bash
claude plugin install lol-coach@lol-coach-marketplace
```

## Setup

You need your own Riot API key. Sign in at <https://developer.riotgames.com> with your Riot
account; the dashboard shows a free **development key** (starts with `RGAPI-`). Development keys
expire every 24 hours, so you regenerate one when you want a coaching session. To get a key that
does not expire, register a **Personal API Key** product on the same site.

Then enter the key, your Riot ID (`GameName#TAG`) and your server one of two ways:

- In Claude Code: `/plugin configure lol-coach@lol-coach-marketplace`, then `/reload-plugins`.
  The key is stored in your system credential store.
- In a terminal: `node server/setup.mjs` from the plugin folder. It saves to
  `~/.config/lol-coach/config.json` (readable only by you) and verifies the key. Use
  `node server/setup.mjs --key` to swap in a fresh key later. This file takes priority over the
  plugin settings and is picked up without restarting.

Do not paste your key into a chat. Run `/lol-coach:setup` any time for help.

## What Claude gets

The bundled MCP server (`server/`, plain Node, no dependencies) exposes these tools:

| Tool | What it returns |
| --- | --- |
| `get_player_profile` | Level, ranked tier/LP/win rate, top champion masteries |
| `get_match_history` | Recent games summarized from your point of view |
| `get_match_detail` | One game: your stats, runes and summoner spells, lane opponent comparison, both scoreboards, objectives |
| `get_match_timeline` | One game minute by minute: CS/gold/XP diffs at 5/10/15/20, every death (when, who, where), objectives, shop visits, warding |
| `analyze_habits` | Patterns over 5-40 games: wins vs losses, per champion and role, laning, lead conversion, death patterns, game length, sessions and tilt |
| `get_coaching_plan` | Rank goal progress, active focuses with per-game scorecards, suggested focuses |
| `set_rank_goal`, `set_focus`, `update_focus` | Manage the plan |
| `get_live_game` | Whether you are in a game now and the two rosters |
| `get_setup_status` | Whether the key works (never returns the key) |

Every tool defaults to your configured account and accepts `riot_id` and `platform` to look at any
other player, so you can scout a friend or a duo partner.

The plugin also bundles [OP.GG's MCP server](https://github.com/opgginc/opgg-mcp) (`opgg`), which
needs no key. The coach uses it for champion win, pick and ban rates, standard items, runes and
skill order by rank tier, lane matchup guides and tier lists. It is a free third-party service
run by OP.GG; if it is unreachable the coach still works from your Riot data.

Match data is cached on disk (matches never change), which keeps repeat analysis fast and inside
the development key rate limits (20 requests per second and 100 per 2 minutes, per routing value). If a large first-time request hits
the limit, the tool returns what it has and says to call again.

## Limits worth knowing

- The Riot API has no replay data: no cooldowns, health bars or exact fight positioning. Death
  "kinds" and map zones are heuristics from event positions and assist counts. The coach gives
  timestamps so you can check the replay yourself.
- Each user brings their own key. Serving many users from one key requires a Riot Production key
  and a hosted service, which this plugin deliberately avoids.

## Setting up with an agent

If you open this repository in Claude Code, ask it to "install lol-coach" (or run `/install`). The
project skill in `.claude/skills/install` walks through the checks, the plugin install, the key
setup and starting the app. `npm run check` reports whether your key is working without showing
it.

## Development

```bash
npm test
```

```bash
claude --plugin-dir .
```

```bash
claude plugin validate .
```

Tests run against synthetic match data with a fake `fetch`; no key or network needed.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

- **Policy & Privacy:** See [`CODE_SIGNING_POLICY.md`](CODE_SIGNING_POLICY.md) (and <https://drewku42.github.io/tact/code-signing-policy.html>).
- **Committers and reviewers:** [`@drewku42`](https://github.com/drewku42)
- **Approvers:** [`@drewku42`](https://github.com/drewku42)
- **Privacy:** This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it.

## Legal

Tact isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games, and all associated properties are trademarks or registered trademarks of Riot Games, Inc.

MIT licensed.
