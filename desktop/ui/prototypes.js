export const esc = (s) =>
  String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

export const signed = (n) =>
  n === null || n === undefined ? '–' : `${n > 0 ? '+' : ''}${Math.round(n).toLocaleString('en-US')}g`;

export function shortFocusLabel(f) {
  const t = String(f.title || '').trim();
  const cur = Number.isInteger(f.current) ? f.current : Number(f.current).toFixed(1);
  const thr = Number.isInteger(f.threshold) ? f.threshold : Number(f.threshold).toFixed(1);
  if (f.metric === 'control_wards') return `CW ${cur}/${thr}`;
  if (f.metric === 'early_deaths') return `Early ${cur}/${thr}`;
  if (f.metric === 'mid_deaths') return `Mid ${cur}/${thr}`;
  if (f.metric === 'deaths') return `Deaths ${cur}/${thr}`;
  if (f.metric === 'cs_per_min') return `CS/m ${cur}/${thr}`;
  if (f.metric === 'cs_at_10') return `CS@10 ${cur}/${thr}`;
  if (f.metric === 'gold_diff_15') return `GD ${signed(f.current)}`;
  return `${t.slice(0, 14)} ${cur}/${thr}`;
}

function formatObjectives(obj) {
  if (!obj) return '';
  const parts = [];
  if (obj.allyDragons || obj.enemyDragons) parts.push(`Drk ${obj.allyDragons}-${obj.enemyDragons}`);
  if (obj.allyGrubs || obj.enemyGrubs) parts.push(`Grub ${obj.allyGrubs}-${obj.enemyGrubs}`);
  if (obj.allyBarons || obj.enemyBarons) parts.push(`Bar ${obj.allyBarons}-${obj.enemyBarons}`);
  if (!parts.length) return '';
  const soul = obj.soulStatus ? ` · ${obj.soulStatus}` : '';
  const cls = obj.soulStatus ? 'obj-pill soul' : 'obj-pill';
  return `<span class="${cls}">${esc(parts.join(' · ') + soul)}</span>`;
}

/**
 * Shared telemetry atom builder so every prototype stays 100% consistent
 * with live Rust telemetry while freely reshaping layout, grouping, and chrome.
 */
function buildAtoms(snap, { compactOpp = false } = {}) {
  const csCls = snap.role === 'support' ? '' : snap.csPerMin >= 7.0 ? 'good' : snap.csPerMin >= 6.0 ? '' : 'warn';
  const laneCls = snap.laneGoldDiff == null ? '' : snap.laneGoldDiff >= 300 ? 'good' : snap.laneGoldDiff <= -300 ? 'bad' : '';
  const teamCls = snap.teamGoldDiff >= 500 ? 'good' : snap.teamGoldDiff <= -500 ? 'bad' : '';

  const econ = [];
  if (snap.role !== 'support') {
    const csSub = snap.projectedCs10 ? `<span class="sub">~${snap.projectedCs10}@10</span>` : '';
    econ.push(`<div class="metric"><span class="k">CS/m</span><span class="v ${csCls}">${snap.csPerMin.toFixed(1)}</span>${csSub}</div>`);
  }
  if (snap.laneGoldDiff != null) {
    let spikeHtml = '';
    if (snap.itemSpikeLabel && snap.oppCompletedItems != null) {
      const diff = (snap.myCompletedItems || 0) - snap.oppCompletedItems;
      const cls = diff > 0 ? 'ahead' : diff < 0 ? 'behind' : '';
      spikeHtml = `<span class="spike-tag ${cls}" title="Completed items vs lane opponent">${esc(snap.itemSpikeLabel)}</span>`;
    }
    const opp = !compactOpp && snap.laneOpponent ? `<span class="sub">vs ${esc(snap.laneOpponent)}</span>` : '';
    econ.push(`<div class="metric"><span class="k">Lane</span><span class="v ${laneCls}">${signed(snap.laneGoldDiff)}</span>${spikeHtml}${opp}</div>`);
  }
  if ((snap.enemies || []).length > 0 || snap.isMock) {
    econ.push(`<div class="metric"><span class="k">Team</span><span class="v ${teamCls}">${signed(snap.teamGoldDiff)}</span></div>`);
  }

  const objHtml = formatObjectives(snap.objectives);
  if (objHtml) econ.push(objHtml);

  const combat = [];
  if (snap.shutdownGold >= 450) {
    combat.push(`<span class="bounty-pill" title="Unbroken ${snap.killStreak}-kill streak — avoid solo facechecks">★ ${snap.shutdownGold}g</span>`);
  }
  if (snap.tempo && snap.tempo.label) {
    combat.push(`<span class="tempo-pill ${snap.tempo.favorable ? '' : 'danger'}">${esc(snap.tempo.label)}</span>`);
  } else if (snap.manAdvantage) {
    combat.push(`<span class="tempo-pill">${esc(snap.manAdvantage)}</span>`);
  }

  const focuses = snap.focuses || [];
  if (focuses.length) {
    const chips = focuses
      .slice(0, 3)
      .map((f) => `<span class="fchip ${f.passing ? 'pass' : 'miss'}" title="${esc(f.title)}">${f.passing ? '✓' : '•'} ${esc(shortFocusLabel(f))}</span>`)
      .join('');
    combat.push(`<div class="focus-group">${chips}</div>`);
  } else if (!snap.tempo) {
    combat.push(`<span class="cw-pill ${snap.hasControlWard ? 'ok' : 'miss'}">${snap.hasControlWard ? 'CW ✓' : 'No CW'}</span>`);
  }

  return { econ, combat };
}

function buildSubStrip(snap) {
  const subParts = [];
  if (snap.nextBuy) {
    const nb = snap.nextBuy;
    subParts.push(`
      <div class="sub-item ${esc(nb.priority || 'medium')}">
        <span class="sub-tag">${esc(nb.tag || 'OPTION')}</span>
        <span class="sub-title">${esc(nb.item)}</span>
        ${nb.cost ? `<span class="sub-cost ${nb.canAfford ? 'ready' : ''}">${nb.cost}g${nb.canAfford ? ' · READY' : ''}</span>` : ''}
      </div>
    `);
  }
  const topNudge = (snap.nudges || [])[0];
  if (topNudge) {
    subParts.push(`
      <div class="sub-item ${esc(topNudge.severity || 'info')}">
        <span class="sub-tag">${topNudge.severity === 'warn' ? 'CHECK' : topNudge.severity === 'good' ? 'TEMPO' : 'TIP'}</span>
        <span class="sub-title">${esc(topNudge.title)}</span>
        ${!snap.nextBuy ? `<span class="sub-body">— ${esc(topNudge.body)}</span>` : ''}
      </div>
    `);
  }
  return subParts.join('<span class="div"></span>');
}

function controlsHtml(unlocked) {
  if (!unlocked) return '';
  return `
    <div class="bar-controls">
      <span class="drag-hint" data-tauri-drag-region>Drag</span>
      <button data-hud-action="lock" class="hud-btn" type="button" title="Lock click-through (Ctrl+Shift+O)">Lock</button>
      <button data-hud-action="hide" class="hud-btn" type="button" title="Hide (Ctrl+Shift+H)">✕</button>
    </div>
  `;
}

function brandHtml(snap) {
  return `
    <div class="bar-brand" data-tauri-drag-region>
      <span class="mark">▲</span>
      ${snap && snap.isMock ? '<span class="badge mock">PREVIEW</span>' : ''}
    </div>
  `;
}

function renderUnifiedBar(snap, unlocked, sepHtml) {
  const { econ, combat } = buildAtoms(snap);
  const all = [...econ, ...combat];
  return `
    <div id="bar" class="bar" data-tauri-drag-region>
      ${brandHtml(snap)}
      <div id="hud-strip" class="strip">${all.join(sepHtml)}</div>
      ${controlsHtml(unlocked)}
    </div>
  `;
}

function renderWaitingBar(unlocked) {
  return `
    <div id="bar" class="bar" data-tauri-drag-region>
      ${brandHtml(null)}
      <div id="hud-strip" class="strip">
        <span class="muted small">Waiting for League match (Ctrl+Shift+H hide · Ctrl+Shift+O move · Ctrl+Shift+P style)</span>
      </div>
      ${controlsHtml(unlocked)}
    </div>
  `;
}

/**
 * Live HUD Prototype Registry
 * Add or tweak entries here and hot-reload picks them up in ~50ms with zero Rust recompile.
 */
export const PROTOTYPES = {
  pill: {
    id: 'pill',
    name: 'Pill Bar',
    shortDesc: 'Single frosted glass bar across top-center',
    render(snap, { unlocked }) {
      if (!snap || !snap.active) return { mainHtml: renderWaitingBar(unlocked), subHtml: '' };
      return {
        mainHtml: renderUnifiedBar(snap, unlocked, '<span class="div"></span>'),
        subHtml: buildSubStrip(snap),
      };
    },
  },

  ghost: {
    id: 'ghost',
    name: 'Ghost Minimal',
    shortDesc: 'Frameless floating typography with crisp drop shadow',
    render(snap, { unlocked }) {
      if (!snap || !snap.active) return { mainHtml: renderWaitingBar(unlocked), subHtml: '' };
      return {
        mainHtml: renderUnifiedBar(snap, unlocked, '<span class="ghost-dot">·</span>'),
        subHtml: buildSubStrip(snap),
      };
    },
  },

  wings: {
    id: 'wings',
    name: 'Split Wings',
    shortDesc: 'Left economy pod + right tempo/focus pod, dead-center open',
    render(snap, { unlocked }) {
      if (!snap || !snap.active) return { mainHtml: renderWaitingBar(unlocked), subHtml: '' };
      const { econ, combat } = buildAtoms(snap, { compactOpp: true });
      const leftHtml = econ.join('<span class="div"></span>');
      const rightHtml = combat.join('<span class="div"></span>');
      return {
        mainHtml: `
          <div id="bar" class="wings-shell" data-tauri-drag-region>
            <div class="bar wing wing-left" data-tauri-drag-region>
              ${brandHtml(snap)}
              <div class="strip">${leftHtml}</div>
            </div>
            <div class="wings-gap" data-tauri-drag-region aria-hidden="true"></div>
            <div class="bar wing wing-right" data-tauri-drag-region>
              <div class="strip">${rightHtml}</div>
              ${controlsHtml(unlocked)}
            </div>
          </div>
        `,
        subHtml: buildSubStrip(snap),
      };
    },
  },
};

export const PROTOTYPE_ORDER = ['pill', 'ghost', 'wings'];

export function getPrototype(id) {
  const key = String(id || 'pill').toLowerCase();
  return PROTOTYPES[key] || PROTOTYPES.pill;
}
