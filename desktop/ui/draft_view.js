// Tact — Single-Window 5v5 Draft Board & Matchup Matrix View
// Shared by the live Tauri app (app.js) and draft-storybook.html for pixel-accurate visual testing.

export const ROLES = ['top', 'jungle', 'mid', 'adc', 'support'];
const ROLE_LABELS = { top: 'TOP', jungle: 'JGL', mid: 'MID', adc: 'ADC', support: 'SUP' };
const ROLE_GLYPHS = { top: '◸', jungle: '❖', mid: '◈', adc: '⌖', support: '✚' };

const esc = (s) =>
  String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

function scoreTier(score) {
  if (score === null || score === undefined) return 'neutral';
  if (score >= 3.4) return 'high';
  if (score >= 2.2) return 'mid';
  return 'low';
}

function fmtMastery(pts) {
  if (!pts) return '–';
  if (pts >= 1_000_000) return `${(pts / 1_000_000).toFixed(1)}m`;
  if (pts >= 1_000) return `${Math.round(pts / 1_000)}k`;
  return String(pts);
}

function fmtDelta(d) {
  return `${d > 0 ? '+' : ''}${Number(d).toFixed(1)}%`;
}

export function createEmptySlots() {
  return ROLES.map((role) => ({ role, champion: '', locked: false }));
}

export function createDemoDraftState() {
  return {
    role: 'adc',
    myChampion: 'Lucian',
    enemyLaner: 'Smolder',
    allySlots: [
      { role: 'top', champion: 'Yorick', locked: true },
      { role: 'jungle', champion: 'Viego', locked: true },
      { role: 'mid', champion: 'Yone', locked: true },
      { role: 'adc', champion: 'Lucian', locked: true },
      { role: 'support', champion: 'Nami', locked: true },
    ],
    enemySlots: [
      { role: 'top', champion: 'Aatrox', locked: true },
      { role: 'jungle', champion: 'Amumu', locked: true },
      { role: 'mid', champion: 'Malzahar', locked: true },
      { role: 'adc', champion: 'Smolder', locked: true },
      { role: 'support', champion: 'Soraka', locked: true },
    ],
    myBans: ['Caitlyn', 'Draven', 'Blitzcrank', 'Thresh', 'Nautilus'],
    enemyBans: ['Zed', 'Yasuo', 'Darius', 'Kayn', 'Lulu'],
    liveActive: false,
  };
}

/**
 * Normalize an LCU `get_champ_select` payload into structured 5-slot Blue/Red arrays.
 */
export function applyLcuChampSelect(state, cs) {
  state.liveActive = Boolean(cs?.active);
  if (!cs?.active) return;

  state.role = cs.myRole || state.role || 'adc';
  if (cs.myChampion) state.myChampion = cs.myChampion;
  if (cs.enemyLaner) state.enemyLaner = cs.enemyLaner;

  const mapTeam = (arr) => {
    const byRole = new Map();
    const extras = [];
    for (const s of arr || []) {
      const r = (s.role || '').toLowerCase();
      const item = { role: r, champion: s.champion || '', locked: Boolean(s.locked), isLocal: Boolean(s.isLocal) };
      if (ROLES.includes(r) && !byRole.has(r)) byRole.set(r, item);
      else extras.push(item);
    }
    return ROLES.map((r) => {
      if (byRole.has(r)) return byRole.get(r);
      const ex = extras.shift();
      return ex ? { ...ex, role: r } : { role: r, champion: '', locked: false, isLocal: false };
    });
  };

  state.allySlots = mapTeam(cs.myTeam);
  state.enemySlots = mapTeam(cs.theirTeam);
  state.myBans = (cs.myTeamBans || []).slice(0, 5);
  state.enemyBans = (cs.theirTeamBans || []).slice(0, 5);
  if (!state.myBans.length && !state.enemyBans.length && Array.isArray(cs.bans)) {
    state.myBans = cs.bans.slice(0, 5);
    state.enemyBans = cs.bans.slice(5, 10);
  }
}

export function buildAnalyzeInput(state) {
  const mySlot = (state.allySlots || []).find((s) => s.role === state.role);
  const oppSlot = (state.enemySlots || []).find((s) => s.role === state.role);
  const myChampion = (state.myChampion || mySlot?.champion || '').trim() || null;
  const enemyLaner = (state.enemyLaner || oppSlot?.champion || '').trim() || null;

  const allies = (state.allySlots || []).map((s) => s.champion).filter(Boolean);
  if (myChampion && !allies.some((a) => a.toLowerCase() === myChampion.toLowerCase())) allies.push(myChampion);
  const enemies = (state.enemySlots || []).map((s) => s.champion).filter(Boolean);
  if (enemyLaner && !enemies.some((e) => e.toLowerCase() === enemyLaner.toLowerCase())) enemies.push(enemyLaner);
  const bans = [...(state.myBans || []), ...(state.enemyBans || [])].filter(Boolean);

  return {
    myRole: state.role || 'adc',
    myChampion,
    enemyLaner,
    allies,
    enemies,
    bans,
    allySlots: (state.allySlots || []).map((s) => ({
      role: s.role,
      champion: s.champion || null,
      locked: Boolean(s.locked),
    })),
    enemySlots: (state.enemySlots || []).map((s) => ({
      role: s.role,
      champion: s.champion || null,
      locked: Boolean(s.locked),
    })),
  };
}

function champAvatar(iconFn, name, size, extraClass = '') {
  if (!name) {
    return `<span class="db-avatar empty ${extraClass}" style="width:${size}px;height:${size}px">?</span>`;
  }
  const img = iconFn('champion', name, size);
  if (img) {
    return `<span class="db-avatar ${extraClass}" style="width:${size}px;height:${size}px">${img}</span>`;
  }
  const abbr = esc(name.slice(0, 2).toUpperCase());
  return `<span class="db-avatar fallback ${extraClass}" style="width:${size}px;height:${size}px" title="${esc(name)}">${abbr}</span>`;
}

function renderBanStrip(bans, side, iconFn) {
  const slots = [];
  for (let i = 0; i < 5; i++) {
    const name = bans[i] || '';
    slots.push(`
      <button type="button" class="db-ban-slot ${name ? 'filled' : ''}" data-slot-kind="ban-${side}" data-slot-idx="${i}" title="${name ? `Banned: ${esc(name)} (click to change)` : 'Click to set ban'}">
        ${name ? champAvatar(iconFn, name, 24, 'ban-img') : '<span class="db-ban-empty">×</span>'}
      </button>
    `);
  }
  return `<div class="db-bans ${side}">${slots.join('')}</div>`;
}

function renderTeamStrip(slots, side, myRole, iconFn) {
  return `<div class="db-team ${side}">${slots
    .map((s, idx) => {
      const isHighlight = s.role === myRole;
      const cls = [
        'db-pick-slot',
        side,
        s.champion ? 'filled' : 'blind',
        isHighlight ? (side === 'ally' ? 'is-me' : 'is-opp') : '',
      ]
        .filter(Boolean)
        .join(' ');
      const title = s.champion
        ? `${ROLE_LABELS[s.role]}: ${s.champion} (click to edit)`
        : `${ROLE_LABELS[s.role]}: Blind / unpicked (click to set)`;
      return `
        <button type="button" class="${cls}" data-slot-kind="${side}" data-slot-idx="${idx}" title="${esc(title)}">
          ${s.champion ? champAvatar(iconFn, s.champion, 36) : `<span class="db-role-placeholder">${ROLE_GLYPHS[s.role] || '•'}</span>`}
          <span class="db-slot-role">${ROLE_LABELS[s.role] || ''}</span>
        </button>
      `;
    })
    .join('')}</div>`;
}

function renderMatrixPair(iconFn, activeChamp, targetChamp, role, side, blind) {
  const ringCls = side === 'ally' ? 'ring-blue' : 'ring-red';
  return `
    <div class="db-pair ${side}">
      <div class="db-pair-me">${champAvatar(iconFn, activeChamp, 24, 'round')}</div>
      <div class="db-pair-target ${ringCls} ${blind ? 'is-blind' : ''}">
        ${targetChamp ? champAvatar(iconFn, targetChamp, 34, 'round') : `<span class="db-blind-ic">${ROLE_GLYPHS[role] || '?'}</span>`}
        ${blind ? '<span class="db-blind-star" title="Blind pick — using role average">*</span>' : ''}
        <span class="db-pair-role">${ROLE_LABELS[role] || ''}</span>
      </div>
    </div>
  `;
}

function renderRuneRow(iconFn, runes) {
  if (!runes) return '';
  const primNames = [runes.keystone, ...(runes.primary || [])].filter(Boolean);
  const secNames = (runes.secondary || []).filter(Boolean);
  const chip = (name, isKeystone = false) => {
    const ic = iconFn('rune', name, isKeystone ? 26 : 20);
    return ic
      ? `<span class="db-rune-ic ${isKeystone ? 'keystone' : ''}" title="${esc(name)}">${ic}</span>`
      : `<span class="db-rune-chip ${isKeystone ? 'keystone' : ''}">${esc(name)}</span>`;
  };
  return `
    <div class="db-runes-block">
      <div class="db-rune-line">
        <span class="db-tree-lbl">${esc((runes.primaryTree || 'Primary').slice(0, 4).toUpperCase())}</span>
        ${primNames.map((n, i) => chip(n, i === 0)).join('')}
      </div>
      ${secNames.length ? `
        <div class="db-rune-line">
          <span class="db-tree-lbl">${esc((runes.secondaryTree || 'Sub').slice(0, 4).toUpperCase())}</span>
          ${secNames.map((n) => chip(n, false)).join('')}
        </div>
      ` : ''}
    </div>
  `;
}

/**
 * Renders the complete single-window Draft Board inside `container`.
 */
export function renderDraftBoard(container, {
  state,
  analysis,
  loading = false,
  error = null,
  focusMode = false,
  activeLeftTab = 'builds',
  flashKey = 'F',
  championList = [],
  iconFn,
  callbacks = {},
}) {
  const allySlots = state.allySlots?.length === 5 ? state.allySlots : createEmptySlots();
  const enemySlots = state.enemySlots?.length === 5 ? state.enemySlots : createEmptySlots();
  const myBans = state.myBans || [];
  const enemyBans = state.enemyBans || [];

  const allPickedCount = [...allySlots, ...enemySlots].filter((s) => s.champion).length;
  const statusPill = state.liveActive
    ? allPickedCount >= 10
      ? '<span class="db-status live"><span class="db-dot"></span>Live · Ready</span>'
      : '<span class="db-status waiting"><span class="db-dot"></span>Live · Picking</span>'
    : '<span class="db-status sim"><span class="db-dot"></span>Simulator</span>';

  const summary = analysis?.selectedSummary || {};
  const activeChamp = summary.champion || analysis?.activeChampion || state.myChampion || '';
  const matrix = analysis?.matchupMatrix || [];
  const recs = analysis?.recommendations || [];
  const opgg = analysis?.opgg || null;
  const runes = opgg?.runes || null;
  const spells = opgg?.summonerSpells || null;
  const spellIds = opgg?.summonerSpellIds || null;
  const coreBuilds = opgg?.coreBuilds || [];
  const coreItems = coreBuilds[0]?.items || [];
  const altCore = coreBuilds[1]?.items || [];
  const threats = analysis?.enemyThreats || [];
  const pivots = analysis?.situationalPivots || [];
  const tp = analysis?.teamProfile || {};
  const gp = analysis?.gamePlan || {};

  const adPct = Number.isFinite(summary.adRatioPct) ? summary.adRatioPct : 50;
  const apPct = Math.max(0, Math.round((100 - adPct) * 10) / 10);
  const adWarn = adPct >= 80 || adPct <= 20;

  const overallTier = scoreTier(summary.overallScore);
  const laneTier = scoreTier(summary.laningScore);
  const synTier = scoreTier(summary.synergyAvg);
  const ctrTier = scoreTier(summary.counterAvg);
  const earlyTier = scoreTier(summary.earlyStrength);

  container.innerHTML = `
    <div class="db-shell">
      <header class="db-header">
        <div class="db-head-left">
          <button type="button" class="db-icon-btn ${focusMode ? 'active' : ''}" id="db-toggle-focus" title="${focusMode ? 'Show navigation sidebar' : 'Expand full-width Draft Focus mode'}">
            <span class="db-brand-tri">▲</span>
            <span>${focusMode ? 'Menu' : 'Focus'}</span>
          </button>
          ${statusPill}
        </div>

        <div class="db-board-strip">
          ${renderBanStrip(myBans, 'ally', iconFn)}
          ${renderTeamStrip(allySlots, 'ally', state.role, iconFn)}
          <span class="db-vs">VS</span>
          ${renderTeamStrip(enemySlots, 'enemy', state.role, iconFn)}
          ${renderBanStrip(enemyBans, 'enemy', iconFn)}
        </div>

        <div class="db-head-right">
          <select id="db-role-select" class="db-role-sel" title="Your assigned role">
            ${ROLES.map((r) => `<option value="${r}" ${state.role === r ? 'selected' : ''}>${ROLE_LABELS[r]}</option>`).join('')}
          </select>
          <button type="button" class="db-mini-btn" id="db-sync-btn" title="Sync live Champ Select from League Client">Sync</button>
          <button type="button" class="db-mini-btn" id="db-demo-btn" title="Load a sample 5v5 draft">Demo</button>
          <button type="button" class="db-mini-btn ghost" id="db-clear-btn" title="Clear simulator slots">Clear</button>
        </div>
      </header>

      ${error ? `<div class="db-alert error">${esc(error)}</div>` : ''}

      <div class="db-grid ${loading ? 'is-loading' : ''}">
        <!-- COLUMN 1: Active Champion Summary + Runes / Builds / 1-Click Import -->
        <aside class="db-col db-col-left">
          <div class="db-panel db-champ-head">
            ${champAvatar(iconFn, activeChamp, 38, 'round')}
            <div class="db-champ-meta">
              <div class="db-champ-name">${esc(activeChamp || 'Select a Champion')}</div>
              <div class="db-champ-sub">
                ${ROLE_LABELS[state.role] || 'ADC'}
                ${!state.myChampion && activeChamp ? ' · <span class="db-tag-gold">Top Pick Preview</span>' : ''}
                ${state.enemyLaner ? ` · vs <b>${esc(state.enemyLaner)}</b>` : ' · Blind'}
              </div>
            </div>
            <button type="button" class="db-mini-btn" data-slot-kind="ally" data-slot-idx="${ROLES.indexOf(state.role)}" title="Change your champion">Swap</button>
          </div>

          <div class="db-hero-pair">
            <div class="db-hero-tile tier-${overallTier}">
              <div class="db-hero-top"><span>Overall Score</span><span class="db-hero-ic">▲</span></div>
              <div class="db-hero-val">
                <strong class="score-${overallTier}">${summary.overallScore != null ? summary.overallScore.toFixed(1) : '–'}</strong>
                <span class="db-hero-sub">${summary.predictedWinRate != null ? `${summary.predictedWinRate.toFixed(1)}% pred` : ''}</span>
              </div>
            </div>
            <div class="db-hero-tile tier-${laneTier}">
              <div class="db-hero-top"><span>Laning Score</span><span class="db-hero-ic">${ROLE_GLYPHS[state.role] || '◈'}</span></div>
              <div class="db-hero-val">
                <strong class="score-${laneTier}">${summary.laningScore != null ? summary.laningScore.toFixed(1) : '–'}</strong>
                <span class="db-hero-sub">${state.enemyLaner ? `vs ${esc(state.enemyLaner)}` : 'Blind safe'}</span>
              </div>
            </div>
          </div>

          <div class="db-panel db-stats-grid">
            <div class="db-stat">
              <span class="db-stat-k">Mastery</span>
              <span class="db-stat-v score-mid">${fmtMastery(summary.masteryPoints)}${summary.masteryLevel ? ` <small>Lv${summary.masteryLevel}</small>` : ''}</span>
            </div>
            <div class="db-stat">
              <span class="db-stat-k">Your WR%</span>
              <span class="db-stat-v ${summary.personalWr >= 52 ? 'score-high' : summary.personalWr != null ? 'score-mid' : ''}">${summary.personalWr != null ? `${summary.personalWr.toFixed(1)}%` : '–'}${summary.personalGames ? ` <small>(${summary.personalGames}g)</small>` : ''}</span>
            </div>
            <div class="db-stat">
              <span class="db-stat-k">Synergy Avg</span>
              <span class="db-stat-v score-${synTier}">${summary.synergyAvg != null ? summary.synergyAvg.toFixed(1) : '–'}</span>
            </div>
            <div class="db-stat">
              <span class="db-stat-k">Counter Avg</span>
              <span class="db-stat-v score-${ctrTier}">${summary.counterAvg != null ? summary.counterAvg.toFixed(1) : '–'}</span>
            </div>
          </div>

          <div class="db-panel db-comp-meter">
            <div class="db-meter-row">
              <span class="db-stat-k">Team AD Ratio</span>
              <span class="db-stat-v ${adWarn ? 'score-low' : 'score-mid'}">${adPct.toFixed(0)}% AD / ${apPct.toFixed(0)}% AP</span>
            </div>
            <div class="db-split-bar" title="AD vs AP damage split across your team">
              <div class="db-split-ad" style="width:${Math.max(4, Math.min(96, adPct))}%"></div>
              <div class="db-split-ap" style="width:${Math.max(4, Math.min(96, apPct))}%"></div>
            </div>
            <div class="db-meter-row" style="margin-top:8px">
              <span class="db-stat-k">Early Strength Advantage</span>
              <span class="db-stat-v score-${earlyTier}">${summary.earlyStrength != null ? summary.earlyStrength.toFixed(1) : '–'}</span>
            </div>
          </div>

          <div class="db-panel db-builds-panel">
            <div class="db-tabs">
              <button type="button" class="db-tab ${activeLeftTab === 'builds' ? 'active' : ''}" data-left-tab="builds">Builds &amp; Import</button>
              <button type="button" class="db-tab ${activeLeftTab === 'focuses' ? 'active' : ''}" data-left-tab="focuses">Active Focuses</button>
            </div>

            ${activeLeftTab === 'builds' ? `
              <div class="db-tab-body">
                ${opgg && activeChamp ? `
                  <div class="db-build-card active">
                    <div class="db-build-strip">
                      ${renderRuneRow(iconFn, runes)}
                      <div class="db-spells-col">
                        ${(spells || []).slice(0, 2).map((sp) => iconFn('spell', sp, 22) || `<span class="db-rune-chip">${esc(sp)}</span>`).join('')}
                      </div>
                    </div>
                    ${coreItems.length ? `
                      <div class="db-items-row">
                        <span class="db-items-lbl">Core</span>
                        ${coreItems.map((it) => iconFn('item', it, 24) || `<span class="db-rune-chip">${esc(it)}</span>`).join('<span class="db-arr">›</span>')}
                      </div>
                    ` : ''}
                    ${altCore.length ? `
                      <div class="db-items-row alt">
                        <span class="db-items-lbl">Alt</span>
                        ${altCore.map((it) => iconFn('item', it, 20) || `<span class="db-rune-chip">${esc(it)}</span>`).join('<span class="db-arr">›</span>')}
                      </div>
                    ` : ''}
                    ${opgg.skillOrder ? `<div class="db-skill-row"><span>Skill order</span><code>${esc(opgg.skillOrder.slice(0, 15))}</code></div>` : ''}
                  </div>
                  <div class="db-import-actions">
                    <button type="button" id="db-import-runes" class="db-btn-primary" ${runes ? '' : 'disabled'}>Import Runes</button>
                    <button type="button" id="db-import-spells" class="db-btn-secondary" ${(spellIds || spells) ? '' : 'disabled'}>Spells (${esc(flashKey)}-Flash)</button>
                  </div>
                  <div id="db-import-status" class="db-import-status"></div>
                ` : `<div class="db-empty-note">${loading ? 'Loading OP.GG runes &amp; core build…' : 'Click any portrait slot above (or pick a recommendation) to load OP.GG runes, items, and 1-click League import.'}</div>`}
              </div>
            ` : `
              <div class="db-tab-body db-plan-body">
                ${(gp.focusReminders || []).length
                  ? gp.focusReminders.map((x) => `<div class="db-plan-item"><h4>Active Focus</h4><p>${esc(x)}</p></div>`).join('')
                  : '<div class="db-empty-note">No active coaching focuses yet. Add one in Habits &amp; Macro to track it here and in your live HUD.</div>'}
              </div>
            `}
          </div>
        </aside>

        <!-- COLUMN 2: 5v5 Synergy & Counter Matrix + Pre-Game Matchup Plan (Center) -->
        <section class="db-col db-col-center">
          <div class="db-panel db-matrix-panel">
            <div class="db-matrix-title">Matchups</div>
            <div class="db-matrix-head">
              <div class="db-mh-cell">
                <span class="db-mh-label">Synergy Average</span>
                <strong class="db-mh-val score-${synTier}">${summary.synergyAvg != null ? summary.synergyAvg.toFixed(1) : '–'}</strong>
              </div>
              <div class="db-mh-cell">
                <span class="db-mh-label">Counter Average</span>
                <strong class="db-mh-val score-${ctrTier}">${summary.counterAvg != null ? summary.counterAvg.toFixed(1) : '–'}</strong>
              </div>
            </div>

            <div class="db-matrix-rows">
              ${(matrix.length ? matrix : ROLES.map((r) => ({
                role: r,
                ally: { champion: null, isMe: r === state.role, blind: true, score: r === state.role ? null : 2.5, tag: r === state.role ? 'Your pick' : 'Blind avg' },
                enemy: { champion: null, isLaneOpp: r === state.role, blind: true, score: 2.5, tag: 'Blind avg' },
              }))).map((row, idx) => {
                const isLane = row.role === state.role;
                const aScore = row.ally?.score;
                const eScore = row.enemy?.score;
                return `
                  <div class="db-matrix-row ${isLane ? 'is-my-lane' : ''}">
                    <div class="db-m-cell ally" data-slot-kind="ally" data-slot-idx="${idx}" title="Click to set ally ${ROLE_LABELS[row.role]}">
                      ${renderMatrixPair(iconFn, activeChamp, row.ally?.champion, row.role, 'ally', Boolean(row.ally?.blind))}
                      <div class="db-m-info">
                        <span class="db-m-name">${esc(row.ally?.champion || `${ROLE_LABELS[row.role]} Blind`)}</span>
                        <span class="db-m-tag">${esc(row.ally?.tag || '')}</span>
                      </div>
                      <span class="db-m-score score-${scoreTier(aScore)}">${aScore != null ? aScore.toFixed(1) : '–'}</span>
                    </div>

                    <div class="db-m-cell enemy" data-slot-kind="enemy" data-slot-idx="${idx}" title="Click to set enemy ${ROLE_LABELS[row.role]}">
                      <span class="db-m-score score-${scoreTier(eScore)}">${eScore != null ? eScore.toFixed(1) : '–'}</span>
                      <div class="db-m-info right">
                        <span class="db-m-name">${esc(row.enemy?.champion || `${ROLE_LABELS[row.role]} Blind`)}</span>
                        <span class="db-m-tag">${esc(row.enemy?.tag || '')}</span>
                      </div>
                      ${renderMatrixPair(iconFn, activeChamp, row.enemy?.champion, row.role, 'enemy', Boolean(row.enemy?.blind))}
                    </div>
                  </div>
                `;
              }).join('')}
            </div>

            <div class="db-matrix-foot">
              <span class="db-star-note">*</span> Blind picks use role &amp; comp averages until revealed. Click any row or portrait to swap.
            </div>
          </div>

          <!-- Pre-Game Matchup Plan directly beneath the Matrix so the Center column stays balanced -->
          <div class="db-panel db-plan-panel">
            <div class="db-sec-head">
              <h3>Pre-Game Matchup Plan</h3>
              <span class="db-sec-sub">${activeChamp ? `${esc(activeChamp)}${state.enemyLaner ? ` vs ${esc(state.enemyLaner)}` : ''}` : 'Deterministic Brief'}</span>
            </div>
            <div class="db-plan-grid">
              <div class="db-plan-card">
                <h4>Early (Lv 1–6)</h4>
                <p>${esc(gp.early || 'Select champions above to generate your Lv 1–6 wave and trade plan.')}</p>
              </div>
              <div class="db-plan-card">
                <h4>Mid (14–25m)</h4>
                <p>${esc(gp.mid || 'Rotate mid after bot tower, swap to Farsight, and protect bounties.')}</p>
              </div>
              <div class="db-plan-card highlight">
                <h4>Win Condition</h4>
                <p>${esc(gp.winCondition || 'Convert early leads around objective timers.')}</p>
              </div>
            </div>
          </div>
        </section>

        <!-- COLUMN 3: 5-Factor Pool Picks + Comp Pivots (Zero ads, 100% value!) -->
        <aside class="db-col db-col-right">
          <div class="db-panel db-recs-panel">
            <div class="db-sec-head">
              <h3>Your Top Picks · ${ROLE_LABELS[state.role] || 'ADC'}</h3>
              <span class="db-sec-sub">5-Factor Engine</span>
            </div>
            ${recs.length ? `<div class="db-rec-list">${recs.map((rec, i) => {
              const isSelected = activeChamp && rec.champion.toLowerCase() === activeChamp.toLowerCase();
              const wr = rec.predictedWinRate;
              const wrCls = wr >= 52.5 ? 'score-high' : wr <= 48.5 ? 'score-low' : 'score-mid';
              return `
                <button type="button" class="db-rec-row ${i === 0 ? 'rank-1' : ''} ${isSelected ? 'selected' : ''}" data-pick-champ="${esc(rec.champion)}">
                  <div class="db-rec-top">
                    <span class="db-rec-rank">#${i + 1}</span>
                    ${champAvatar(iconFn, rec.champion, 26, 'round')}
                    <div class="db-rec-id">
                      <strong>${esc(rec.champion)}</strong>
                      <span class="db-rec-meta">${rec.games ? `${rec.winRate}% (${rec.games}g)` : rec.masteryPoints ? `${fmtMastery(rec.masteryPoints)} pts` : 'Pool pick'}</span>
                    </div>
                    <span class="db-rec-wr ${wrCls}">${wr != null ? `${Number(wr).toFixed(1)}%` : '–'}</span>
                  </div>
                  ${(rec.factors || []).length ? `
                    <div class="db-rec-factors">
                      ${rec.factors.slice(0, 3).map((f) => `<span class="db-fchip ${f.delta > 0 ? 'pos' : f.delta < 0 ? 'neg' : ''}">${fmtDelta(f.delta)} ${esc(f.label)}</span>`).join('')}
                    </div>
                  ` : ''}
                </button>
              `;
            }).join('')}</div>` : '<div class="db-empty-note">Sync your Dashboard match history to score picks from your own champion pool &amp; mastery.</div>'}
          </div>

          <div class="db-panel db-pivots-panel">
            <div class="db-sec-head">
              <h3>Comp Threats &amp; Build Pivots</h3>
              <span class="db-sec-sub">${tp.ad ?? 0} AD · ${tp.ap ?? 0} AP · ${tp.tanks ?? 0} Tank</span>
            </div>
            ${threats.length ? `
              <div class="db-threat-row">
                ${threats.map((t) => `<span class="db-threat-pill ${esc(t.severity)}" title="${esc((t.champions || []).join(', '))}">${esc(t.label)}</span>`).join('')}
              </div>
            ` : ''}
            ${(tp.warnings || []).map((w) => `<div class="db-pivot warn"><b>Comp Warning:</b> ${esc(w)}</div>`).join('')}
            ${pivots.length ? pivots.slice(0, 3).map((p) => `
              <div class="db-pivot ${esc(p.priority)}">
                <div class="db-pivot-head"><b>${esc(p.category)}</b><span>${esc(p.item)}</span></div>
                <div class="db-pivot-body">${esc(p.reason)}</div>
              </div>
            `).join('') : '<div class="db-empty-note">Add enemy champions to reveal anti-heal, armor pen, QSS/Cleanse, and MR build pivots.</div>'}
          </div>
        </aside>
      </div>

      <!-- Lightweight Inline Champion Slot Picker Popover -->
      <div id="db-picker" class="db-picker" hidden>
        <div class="db-picker-card">
          <div class="db-picker-head">
            <strong id="db-picker-title">Pick Champion</strong>
            <input id="db-picker-search" type="text" placeholder="Type champion name…" autocomplete="off" />
            <button type="button" id="db-picker-clear" class="db-mini-btn ghost">Clear Slot</button>
            <button type="button" id="db-picker-close" class="db-mini-btn">✕</button>
          </div>
          <div id="db-picker-grid" class="db-picker-grid"></div>
        </div>
      </div>
    </div>
  `;

  // Wire event handlers
  const bindClick = (id, fn) => {
    const el = container.querySelector(`#${id}`);
    if (el && fn) el.onclick = fn;
  };
  bindClick('db-toggle-focus', () => callbacks.onToggleFocus?.());
  bindClick('db-sync-btn', () => callbacks.onSyncLcu?.());
  bindClick('db-demo-btn', () => callbacks.onLoadDemo?.());
  bindClick('db-clear-btn', () => callbacks.onClear?.());

  const roleSel = container.querySelector('#db-role-select');
  if (roleSel) {
    roleSel.onchange = () => callbacks.onRoleChange?.(roleSel.value);
  }

  container.querySelectorAll('[data-left-tab]').forEach((btn) => {
    btn.onclick = () => callbacks.onLeftTabChange?.(btn.dataset.leftTab);
  });

  container.querySelectorAll('[data-pick-champ]').forEach((btn) => {
    btn.onclick = () => callbacks.onPickRecommendation?.(btn.dataset.pickChamp);
  });

  bindClick('db-import-runes', () => callbacks.onImportRunes?.(activeChamp, runes, container.querySelector('#db-import-status')));
  bindClick('db-import-spells', () => callbacks.onImportSpells?.(spellIds, spells, container.querySelector('#db-import-status')));

  // Inline champion slot picker popover
  const picker = container.querySelector('#db-picker');
  const pickerTitle = container.querySelector('#db-picker-title');
  const pickerSearch = container.querySelector('#db-picker-search');
  const pickerGrid = container.querySelector('#db-picker-grid');
  const pickerClear = container.querySelector('#db-picker-clear');
  const pickerClose = container.querySelector('#db-picker-close');
  let activeSlot = null;

  const fallbackChamps = [
    'Aatrox', 'Ahri', 'Amumu', 'Ashe', 'Blitzcrank', 'Caitlyn', 'Darius', 'Draven', 'Ezreal', 'Garen',
    'Jhin', 'Jinx', "Kai'Sa", 'Leona', 'Lucian', 'Lulu', 'Lux', 'Malzahar', 'Miss Fortune', 'Morgana',
    'Nami', 'Nautilus', 'Ornn', 'Sivir', 'Smolder', 'Soraka', 'Thresh', 'Tristana', 'Twitch', 'Varus',
    'Vayne', 'Viego', 'Xayah', 'Yasuo', 'Yone', 'Yorick', 'Zed',
  ];
  const allChamps = (championList && championList.length ? championList : fallbackChamps).slice().sort();

  const renderPickerList = (query = '') => {
    const q = query.trim().toLowerCase();
    const matches = q ? allChamps.filter((c) => c.toLowerCase().includes(q)) : allChamps;
    pickerGrid.innerHTML = matches
      .slice(0, 72)
      .map(
        (c) => `
          <button type="button" class="db-pick-opt" data-choose-champ="${esc(c)}">
            ${champAvatar(iconFn, c, 28, 'round')}
            <span>${esc(c)}</span>
          </button>
        `
      )
      .join('') || '<div class="db-empty-note">No matching champions</div>';

    pickerGrid.querySelectorAll('[data-choose-champ]').forEach((opt) => {
      opt.onclick = () => {
        if (!activeSlot) return;
        const chosen = opt.dataset.chooseChamp;
        picker.hidden = true;
        callbacks.onSlotSelect?.(activeSlot.kind, activeSlot.idx, chosen);
      };
    });
  };

  container.querySelectorAll('[data-slot-kind]').forEach((el) => {
    el.onclick = () => {
      const kind = el.dataset.slotKind;
      const idx = Number(el.dataset.slotIdx);
      activeSlot = { kind, idx };
      const label = kind === 'ally'
        ? `Your Team · ${ROLE_LABELS[ROLES[idx]] || ''}`
        : kind === 'enemy'
          ? `Enemy Team · ${ROLE_LABELS[ROLES[idx]] || ''}`
          : kind === 'ban-ally'
            ? `Blue Ban #${idx + 1}`
            : `Red Ban #${idx + 1}`;
      pickerTitle.textContent = label;
      pickerSearch.value = '';
      renderPickerList('');
      picker.hidden = false;
      setTimeout(() => pickerSearch.focus(), 20);
    };
  });

  if (pickerSearch) {
    pickerSearch.oninput = () => renderPickerList(pickerSearch.value);
    pickerSearch.onkeydown = (e) => {
      if (e.key === 'Escape') picker.hidden = true;
      if (e.key === 'Enter') {
        const first = pickerGrid.querySelector('[data-choose-champ]');
        if (first) first.click();
      }
    };
  }
  if (pickerClear) {
    pickerClear.onclick = () => {
      if (!activeSlot) return;
      picker.hidden = true;
      callbacks.onSlotSelect?.(activeSlot.kind, activeSlot.idx, '');
    };
  }
  if (pickerClose) pickerClose.onclick = () => { picker.hidden = true; };
  if (picker) {
    picker.onclick = (e) => {
      if (e.target === picker) picker.hidden = true;
    };
  }
}
