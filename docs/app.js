'use strict';

const REPO = 'drewku42/lol-coach';
const RELEASES_FALLBACK = `https://github.com/${REPO}/releases/latest`;

// Interactive HUD preview matching Tact's 3 real live_client.rs mock scenarios.
const SCENARIOS = {
  ahead: {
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
      item: "Guardian Angel / Steelcaps",
      cost: '1,200g',
      canAfford: false,
      reason: 'Fed enemy Zed (6/1) — protect your 700g shutdown bounty before Baron setups.',
    },
    focuses: [
      { title: 'CS/min', val: '7.6/7.0', pass: true },
      { title: 'Early Deaths', val: '1/1', pass: true },
    ],
    nudges: [
      {
        sev: 'good',
        title: 'Push Your +1,100g Lead',
        body: 'Rotate mid after crashing bot wave to crack mid T1 and take river control.',
      },
      {
        sev: 'info',
        title: '1,150g Unspent',
        body: 'Crash the next cannon wave and reset for a component + Control Ward before Drake.',
      },
    ],
  },
  tanks: {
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
      item: "Executioner's → Mortal Reminder",
      cost: '800g',
      canAfford: true,
      reason: 'Enemy Ornn & Amumu stacking Armor + Soraka healing — 1-slot Last Whisper pivot.',
    },
    focuses: [
      { title: 'CS/min', val: '7.2/7.0', pass: true },
      { title: 'Control Ward', val: '0/1', pass: false },
    ],
    nudges: [
      {
        sev: 'warn',
        title: 'No Control Ward in Bag',
        body: 'Grab a 75g Control Ward on this reset — Baron is live and river is dark.',
      },
    ],
  },
  farsight: {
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
      item: "Wit's End / Negatron Cloak",
      cost: '850g',
      canAfford: true,
      reason: 'Fed enemy Syndra (5/0) — on-hit MR keeps Q/E evolves online without losing DPS.',
    },
    focuses: [
      { title: 'Early Deaths', val: '1/1', pass: true },
      { title: 'Vision / Min', val: '0.77/0.8', pass: false },
    ],
    nudges: [
      {
        sev: 'warn',
        title: 'Swap to Farsight Alteration',
        body: 'Past 14:00 as ADC with Yellow Trinket — swap to Blue Trinket on next base to avoid facechecking.',
      },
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

  set('sim-champ', s.champ);
  set('sim-clock', s.clock);
  set('sim-cspm', s.csPerMin, `ht-v mono ${s.csCls}`);
  set('sim-cs-sub', s.csSub);
  set('sim-kda', s.kda);
  set('sim-gold-sub', s.goldSub);
  set('sim-lane', s.lane, `ht-v mono ${s.laneCls}`);
  set('sim-opp', s.opp);
  set('sim-team', s.team, `ht-v mono ${s.teamCls}`);
  set('sim-vis', s.vis);

  const nbEl = document.getElementById('sim-nextbuy');
  if (nbEl && s.nextBuy) {
    const nb = s.nextBuy;
    nbEl.className = `hud-nextbuy ${nb.priority}`;
    nbEl.innerHTML = `
      <div class="nb-head">
        <span class="nb-tag">${nb.tag}</span>
        <span class="nb-item">${nb.item}</span>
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
      .map((n) => `<div class="hn-item ${n.sev}"><strong>${n.title}</strong><span>${n.body}</span></div>`)
      .join('');
  }

  document.querySelectorAll('.stab').forEach((btn) => {
    const active = btn.dataset.scenario === key;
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
  const subEl = document.getElementById('dl-sub');
  const heroBtn = document.getElementById('hero-download');
  const navBtn = document.getElementById('nav-download');
  const footBtn = document.getElementById('footer-download');
  const verEl = document.getElementById('release-ver');
  const sizeEl = document.getElementById('release-size');

  if (labelEl) labelEl.textContent = `Download for ${osNames[os]}`;

  try {
    const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
      headers: { Accept: 'application/vnd.github+json' },
    });
    if (!res.ok) return;
    const rel = await res.json();
    const tag = rel.tag_name || 'v0.6.0';
    const picked = pickAssets(rel.assets);

    if (verEl) verEl.textContent = tag;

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
    if (footBtn) {
      footBtn.href = href;
      footBtn.textContent = `Download Tact for ${osNames[os]}`;
    }
    if (subEl) subEl.textContent = `${tag}${primary ? ` · ${fmtSize(primary.size)}` : ''}`;
    if (sizeEl && primary) sizeEl.textContent = fmtSize(primary.size);
  } catch {
    // Graceful fallback to GitHub Releases page if offline or rate-limited.
  }
}

document.addEventListener('DOMContentLoaded', () => {
  document.querySelectorAll('.stab').forEach((btn) => {
    btn.addEventListener('click', () => renderScenario(btn.dataset.scenario));
  });
  renderScenario('ahead');
  wireDownloads();
});
