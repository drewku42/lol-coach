import { invoke, listen, openExternal } from './bridge.js';

const view = document.getElementById('view');
const tip = document.getElementById('tip');
const toastEl = document.getElementById('toast');
const pageTitle = document.getElementById('page-title');
const rankBadge = document.getElementById('rank-badge');
const playerPill = document.getElementById('player-pill');
const lcuPill = document.getElementById('lcu-pill');
const lcuText = document.getElementById('lcu-text');

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const fmt = (n) => (n === null || n === undefined ? '–' : Number(n).toLocaleString('en-US'));
const signed = (n) => (n === null || n === undefined ? '–' : `${n > 0 ? '+' : ''}${fmt(Math.round(n))}`);
const day = (ms) => new Date(ms).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
const cap = (s) => (s ? s[0].toUpperCase() + s.slice(1).toLowerCase() : '');
const QUEUE = { ranked_solo: 'Solo', ranked_flex: 'Flex', normal_draft: 'Normal', quickplay: 'Quickplay', swiftplay: 'Swiftplay', aram: 'ARAM', clash: 'Clash' };
const queueLabel = (q) => QUEUE[q] || (String(q).startsWith('queue_') ? 'Other' : q);

// ---- Data Dragon art ----------------------------------------------------------
let art = { version: null, icons: { champion: {}, item: {}, rune: {}, spell: {} } };
const DD = 'https://ddragon.leagueoflegends.com/cdn';

function icon(kind, name, size = 22) {
  const key = art.icons?.[kind]?.[name];
  if (!key || !art.version) return '';
  const src = kind === 'rune' ? `${DD}/img/${key}` : `${DD}/${art.version}/img/${kind}/${key}.png`;
  return `<img class="ic ${kind}" src="${esc(src)}" alt="${esc(name)}" width="${size}" height="${size}" loading="lazy" data-tip="${esc(name)}">`;
}
const champ = (name, size = 22) => (name ? `<span class="withic">${icon('champion', name, size)}<span>${esc(name)}</span></span>` : '');
const icons = (kind, names, size = 26, sep = '') =>
  `<span class="icrow">${(names || []).map((n) => icon(kind, n, size) || `<span class="pill">${esc(n)}</span>`).join(sep)}</span>`;

// ---- UI utilities -------------------------------------------------------------
let toastTimer = null;
function showToast(msg) {
  toastEl.textContent = msg;
  toastEl.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { toastEl.hidden = true; }, 3500);
}

function showTip(html, ev) {
  tip.innerHTML = html;
  tip.hidden = false;
  const pad = 14, r = tip.getBoundingClientRect();
  let x = ev.clientX + pad, y = ev.clientY + pad;
  if (x + r.width > innerWidth - 8) x = ev.clientX - r.width - pad;
  if (y + r.height > innerHeight - 8) y = ev.clientY - r.height - pad;
  tip.style.left = `${Math.max(8, x)}px`;
  tip.style.top = `${Math.max(8, y)}px`;
}
const hideTip = () => { tip.hidden = true; };

function ticks(min, max, n = 5) {
  if (min === max) { min -= 1; max += 1; }
  const step0 = (max - min) / n, mag = 10 ** Math.floor(Math.log10(step0));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= step0);
  const out = [];
  for (let v = Math.ceil(min / step) * step; v <= max + 1e-9; v += step) out.push(Math.round(v * 1e6) / 1e6);
  return out;
}
const kfmt = (v) => (Math.abs(v) >= 1000 ? `${v / 1000}k` : `${v}`);

// ---- App state ----------------------------------------------------------------
const state = {
  route: 'dashboard',
  matchId: null,
  roleFilter: 'all',
  queueFilter: 'all',
  overview: null,
  settings: null,
  lcu: { connected: false, phase: 'Disconnected', phaseLabel: 'League offline', inGame: false },
  currentReview: null,
};

function updateLcuBadge(status) {
  state.lcu = status;
  lcuPill.className = 'lcu-pill ' + (status.inGame ? 'ingame' : status.connected ? 'online' : 'offline');
  lcuText.textContent = status.connected ? status.phaseLabel : 'League offline';
}

function setActiveNav(route) {
  document.querySelectorAll('.nav-item').forEach((b) => {
    b.classList.toggle('active', b.dataset.route === route);
  });
}

async function ensureOverview(force = false) {
  if (!state.overview || force) {
    state.overview = await invoke('get_overview', {
      role: state.roleFilter,
      queue: state.queueFilter,
    });
    playerPill.textContent = `${state.overview.riotId} · ${state.overview.platform.toUpperCase()}`;
    const solo = state.overview.ranks?.ranked_solo;
    if (solo) {
      rankBadge.textContent = `${cap(solo.tier)} ${solo.division || ''} · ${solo.lp} LP`.trim();
      rankBadge.hidden = false;
    } else {
      rankBadge.hidden = true;
    }
  }
  return state.overview;
}

function rankText(r) {
  if (!r) return 'Unranked';
  return ['MASTER', 'GRANDMASTER', 'CHALLENGER'].includes(r.tier)
    ? `${cap(r.tier)} ${r.lp} LP`
    : `${cap(r.tier)} ${r.division} · ${r.lp} LP`;
}

// ---- Dashboard view -----------------------------------------------------------
async function renderDashboard(force = false) {
  pageTitle.textContent = 'Dashboard';
  setActiveNav('dashboard');
  view.innerHTML = '<div class="container"><p class="muted pad">Loading your games and plan…</p></div>';
  const o = await ensureOverview(force);
  const roles = ['all', 'adc', 'support', 'jungle', 'mid', 'top'];

  view.innerHTML = `<div class="container">
    ${o.plan.partial ? `<div class="card banner small">${esc(o.plan.partial)}</div>` : ''}
    ${goalCard(o)}
    <section>
      <div class="row" style="margin-bottom:10px">
        <h2 style="margin:0">Active focuses</h2>
        <span class="muted small">${o.plan.activeFocuses.length} of 3 · checked automatically after every game</span>
      </div>
      <div class="grid3">${o.plan.activeFocuses.map(focusCard).join('') || '<div class="card muted small">No active focuses yet. Adopt a suggestion below or ask the AI Coach to design one.</div>'}</div>
    </section>
    ${o.plan.openSlots && o.plan.suggestions.length ? `<section>
      <h2>Suggested from your last ${o.allHabits?.sample?.games ?? o.totalGames} games</h2>
      <div class="grid3">${o.plan.suggestions.slice(0, 3).map(suggestCard).join('')}</div>
    </section>` : ''}
    <section class="card">
      <div class="row" style="margin-bottom:10px">
        <h2 style="margin:0">Trend</h2>
        <select id="metric" aria-label="Metric">${TRENDS.map((t, i) => `<option value="${i}">${esc(t.label)}</option>`).join('')}</select>
        <div class="pills" id="dash-roles">${roles.map((r) => `<button type="button" class="pill-btn ${state.roleFilter === r ? 'active' : ''}" data-role="${r}">${r === 'all' ? 'All roles' : r.toUpperCase()}</button>`).join('')}</div>
      </div>
      <div id="trend" class="chart"></div>
      <div class="legend"><span>● win</span><span>○ loss</span><span><i class="swatch" style="background:var(--series-1)"></i>5-game average</span></div>
    </section>
    <section class="card">
      <div class="row" style="margin-bottom:10px">
        <h2 style="margin:0">Recent games</h2>
        <span class="muted small">${o.games.length} shown · click any game for timeline, death map &amp; ward cadence</span>
      </div>
      <div class="tablewrap">${gamesTable(o.games.slice(0, 12))}</div>
    </section>
  </div>`;

  bindDashboardEvents(o);
}

function bindDashboardEvents(o) {
  const sel = document.getElementById('metric');
  const focusMetric = o.plan.activeFocuses[0]?.metric;
  sel.value = String(Math.max(0, TRENDS.findIndex((t) => t.metric === focusMetric)));
  const draw = () => trendChart(document.getElementById('trend'), o, TRENDS[Number(sel.value)]);
  sel.onchange = draw;
  draw();

  view.querySelectorAll('#dash-roles [data-role]').forEach((b) => {
    b.onclick = async () => {
      state.roleFilter = b.dataset.role;
      await renderDashboard(true);
    };
  });
  view.querySelectorAll('tr[data-id]').forEach((tr) => {
    tr.onclick = () => openMatch(tr.dataset.id);
  });
  view.querySelectorAll('[data-adopt]').forEach((b) => {
    b.onclick = () => act(async () => {
      const s = o.plan.suggestions[Number(b.dataset.adopt)];
      await invoke('create_focus', { focus: s });
      showToast(`Adopted focus: ${s.title}`);
    });
  });
  view.querySelectorAll('[data-status]').forEach((b) => {
    b.onclick = () => act(async () => {
      await invoke('update_focus_status', { id: b.dataset.id, status: b.dataset.status });
      showToast(`Focus marked ${b.dataset.status}`);
    });
  });
  const form = document.getElementById('goalform');
  if (form) {
    form.onsubmit = (e) => {
      e.preventDefault();
      const fd = new FormData(form);
      act(async () => {
        await invoke('set_rank_goal', {
          tier: fd.get('tier'),
          division: fd.get('division'),
          queue: fd.get('queue'),
        });
        showToast('Rank goal updated');
      });
    };
  }
  const edit = document.getElementById('goaledit');
  if (edit) edit.onclick = () => { document.getElementById('goalformwrap').hidden = false; edit.hidden = true; };
}

async function act(fn) {
  try {
    await fn();
    state.overview = null;
    await renderCurrent(true);
  } catch (err) {
    showToast(String(err));
  }
}

function goalForm(o, hidden) {
  const g = o.plan.goal;
  const opt = (v, cur, text = v) => `<option value="${v}" ${v === cur ? 'selected' : ''}>${text}</option>`;
  return `<div id="goalformwrap" ${hidden ? 'hidden' : ''}><form id="goalform" class="row" style="margin-top:10px">
    <span class="muted">Reach</span>
    <select name="tier">${o.tiers.map((t) => opt(t, g?.tier || 'GOLD', cap(t))).join('')}</select>
    <select name="division">${['IV', 'III', 'II', 'I'].map((d) => opt(d, g?.division || 'IV')).join('')}</select>
    <span class="muted">in</span>
    <select name="queue">${opt('ranked_solo', g?.queue || 'ranked_solo', 'Solo/Duo')}${opt('ranked_flex', g?.queue, 'Flex')}</select>
    <button class="primary" type="submit">${g ? 'Update goal' : 'Set goal'}</button>
  </form></div>`;
}

function goalCard(o) {
  const g = o.plan.goal;
  if (!g) {
    return `<section class="card"><h2>Rank goal</h2>
      <p class="muted" style="margin:0">Solo/Duo: <b>${esc(rankText(o.ranks.ranked_solo))}</b> · Flex: <b>${esc(rankText(o.ranks.ranked_flex))}</b>. Pick the rank you are climbing toward.</p>
      ${goalForm(o, false)}</section>`;
  }
  return `<section class="card">
    <div class="row"><h2 style="margin:0">Rank goal · ${esc(queueLabel(g.queue))}</h2><span class="spacer"></span>
      <button id="goaledit" class="ghost small" type="button">Change</button></div>
    <div class="goal-ranks" style="margin-top:8px"><span>${esc(g.current || 'Unranked')}</span><span class="arrow">→</span><span>${esc(g.target)}</span></div>
    ${g.status === 'unranked' ? `<p class="muted">${esc(g.note)}</p>` : `
      <div class="bar"><i style="width:${g.percent}%"></i></div>
      <div class="row muted small">
        <span>${g.status === 'reached' ? '<b>Goal reached!</b> Set your next rank.' : `<b>${fmt(g.lpToGo)} LP to go</b> (${g.divisionsToGo} division${g.divisionsToGo === 1 ? '' : 's'})`}</span>
        <span>· started at ${esc(g.started)} (${signed(g.lpGainedSinceSet)} LP)</span>
        ${g.paceNote ? `<span>· ${esc(g.paceNote)}</span>` : ''}
      </div>`}
    ${goalForm(o, true)}</section>`;
}

function chips(rows, size) {
  const cells = rows.map((r) => `<button type="button" class="chip ${r.pass ? 'pass' : 'fail'}" data-open-match="${esc(r.matchId)}" data-tip="${esc(`${day(r.start)} · ${r.champion} · ${r.win ? 'Win' : 'Loss'} · value ${r.value}`)}">${r.pass ? '✓' : '✕'}</button>`);
  for (let i = rows.length; i < size; i++) cells.push('<span class="chip empty"></span>');
  return cells.join('');
}

function focusCard(f) {
  const s = f.scorecard;
  return `<article class="card focus"><div class="muted small">${esc(f.title)}</div>
    <div class="rule">${esc(f.rule)}</div>
    <div class="small"><b>Target:</b> ${esc(f.targetText)}</div>
    <div class="chips"><span class="label">Since set</span>${chips(s.since.recent, f.targetWindow)}</div>
    <div class="small">${s.since.games ? `<b>${s.since.recent.filter((r) => r.pass).length} of ${s.since.recent.length}</b> so far` : 'No games since set.'}${s.achieved ? ' · <b>Target met</b>' : s.since.games ? ` · need ${f.targetHits} of ${f.targetWindow}` : ''}</div>
    ${s.before.games ? `<div class="chips"><span class="label">Before</span>${chips(s.before.recent, 0)}</div><div class="small muted">${s.before.hits} of ${s.before.games} before set</div>` : ''}
    <div class="row" style="margin-top:10px">
      ${s.achieved ? `<button class="primary small" data-id="${f.id}" data-status="achieved" type="button">Mark achieved</button>` : ''}
      <button class="ghost small" data-id="${f.id}" data-status="dropped" type="button">Drop</button>
    </div></article>`;
}

function suggestCard(s, i) {
  return `<article class="card suggest"><h3>${esc(s.title)}</h3>
    <p class="small muted" style="margin:0 0 6px">${esc(s.finding)}</p>
    <p class="small" style="margin:0 0 10px"><b>Rule:</b> ${esc(s.rule)}</p>
    <button data-adopt="${i}" type="button">Adopt focus</button></article>`;
}

function gamesTable(games) {
  if (!games.length) return '<p class="muted small">No games match this filter.</p>';
  const rows = games.map((g) => `<tr class="click" data-id="${esc(g.matchId)}">
    <td>${day(g.start)}</td>
    <td>${esc(queueLabel(g.queue))}</td>
    <td>${g.remake ? '<span class="muted">Remake</span>' : `<span class="wl ${g.win ? 'w' : 'l'}">${g.win ? 'W' : 'L'}</span>`}</td>
    <td>${champ(g.champion, 24)}</td>
    <td>${esc(g.role || '–')}</td>
    <td class="muted">${g.vs ? `<span class="withic"><span>vs</span>${icon('champion', g.vs, 20)}<span>${esc(g.vs)}</span></span>` : ''}</td>
    <td class="num">${esc(g.kda)}</td>
    <td class="num">${fmt(g.csPerMin)}</td>
    <td class="num">${fmt(g.earlyDeaths)} / ${fmt(g.midDeaths)}</td>
    <td class="num">${signed(g.goldDiffAt15)}</td>
    <td class="num">${fmt(g.controlWards)}</td>
    <td class="num">${fmt(g.minutes)}m</td>
  </tr>`).join('');
  return `<table><thead><tr><th>Date</th><th>Queue</th><th></th><th>Champion</th><th>Role</th><th>Lane</th>
    <th class="num">K/D/A</th><th class="num">CS/m</th><th class="num">E/M Deaths</th>
    <th class="num">GD @15</th><th class="num">CWs</th><th class="num">Len</th></tr></thead><tbody>${rows}</tbody></table>`;
}

const TRENDS = [
  { label: 'Deaths before 14:00', key: 'earlyDeaths', metric: 'early_deaths' },
  { label: 'Mid-game deaths (14–25m)', key: 'midDeaths', metric: 'mid_deaths' },
  { label: 'Total deaths', key: 'deaths', metric: 'deaths' },
  { label: 'CS per minute', key: 'csPerMin', metric: 'cs_per_min' },
  { label: 'CS at 10:00', key: 'csAt10', metric: 'cs_at_10' },
  { label: 'Gold lead at 15:00', key: 'goldDiffAt15', metric: 'gold_diff_15' },
  { label: 'Control wards bought', key: 'controlWards', metric: 'control_wards' },
  { label: 'Vision score per minute', key: 'visionPerMin', metric: 'vision_per_min' },
  { label: 'Kill participation %', key: 'killParticipation', metric: 'kill_participation' },
];

function trendChart(el, o, trend) {
  const games = o.games.filter((g) => !g.remake && g[trend.key] !== null && g[trend.key] !== undefined).slice().reverse();
  if (games.length < 2) { el.innerHTML = '<p class="muted small">Not enough games for this metric yet.</p>'; return; }
  const W = 1040, H = 230, m = { l: 44, r: 16, t: 12, b: 26 };
  const vals = games.map((g) => g[trend.key]);
  const focus = o.plan.activeFocuses.find((f) => f.metric === trend.metric);
  let lo = Math.min(0, ...vals), hi = Math.max(...vals, focus ? focus.threshold : -Infinity);
  if (hi === lo) hi = lo + 1;
  const tk = ticks(lo, hi, 4); lo = Math.min(lo, tk[0]); hi = Math.max(hi, tk[tk.length - 1]);
  const x = (i) => m.l + ((W - m.l - m.r) * (i + 0.5)) / games.length;
  const y = (v) => m.t + (H - m.t - m.b) * (1 - (v - lo) / (hi - lo));
  const avg = vals.map((_, i) => { const w = vals.slice(Math.max(0, i - 4), i + 1); return w.reduce((a, b) => a + b, 0) / w.length; });
  el.innerHTML = `<svg viewBox="0 0 ${W} ${H}">
    ${tk.map((t) => `<line x1="${m.l}" x2="${W - m.r}" y1="${y(t)}" y2="${y(t)}" stroke="var(--grid)"/><text x="${m.l - 6}" y="${y(t) + 4}" text-anchor="end">${kfmt(t)}</text>`).join('')}
    ${focus ? `<line x1="${m.l}" x2="${W - m.r}" y1="${y(focus.threshold)}" y2="${y(focus.threshold)}" stroke="var(--text-secondary)" stroke-dasharray="5 4"/>
      <text class="direct" x="${W - m.r}" y="${y(focus.threshold) - 6}" text-anchor="end">focus target: ${focus.op === '>=' ? 'at least' : 'at most'} ${focus.threshold}</text>` : ''}
    <polyline fill="none" stroke="var(--series-1)" stroke-width="2.2" stroke-linejoin="round" points="${avg.map((v, i) => `${x(i)},${y(v)}`).join(' ')}"/>
    ${games.map((g, i) => `<circle cx="${x(i)}" cy="${y(g[trend.key])}" r="5" fill="${g.win ? 'var(--text-primary)' : 'var(--surface-1)'}" stroke="var(--text-primary)" stroke-width="1.5"/>
      <rect data-i="${i}" x="${x(i) - (W - m.l - m.r) / games.length / 2}" y="${m.t}" width="${(W - m.l - m.r) / games.length}" height="${H - m.t - m.b}" fill="transparent"/>`).join('')}
    <text x="${m.l}" y="${H - 6}">${day(games[0].start)}</text><text x="${W - m.r}" y="${H - 6}" text-anchor="end">${day(games[games.length - 1].start)}</text></svg>`;
  el.querySelectorAll('rect[data-i]').forEach((r) => {
    const g = games[Number(r.dataset.i)];
    r.onmousemove = (ev) => showTip(`<span class="withic">${icon('champion', g.champion, 20)}<b>${esc(g.champion)}</b></span> ${g.vs ? `vs ${esc(g.vs)}` : ''} · ${g.win ? 'Win' : 'Loss'}<br>${day(g.start)} · ${esc(queueLabel(g.queue))} · ${esc(g.kda)}<br>${esc(trend.label)}: <b>${fmt(g[trend.key])}</b>`, ev);
    r.onmouseleave = hideTip;
    r.onclick = () => openMatch(g.matchId);
    r.style.cursor = 'pointer';
  });
}

// ---- Habits & Macro view ------------------------------------------------------
async function renderHabits(force = false) {
  pageTitle.textContent = 'Habits & Macro';
  setActiveNav('habits');
  view.innerHTML = '<div class="container"><p class="muted pad">Crunching your match patterns…</p></div>';
  const o = await ensureOverview(force);
  const h = o.habits;
  const roles = ['all', 'adc', 'support', 'jungle', 'mid', 'top'];
  const queues = ['all', 'ranked_solo', 'ranked_flex', 'normal_draft', 'aram'];

  if (!h.overall) {
    view.innerHTML = `<div class="container">
      ${filterBar(roles, queues)}
      <div class="card muted">No completed games match the current filter.</div>
    </div>`;
    bindHabitFilters();
    return;
  }

  const ov = h.overall, ln = h.laning, dt = h.deaths;
  view.innerHTML = `<div class="container">
    ${filterBar(roles, queues)}
    <div class="grid4">
      <div class="kpi"><div class="small muted">Win Rate (${h.sample.games}g)</div><div class="val ${ov.winRate >= 55 ? 'good' : ov.winRate < 45 ? 'bad' : ''}">${ov.winRate}%</div><div class="small muted">${ov.wins}W–${ov.games - ov.wins}L · Streak ${esc(h.recentForm?.currentStreak)}</div></div>
      <div class="kpi"><div class="small muted">KDA Ratio</div><div class="val">${ov.kdaRatio}</div><div class="small muted">${esc(ov.kda)}</div></div>
      <div class="kpi"><div class="small muted">Avg Gold Diff @ 15</div><div class="val ${ln?.avgGoldDiffAt15 >= 400 ? 'good' : ln?.avgGoldDiffAt15 <= -400 ? 'bad' : ''}">${signed(ln?.avgGoldDiffAt15)}</div><div class="small muted">CS @10: ${fmt(ln?.avgCsAt10)} (${signed(ln?.avgCsDiffAt10)})</div></div>
      <div class="kpi"><div class="small muted">Vision / Control Wards</div><div class="val ${ov.controlWardsPerGame < 0.7 ? 'warn' : ''}">${ov.visionPerMin}/m</div><div class="small muted">${ov.controlWardsPerGame} control wards / game</div></div>
    </div>

    <div class="grid2">
      <section class="card">
        <h2>Laning &amp; Lead Conversion</h2>
        ${ln ? `<div class="grid3">
          <div class="kpi"><div class="small muted">Ahead @ 15 (+500g)</div><div class="val good">${ln.aheadAt15.winRate ?? '–'}%</div><div class="small muted">${ln.aheadAt15.wins}W / ${ln.aheadAt15.games}g</div></div>
          <div class="kpi"><div class="small muted">Even @ 15</div><div class="val">${ln.evenAt15.winRate ?? '–'}%</div><div class="small muted">${ln.evenAt15.wins}W / ${ln.evenAt15.games}g</div></div>
          <div class="kpi"><div class="small muted">Behind @ 15 (-500g)</div><div class="val bad">${ln.behindAt15.winRate ?? '–'}%</div><div class="small muted">${ln.behindAt15.wins}W / ${ln.behindAt15.games}g</div></div>
        </div>` : '<p class="muted small">No timeline laning data for this filter.</p>'}
      </section>

      <section class="card">
        <h2>Deaths by Phase &amp; Pattern</h2>
        ${dt ? `<div class="grid3" style="margin-bottom:10px">
          <div class="kpi"><div class="small muted">Early (&lt;14m)</div><div class="val">${dt.perGameByPhase.early}</div><div class="small muted">per game</div></div>
          <div class="kpi"><div class="small muted">Mid (14–25m)</div><div class="val warn">${dt.perGameByPhase.mid}</div><div class="small muted">per game</div></div>
          <div class="kpi"><div class="small muted">Late (25m+)</div><div class="val">${dt.perGameByPhase.late}</div><div class="small muted">per game</div></div>
        </div>
        <div class="small muted">Top causes: ${(dt.byKind || []).slice(0, 4).map((x) => `<b>${esc(x.name)}</b> ${x.pct}%`).join(' · ')}</div>
        <div class="small muted" style="margin-top:4px">Top zones: ${(dt.byZone || []).slice(0, 4).map((x) => `<b>${esc(x.name)}</b> ${x.pct}%`).join(' · ')}</div>` : '<p class="muted small">No timeline death data.</p>'}
      </section>
    </div>

    <section class="card">
      <h2>Champion Pool (${h.championPool.uniqueChampions} unique · top 3 = ${h.championPool.top3ShareOfGames}%)</h2>
      <div class="tablewrap"><table><thead><tr><th>Champion</th><th class="num">Games</th><th class="num">Win %</th><th class="num">KDA</th><th class="num">CS/m</th><th class="num">DPM</th><th class="num">Dmg %</th><th class="num">CWs</th></tr></thead>
      <tbody>${(h.byChampion || []).map((c) => `<tr><td>${champ(c.champion, 24)}</td><td class="num">${c.games}</td><td class="num">${c.winRate}%</td><td class="num">${esc(c.kda)} (${c.kdaRatio})</td><td class="num">${c.csPerMin}</td><td class="num">${fmt(c.damagePerMin)}</td><td class="num">${c.damageShare}%</td><td class="num">${c.controlWardsPerGame}</td></tr>`).join('')}</tbody></table></div>
    </section>
  </div>`;

  bindHabitFilters();
}

function filterBar(roles, queues) {
  return `<div class="card row">
    <div class="pills" id="role-pills">${roles.map((r) => `<button type="button" class="pill-btn ${state.roleFilter === r ? 'active' : ''}" data-role="${r}">${r === 'all' ? 'All roles' : r.toUpperCase()}</button>`).join('')}</div>
    <span class="spacer"></span>
    <select id="queue-sel" aria-label="Queue">${queues.map((q) => `<option value="${q}" ${state.queueFilter === q ? 'selected' : ''}>${q === 'all' ? 'All queues' : queueLabel(q)}</option>`).join('')}</select>
  </div>`;
}

function bindHabitFilters() {
  view.querySelectorAll('#role-pills [data-role]').forEach((b) => {
    b.onclick = async () => { state.roleFilter = b.dataset.role; await renderHabits(true); };
  });
  const qsel = document.getElementById('queue-sel');
  if (qsel) qsel.onchange = async () => { state.queueFilter = qsel.value; await renderHabits(true); };
}

// ---- Matches view -------------------------------------------------------------
async function renderMatches(force = false) {
  pageTitle.textContent = 'Matches';
  setActiveNav('matches');
  view.innerHTML = '<div class="container"><p class="muted pad">Loading match history…</p></div>';
  const o = await ensureOverview(force);
  const roles = ['all', 'adc', 'support', 'jungle', 'mid', 'top'];
  const queues = ['all', 'ranked_solo', 'ranked_flex', 'normal_draft', 'aram'];
  view.innerHTML = `<div class="container">
    ${filterBar(roles, queues)}
    <section class="card">
      <h2>All Loaded Matches (${o.games.length})</h2>
      <div class="tablewrap">${gamesTable(o.games)}</div>
    </section>
  </div>`;
  view.querySelectorAll('#role-pills [data-role]').forEach((b) => {
    b.onclick = async () => { state.roleFilter = b.dataset.role; await renderMatches(true); };
  });
  const qsel = document.getElementById('queue-sel');
  if (qsel) qsel.onchange = async () => { state.queueFilter = qsel.value; await renderMatches(true); };
  view.querySelectorAll('tr[data-id]').forEach((tr) => {
    tr.onclick = () => openMatch(tr.dataset.id);
  });
}

// ---- Visual Game Review (with Ward Cadence & Drought Inspector) ---------------
async function openMatch(id) {
  state.route = 'review';
  state.matchId = id;
  pageTitle.textContent = `Match Review · ${id}`;
  setActiveNav('matches');
  view.innerHTML = '<div class="container"><p class="muted pad">Loading game review &amp; timeline…</p></div>';

  const r = await invoke('get_review', { matchId: id });
  state.currentReview = r;
  const d = r.detail, tl = r.timeline;
  const wards = tl.wards || {};
  const droughts = wards.droughts || [];
  const wardEvents = wards.events || [];

  view.innerHTML = `<div class="container">
    <div class="row"><button id="back-btn" class="ghost small" type="button">← Back</button></div>
    <section class="card">
      <div class="row">
        <span class="wl ${d.win ? 'w' : 'l'}">${d.win ? 'W' : 'L'}</span>
        ${icon('champion', d.champion, 46)}
        <h2 style="margin:0;font-size:19px">${esc(d.champion)} ${esc(d.role || '')}</h2>
        ${d.vs ? `<span class="muted">vs</span>${icon('champion', d.vs, 34)}<h2 style="margin:0;font-size:19px">${esc(d.vs)}</h2>` : ''}
        <span class="spacer"></span>
        <span class="muted small">${day(Date.parse(d.playedAt))} · ${esc(queueLabel(d.queue))} · ${fmt(d.durationMin)}m · Patch ${esc(d.patch)}</span>
      </div>
      <div class="row" style="margin-top:12px;gap:20px">
        ${[['K/D/A', d.kda], ['KP', `${d.killParticipation}%`], ['CS/min', d.csPerMin], ['Dmg Share', `${d.damageShare}%`], ['Vision', d.visionScore], ['Control Wards', d.controlWardsBought], ['Time Dead', `${d.player.timeDeadPct}%`]]
          .map(([k, v]) => `<div><div class="muted small">${k}</div><div style="font-size:17px;font-weight:700">${esc(v)}</div></div>`).join('')}
        <span class="spacer"></span>
        <div><div class="muted small">Items</div>${icons('item', (d.items || []).filter((i) => !/Ward|Lens|Trinket/.test(i)), 28)}</div>
      </div>
    </section>

    <section class="card">
      <h2>Gold lead through the game</h2>
      <div id="gold" class="chart"></div>
      <div class="legend">
        <span><i class="swatch" style="background:var(--series-1)"></i>You vs ${esc(d.vs || 'lane')}</span>
        <span><i class="swatch" style="background:var(--series-2)"></i>Your team vs enemy</span>
        <span>✕ death</span><span>● kill/assist</span><span>▲ ally objective</span><span>▼ enemy objective</span>
      </div>
      <h3 style="margin-top:14px">Shop visits</h3>
      <div class="visits">${(tl.shopVisits || []).map((v) => `<div class="visit"><span class="t">${esc(v.time)}</span>${icons('item', v.items, 24)}</div>`).join('') || '<span class="muted small">None recorded.</span>'}</div>
    </section>

    <div class="grid2">
      <section class="card">
        <h2>Where you died</h2>
        <div class="mapwrap" id="map"></div>
        <ol class="deaths small" id="deathlist" style="margin-top:10px"></ol>
      </section>
      <section class="card">
        <h2>Key moments</h2>
        <div id="moments"></div>
      </section>
    </div>

    <section class="card">
      <div class="row">
        <h2 style="margin:0">Ward cadence &amp; blind droughts</h2>
        <span class="muted small">${wards.placed ?? 0} placed (${wards.controlPlaced ?? 0} control) · ${wards.killed ?? 0} cleared · Early ${wards.placedByPhase?.early ?? 0} / Mid ${wards.placedByPhase?.mid ?? 0} / Late ${wards.placedByPhase?.late ?? 0}</span>
      </div>
      ${droughts.length ? `<div class="row" style="margin-top:8px">${droughts.map((dr) => `<span class="drought-tag">Blind window: ${esc(dr.from)} → ${esc(dr.to)} (${dr.minutes}m)</span>`).join('')}</div>` : '<p class="small" style="color:var(--good);margin:8px 0 0">No ward droughts (&ge; 4.5 min) in this game.</p>'}
      <div class="ward-strip">
        ${wardEvents.map((w) => {
          const cls = w.wardType === 'CONTROL_WARD' ? 'cw' : w.wardType === 'BLUE_TRINKET' ? 'blue' : '';
          const tag = w.wardType === 'CONTROL_WARD' ? 'CW' : w.wardType === 'BLUE_TRINKET' ? 'Blue' : 'Yellow';
          return `<span class="ward-tag ${cls}">${esc(w.time)} · ${tag}${w.approxZone ? ` (~${esc(w.approxZone)})` : ''}</span>`;
        }).join('') || '<span class="muted small">No wards placed.</span>'}
      </div>
    </section>

    <section class="card">
      <h2>OP.GG Matchup Build Check</h2>
      <div id="build"><p class="muted small">Loading matchup benchmarks…</p></div>
    </section>

    <section class="card">
      <h2>Scoreboard</h2>
      <div class="tablewrap">${scoreboard(d)}</div>
    </section>
  </div>`;

  document.getElementById('back-btn').onclick = () => { state.route = 'dashboard'; state.matchId = null; renderDashboard(false); };
  goldChart(document.getElementById('gold'), r);
  deathMap(document.getElementById('map'), document.getElementById('deathlist'), r);
  document.getElementById('moments').innerHTML = (r.keyMoments || []).map((k) => `<div class="moment ${k.type === 'good-play' || k.type === 'swing-for' ? 'good' : 'bad'}">
    <div class="t">${esc(k.time)}</div><div><b>${esc(k.title)}</b></div><div class="small muted">${esc(k.detail)}</div></div>`).join('') || '<p class="muted small">Nothing stood out in this game.</p>';

  invoke('get_matchup', { matchId: id })
    .then((mu) => buildCheck(document.getElementById('build'), r, mu))
    .catch((e) => { document.getElementById('build').innerHTML = `<p class="muted small">${esc(e)}</p>`; });
}

function goldChart(el, r) {
  const s = r.series, tl = r.timeline, hasLane = s.some((p) => p.goldDiff !== null);
  if (!s.length) return;
  const W = 1040, H = 320, m = { l: 60, r: 118, t: 14, b: 74 };
  const all = s.flatMap((p) => [p.teamGoldDiff, hasLane ? p.goldDiff : 0]);
  let lo = Math.min(0, ...all), hi = Math.max(0, ...all);
  const tk = ticks(lo, hi, 5); lo = Math.min(lo, tk[0]); hi = Math.max(hi, tk[tk.length - 1]);
  const last = Math.max(1, s.length - 1);
  const x = (min) => m.l + ((W - m.l - m.r) * min) / last;
  const y = (v) => m.t + (H - m.t - m.b) * (1 - (v - lo) / (hi - lo));
  const line = (key) => s.map((p) => `${x(p.minute)},${y(p[key])}`).join(' ');
  const laneY = H - m.b + 30;
  const marks = [
    ...(tl.objectives || []).map((o) => ({ ...o, kind: 'obj' })),
    ...(tl.killsAndAssists || []).map((k) => ({ ...k, kind: 'ka' })),
    ...(tl.deaths || []).map((dth) => ({ ...dth, kind: 'death' })),
  ].filter((e) => e.minute <= last);
  const markSvg = (e) => {
    const cx = x(e.minute);
    if (e.kind === 'death') return `<g stroke="var(--critical)" stroke-width="2.4" stroke-linecap="round"><line x1="${cx - 4.5}" y1="${laneY - 4.5}" x2="${cx + 4.5}" y2="${laneY + 4.5}"/><line x1="${cx - 4.5}" y1="${laneY + 4.5}" x2="${cx + 4.5}" y2="${laneY - 4.5}"/></g>`;
    if (e.kind === 'ka') return `<circle cx="${cx}" cy="${laneY + 13}" r="3.2" fill="var(--good)"/>`;
    const yy = laneY - 15, up = e.team === 'ally';
    return `<path d="M${cx - 4.5},${yy + (up ? 4 : -4)} L${cx + 4.5},${yy + (up ? 4 : -4)} L${cx},${yy + (up ? -4.5 : 4.5)} Z" fill="${up ? 'var(--good)' : 'var(--critical)'}"/>`;
  };
  el.innerHTML = `<svg viewBox="0 0 ${W} ${H}">
    ${tk.map((t) => `<line x1="${m.l}" x2="${W - m.r}" y1="${y(t)}" y2="${y(t)}" stroke="${t === 0 ? 'var(--axis)' : 'var(--grid)'}"/><text x="${m.l - 6}" y="${y(t) + 4}" text-anchor="end">${t > 0 ? '+' : ''}${kfmt(t)}</text>`).join('')}
    ${s.filter((p) => p.minute % 5 === 0).map((p) => `<text x="${x(p.minute)}" y="${H - 4}" text-anchor="middle">${p.minute}:00</text>`).join('')}
    <polyline fill="none" stroke="var(--series-2)" stroke-width="2" stroke-linejoin="round" points="${line('teamGoldDiff')}"/>
    ${hasLane ? `<polyline fill="none" stroke="var(--series-1)" stroke-width="2" stroke-linejoin="round" points="${line('goldDiff')}"/>` : ''}
    ${marks.map(markSvg).join('')}
    <line id="cross" y1="${m.t}" y2="${laneY + 22}" stroke="var(--axis)" stroke-dasharray="3 3" visibility="hidden"/>
    <rect id="hit" x="${m.l}" y="${m.t}" width="${W - m.l - m.r}" height="${laneY + 22 - m.t}" fill="transparent"/></svg>`;
  const svg = el.querySelector('svg'), cross = el.querySelector('#cross'), hit = el.querySelector('#hit');
  hit.onmousemove = (ev) => {
    const box = svg.getBoundingClientRect();
    const sx = ((ev.clientX - box.left) / box.width) * W;
    const min = Math.max(0, Math.min(s.length - 1, Math.round(((sx - m.l) / (W - m.l - m.r)) * last)));
    cross.setAttribute('x1', x(min)); cross.setAttribute('x2', x(min)); cross.setAttribute('visibility', 'visible');
    const p = s[min];
    showTip(`<b>${min}:00</b>${hasLane ? `<div class="tl"><span>You vs lane</span><b>${signed(p.goldDiff)}</b></div>` : ''}
      <div class="tl"><span>Team gold</span><b>${signed(p.teamGoldDiff)}</b></div>
      <div class="tl muted"><span>CS ${p.cs}${p.csDiff !== null ? ` (${signed(p.csDiff)})` : ''}</span><span>Lv ${p.level}</span></div>`, ev);
  };
  hit.onmouseleave = () => { hideTip(); cross.setAttribute('visibility', 'hidden'); };
}

function deathMap(el, list, r) {
  const size = r.mapSize, tl = r.timeline;
  const px = (v) => (100 * v) / size, py = (v) => 100 - (100 * v) / size;
  const img = r.ddragonVersion ? `<img alt="" src="https://ddragon.leagueoflegends.com/cdn/${esc(r.ddragonVersion)}/img/map/map11.png">` : '';
  const deaths = (tl.deaths || []).filter((d) => d.x !== undefined && d.x !== null);
  el.innerHTML = `${img}<svg viewBox="0 0 100 100">
    ${(tl.killsAndAssists || []).filter((k) => k.x !== undefined && k.x !== null).map((k) => `<circle cx="${px(k.x)}" cy="${py(k.y)}" r="1.3" fill="var(--good)" stroke="#000" stroke-width=".3"/>`).join('')}
    ${deaths.map((d, i) => `<g data-d="${i}"><circle cx="${px(d.x)}" cy="${py(d.y)}" r="3.6" fill="var(--critical)" stroke="#fff" stroke-width=".6"/>
      <text x="${px(d.x)}" y="${py(d.y) + 1.3}" text-anchor="middle" style="fill:#fff;font-size:3.6px;font-weight:700">${i + 1}</text></g>`).join('')}</svg>`;
  const text = (d) => `<b>${esc(d.time)}</b> · ${esc(d.kind)} by ${esc(d.killedBy)}${(d.assistedBy || []).length ? ` + ${esc(d.assistedBy.join(', '))}` : ''} · ${esc(d.zone || '')}`;
  list.innerHTML = deaths.map((d) => `<li>${text(d)}</li>`).join('') || '<p class="muted">Zero deaths — clean game.</p>';
}

function buildCheck(el, r, mu) {
  if (!mu.available) { el.innerHTML = `<p class="muted small">${esc(mu.reason)}</p>`; return; }
  const me = r.detail.player, tl = r.timeline;
  const finished = (me.items || []).filter((i) => !/Ward|Lens|Trinket|Potion|Doran/.test(i));
  el.innerHTML = `
    <p class="small" style="margin-top:0">
      ${mu.headToHead ? `<b>${esc(mu.champion)}</b> wins <b>${mu.headToHead.winRate}%</b> vs ${esc(mu.opponent)} (${fmt(mu.headToHead.games)} games). ` : ''}
      ${mu.laneAdvantage ? `Lane advantage: <b>${esc(mu.laneAdvantage)}</b>. ` : ''}
      ${mu.playStyle ? `Style: <b>${esc(mu.playStyle)}</b>.` : ''}
    </p>
    <div class="kv small">
      <div></div><div class="h">You</div><div class="h">Most common (OP.GG)</div>
      <div class="h">Skill Order</div><div><code>${esc((tl.skillOrder || '').slice(0, 15))}</code></div><div><code>${esc(mu.skillOrder || '–')}</code></div>
      <div class="h">Items</div><div>${icons('item', finished, 28)}</div><div>${(mu.coreBuilds || []).map((b) => `<div class="row" style="gap:6px;margin-bottom:4px">${icons('item', b.items, 26, '<span class="muted">→</span>')}<span class="muted">${b.winRate}% (${fmt(b.games)}g)</span></div>`).join('')}</div>
    </div>`;
}

function scoreboard(d) {
  const maxDmg = Math.max(1, ...d.teams.flatMap((t) => t.players.map((p) => p.damageToChamps || 0)));
  const team = (t) => `<tr><th colspan="8">${t.isPlayersTeam ? 'Your team' : 'Enemy team'} · ${t.win ? 'Victory' : 'Defeat'} · ${t.kills} kills · towers ${t.objectives.towers ?? 0} · dragons ${t.objectives.dragons ?? 0} · barons ${t.objectives.barons ?? 0}</th></tr>
    ${t.players.map((p) => `<tr class="${t.isPlayersTeam && p.champion === d.champion && p.role === d.role ? 'me' : ''}"><td>${champ(p.champion, 24)}</td><td class="muted">${esc(p.role || '')}</td><td class="num">${esc(p.kda)}</td>
      <td class="num">${p.cs}</td><td class="num">${fmt(p.gold)}</td>
      <td style="min-width:140px"><div class="row" style="flex-wrap:nowrap;gap:6px"><div class="bar" style="flex:1;margin:0;height:6px"><i style="width:${(100 * p.damageToChamps) / maxDmg}%"></i></div><span class="small" style="min-width:44px;text-align:right">${fmt(p.damageToChamps)}</span></div></td>
      <td class="num">${p.visionScore}</td><td>${icons('item', (p.items || []).filter((i) => !/Ward|Lens|Trinket/.test(i)), 22)}</td></tr>`).join('')}`;
  return `<table><thead><tr><th>Champion</th><th>Role</th><th class="num">K/D/A</th><th class="num">CS</th><th class="num">Gold</th><th>Damage</th><th class="num">Vis</th><th>Items</th></tr></thead>
    <tbody>${d.teams.slice().sort((a) => (a.isPlayersTeam ? -1 : 1)).map(team).join('')}</tbody></table>`;
}

// ---- Draft & Matchup Helper (Live Champ Select + 1-Click Import + Challenger Brief) ---
const draftState = {
  role: 'adc',
  myChampion: '',
  enemyLaner: '',
  allies: '',
  enemies: '',
  bans: '',
  liveActive: false,
  lastAnalysis: null,
};

async function renderDraft(syncLcu = true) {
  pageTitle.textContent = 'Draft & Matchup';
  setActiveNav('draft');

  // Ensure cached_records are warm so personal champion pool recommendations work immediately.
  if (!state.overview) {
    try { await ensureOverview(false); } catch { /* allow offline draft sim */ }
  }

  let lcuBanner = '';
  if (syncLcu) {
    try {
      const cs = await invoke('get_champ_select');
      if (cs?.active) {
        draftState.liveActive = true;
        draftState.role = cs.myRole || draftState.role;
        if (cs.myChampion) draftState.myChampion = cs.myChampion;
        if (cs.enemyLaner) draftState.enemyLaner = cs.enemyLaner;
        draftState.allies = (cs.myTeam || []).map((s) => s.champion).filter(Boolean).join(', ');
        draftState.enemies = (cs.theirTeam || []).map((s) => s.champion).filter(Boolean).join(', ');
        draftState.bans = (cs.bans || []).join(', ');
        lcuBanner = '<div class="card banner small"><b>Live Champ Select synced from League Client!</b> Pick recommendations, 1-click imports, and comp pivots update automatically.</div>';
      } else {
        draftState.liveActive = false;
      }
    } catch {
      draftState.liveActive = false;
    }
  }

  const champs = art.championList || [];
  const listHtml = `<datalist id="champ-datalist">${champs.map((c) => `<option value="${esc(c)}"></option>`).join('')}</datalist>`;

  view.innerHTML = `<div class="container">
    ${listHtml}
    ${lcuBanner}
    <section class="card">
      <div class="row" style="margin-bottom:10px">
        <h2 style="margin:0">${draftState.liveActive ? 'Live Champ Select' : 'Champ Select Helper & Pre-Game Planner'}</h2>
        <span class="spacer"></span>
        <button id="draft-sync-lcu" type="button">Sync Live Champ Select</button>
        <button id="draft-analyze" class="primary" type="button">Analyze Draft</button>
      </div>
      <div class="draft-inputs">
        <div class="field">
          <label for="d-role">Your Role</label>
          <select id="d-role">
            ${['adc', 'support', 'jungle', 'mid', 'top'].map((r) => `<option value="${r}" ${draftState.role === r ? 'selected' : ''}>${r.toUpperCase()}</option>`).join('')}
          </select>
        </div>
        <div class="field">
          <label for="d-my-champ">Your Champion (optional)</label>
          <input id="d-my-champ" type="text" list="champ-datalist" placeholder="e.g. Lucian" value="${esc(draftState.myChampion)}" />
        </div>
        <div class="field">
          <label for="d-opp-champ">Enemy Laner (optional)</label>
          <input id="d-opp-champ" type="text" list="champ-datalist" placeholder="e.g. Smolder" value="${esc(draftState.enemyLaner)}" />
        </div>
        <div class="field">
          <label for="d-allies">Your Team (comma-separated)</label>
          <input id="d-allies" type="text" placeholder="Garen, Viego, Ahri, Lucian, Thresh" value="${esc(draftState.allies)}" />
        </div>
        <div class="field">
          <label for="d-enemies">Enemy Team (comma-separated)</label>
          <input id="d-enemies" type="text" placeholder="Aatrox, Amumu, Malzahar, Smolder, Soraka" value="${esc(draftState.enemies)}" />
        </div>
        <div class="field">
          <label for="d-bans">Bans (comma-separated)</label>
          <input id="d-bans" type="text" placeholder="Caitlyn, Draven" value="${esc(draftState.bans)}" />
        </div>
      </div>
    </section>
    <div id="draft-out"><div class="card muted small">Click <b>Analyze Draft</b> (or enter Champ Select in League) to score your champion pool, inspect enemy threats, import runes/spells in 1 click, and build your pre-game game plan.</div></div>
  </div>`;

  const splitNames = (s) => String(s || '').split(',').map((x) => x.trim()).filter(Boolean);
  const runDraftAnalysis = async () => {
    draftState.role = document.getElementById('d-role').value;
    draftState.myChampion = document.getElementById('d-my-champ').value.trim();
    draftState.enemyLaner = document.getElementById('d-opp-champ').value.trim();
    draftState.allies = document.getElementById('d-allies').value.trim();
    draftState.enemies = document.getElementById('d-enemies').value.trim();
    draftState.bans = document.getElementById('d-bans').value.trim();

    const allies = splitNames(draftState.allies);
    if (draftState.myChampion && !allies.some((a) => a.toLowerCase() === draftState.myChampion.toLowerCase())) allies.push(draftState.myChampion);
    const enemies = splitNames(draftState.enemies);
    if (draftState.enemyLaner && !enemies.some((e) => e.toLowerCase() === draftState.enemyLaner.toLowerCase())) enemies.push(draftState.enemyLaner);

    const outEl = document.getElementById('draft-out');
    outEl.innerHTML = '<div class="card muted small">Analyzing team comps, your champion pool, and OP.GG matchup data…</div>';

    try {
      const res = await invoke('analyze_draft_cmd', {
        input: {
          myRole: draftState.role,
          myChampion: draftState.myChampion || null,
          enemyLaner: draftState.enemyLaner || null,
          allies,
          enemies,
          bans: splitNames(draftState.bans),
        },
      });
      draftState.lastAnalysis = res;
      renderDraftResults(outEl, res);
    } catch (err) {
      outEl.innerHTML = `<div class="card error small">${esc(err)}</div>`;
    }
  };

  document.getElementById('draft-sync-lcu').onclick = () => renderDraft(true);
  document.getElementById('draft-analyze').onclick = runDraftAnalysis;

  if (draftState.liveActive || draftState.myChampion || draftState.enemies) {
    await runDraftAnalysis();
  }
}

function renderDraftResults(container, res) {
  const opgg = res.opgg || null;
  const runes = opgg?.runes || null;
  const spells = opgg?.summonerSpells || null;
  const spellIds = opgg?.summonerSpellIds || null;
  const core = opgg?.coreBuilds?.[0]?.items || [];
  const tp = res.teamProfile || {};
  const gp = res.gamePlan || {};

  container.innerHTML = `<div class="container" style="margin:0;max-width:none">
    <div class="grid2">
      <section class="card">
        <h2>Best Picks From Your ${esc(res.role.toUpperCase())} Pool</h2>
        ${(res.recommendations || []).length ? `<div class="grid2" style="gap:10px">${res.recommendations.map((rec, i) => `
          <div class="rec-card ${i === 0 ? 'top-pick' : ''}">
            <div class="row">
              ${champ(rec.champion, 28)}
              <span class="spacer"></span>
              <button type="button" class="small" data-pick-champ="${esc(rec.champion)}">Select</button>
            </div>
            <div class="small muted">${rec.reasons.map((x) => `• ${esc(x)}`).join('<br>')}</div>
          </div>`).join('')}</div>` : '<p class="muted small">Load your Dashboard first (or play a few games in this role) so lol-coach can score picks from your own champion pool.</p>'}
      </section>

      <section class="card">
        <div class="row" style="margin-bottom:8px">
          <h2 style="margin:0">1-Click Client Import &amp; Core Build</h2>
          <span class="spacer"></span>
          ${opgg ? `<span class="muted small">${esc(opgg.source || 'OP.GG')}</span>` : ''}
        </div>
        ${res.myChampion && opgg ? `
          <div class="row" style="margin-bottom:10px">
            <button id="btn-import-runes" class="primary" type="button" ${runes ? '' : 'disabled'}>Import Runes to League</button>
            <button id="btn-import-spells" type="button" ${(spellIds || spells) ? '' : 'disabled'}>Import Spells (${esc(state.settings?.flashKey || 'F')}-Flash)</button>
          </div>
          ${runes ? `<div class="small" style="margin-bottom:8px"><b>Runes:</b> ${esc(runes.keystone || '')}${runes.primary?.length ? `, ${esc(runes.primary.join(', '))}` : ''}${runes.secondary?.length ? ` · ${esc(runes.secondary.join(', '))}` : ''}</div>` : ''}
          ${core.length ? `<div class="row small" style="margin-bottom:6px"><b>Core:</b> ${icons('item', core, 26, '<span class="muted">→</span>')}</div>` : ''}
          ${opgg.skillOrder ? `<div class="small muted">Skill order: <code>${esc(opgg.skillOrder.slice(0, 15))}</code></div>` : ''}
          <div id="import-status" class="small muted" style="margin-top:8px"></div>
        ` : '<p class="muted small">Enter or lock your champion above to load OP.GG runes, summoner spells, and 1-click League Client import.</p>'}
      </section>
    </div>

    <div class="grid2">
      <section class="card">
        <h2>Comp-Aware Build Pivots</h2>
        <div class="row" style="margin-bottom:10px">
          <span class="threat-badge">Your Team: <b>${tp.ad ?? 0} AD</b> / <b>${tp.ap ?? 0} AP</b> · ${tp.tanks ?? 0} Tank</span>
          ${(res.enemyThreats || []).map((t) => `<span class="threat-badge ${esc(t.severity)}">${esc(t.label)}: <b>${esc((t.champions || []).join(', '))}</b></span>`).join('')}
        </div>
        ${(tp.warnings || []).map((w) => `<div class="pivot-card medium small"><b>Comp note:</b> ${esc(w)}</div>`).join('')}
        ${(res.situationalPivots || []).length ? res.situationalPivots.map((p) => `
          <div class="pivot-card ${esc(p.priority)} small">
            <div><b>${esc(p.category)}:</b> ${esc(p.item)}</div>
            <div class="muted">${esc(p.reason)} <i>(${esc(p.when)})</i></div>
          </div>`).join('') : '<p class="muted small">Add enemy champions above to get comp-specific anti-heal, armor pen, QSS/Cleanse, and MR pivots.</p>'}
      </section>

      <section class="card">
        <div class="row" style="margin-bottom:10px">
          <h2 style="margin:0">Pre-Game "Challenger Earpiece" Plan</h2>
          <span class="spacer"></span>
          <button id="btn-challenger-brief" class="primary small" type="button">Ask Challenger Coach</button>
        </div>
        <div style="display:grid;gap:10px" class="small">
          <div class="plan-step"><h3>Early Game (Lv 1–6)</h3><div>${esc(gp.early || '')}</div></div>
          <div class="plan-step"><h3>Mid Game (14–25m)</h3><div>${esc(gp.mid || '')}</div></div>
          <div class="plan-step"><h3>Win Condition</h3><div>${esc(gp.winCondition || '')}</div></div>
          ${(gp.focusReminders || []).length ? `<div class="plan-step"><h3>Active Focus Reminders</h3><div>${gp.focusReminders.map((x) => `• ${esc(x)}`).join('<br>')}</div></div>` : ''}
        </div>
      </section>
    </div>
  </div>`;

  container.querySelectorAll('[data-pick-champ]').forEach((b) => {
    b.onclick = () => {
      document.getElementById('d-my-champ').value = b.dataset.pickChamp;
      document.getElementById('draft-analyze').click();
    };
  });

  const btnRunes = document.getElementById('btn-import-runes');
  if (btnRunes && runes) {
    btnRunes.onclick = async () => {
      const st = document.getElementById('import-status');
      st.textContent = 'Importing rune page into League Client…';
      try {
        const r = await invoke('import_runes_cmd', {
          req: {
            champion: res.myChampion,
            primaryTreeId: runes.primaryTreeId || null,
            secondaryTreeId: runes.secondaryTreeId || null,
            primaryTree: runes.primaryTree || null,
            secondaryTree: runes.secondaryTree || null,
            primaryIds: runes.primaryIds || null,
            secondaryIds: runes.secondaryIds || null,
            statModIds: runes.statModIds || null,
            keystone: runes.keystone || null,
            primary: runes.primary || null,
            secondary: runes.secondary || null,
          },
        });
        st.innerHTML = `<span style="color:var(--good)">✓ ${esc(r.message)}</span>`;
        showToast(r.message);
      } catch (err) {
        st.innerHTML = `<span style="color:var(--critical)">${esc(err)}</span>`;
      }
    };
  }

  const btnSpells = document.getElementById('btn-import-spells');
  if (btnSpells) {
    btnSpells.onclick = async () => {
      const st = document.getElementById('import-status');
      st.textContent = 'Updating Summoner Spells in Champ Select…';
      try {
        const r = await invoke('import_spells_cmd', {
          req: {
            spellIds: Array.isArray(spellIds) ? spellIds : null,
            spellNames: Array.isArray(spells) ? spells : null,
          },
        });
        st.innerHTML = `<span style="color:var(--good)">✓ ${esc(r.message)} (Flash on ${esc(r.flashKey)})</span>`;
        showToast(r.message);
      } catch (err) {
        st.innerHTML = `<span style="color:var(--critical)">${esc(err)}</span>`;
      }
    };
  }

  const btnCoach = document.getElementById('btn-challenger-brief');
  if (btnCoach && res.challengerPrompt) {
    btnCoach.onclick = () => {
      toggleChat(true);
      startChat(res.challengerPrompt);
    };
  }
}

// ---- Live Client & Single-Monitor Overlay View --------------------------------
async function renderLive() {
  pageTitle.textContent = 'Live & Overlay';
  setActiveNav('live');
  view.innerHTML = '<div class="container"><p class="muted pad">Checking League Client, Overlay &amp; Spectator…</p></div>';
  const [lcu, ov] = await Promise.all([
    invoke('get_lcu_status'),
    invoke('get_overlay_state').catch(() => ({ visible: false, clickThrough: true, isMock: false })),
  ]);
  updateLcuBadge(lcu);

  let live = { inGame: false };
  let liveErr = null;
  try {
    live = await invoke('get_live_game');
  } catch (e) {
    liveErr = String(e);
  }

  view.innerHTML = `<div class="container">
    <section class="card">
      <div class="row" style="margin-bottom:8px">
        <h2 style="margin:0">Single-Monitor In-Game Overlay ("Challenger Earpiece")</h2>
        <span class="spacer"></span>
        <span class="status-box ${ov.visible ? 'ok' : ''}" style="padding:4px 10px">
          ${ov.visible ? (ov.isMock ? 'Preview Active' : 'Overlay Visible') : 'Overlay Hidden'} · ${ov.clickThrough ? 'Click-Through Locked' : 'Unlocked (Draggable)'}
        </span>
      </div>
      <p class="muted small" style="margin:0 0 12px">
        Renders a lightweight frosted HUD directly over League using Riot's official Live Client Data API (<code>127.0.0.1:2999</code>) — live CS/min, lane &amp; team item-gold diff, active focus progress, and timing-aware coaching nudges.
        <b>Set League's Video Mode to Borderless</b> so the overlay displays cleanly on a single monitor.
      </p>
      <div class="row" style="margin-bottom:10px">
        <button id="ov-preview" class="primary" type="button">Preview Overlay (Mock Match)</button>
        <button id="ov-unlock" type="button">${ov.clickThrough ? 'Unlock to Drag / Move' : 'Lock Click-Through'}</button>
        <button id="ov-hide" class="ghost" type="button">Hide Overlay</button>
      </div>
      <div class="small muted">
        Global in-game hotkeys: <span class="kbd">Ctrl+Shift+H</span> Show / Hide overlay · <span class="kbd">Ctrl+Shift+O</span> Unlock drag / Lock click-through
      </div>
    </section>

    <section class="card">
      <h2>Local League Client (LCU)</h2>
      <div class="row">
        <span class="status-box ${lcu.connected ? 'ok' : ''}">
          <b>Status:</b> ${lcu.connected ? esc(lcu.phaseLabel) : 'Not detected (launch League of Legends)'}
          ${lcu.summonerRiotId ? ` · Signed in as <b>${esc(lcu.summonerRiotId)}</b>` : ''}
          ${lcu.detectedPlatform ? ` (${esc(lcu.detectedPlatform.toUpperCase())})` : ''}
        </span>
        <button id="recheck-lcu" type="button">Re-check Client</button>
      </div>
      <p class="muted small" style="margin:10px 0 0">Reads League's local lockfile without burning Riot API quota. Automatically detects Champ Select, launches the HUD when a match starts, and refreshes your scorecards when the match ends.</p>
    </section>

    <section class="card">
      <h2>Active Match (Riot Spectator v5)</h2>
      ${liveErr ? `<p class="muted small">${esc(liveErr)}</p>` : live.inGame ? `
        <p class="small"><b>${esc(queueLabel(live.queue))}</b> · ${live.minutesElapsed}m elapsed</p>
        <div class="grid2">
          <div><h3>Blue Team</h3>${live.blueTeam.map((p) => `<div class="row" style="margin:6px 0">${champ(p.champion, 26)}<span>${p.isPlayer ? `<b>${esc(p.riotId)} (You)</b>` : esc(p.riotId || '')}</span></div>`).join('')}</div>
          <div><h3>Red Team</h3>${live.redTeam.map((p) => `<div class="row" style="margin:6px 0">${champ(p.champion, 26)}<span>${p.isPlayer ? `<b>${esc(p.riotId)} (You)</b>` : esc(p.riotId || '')}</span></div>`).join('')}</div>
        </div>
      ` : '<p class="muted small">Not currently in an active match.</p>'}
    </section>
  </div>`;

  document.getElementById('ov-preview').onclick = async () => {
    await invoke('set_overlay_visible', { visible: true, mock: true });
    showToast('Overlay preview opened — drag the top bar to position it, then press Ctrl+Shift+O to lock.');
    await renderLive();
  };
  document.getElementById('ov-unlock').onclick = async () => {
    const res = await invoke('toggle_overlay_click_through');
    showToast(res.clickThrough ? 'Overlay locked (click-through)' : 'Overlay unlocked — drag to reposition');
    await renderLive();
  };
  document.getElementById('ov-hide').onclick = async () => {
    await invoke('set_overlay_visible', { visible: false, mock: false });
    await renderLive();
  };
  document.getElementById('recheck-lcu').onclick = () => renderLive();
}

// ---- Settings & First-Run Onboarding View -------------------------------------
async function renderSettings(notice = '') {
  pageTitle.textContent = 'Settings';
  setActiveNav('settings');
  const s = await invoke('get_settings');
  state.settings = s;

  view.innerHTML = `<div class="container">
    ${notice ? `<div class="card banner small">${esc(notice)}</div>` : ''}
    <section class="card">
      <h2>Riot API &amp; Account</h2>
      <p class="muted small" style="margin-top:0">
        Your key is saved locally in <code>${esc(s.configFile)}</code> (owner-only permissions) and shared with the Claude Code plugin.
        Development keys last 24 hours; for permanent personal use, register a <b>Personal API Key</b> at
        <a href="#" id="open-riot-portal">developer.riotgames.com</a>.
      </p>
      <form id="settings-form" class="form-grid">
        <div class="field">
          <label for="s-riot-id">Riot ID (GameName#TAG)</label>
          <div class="row" style="flex-wrap:nowrap">
            <input id="s-riot-id" type="text" placeholder="Baja#42069" value="${esc(s.riotId)}" />
            <button id="detect-lcu" type="button">Auto-detect from League</button>
          </div>
        </div>
        <div class="field">
          <label for="s-platform">Server / Platform</label>
          <select id="s-platform">${s.platforms.map((p) => `<option value="${p}" ${p === s.platform ? 'selected' : ''}>${p.toUpperCase()}</option>`).join('')}</select>
        </div>
        <div class="field">
          <label for="s-api-key">Riot API Key ${s.hasApiKey ? `<span class="muted">(saved: ${esc(s.apiKeyPreview)} via ${esc(s.apiKeySource)})</span>` : ''}</label>
          <input id="s-api-key" type="password" placeholder="${s.hasApiKey ? 'Leave blank to keep current key, or paste a new RGAPI- key…' : 'RGAPI-xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx'}" autocomplete="off" />
        </div>

        <hr style="border:0;border-top:1px solid var(--border);width:100%">
        <h3 style="margin:0">AI Coach Chat</h3>
        <div class="field">
          <label for="s-chat-mode">Coach Engine</label>
          <select id="s-chat-mode">
            <option value="auto" ${s.chatMode === 'auto' ? 'selected' : ''}>Auto (Anthropic API key if set, else Claude Code CLI)</option>
            <option value="claude_cli" ${s.chatMode === 'claude_cli' ? 'selected' : ''}>Local Claude Code CLI (uses your Claude subscription)</option>
            <option value="anthropic_api" ${s.chatMode === 'anthropic_api' ? 'selected' : ''}>Direct Anthropic API Key (standalone, no CLI needed)</option>
          </select>
        </div>
        <div class="field">
          <label for="s-anthropic-key">Optional Anthropic API Key ${s.hasAnthropicKey ? `<span class="muted">(saved: ${esc(s.anthropicKeyPreview)})</span>` : ''}</label>
          <input id="s-anthropic-key" type="password" placeholder="${s.hasAnthropicKey ? 'Leave blank to keep current key…' : 'sk-ant-...'}" autocomplete="off" />
        </div>

        <hr style="border:0;border-top:1px solid var(--border);width:100%">
        <h3 style="margin:0">In-Game Overlay &amp; Client Import</h3>
        <div class="field">
          <label for="s-flash-key">Flash Key (for 1-click Summoner Spell import)</label>
          <select id="s-flash-key">
            <option value="F" ${s.flashKey === 'F' ? 'selected' : ''}>Flash on F</option>
            <option value="D" ${s.flashKey === 'D' ? 'selected' : ''}>Flash on D</option>
          </select>
        </div>
        <label class="check-row"><input id="s-overlay-enabled" type="checkbox" ${s.overlayEnabled ? 'checked' : ''} /><span>Enable single-monitor In-Game Overlay HUD (Borderless mode)</span></label>
        <label class="check-row"><input id="s-overlay-auto" type="checkbox" ${s.overlayAutoShow ? 'checked' : ''} /><span>Auto-show overlay when a League match starts and hide when it ends</span></label>
        <label class="check-row"><input id="s-tray" type="checkbox" ${s.minimizeToTray ? 'checked' : ''} /><span>Minimize to system tray when closing window</span></label>
        <label class="check-row"><input id="s-notify" type="checkbox" ${s.autoNotify ? 'checked' : ''} /><span>Send desktop notification when a League match finishes</span></label>
        <div class="field">
          <label for="s-lcu-path">Custom League of Legends install folder (optional)</label>
          <input id="s-lcu-path" type="text" placeholder="Auto-detected on Windows & macOS" value="${esc(s.lcuPath)}" />
        </div>

        <div class="row">
          <button class="primary" type="submit">Save &amp; Verify Connection</button>
          <button id="test-only" type="button">Test Current Key</button>
        </div>
        <div id="verify-out"></div>
      </form>
    </section>
  </div>`;

  document.getElementById('open-riot-portal').onclick = (e) => {
    e.preventDefault();
    openExternal('https://developer.riotgames.com/app-type');
  };

  document.getElementById('detect-lcu').onclick = async () => {
    try {
      const lcu = await invoke('detect_lcu_account');
      updateLcuBadge(lcu);
      if (lcu.summonerRiotId) document.getElementById('s-riot-id').value = lcu.summonerRiotId;
      if (lcu.detectedPlatform) document.getElementById('s-platform').value = lcu.detectedPlatform;
      showToast(`Detected ${lcu.summonerRiotId || 'League Client'}`);
    } catch (err) {
      showToast(String(err));
    }
  };

  const runVerify = async () => {
    const box = document.getElementById('verify-out');
    box.innerHTML = '<div class="status-box">Testing Riot API key…</div>';
    const res = await invoke('test_connection');
    if (res.apiKeyValid) {
      box.innerHTML = `<div class="status-box ok"><b>Connected!</b> ${esc(res.player || `Key valid on ${res.defaultPlatform}`)}</div>`;
      state.overview = null;
      art = await invoke('get_static_data').catch(() => art);
    } else {
      box.innerHTML = `<div class="status-box bad"><b>Could not verify:</b> ${esc(res.error || res.playerError || 'Invalid key')}</div>`;
    }
  };

  document.getElementById('test-only').onclick = runVerify;
  document.getElementById('settings-form').onsubmit = async (e) => {
    e.preventDefault();
    try {
      const updated = await invoke('update_settings', {
        update: {
          riotId: document.getElementById('s-riot-id').value,
          platform: document.getElementById('s-platform').value,
          apiKey: document.getElementById('s-api-key').value || undefined,
          anthropicApiKey: document.getElementById('s-anthropic-key').value || undefined,
          chatMode: document.getElementById('s-chat-mode').value,
          flashKey: document.getElementById('s-flash-key').value,
          overlayEnabled: document.getElementById('s-overlay-enabled').checked,
          overlayAutoShow: document.getElementById('s-overlay-auto').checked,
          minimizeToTray: document.getElementById('s-tray').checked,
          autoNotify: document.getElementById('s-notify').checked,
          lcuPath: document.getElementById('s-lcu-path').value,
        },
      });
      state.settings = updated;
      document.getElementById('s-api-key').value = '';
      document.getElementById('s-anthropic-key').value = '';
      showToast('Settings saved');
      await runVerify();
    } catch (err) {
      document.getElementById('verify-out').innerHTML = `<div class="status-box bad">${esc(err)}</div>`;
    }
  };
}

// ---- Coach Chat Drawer --------------------------------------------------------
const chatEl = document.getElementById('chat');
const chatLog = document.getElementById('chatlog');
const chatInput = document.getElementById('chatinput');
const chatSend = document.getElementById('chatsend');
const chatStop = document.getElementById('chatstop');

let chatSession = null;
let chatHistory = [];
let chatBusy = false;
let currentBubble = null;
let currentStatus = null;
let currentText = '';

function md(text) {
  const inline = (t) => esc(t).replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>').replace(/`([^`]+)`/g, '<code>$1</code>');
  const out = [];
  let list = null;
  const close = () => { if (list) { out.push(`</${list}>`); list = null; } };
  for (const block of String(text).split(/\n{2,}/)) {
    for (const line of block.split('\n')) {
      const b = line.match(/^\s*[-*]\s+(.*)$/), n = line.match(/^\s*\d+[.)]\s+(.*)$/), h = line.match(/^#{1,6}\s+(.*)$/);
      if (b || n) {
        const kind = b ? 'ul' : 'ol';
        if (list !== kind) { close(); out.push(`<${kind}>`); list = kind; }
        out.push(`<li>${inline((b || n)[1])}</li>`);
      } else if (line.trim()) {
        close();
        out.push(h ? `<p><b>${inline(h[1])}</b></p>` : `<p>${inline(line)}</p>`);
      }
    }
    close();
  }
  return out.join('');
}

function buildChatContext() {
  const parts = [];
  if (state.overview) {
    const o = state.overview;
    parts.push(`Player: ${o.riotId} (${o.platform}).`);
    if (o.plan?.goal) parts.push(`Goal: ${o.plan.goal.current} -> ${o.plan.goal.target} (${o.plan.goal.lpToGo} LP to go).`);
    if (o.habits?.overall) {
      const ov = o.habits.overall;
      parts.push(`Recent (${o.habits.sample.games}g, role=${state.roleFilter}): ${ov.winRate}% WR, ${ov.kda} KDA, ${ov.csPerMin} CS/m, ${ov.controlWardsPerGame} CWs/g.`);
    }
  }
  if (state.route === 'review' && state.currentReview) {
    const d = state.currentReview.detail;
    const w = state.currentReview.timeline?.wards;
    parts.push(`Viewing match ${d.matchId}: ${d.win ? 'WIN' : 'LOSS'} ${d.champion} vs ${d.vs || '?'} (${d.kda}, ${d.csPerMin} CS/m, ${w?.placed ?? 0} wards, ${(w?.droughts || []).length} ward droughts).`);
  }
  if (state.route === 'draft' && draftState.lastAnalysis) {
    const a = draftState.lastAnalysis;
    parts.push(`In Draft/Matchup: role=${a.role}, champ=${a.myChampion || 'undecided'}, vs=${a.enemyLaner || 'unknown'}.`);
  }
  return parts.join('\n');
}

function renderChatStarters() {
  const ideas = state.route === 'review'
    ? ['Review my wards and macro in this game', 'What was my biggest mistake here?', 'Was my build optimal for this matchup?']
    : state.route === 'draft'
      ? ['Give me a 15-second lane & win-condition plan for this draft', 'Which situational items matter most against this enemy comp?', 'Should I play aggressive or scale in this matchup?']
      : ['How am I tracking toward my rank goal?', 'What should I focus on in my next session?', 'Review my recent warding and deaths'];
  chatLog.innerHTML = `<div class="muted small">Ask about your games, draft, ward habits, builds, or coaching plan.</div>
    <div class="starters">${ideas.map((t) => `<button type="button" data-starter="${esc(t)}">${esc(t)}</button>`).join('')}</div>`;
  chatLog.querySelectorAll('[data-starter]').forEach((b) => { b.onclick = () => startChat(b.dataset.starter); });
}

function addMsg(cls, html) {
  const el = document.createElement('div');
  el.className = `msg ${cls}`;
  el.innerHTML = html;
  chatLog.appendChild(el);
  chatLog.scrollTop = chatLog.scrollHeight;
  return el;
}

async function startChat(message) {
  message = message.trim();
  if (!message || chatBusy) return;
  chatBusy = true;
  chatSend.disabled = true;
  chatStop.hidden = false;
  chatInput.value = '';
  if (chatLog.querySelector('.starters')) chatLog.innerHTML = '';
  addMsg('user', esc(message));
  currentBubble = addMsg('coach', '');
  currentStatus = document.createElement('div');
  currentStatus.className = 'working';
  currentStatus.textContent = 'Thinking…';
  chatLog.appendChild(currentStatus);
  currentText = '';

  const historySnapshot = chatHistory.slice(-12);
  chatHistory.push({ role: 'user', content: message });

  try {
    await invoke('send_chat', {
      message,
      sessionId: chatSession,
      context: buildChatContext(),
      history: historySnapshot,
    });
  } catch (err) {
    handleChatEvent({ type: 'done', error: String(err) });
  }
}

function handleChatEvent(e) {
  if (e.type === 'text' && currentBubble) {
    currentText += e.delta || '';
    currentBubble.innerHTML = md(currentText);
    if (currentStatus) currentStatus.textContent = 'Writing…';
  } else if (e.type === 'tool' && currentStatus) {
    currentStatus.textContent = e.label || 'Working…';
  } else if (e.type === 'done') {
    if (e.sessionId) chatSession = e.sessionId;
    if (currentText) chatHistory.push({ role: 'assistant', content: currentText });
    if (e.error && currentBubble) {
      currentBubble.classList.add('error');
      currentBubble.innerHTML = `${currentText ? md(currentText) : ''}<p>${esc(e.error)}</p>`;
    }
    if (currentBubble && !currentBubble.innerHTML) currentBubble.remove();
    if (currentStatus) currentStatus.remove();
    currentBubble = null;
    currentStatus = null;
    chatBusy = false;
    chatSend.disabled = false;
    chatStop.hidden = true;
    chatInput.focus();
    if (e.planChanged) {
      state.overview = null;
      if (state.route === 'dashboard') renderDashboard(true);
    }
  }
  chatLog.scrollTop = chatLog.scrollHeight;
}

function toggleChat(open) {
  chatEl.hidden = !open;
  document.getElementById('chat-toggle').setAttribute('aria-expanded', String(open));
  if (open) {
    if (!chatLog.children.length) renderChatStarters();
    chatInput.focus();
  }
}

document.getElementById('chat-toggle').onclick = () => toggleChat(chatEl.hidden);
document.getElementById('chatclose').onclick = () => toggleChat(false);
document.getElementById('chatnew').onclick = () => {
  if (chatBusy) return;
  chatSession = null;
  chatHistory = [];
  renderChatStarters();
};
chatStop.onclick = async () => {
  await invoke('stop_chat');
  handleChatEvent({ type: 'done', error: 'Stopped.' });
};
document.getElementById('chatform').onsubmit = (e) => { e.preventDefault(); startChat(chatInput.value); };
chatInput.onkeydown = (e) => { if (e.key === 'Enter' && !e.shiftKey) { e.preventDefault(); startChat(chatInput.value); } };

// ---- Router & global listeners ------------------------------------------------
async function renderCurrent(force = false) {
  hideTip();
  try {
    if (state.route === 'settings') return await renderSettings();
    if (state.route === 'live') return await renderLive();
    if (state.route === 'draft') return await renderDraft(true);
    if (state.route === 'review' && state.matchId) return await openMatch(state.matchId);
    if (state.route === 'habits') return await renderHabits(force);
    if (state.route === 'matches') return await renderMatches(force);
    return await renderDashboard(force);
  } catch (err) {
    view.innerHTML = `<div class="container"><div class="card error">
      <h2>Could not load data</h2>
      <p>${esc(err)}</p>
      <div class="row"><button id="go-settings" class="primary" type="button">Open Settings</button><button id="retry-load" type="button">Retry</button></div>
    </div></div>`;
    document.getElementById('go-settings').onclick = () => { state.route = 'settings'; renderSettings(); };
    document.getElementById('retry-load').onclick = () => renderCurrent(true);
  }
}

document.querySelectorAll('.nav-item').forEach((b) => {
  b.onclick = () => {
    state.route = b.dataset.route;
    state.matchId = null;
    renderCurrent(false);
  };
});

document.getElementById('refresh-btn').onclick = () => {
  state.overview = null;
  renderCurrent(true);
};

document.addEventListener('click', (ev) => {
  const chip = ev.target.closest?.('[data-open-match]');
  if (chip) openMatch(chip.dataset.openMatch);
});
document.addEventListener('mouseover', (ev) => {
  const t = ev.target.closest?.('[data-tip]');
  if (t) showTip(esc(t.dataset.tip), ev);
});
document.addEventListener('mouseout', (ev) => {
  if (ev.target.closest?.('[data-tip]')) hideTip();
});

// ---- Boot ---------------------------------------------------------------------
async function boot() {
  listen('chat-event', handleChatEvent);
  listen('lcu-status', (s) => updateLcuBadge(s));
  listen('app-refresh', () => { state.overview = null; renderCurrent(true); });
  listen('champ-select-entered', () => {
    showToast('Champ Select detected — opening Draft & Matchup Helper!');
    state.route = 'draft';
    renderDraft(true);
  });
  listen('match-finished', () => {
    showToast('League match finished — refreshing stats!');
    state.overview = null;
    if (state.route === 'dashboard' || state.route === 'matches' || state.route === 'habits') {
      renderCurrent(true);
    }
  });

  const [settings, lcu] = await Promise.all([
    invoke('get_settings'),
    invoke('get_lcu_status').catch(() => state.lcu),
  ]);
  state.settings = settings;
  updateLcuBadge(lcu);
  if (settings.riotId) playerPill.textContent = `${settings.riotId} · ${settings.platform.toUpperCase()}`;

  art = await invoke('get_static_data').catch(() => art);

  if (!settings.hasApiKey || !settings.riotId) {
    state.route = 'settings';
    await renderSettings('Welcome to lol-coach! Add your Riot API key and Riot ID (or auto-detect from League) to get started.');
  } else {
    await renderDashboard(false);
  }
}

boot();
