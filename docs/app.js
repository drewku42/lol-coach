'use strict';

const REPO = 'drewku42/tact';
const RELEASES_FALLBACK = `https://github.com/${REPO}/releases/latest`;
let DD_VER = '15.24.1';

const ddChamp = (id) => `https://ddragon.leagueoflegends.com/cdn/${DD_VER}/img/champion/${id}.png`;
const ddItem = (id) => `https://ddragon.leagueoflegends.com/cdn/${DD_VER}/img/item/${id}.png`;
const ddMap = () => `https://ddragon.leagueoflegends.com/cdn/${DD_VER}/img/map/map11.png`;

// Live in-game HUD scenarios matching Tact's real overlay
const SCENARIOS = {
  ahead: {
    champId: 'Lucian',
    champ: 'Lucian · ADC',
    clock: '16:40',
    csPerMin: '7.6',
    csCls: 'good',
    csSub: '127 CS · On pace',
    kda: '5/1/3',
    goldSub: 'Lv 11 · 1,150g bag',
    lane: '+1,100g',
    laneCls: 'good',
    opp: 'vs Smolder',
    team: '+1,650g',
    teamCls: 'good',
    vis: 'Vis 14 · CW ✓',
    nextBuy: {
      priority: 'high',
      tag: 'SURVIVAL',
      itemId: 3026,
      item: 'Guardian Angel / Steelcaps',
      cost: '1,200g',
      canAfford: false,
      reason: 'Enemy Zed is 6/1 — protect your 700g shutdown before Baron setups.',
    },
    focuses: [
      { title: 'CS/min', val: '7.6/7.0', pass: true },
      { title: 'Early Deaths', val: '1/1', pass: true },
    ],
    nudges: [
      { sev: 'good', title: 'Press Your +1,100g Lead', body: 'Rotate mid after crashing bot wave to crack mid T1 and take river control.' },
    ],
  },
  tanks: {
    champId: 'Lucian',
    champ: 'Lucian · ADC',
    clock: '21:15',
    csPerMin: '7.2',
    csCls: 'good',
    csSub: '153 CS · Solid',
    kda: '3/2/4',
    goldSub: 'Lv 13 · 950g bag',
    lane: '+250g',
    laneCls: '',
    opp: 'vs Jinx',
    team: '-400g',
    teamCls: '',
    vis: 'Vis 17 · No CW',
    nextBuy: {
      priority: 'high',
      tag: 'ANTI-HEAL + PEN',
      itemId: 3033,
      item: "Executioner's → Mortal Reminder",
      cost: '800g',
      canAfford: true,
      reason: 'Ornn & Amumu stacking Armor + Soraka healing — covers both in one slot.',
    },
    focuses: [
      { title: 'CS/min', val: '7.2/7.0', pass: true },
      { title: 'Control Ward', val: '0/1', pass: false },
    ],
    nudges: [
      { sev: 'warn', title: 'No Control Ward in Bag', body: 'Grab a 75g Control Ward on this reset — Baron is live and river is dark.' },
    ],
  },
  farsight: {
    champId: 'Kaisa',
    champ: "Kai'Sa · ADC",
    clock: '14:20',
    csPerMin: '6.8',
    csCls: '',
    csSub: '97 CS · Push to 7.0',
    kda: '2/1/2',
    goldSub: 'Lv 10 · 1,350g bag',
    lane: '+400g',
    laneCls: 'good',
    opp: 'vs Caitlyn',
    team: '+300g',
    teamCls: '',
    vis: 'Vis 11 · CW ✓',
    nextBuy: {
      priority: 'medium',
      tag: 'MAGIC RESIST',
      itemId: 3091,
      item: "Wit's End / Negatron Cloak",
      cost: '850g',
      canAfford: true,
      reason: 'Fed enemy Syndra (5/0) — keeps your on-hit DPS rolling without getting one-shot.',
    },
    focuses: [
      { title: 'Early Deaths', val: '1/1', pass: true },
      { title: 'Vision / Min', val: '0.77/0.8', pass: false },
    ],
    nudges: [
      { sev: 'warn', title: 'Swap to Farsight Alteration', body: 'Past 14:00 as ADC with Yellow Trinket — swap to Blue Trinket on next base.' },
    ],
  },
};

function renderScenario(key) {
  const s = SCENARIOS[key] || SCENARIOS.ahead;
  const set = (id, text, cls) => {
    const el = document.getElementById(id);
    if (!el) return;
    el.textContent = text;
    if (cls !== undefined) el.className = cls;
  };

  const img = document.getElementById('sim-champ-img');
  if (img) { img.src = ddChamp(s.champId); img.alt = s.champ; }

  set('sim-champ', s.champ);
  set('sim-clock', s.clock);
  set('sim-cspm', s.csPerMin, `hv mono ${s.csCls}`);
  set('sim-cs-sub', s.csSub);
  set('sim-kda', s.kda);
  set('sim-gold-sub', s.goldSub);
  set('sim-lane', s.lane, `hv mono ${s.laneCls}`);
  set('sim-opp', s.opp);
  set('sim-team', s.team, `hv mono ${s.teamCls}`);
  set('sim-vis', s.vis);

  const nbEl = document.getElementById('sim-nextbuy');
  if (nbEl && s.nextBuy) {
    const nb = s.nextBuy;
    nbEl.className = `hud-nextbuy ${nb.priority}`;
    nbEl.innerHTML = `
      <div class="nb-row">
        <img class="nb-ic" src="${ddItem(nb.itemId)}" alt="${nb.item}">
        <span class="nb-tag">${nb.tag}</span>
        <span class="nb-name">${nb.item}</span>
        <span class="nb-cost ${nb.canAfford ? 'ready' : ''}">${nb.cost}${nb.canAfford ? ' · BUY' : ''}</span>
      </div>
      <div class="nb-reason">${nb.reason}</div>
    `;
  }

  const focEl = document.getElementById('sim-focuses');
  if (focEl) {
    focEl.innerHTML = s.focuses
      .map((f) => `<span class="hf-chip ${f.pass ? 'pass' : 'miss'}">${f.pass ? '✓' : '•'} ${f.title} (${f.val})</span>`)
      .join('');
  }

  const nudEl = document.getElementById('sim-nudges');
  if (nudEl) {
    nudEl.innerHTML = s.nudges
      .map((n) => `<div class="hn-card ${n.sev}"><strong>${n.title}</strong><span>${n.body}</span></div>`)
      .join('');
  }

  document.querySelectorAll('.gc-pill').forEach((btn) => {
    const active = btn.dataset.scenario === key;
    btn.classList.toggle('active', active);
    btn.setAttribute('aria-selected', String(active));
  });
}

// Interactive Desktop App Showcase Screens
function renderAppScreen(screen) {
  const stage = document.getElementById('app-stage');
  if (!stage) return;

  if (screen === 'draft') {
    stage.innerHTML = `
      <div class="st-row" style="justify-content:space-between">
        <div class="st-row">
          <strong>Live Champ Select · ADC</strong>
          <span class="muted" style="font-size:12.5px">Allies: Garen, Viego, Ahri, Nami · Enemies: Aatrox, Amumu, Malzahar, Smolder, Soraka</span>
        </div>
      </div>

      <div class="st-grid2">
        <div class="st-card">
          <h3>Best Picks From Your Pool</h3>
          <div style="display:flex;flex-direction:column;gap:9px">
            <div class="pick-box best">
              <div class="st-row">
                <img class="champ-ic" src="${ddChamp('Lucian')}" alt="Lucian">
                <strong>Lucian</strong>
                <span class="st-sp"></span>
                <span class="wr-pill good mono">54.8% pred</span>
              </div>
              <div class="fchips mono">
                <span class="fchip pos">+2.4% Your Mastery &amp; WR</span>
                <span class="fchip pos">+1.9% vs Smolder</span>
                <span class="fchip pos">+1.6% Nami Synergy</span>
              </div>
            </div>
            <div class="pick-box">
              <div class="st-row">
                <img class="champ-ic" src="${ddChamp('Kaisa')}" alt="Kai'Sa">
                <strong>Kai'Sa</strong>
                <span class="st-sp"></span>
                <span class="wr-pill good mono">53.2% pred</span>
              </div>
              <div class="fchips mono">
                <span class="fchip pos">+1.5% Mixed AP/AD</span>
                <span class="fchip pos">+1.2% Tank Shred</span>
              </div>
            </div>
          </div>
        </div>

        <div class="st-card">
          <h3>1-Click Import &amp; Comp Pivots</h3>
          <div class="st-row" style="margin-bottom:12px">
            <span class="fake-btn">Import Runes to League</span>
            <span class="fake-btn sec">Import Spells (F-Flash)</span>
          </div>
          <div class="st-row" style="margin-bottom:12px;font-size:12.5px">
            <span class="muted">Core:</span>
            <img class="item-ic" src="${ddItem(3508)}" alt="Essence Reaver" title="Essence Reaver">
            <span class="muted">→</span>
            <img class="item-ic" src="${ddItem(6675)}" alt="Navori Flickerblade" title="Navori Flickerblade">
            <span class="muted">→</span>
            <img class="item-ic" src="${ddItem(3031)}" alt="Infinity Edge" title="Infinity Edge">
          </div>
          <div style="display:flex;flex-direction:column;gap:8px">
            <div class="pivot-row high">
              <div class="st-row" style="margin-bottom:3px">
                <img class="item-ic" style="width:22px;height:22px" src="${ddItem(3033)}" alt="Mortal Reminder">
                <strong>Mortal Reminder</strong>
                <span class="muted">· Anti-Heal + Armor Pen (1 slot)</span>
              </div>
              <div class="muted" style="font-size:12px">Covers Soraka/Aatrox healing and Amumu armor together.</div>
            </div>
            <div class="pivot-row">
              <div class="st-row" style="margin-bottom:3px">
                <img class="item-ic" style="width:22px;height:22px" src="${ddItem(3140)}" alt="Quicksilver Sash">
                <strong>Quicksilver Sash</strong>
                <span class="muted">· Sit on 1,300g vs Malzahar R</span>
              </div>
            </div>
          </div>
        </div>
      </div>
    `;
  } else if (screen === 'review') {
    stage.innerHTML = `
      <div class="st-card">
        <div class="st-row">
          <span class="gc-box p" style="width:26px;height:26px">W</span>
          <img class="champ-ic lg" src="${ddChamp('Lucian')}" alt="Lucian">
          <div>
            <strong>Lucian ADC</strong> <span class="muted">vs Smolder</span>
            <div class="muted" style="font-size:12px">11/2/7 · 7.9 CS/min · +1,420g @ 15 · 3 Control Wards</div>
          </div>
          <span class="st-sp"></span>
          <div class="st-row">
            <img class="item-ic" src="${ddItem(3508)}" alt="Essence Reaver">
            <img class="item-ic" src="${ddItem(6675)}" alt="Navori Flickerblade">
            <img class="item-ic" src="${ddItem(3033)}" alt="Mortal Reminder">
            <img class="item-ic" src="${ddItem(3031)}" alt="Infinity Edge">
          </div>
        </div>
      </div>

      <div class="st-grid2">
        <div class="st-card">
          <h3>Where You Died</h3>
          <div class="st-row" style="align-items:flex-start;gap:14px;flex-wrap:nowrap">
            <div class="review-map">
              <img src="${ddMap()}" alt="Summoner's Rift death map">
              <svg viewBox="0 0 100 100">
                <circle cx="72" cy="78" r="1.8" fill="#2ee570" stroke="#000" stroke-width="0.4"/>
                <circle cx="64" cy="72" r="1.8" fill="#2ee570" stroke="#000" stroke-width="0.4"/>
                <circle cx="52" cy="54" r="1.8" fill="#2ee570" stroke="#000" stroke-width="0.4"/>
                <circle cx="38" cy="36" r="1.8" fill="#2ee570" stroke="#000" stroke-width="0.4"/>
                <circle cx="61" cy="67" r="4.2" fill="#e5484d" stroke="#fff" stroke-width="0.7"/>
                <text x="61" y="68.5" text-anchor="middle" fill="#fff" font-size="4.2" font-weight="700">1</text>
                <circle cx="48" cy="43" r="4.2" fill="#e5484d" stroke="#fff" stroke-width="0.7"/>
                <text x="48" y="44.5" text-anchor="middle" fill="#fff" font-size="4.2" font-weight="700">2</text>
              </svg>
            </div>
            <div style="font-size:12.5px;display:flex;flex-direction:column;gap:8px">
              <div><strong class="mono">11:42</strong> · Ganked by Amumu + Smolder in Bot River</div>
              <div><strong class="mono">22:18</strong> · Caught mid-rotation by Malzahar flash-R</div>
              <div class="muted" style="font-size:12px">Green dots = kills/assists · Red = deaths</div>
            </div>
          </div>
        </div>

        <div class="st-card">
          <h3>Ward Cadence &amp; Blind Windows</h3>
          <div class="drought-banner mono">Blind window: 15:20 → 21:05 (5.8m without warding)</div>
          <div class="st-row" style="gap:6px;margin-bottom:12px">
            <span class="ward-pill mono">02:40 · Yellow (~Bot Tri)</span>
            <span class="ward-pill cw mono">07:15 · CW (~Drake)</span>
            <span class="ward-pill mono">11:10 · Yellow (~River)</span>
            <span class="ward-pill blue mono">21:05 · Blue (~Baron)</span>
            <span class="ward-pill cw mono">24:50 · CW (~Mid)</span>
          </div>
          <p class="muted" style="margin:0;font-size:12.5px">
            Tact catches mid-game blind droughts automatically so you know exactly when your vision drops off.
          </p>
        </div>
      </div>
    `;
  } else {
    stage.innerHTML = `
      <div class="st-card">
        <div class="st-row">
          <h3 style="margin:0">Rank Goal · Solo/Duo</h3>
          <span class="st-sp"></span>
          <span class="mono good" style="font-size:12.5px">+114 LP since goal set</span>
        </div>
        <div class="st-row" style="margin-top:8px;font-size:19px;font-weight:700">
          <span>Silver I · 32 LP</span>
          <span class="muted">→</span>
          <span style="color:var(--gold)">Gold IV</span>
        </div>
        <div class="goal-bar"><i style="width:74%"></i></div>
        <div class="muted" style="font-size:12.5px"><b>68 LP to go</b> · 64% WR over last 14 ADC games</div>
      </div>

      <div class="st-grid3">
        <div class="st-card">
          <div class="muted" style="font-size:11.5px">Vision habit</div>
          <div style="font-weight:700;margin:4px 0">Buy 2+ Control Wards</div>
          <div class="gchips">
            <span class="gc-box p">✓</span><span class="gc-box p">✓</span><span class="gc-box f">✕</span><span class="gc-box p">✓</span><span class="gc-box p">✓</span>
          </div>
          <div class="good" style="font-size:12px"><b>4 of 5</b> · Target met</div>
        </div>
        <div class="st-card">
          <div class="muted" style="font-size:11.5px">Lane discipline</div>
          <div style="font-weight:700;margin:4px 0">≤ 1 Death Before 14:00</div>
          <div class="gchips">
            <span class="gc-box p">✓</span><span class="gc-box p">✓</span><span class="gc-box p">✓</span><span class="gc-box f">✕</span><span class="gc-box e"></span>
          </div>
          <div class="muted" style="font-size:12px"><b>3 of 4</b> · Need 4 of 5</div>
        </div>
        <div class="st-card">
          <div class="muted" style="font-size:11.5px">Farm pace</div>
          <div style="font-weight:700;margin:4px 0">Hit 7.0+ CS / min</div>
          <div class="gchips">
            <span class="gc-box p">✓</span><span class="gc-box f">✕</span><span class="gc-box p">✓</span><span class="gc-box p">✓</span><span class="gc-box e"></span>
          </div>
          <div class="muted" style="font-size:12px"><b>3 of 4</b> · Need 4 of 5</div>
        </div>
      </div>
    `;
  }

  document.querySelectorAll('.as-nav').forEach((btn) => {
    const active = btn.dataset.screen === screen;
    btn.classList.toggle('active', active);
    btn.setAttribute('aria-selected', String(active));
  });
}

function detectOS() {
  const ua = (navigator.userAgent || '').toLowerCase();
  const plat = (navigator.platform || '').toLowerCase();
  if (ua.includes('win') || plat.includes('win')) return 'windows';
  if (ua.includes('mac') || plat.includes('mac')) return 'macos';
  if (ua.includes('linux') || plat.includes('linux')) return 'linux';
  return 'windows';
}

function pickAssets(assets) {
  const list = Array.isArray(assets) ? assets : [];
  const find = (re) => list.find((a) => re.test(a.name) && !a.name.endsWith('.sig'));
  return {
    windows: find(/setup\.exe$/i) || find(/\.msi$/i) || find(/\.exe$/i),
    macos: find(/\.dmg$/i),
    linux: find(/\.AppImage$/i) || find(/\.deb$/i),
  };
}

function fmtSize(bytes) {
  if (!bytes || bytes <= 0) return '~9 MB';
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

async function wireDownloads() {
  const os = detectOS();
  const osNames = { windows: 'Windows', macos: 'macOS', linux: 'Linux' };
  const labelEl = document.getElementById('dl-label');
  const metaEl = document.getElementById('dl-meta');
  const heroBtn = document.getElementById('hero-download');
  const navBtn = document.getElementById('nav-download');
  const footBtn = document.getElementById('footer-download');
  const sizeEl = document.getElementById('tact-dl-size');

  if (labelEl) labelEl.textContent = `Download Free for ${osNames[os]}`;
  if (footBtn) footBtn.textContent = `Download Free for ${osNames[os]}`;

  try {
    const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
      headers: { Accept: 'application/vnd.github+json' },
    });
    if (!res.ok) return;
    const rel = await res.json();
    const tag = rel.tag_name || 'v0.6.0';
    const picked = pickAssets(rel.assets);

    const winLink = document.getElementById('dl-win');
    const macLink = document.getElementById('dl-mac');
    const linLink = document.getElementById('dl-lin');
    if (winLink && picked.windows) winLink.href = picked.windows.browser_download_url;
    if (macLink && picked.macos) macLink.href = picked.macos.browser_download_url;
    if (linLink && picked.linux) linLink.href = picked.linux.browser_download_url;

    const primary = picked[os] || picked.windows || picked.macos || picked.linux;
    const href = primary ? primary.browser_download_url : (rel.html_url || RELEASES_FALLBACK);
    if (heroBtn) heroBtn.href = href;
    if (navBtn) navBtn.href = href;
    if (footBtn) footBtn.href = href;
    if (metaEl) metaEl.textContent = primary ? `${tag} · ${fmtSize(primary.size)}` : tag;
    if (sizeEl && primary) sizeEl.textContent = fmtSize(primary.size);
  } catch {
    // Graceful fallback to GitHub Releases.
  }
}

async function loadLatestDDragon() {
  try {
    const res = await fetch('https://ddragon.leagueoflegends.com/api/versions.json');
    if (res.ok) {
      const vers = await res.json();
      if (Array.isArray(vers) && vers[0]) DD_VER = vers[0];
    }
  } catch {
    // Keep fallback version.
  }
}

document.addEventListener('DOMContentLoaded', async () => {
  let activeScenario = 'ahead';
  let activeScreen = 'draft';

  document.querySelectorAll('.gc-pill').forEach((btn) => {
    btn.addEventListener('click', () => {
      activeScenario = btn.dataset.scenario;
      renderScenario(activeScenario);
    });
  });

  document.querySelectorAll('.as-nav').forEach((btn) => {
    btn.addEventListener('click', () => {
      activeScreen = btn.dataset.screen;
      renderAppScreen(activeScreen);
    });
  });

  renderScenario(activeScenario);
  renderAppScreen(activeScreen);
  wireDownloads();

  await loadLatestDDragon();
  renderScenario(activeScenario);
  renderAppScreen(activeScreen);
});
