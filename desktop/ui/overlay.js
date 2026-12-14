import { invoke, listen } from './bridge.js';

const hudEl = document.getElementById('hud');
const stripEl = document.getElementById('hud-strip');
const subEl = document.getElementById('sub-strip');
const mockEl = document.getElementById('hud-mock');
const controlsEl = document.getElementById('bar-controls');
const btnLock = document.getElementById('btn-lock');
const btnHide = document.getElementById('btn-hide');

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const signed = (n) => (n === null || n === undefined ? '–' : `${n > 0 ? '+' : ''}${Math.round(n).toLocaleString('en-US')}g`);

function shortFocusLabel(f) {
  const t = String(f.title || '').trim();
  const cur = Number.isInteger(f.current) ? f.current : Number(f.current).toFixed(1);
  const thr = Number.isInteger(f.threshold) ? f.threshold : Number(f.threshold).toFixed(1);
  if (f.metric === 'control_wards') return `CW ${cur}/${thr}`;
  if (f.metric === 'early_deaths') return `Early Deaths ${cur}/${thr}`;
  if (f.metric === 'mid_deaths') return `Mid Deaths ${cur}/${thr}`;
  if (f.metric === 'cs_per_min') return `CS/m ${cur}/${thr}`;
  if (f.metric === 'cs_at_10') return `CS@10 ${cur}/${thr}`;
  if (f.metric === 'gold_diff_15') return `GD ${signed(f.current)}`;
  return `${t.slice(0, 18)} ${cur}/${thr}`;
}

function applyMode({ clickThrough }) {
  const unlocked = !clickThrough;
  hudEl.classList.toggle('unlocked', unlocked);
  hudEl.classList.toggle('locked', !unlocked);
  controlsEl.hidden = !unlocked;
}

function renderHud(snap) {
  if (!snap || !snap.active) {
    mockEl.hidden = true;
    stripEl.innerHTML = '<span class="muted small">Waiting for League match (Ctrl+Shift+H hide · Ctrl+Shift+O move)</span>';
    subEl.hidden = true;
    subEl.innerHTML = '';
    return;
  }

  mockEl.hidden = !snap.isMock;

  const csCls = snap.role === 'support' ? '' : snap.csPerMin >= 7.0 ? 'good' : snap.csPerMin >= 6.0 ? '' : 'warn';
  const laneCls = snap.laneGoldDiff == null ? '' : snap.laneGoldDiff >= 300 ? 'good' : snap.laneGoldDiff <= -300 ? 'bad' : '';
  const teamCls = snap.teamGoldDiff >= 500 ? 'good' : snap.teamGoldDiff <= -500 ? 'bad' : '';

  const segments = [];

  // 1. CS/min (League only shows raw CS, not CS/min or @10 pace)
  if (snap.role !== 'support') {
    const csSub = snap.projectedCs10 ? `<span class="sub">~${snap.projectedCs10}@10</span>` : '';
    segments.push(`<div class="metric"><span class="k">CS/m</span><span class="v ${csCls}">${snap.csPerMin.toFixed(1)}</span>${csSub}</div>`);
  }

  // 2. Lane Item Gold Diff (Scoreboard never computes this)
  if (snap.laneGoldDiff != null) {
    const opp = snap.laneOpponent ? `<span class="sub">vs ${esc(snap.laneOpponent)}</span>` : '';
    segments.push(`<div class="metric"><span class="k">Lane</span><span class="v ${laneCls}">${signed(snap.laneGoldDiff)}</span>${opp}</div>`);
  }

  // 3. Team Item Gold Diff (Scoreboard never computes this)
  if ((snap.enemies || []).length > 0 || snap.isMock) {
    segments.push(`<div class="metric"><span class="k">Team</span><span class="v ${teamCls}">${signed(snap.teamGoldDiff)}</span></div>`);
  }

  // 4. Active Focuses (e.g. "Buy control wards", "Survive early game") — first-class inline pills!
  const focuses = snap.focuses || [];
  if (focuses.length) {
    const chips = focuses
      .slice(0, 3)
      .map((f) => `<span class="fchip ${f.passing ? 'pass' : 'miss'}" title="${esc(f.title)}">${f.passing ? '✓' : '•'} ${esc(shortFocusLabel(f))}</span>`)
      .join('');
    segments.push(`<div class="focus-group">${chips}</div>`);
  }

  // 5. Live Numbers Advantage (e.g. 5v3 · 24s) or Control Ward status
  if (snap.manAdvantage) {
    segments.push(`<span class="tempo-pill">${esc(snap.manAdvantage)}</span>`);
  } else if (!focuses.some((f) => f.metric === 'control_wards')) {
    segments.push(`<span class="cw-pill ${snap.hasControlWard ? 'ok' : 'miss'}">${snap.hasControlWard ? 'CW ✓' : 'No CW'}</span>`);
  }

  stripEl.innerHTML = segments.join('<span class="div"></span>');

  // Slim collapsible sub-strip: Next Buy Option + at most 1 concise nudge
  const subParts = [];
  if (snap.nextBuy) {
    const nb = snap.nextBuy;
    subParts.push(`
      <div class="sub-item ${esc(nb.priority || 'medium')}">
        <span class="sub-tag">${esc(nb.tag || 'OPTION')}</span>
        <span class="sub-title">${esc(nb.item)}</span>
        ${nb.cost ? `<span class="sub-cost ${nb.canAfford ? 'ready' : ''}">${nb.cost}g${nb.canAfford ? ' · BUY' : ''}</span>` : ''}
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

  if (subParts.length) {
    subEl.innerHTML = subParts.join('<span class="div"></span>');
    subEl.hidden = false;
  } else {
    subEl.innerHTML = '';
    subEl.hidden = true;
  }
}

btnLock.onclick = () => invoke('toggle_overlay_click_through');
btnHide.onclick = () => invoke('set_overlay_visible', { visible: false, mock: false });

async function boot() {
  listen('live-hud', renderHud);
  listen('overlay-mode', applyMode);
  const st = await invoke('get_overlay_state').catch(() => null);
  if (st) {
    applyMode(st);
    renderHud(st.hud);
  }
}

boot();
