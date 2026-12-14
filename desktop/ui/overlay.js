import { invoke, listen } from './bridge.js';

const hudEl = document.getElementById('hud');
const bodyEl = document.getElementById('hud-body');
const champEl = document.getElementById('hud-champ');
const clockEl = document.getElementById('hud-clock');
const mockEl = document.getElementById('hud-mock');
const hintEl = document.getElementById('hud-hint');
const btnLock = document.getElementById('btn-lock');
const btnHide = document.getElementById('btn-hide');

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const signed = (n) => (n === null || n === undefined ? '–' : `${n > 0 ? '+' : ''}${Math.round(n).toLocaleString('en-US')}g`);

function applyMode({ clickThrough }) {
  const unlocked = !clickThrough;
  hudEl.classList.toggle('unlocked', unlocked);
  hudEl.classList.toggle('locked', !unlocked);
  btnLock.hidden = !unlocked;
  btnHide.hidden = !unlocked;
  hintEl.textContent = unlocked
    ? 'UNLOCKED — Drag top bar to move · Ctrl+Shift+O to lock click-through'
    : 'Ctrl+Shift+H hide · Ctrl+Shift+O unlock & move';
}

function renderHud(snap) {
  if (!snap || !snap.active) {
    champEl.textContent = 'Tact HUD';
    clockEl.textContent = '--:--';
    mockEl.hidden = true;
    bodyEl.innerHTML = '<div class="muted small">Waiting for active League match (127.0.0.1:2999)…</div>';
    return;
  }

  champEl.textContent = `${snap.champion}${snap.role ? ` · ${snap.role.toUpperCase()}` : ''}`;
  clockEl.textContent = snap.clock || '--:--';
  mockEl.hidden = !snap.isMock;

  const laneCls = snap.laneGoldDiff == null ? '' : snap.laneGoldDiff >= 300 ? 'good' : snap.laneGoldDiff <= -300 ? 'bad' : '';
  const teamCls = snap.teamGoldDiff >= 500 ? 'good' : snap.teamGoldDiff <= -500 ? 'bad' : '';
  const csCls = snap.role === 'support' ? '' : snap.csPerMin >= 7.0 ? 'good' : snap.csPerMin >= 6.0 ? '' : 'warn';

  const nextBuyHtml = snap.nextBuy
    ? `<div class="next-buy ${esc(snap.nextBuy.priority || 'medium')}">
        <div class="next-buy-head">
          <span class="next-tag">${esc(snap.nextBuy.tag || 'PIVOT')}</span>
          <span class="next-item">${esc(snap.nextBuy.item)}</span>
          <span class="next-cost ${snap.nextBuy.canAfford ? 'ready' : ''}">${snap.nextBuy.cost ? `${snap.nextBuy.cost}g` : ''}${snap.nextBuy.canAfford ? ' · BUY' : ''}</span>
        </div>
        <div class="next-reason">${esc(snap.nextBuy.reason)}</div>
      </div>`
    : '';

  const focusesHtml = (snap.focuses || []).length
    ? `<div class="focus-row">${snap.focuses.map((f) => `<span class="fchip ${f.passing ? 'pass' : 'miss'}">${f.passing ? '✓' : '•'} ${esc(f.title)} (${f.current}/${f.threshold})</span>`).join('')}</div>`
    : '';

  const nudgesHtml = (snap.nudges || []).length
    ? `<div class="nudges">${snap.nudges.map((n) => `<div class="nudge ${esc(n.severity)}"><div class="nt">${esc(n.title)}</div><div class="nb">${esc(n.body)}</div></div>`).join('')}</div>`
    : '';

  bodyEl.innerHTML = `
    <div class="stat-grid">
      <div class="tile">
        <div class="k">CS / Min</div>
        <div class="v ${csCls}">${snap.csPerMin.toFixed(1)}</div>
        <div class="sub">${snap.cs} CS${snap.projectedCs10 ? ` · ~${snap.projectedCs10}@10` : ''}</div>
      </div>
      <div class="tile">
        <div class="k">K / D / A</div>
        <div class="v">${snap.kills}/${snap.deaths}/${snap.assists}</div>
        <div class="sub">Lv ${snap.level} · ${snap.currentGold.toLocaleString('en-US')}g bag</div>
      </div>
      <div class="tile">
        <div class="k">Lane Items</div>
        <div class="v ${laneCls}">${signed(snap.laneGoldDiff)}</div>
        <div class="sub">${snap.laneOpponent ? `vs ${esc(snap.laneOpponent)}` : 'No lane opp'}</div>
      </div>
      <div class="tile">
        <div class="k">Team Items</div>
        <div class="v ${teamCls}">${signed(snap.teamGoldDiff)}</div>
        <div class="sub">Vis ${snap.wardScore} · ${snap.hasControlWard ? 'CW ✓' : 'No CW'}</div>
      </div>
    </div>
    ${nextBuyHtml}
    ${focusesHtml}
    ${nudgesHtml}
  `;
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
