(() => {
  'use strict';

  // Pages in language folders share this script, so image paths start from it.
  const ASSETS = new URL('assets/', document.currentScript.src).href;
  const root = document.documentElement;
  const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const $ = (selector) => document.querySelector(selector);
  const pad = (n) => String(n).padStart(2, '0');

  /* Optional Click Audio */
  let audioCtx = null;
  let soundEnabled = localStorage.getItem('archeasy-site-sound') === 'true';
  const soundToggleBtn = $('#soundToggleBtn');
  const soundToggleLabel = $('#soundToggleLabel');

  function updateSoundUI() {
    if (!soundToggleBtn) return;
    soundToggleBtn.setAttribute('aria-pressed', String(soundEnabled));
    if (soundToggleLabel) {
      soundToggleLabel.textContent = soundEnabled ? tr('Click sound on') : tr('Click sound off');
    }
  }

  function playClick(freq = 600) {
    if (!soundEnabled) return;
    const AudioCtor = window.AudioContext || window.webkitAudioContext;
    if (!AudioCtor) return;
    try {
      if (!audioCtx) audioCtx = new AudioCtor();
      if (audioCtx.state === 'suspended') {
        audioCtx.resume().catch(() => undefined);
      }
      const osc = audioCtx.createOscillator();
      const gain = audioCtx.createGain();
      osc.type = 'sine';
      osc.frequency.setValueAtTime(freq, audioCtx.currentTime);
      osc.frequency.exponentialRampToValueAtTime(freq * 0.55, audioCtx.currentTime + 0.045);
      gain.gain.setValueAtTime(0.03, audioCtx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.0001, audioCtx.currentTime + 0.05);
      osc.connect(gain);
      gain.connect(audioCtx.destination);
      osc.start();
      osc.stop(audioCtx.currentTime + 0.055);
    } catch (err) {
      console.warn('Click sound unavailable:', err);
    }
  }

  updateSoundUI();
  if (soundToggleBtn) {
    soundToggleBtn.addEventListener('click', () => {
      soundEnabled = !soundEnabled;
      localStorage.setItem('archeasy-site-sound', String(soundEnabled));
      updateSoundUI();
      if (soundEnabled) playClick(720);
    });
  }

  /* Stage Modules & Swarm Data */
  const ICONS = {
    arch: '<path d="M12 3 4 20l8-4 8 4-8-17Z"/>',
    cube: '<path d="M12 2 21 7v10l-9 5-9-5V7z"/><path d="M12 22V12M21 7l-9 5-9-5"/>',
    layers: '<path d="m12 2 10 5-10 5L2 7z"/><path d="m2 12 10 5 10-5M2 17l10 5 10-5"/>',
    code: '<path d="m8 6-6 6 6 6M16 6l6 6-6 6M14 4l-4 16"/>',
    loop: '<path d="M21 12a9 9 0 1 1-3-6.7L21 8"/><path d="M21 3v5h-5"/>',
    pulse: '<path d="M2 12h4l2-6 4 12 3-9 2 3h5"/>',
    shield: '<path d="M12 2 4 5v6c0 5 3.5 9 8 11 4.5-2 8-6 8-11V5z"/><path d="m9 12 2 2 4-4"/>',
    sliders: '<path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M2 14h4M10 8h4M18 16h4"/>',
    terminal: '<rect x="3" y="4" width="18" height="16" rx="2"/><polyline points="7 13 10 10 7 7"/><line x1="12" y1="15" x2="17" y2="15"/>',
    eye: '<path d="M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z"/><circle cx="12" cy="12" r="3"/>',
    lock: '<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>',
    image: '<rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-5-5L5 21"/>',
    gamepad: '<rect width="20" height="12" x="2" y="6" rx="2"/><line x1="6" x2="10" y1="12" y2="12"/><line x1="8" x2="8" y1="10" y2="14"/><circle cx="15" cy="13" r=".8"/><circle cx="18" cy="11" r=".8"/>',
    fork: '<circle cx="12" cy="4" r="2"/><circle cx="5" cy="20" r="2"/><circle cx="19" cy="20" r="2"/><path d="M12 6v5M12 11l-6 7M12 11l6 7"/>',
    filter: '<path d="M3 4h18l-7 8v6l-4 2v-8z"/>',
    target: '<circle cx="12" cy="12" r="8"/><path d="M12 1v5M12 18v5M1 12h5M18 12h5"/><circle cx="12" cy="12" r="2"/>',
    merge: '<circle cx="5" cy="5" r="2"/><circle cx="19" cy="5" r="2"/><circle cx="12" cy="19" r="2.5"/><path d="M6.4 6.6 11 16.6M17.6 6.6 13 16.6M7 5h10"/>',
    trash: '<path d="M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>'
  };

  const GLYPHS = [
    '<path d="M24 5 40 14v20L24 43 8 34V14z"/><path d="M24 14 32 18.5v11L24 34l-8-4.5v-11z" opacity=".65"/><path d="M24 5v9M40 14l-8 4.5M40 34l-8-4.5M24 43v-9M8 34l8-4.5M8 14l8 4.5" opacity=".4"/>',
    '<circle cx="24" cy="24" r="7"/><ellipse cx="24" cy="24" rx="20" ry="8" transform="rotate(-25 24 24)"/><ellipse cx="24" cy="24" rx="20" ry="8" transform="rotate(35 24 24)" opacity=".55"/><circle cx="24" cy="24" r="2" fill="currentColor"/>',
    '<path d="M14 8h20v32H14z" opacity=".55"/><path d="M19 17l5 5-5 5M25 27h6"/>',
    '<path d="M14 4c0 10 20 10 20 20s-20 10-20 20"/><path d="M34 4c0 10-20 10-20 20s20 10 20 20" opacity=".6"/><path d="M17 9h14M17 39h14M15 24h18" opacity=".45"/>',
    '<circle cx="24" cy="24" r="3" fill="currentColor"/><circle cx="24" cy="24" r="10"/><circle cx="24" cy="24" r="17" opacity=".55" stroke-dasharray="3 4"/><path d="M24 2v5M24 41v5M2 24h5M41 24h5" opacity=".45"/>'
  ];

  const MODULES = [
    {
      name: 'STORE',
      role: tr('Package Centre'),
      topo: tr('Unified four-source query'),
      tagline: tr('Software made simple for Arch Linux.'),
      desc: tr('Search Pacman, AUR, Flatpak, and GitHub together in one native Rust and GTK4 desktop app. Queue packages across sources and run reviewed installs in your real terminal.'),
      stats: [
        [tr('Sources'), '4'],
        [tr('Fastfetch'), '164'],
        [tr('Runtime'), 'GTK4']
      ],
      jumpHref: '#sources',
      jumpLabel: tr('Inspect sources'),
      theme: { c1: '#3daee9', c2: '#9ad8f8', c3: '#ebf7fe', bg1: '#060b11', bg2: '#0d2233' },
      abilities: [
        ['arch', tr('Pacman official'), tr('Searches locally synced Arch repositories and installs through reviewed sudo pacman -Syu --needed.')],
        ['cube', tr('AUR via paru or yay'), tr('Queries the online AUR RPC API and builds with full PKGBUILD inspection inside your terminal.')],
        ['layers', tr('Flatpak & Flathub'), tr('Browses AppStream catalogs and lets you toggle per-user sandbox permissions visually.')],
        ['code', tr('GitHub & task search'), tr('Matches plain task queries like "video editor like Premiere" without AI calls and verifies SHA-256 releases.')]
      ]
    },
    {
      name: 'WORKBENCH',
      role: tr('System Sidebar'),
      topo: tr('Diagnostics & updates'),
      tagline: tr('One sidebar for your entire Arch desktop.'),
      desc: tr('Every workbench module separates read-only hardware diagnostics, reviewed package updates, and guided manual recovery so nothing happens behind your back.'),
      stats: [
        [tr('Modules'), '6'],
        [tr('Check'), 'Pre-flight'],
        [tr('Auth'), 'Polkit']
      ],
      jumpHref: '#workbench',
      jumpLabel: tr('Explore workbench'),
      theme: { c1: '#ff7a5c', c2: '#ffb5a3', c3: '#fff1ed', bg1: '#0e0807', bg2: '#2a1410' },
      abilities: [
        ['loop', tr('Reviewed updates'), tr('Runs pre-flight lock and space checks, fresh checkupdates previews, and optional snapshots before upgrading.')],
        ['pulse', tr('Live telemetry'), tr('Displays CPU, memory, GPU, swap, disk health, and failed systemd units in read-only views.')],
        ['shield', tr('Driver & kernel check'), tr('Detects linux, zen, lts, and hardened kernels plus matching DKMS headers without blind edits.')],
        ['sliders', tr('AppCleaner & rescue'), tr('Scans leftover app folders into desktop Trash and keeps disk or boot recovery guided and manual.')]
      ]
    },
    {
      name: 'FASTFETCH',
      role: tr('Config Gallery'),
      topo: tr('164 commit-pinned layouts'),
      tagline: tr('Live-previewed on your real machine.'),
      desc: tr('Browse Danny’s 2 built-in presets and 162 commit-pinned community layouts from ten sources. Preview real ANSI escape output, swap logos, and apply in one click with undo.'),
      stats: [
        [tr('Configs'), '164'],
        [tr('Sources'), '10'],
        [tr('Images'), 'SHA-256']
      ],
      jumpHref: '#fastfetch',
      jumpLabel: tr('Open Fastfetch gallery'),
      theme: { c1: '#34c98e', c2: '#92e8c4', c3: '#ebfdf5', bg1: '#050d0a', bg2: '#0c291d' },
      abilities: [
        ['terminal', tr('Live ANSI previews'), tr('Renders your real machine fastfetch output with 16, 256, and 24-bit colour escapes, 4 cards at a time.')],
        ['eye', tr('One-click undo'), tr('Backs up ~/.config/fastfetch/config.jsonc automatically with an Undo toast and Restore action.')],
        ['lock', tr('Commit-pinned'), tr('Pinned to exact commit SHAs; Git LFS logo assets are SHA-256 checked and paths rewritten cleanly.')],
        ['image', tr('Kitty image logos'), tr('Renders custom PNG/SVG logo previews alongside output for Kitty, Ghostty, WezTerm, and Konsole.')]
      ]
    },
    {
      name: 'STACKS',
      role: tr('Setup Presets'),
      topo: tr('Gaming & Developer kits'),
      tagline: tr('Curated stacks with live terminal logs.'),
      desc: tr('Prepare an x86_64 Arch desktop for gaming or software development with matching 64/32-bit Vulkan libraries, container runtimes, and interactive log streaming.'),
      stats: [
        [tr('Dev kits'), '4'],
        [tr('Vulkan'), '64/32-bit'],
        [tr('Shells'), '9 terms']
      ],
      jumpHref: '#install',
      jumpLabel: tr('View install guide'),
      theme: { c1: '#eab043', c2: '#f8d794', c3: '#fef8eb', bg1: '#0d0a04', bg2: '#291e09' },
      abilities: [
        ['gamepad', tr('Gaming & Creator'), tr('Installs Steam, Heroic, Lutris, MangoHud, GameMode, and multilib Vulkan drivers with explicit approval.')],
        ['fork', tr('Developer presets'), tr('Provides Basic, Full Stack, Linux App, and AI Developer toolkits with environment version checks.')],
        ['filter', tr('Retry incomplete'), tr('Cancel mid-stage safely or retry only incomplete tools after an interrupted installation run.')],
        ['code', tr('Ask AI suggestions'), tr('Optional ChatGPT, Gemini, or Claude suggestions stay read-only and are never auto-executed.')]
      ]
    },
    {
      name: 'SNAPSHOTS',
      role: tr('Backup & Rollback'),
      topo: tr('Restic, diffs & Trash'),
      tagline: tr('Approachable, never a black box.'),
      desc: tr('Pair Timeshift or Snapper filesystem snapshots with encrypted Restic file backups, Config Timeline diffs, and portable setup-my-pc.sh exports.'),
      stats: [
        [tr('Engine'), 'Restic'],
        [tr('Configs'), 'Diff + Undo'],
        [tr('License'), 'MIT']
      ],
      jumpHref: '#principles',
      jumpLabel: tr('Read safety model'),
      theme: { c1: '#4ec6c0', c2: '#a4e4e1', c3: '#eefbfa', bg1: '#050c0d', bg2: '#0d2629' },
      abilities: [
        ['shield', tr('Snapshots & Restic'), tr('Inspect Timeshift or Snapper providers and create encrypted Restic backups to local-mounted storage.')],
        ['merge', tr('Config Timeline'), tr('Preview exact dry-run diffs, validate Fish syntax before saving, and roll back dated config versions.')],
        ['layers', tr('Portable exports'), tr('Export full setup archives to ZIP or Google Drive, or generate a portable setup-my-pc.sh script.')],
        ['trash', tr('Safe Trash cleanup'), tr('AppCleaner and orphan checks move selected leftover folders to desktop Trash rather than rm -rf.')]
      ]
    }
  ];

  let cur = 0;
  let stageVisible = true;
  let elapsed = 0;
  let paused = false;
  const AUTO_MS = 9000;

  const moduleNav = $('#moduleNav');
  const swatches = Array.from(document.querySelectorAll('.swatch'));
  const navItems = MODULES.map((mod, idx) => {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'nav-item';
    btn.style.setProperty('--ac', mod.theme.c1);
    btn.setAttribute('aria-label', `${mod.name}: ${mod.role}`);
    btn.innerHTML =
      `<span class="ni-text">` +
      `<span class="ni-num">${pad(idx + 1)}</span>` +
      `<span class="ni-name">${mod.name}</span>` +
      `<span class="ni-bar"><i></i></span>` +
      `</span>` +
      `<span class="ni-glyph"><svg viewBox="0 0 48 48">${GLYPHS[idx]}</svg></span>`;
    btn.addEventListener('click', () => {
      go(idx);
      playClick(640);
    });
    if (moduleNav) moduleNav.appendChild(btn);
    return btn;
  });

  const ticks = $('#ticks');
  if (ticks) {
    let th = '';
    for (let i = 0; i < 90; i += 1) {
      const a = (i / 90) * Math.PI * 2;
      const r1 = i % 5 === 0 ? 180 : 184;
      const r2 = 188;
      th += `<line x1="${(200 + Math.cos(a) * r1).toFixed(2)}" y1="${(200 + Math.sin(a) * r1).toFixed(2)}" x2="${(200 + Math.cos(a) * r2).toFixed(2)}" y2="${(200 + Math.sin(a) * r2).toFixed(2)}" stroke-width="${i % 5 === 0 ? 1.2 : 0.6}"/>`;
    }
    ticks.innerHTML = th;
  }

  /* Glyph Matrix Core */
  const GLYPH_CHARS = '0123456789ABCDEF/\\─│┌┐└┘├┤▲◆·:';
  const matrix = $('#matrix');
  const orbitWrap = $('#orbitWrap');
  let mxCols = 0;
  let mxRows = 0;

  function buildMatrix() {
    if (!matrix || !orbitWrap) return;
    const st = matrix.parentElement.getBoundingClientRect();
    const ow = orbitWrap.getBoundingClientRect();
    if (!ow.width) return;
    const size = ow.width * 0.9;
    matrix.style.width = `${size}px`;
    matrix.style.height = `${size}px`;
    matrix.style.left = `${ow.left - st.left + (ow.width - size) / 2}px`;
    matrix.style.top = `${ow.top - st.top + (ow.height - size) / 2}px`;
    const cell = size < 420 ? 18 : 22;
    const cols = Math.max(8, Math.ceil(size / cell));
    if (cols === mxCols && cols === mxRows) return;
    mxCols = cols;
    mxRows = cols;
    matrix.style.setProperty('--cols', String(cols));
    matrix.style.setProperty('--cell', `${cell}px`);
    let html = '';
    for (let i = 0, n = cols * cols; i < n; i += 1) {
      html += `<span>${GLYPH_CHARS[(Math.random() * GLYPH_CHARS.length) | 0]}</span>`;
    }
    matrix.innerHTML = html;
  }

  if (!prefersReducedMotion && matrix) {
    setInterval(() => {
      if (!stageVisible) return;
      const cells = matrix.children;
      if (!cells.length) return;
      for (let k = 0; k < 3; k += 1) {
        const c = cells[(Math.random() * cells.length) | 0];
        if (!c) continue;
        c.textContent = GLYPH_CHARS[(Math.random() * GLYPH_CHARS.length) | 0];
        c.classList.add('is-lit');
        setTimeout(() => c.classList.remove('is-lit'), 420);
      }
    }, 180);
  }

  function showAbility(idx) {
    const ab = MODULES[cur].abilities[idx];
    if (!ab) return;
    const adKey = $('#adKey');
    const adName = $('#adName');
    const adDesc = $('#adDesc');
    if (adKey) adKey.textContent = String(idx + 1);
    if (adName) adName.textContent = ab[1];
    if (adDesc) adDesc.textContent = ab[2];
    document.querySelectorAll('#abilities .ab').forEach((el, k) => {
      el.classList.toggle('sel', k === idx);
    });
  }

  function fillModule(idx) {
    const m = MODULES[idx];
    if (!m) return;
    const idxEl = $('#idx');
    const taglineEl = $('#tagline');
    const roleEl = $('#role');
    const topoEl = $('#topoShort');
    const descEl = $('#desc');
    const jumpEl = $('#jumpLink');
    if (idxEl) idxEl.textContent = pad(idx + 1);
    if (taglineEl) taglineEl.textContent = m.tagline;
    if (roleEl) roleEl.textContent = m.role;
    if (topoEl) topoEl.textContent = m.topo;
    if (descEl) descEl.textContent = m.desc;
    if (jumpEl) {
      jumpEl.setAttribute('href', m.jumpHref);
      jumpEl.textContent = m.jumpLabel;
    }

    const wrap = $('#abilities');
    if (wrap) {
      wrap.innerHTML = m.abilities
        .map(
          (ab, k) =>
            `<button class="ab" type="button" aria-label="${ab[1]}">` +
            `<span class="ab-icon"><svg viewBox="0 0 24 24">${ICONS[ab[0]]}</svg></span>` +
            `<span class="ab-key">${k + 1}</span>` +
            `</button>`
        )
        .join('');

      wrap.querySelectorAll('.ab').forEach((el, k) => {
        el.addEventListener('mouseenter', () => showAbility(k));
        el.addEventListener('focus', () => showAbility(k));
        el.addEventListener('click', () => {
          showAbility(k);
          playClick(620);
        });
      });
    }
    showAbility(0);
  }

  function scrambleName(el, text) {
    if (!el) return;
    if (prefersReducedMotion) {
      el.textContent = text;
      return;
    }
    const chars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/+-';
    const start = performance.now();
    const dur = 520;
    (function step(now) {
      const p = Math.min(1, (now - start) / dur);
      let out = '';
      for (let k = 0; k < text.length; k += 1) {
        out += p * text.length > k + 0.2 ? text[k] : chars[(Math.random() * chars.length) | 0];
      }
      el.textContent = out;
      if (p < 1) requestAnimationFrame(step);
    })(start);
  }

  function applyChrome(idx) {
    const m = MODULES[idx];
    for (const key in m.theme) {
      root.style.setProperty(`--${key}`, m.theme[key]);
    }
    const metaTheme = document.querySelector('meta[name="theme-color"]');
    if (metaTheme) metaTheme.setAttribute('content', m.theme.bg1);

    navItems.forEach((item, k) => item.classList.toggle('active', k === idx));
    swatches.forEach((sw, k) => {
      const active = k === idx;
      sw.classList.toggle('active', active);
      sw.setAttribute('aria-checked', String(active));
    });

    const counter = $('#counter');
    if (counter) counter.textContent = pad(idx + 1);

    m.stats.forEach(([label, val], sIdx) => {
      const kEl = $(`#stLabel${sIdx + 1}`);
      const vEl = $(`#stVal${sIdx + 1}`);
      if (kEl) kEl.textContent = label;
      if (vEl) vEl.textContent = val;
    });

    setTargetColors(m.theme);
  }

  /* 3D Particle Swarm Engine */
  const canvas = $('#swarm');
  const ctx = canvas ? canvas.getContext('2d') : null;
  const stage = $('#overview');
  const visual = $('#visual');
  const N = window.innerWidth < 700 ? 360 : 560;
  let W = 0;
  let H = 0;
  let DPR = 1;
  let CX = 0;
  let CY = 0;
  let R = 200;

  const rnd = (a, b) => a + Math.random() * (b - a);
  const rotX = (p, a) => {
    const c = Math.cos(a);
    const s = Math.sin(a);
    return [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c];
  };
  const rotZ = (p, a) => {
    const c = Math.cos(a);
    const s = Math.sin(a);
    return [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]];
  };

  function shapeIcosa() {
    const phi = (1 + Math.sqrt(5)) / 2;
    const V = [
      [-1, phi, 0], [1, phi, 0], [-1, -phi, 0], [1, -phi, 0],
      [0, -1, phi], [0, 1, phi], [0, -1, -phi], [0, 1, -phi],
      [phi, 0, -1], [phi, 0, 1], [-phi, 0, -1], [-phi, 0, 1]
    ];
    const E = [];
    for (let i = 0; i < 12; i += 1) {
      for (let j = i + 1; j < 12; j += 1) {
        const d = (V[i][0] - V[j][0]) ** 2 + (V[i][1] - V[j][1]) ** 2 + (V[i][2] - V[j][2]) ** 2;
        if (Math.abs(d - 4) < 0.01) E.push([i, j]);
      }
    }
    const s = 0.96 / Math.hypot(1, phi);
    const out = [];
    const per = Math.floor((N * 0.86) / E.length);
    E.forEach(([a, b]) => {
      for (let k = 0; k < per; k += 1) {
        const t = (k + 0.5) / per;
        out.push([0, 1, 2].map((c) => (V[a][c] + (V[b][c] - V[a][c]) * t) * s + rnd(-0.01, 0.01)));
      }
    });
    let v = 0;
    while (out.length < N) {
      const q = V[v % 12];
      v += 1;
      out.push(q.map((c) => c * s + rnd(-0.04, 0.04)));
    }
    return out;
  }

  function shapeSphere() {
    const out = [];
    const core = Math.floor(N * 0.58);
    for (let i = 0; i < core; i += 1) {
      const y = 1 - (i / (core - 1)) * 2;
      const r = Math.sqrt(1 - y * y);
      const t = i * 2.39996;
      out.push([Math.cos(t) * r * 0.58, y * 0.58, Math.sin(t) * r * 0.58]);
    }
    for (let i = core; i < N; i += 1) {
      const k = i % 2;
      const a = Math.random() * Math.PI * 2;
      const rr = (k ? 1.02 : 0.86) + rnd(-0.02, 0.02);
      let p = [Math.cos(a) * rr, rnd(-0.02, 0.02), Math.sin(a) * rr];
      p = rotX(p, k ? 1.2 : -0.55);
      p = rotZ(p, k ? 0.35 : -0.45);
      out.push(p);
    }
    return out;
  }

  function shapeKnot() {
    const out = [];
    for (let i = 0; i < N; i += 1) {
      const t = (i / N) * Math.PI * 2;
      const r = Math.cos(3 * t) + 2;
      out.push([
        r * Math.cos(2 * t) * 0.36 + rnd(-0.03, 0.03),
        r * Math.sin(2 * t) * 0.36 + rnd(-0.03, 0.03),
        -Math.sin(3 * t) * 0.36 + rnd(-0.03, 0.03)
      ]);
    }
    return out;
  }

  function shapeHelix() {
    const out = [];
    const strand = Math.floor(N * 0.78);
    const half = strand / 2;
    for (let i = 0; i < strand; i += 1) {
      const s = i % 2;
      const idx = Math.floor(i / 2);
      const t = (idx / half) * 2 - 1;
      const a = t * Math.PI * 3.2 + s * Math.PI;
      out.push([Math.cos(a) * 0.5 + rnd(-0.02, 0.02), t * 1.08, Math.sin(a) * 0.5 + rnd(-0.02, 0.02)]);
    }
    const rungs = 18;
    for (let i = strand; i < N; i += 1) {
      const r = (i - strand) % rungs;
      const t = ((r + 0.5) / rungs) * 2 - 1;
      const a = t * Math.PI * 3.2;
      const u = Math.random() * 2 - 1;
      out.push([Math.cos(a) * 0.5 * u, t * 1.08, Math.sin(a) * 0.5 * u]);
    }
    return out;
  }

  function shapeRipple() {
    const out = [];
    const rings = 7;
    const radii = [];
    const tot = [];
    let sum = 0;
    for (let k = 0; k < rings; k += 1) {
      radii.push(0.16 + k * 0.145);
      sum += radii[k];
    }
    for (let k = 0; k < rings; k += 1) {
      tot.push(Math.round(((N - 20) * radii[k]) / sum));
    }
    for (let k = 0; k < rings; k += 1) {
      for (let j = 0; j < tot[k]; j += 1) {
        const a = (j / tot[k]) * Math.PI * 2 + k * 0.3;
        out.push([Math.cos(a) * radii[k], 0, Math.sin(a) * radii[k]]);
      }
    }
    while (out.length < N) {
      out.push([rnd(-0.03, 0.03), rnd(-0.45, 0.45), rnd(-0.03, 0.03)]);
    }
    return out.slice(0, N);
  }

  const SHAPES = [shapeIcosa, shapeSphere, shapeKnot, shapeHelix, shapeRipple].map((fn) => {
    const pts = fn();
    const T = new Float32Array(N * 3);
    pts.forEach((p, i) => {
      T[i * 3] = p[0];
      T[i * 3 + 1] = p[1];
      T[i * 3 + 2] = p[2];
    });
    const NB = new Int16Array(N * 2);
    for (let i = 0; i < N; i += 1) {
      let b1 = -1;
      let b2 = -1;
      let d1 = 1e9;
      let d2 = 1e9;
      const x = T[i * 3];
      const y = T[i * 3 + 1];
      const z = T[i * 3 + 2];
      for (let j = 0; j < N; j += 1) {
        if (j === i) continue;
        const dx = T[j * 3] - x;
        const dy = T[j * 3 + 1] - y;
        const dz = T[j * 3 + 2] - z;
        const d = dx * dx + dy * dy + dz * dz;
        if (d < d1) {
          d2 = d1;
          b2 = b1;
          d1 = d;
          b1 = j;
        } else if (d < d2) {
          d2 = d;
          b2 = j;
        }
      }
      NB[i * 2] = b1;
      NB[i * 2 + 1] = b2;
    }
    return { T, NB };
  });

  const P = new Float32Array(N * 3);
  const Vv = new Float32Array(N * 3);
  const K = new Float32Array(N);
  const SX = new Float32Array(N);
  const SY = new Float32Array(N);
  const SS = new Float32Array(N);
  for (let i = 0; i < N; i += 1) {
    const a = Math.random() * Math.PI * 2;
    const b = Math.acos(rnd(-1, 1));
    const r = rnd(1.4, 2.8);
    P[i * 3] = Math.sin(b) * Math.cos(a) * r;
    P[i * 3 + 1] = Math.cos(b) * r;
    P[i * 3 + 2] = Math.sin(b) * Math.sin(a) * r;
    K[i] = rnd(0.014, 0.042);
  }

  let shape = 0;
  const pulses = [];
  function morphTo(idx) {
    shape = idx;
    for (let k = 0; k < N * 3; k += 1) Vv[k] += rnd(-0.05, 0.05);
    pulses.length = 0;
  }

  const hexToRgb = (h) => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
  const col = {
    c1: hexToRgb(MODULES[0].theme.c1),
    c2: hexToRgb(MODULES[0].theme.c2),
    c3: hexToRgb(MODULES[0].theme.c3)
  };
  let tcol = {
    c1: [...col.c1],
    c2: [...col.c2],
    c3: [...col.c3]
  };

  function setTargetColors(theme) {
    tcol = {
      c1: hexToRgb(theme.c1),
      c2: hexToRgb(theme.c2),
      c3: hexToRgb(theme.c3)
    };
  }

  const rgbStr = (c) => `${c[0] | 0},${c[1] | 0},${c[2] | 0}`;
  function makeSprite(core, mid, edge) {
    const c = document.createElement('canvas');
    c.width = 64;
    c.height = 64;
    const g = c.getContext('2d');
    const gr = g.createRadialGradient(32, 32, 0, 32, 32, 32);
    gr.addColorStop(0, `rgba(${core},1)`);
    gr.addColorStop(0.18, `rgba(${mid},0.9)`);
    gr.addColorStop(0.45, `rgba(${edge},0.22)`);
    gr.addColorStop(1, `rgba(${edge},0)`);
    g.fillStyle = gr;
    g.fillRect(0, 0, 64, 64);
    return c;
  }

  let sprA = null;
  let sprB = null;
  let sprKey = '';
  function refreshSprites() {
    const key = rgbStr(col.c1) + rgbStr(col.c2) + rgbStr(col.c3);
    if (key === sprKey) return;
    sprKey = key;
    sprA = makeSprite(rgbStr(col.c2), rgbStr(col.c1), rgbStr(col.c1));
    sprB = makeSprite(rgbStr(col.c3), rgbStr(col.c3), rgbStr(col.c2));
  }

  function resizeStage() {
    if (!stage || !visual || !canvas) return;
    const sr = stage.getBoundingClientRect();
    const vr = (orbitWrap && orbitWrap.getBoundingClientRect().width) ? orbitWrap.getBoundingClientRect() : visual.getBoundingClientRect();
    DPR = Math.min(window.devicePixelRatio || 1, 2);
    W = sr.width;
    H = sr.height;
    canvas.width = W * DPR;
    canvas.height = H * DPR;
    CX = vr.left - sr.left + vr.width / 2;
    CY = vr.top - sr.top + vr.height / 2;
    R = Math.min(vr.width, vr.height) * 0.4;
    buildMatrix();
  }

  if (stage && 'ResizeObserver' in window) {
    new ResizeObserver(resizeStage).observe(stage);
  }
  window.addEventListener('resize', resizeStage);

  let tmx = 0;
  let tmy = 0;
  let mx = 0;
  let my = 0;
  let px = -9999;
  let py = -9999;
  if (canvas) {
    window.addEventListener('mousemove', (e) => {
      if (!stageVisible) return;
      tmx = (e.clientX / window.innerWidth - 0.5) * 2;
      tmy = (e.clientY / window.innerHeight - 0.5) * 2;
      const r = canvas.getBoundingClientRect();
      px = e.clientX - r.left;
      py = e.clientY - r.top;
    });
    document.addEventListener('mouseleave', () => {
      px = -9999;
      py = -9999;
    });
  }

  let rot = 0;
  let lastFrameTime = performance.now();
  let rafId = null;

  function renderFrame(now) {
    rafId = null;
    if (!stageVisible || !ctx) return;

    const dt = Math.min(50, now - lastFrameTime);
    lastFrameTime = now;
    const t = now * 0.001;

    if (!paused && !prefersReducedMotion) {
      elapsed += dt;
      if (elapsed >= AUTO_MS) go(cur + 1);
    }

    navItems.forEach((item, k) => {
      const bar = item.querySelector('.ni-bar i');
      if (!bar) return;
      bar.style.width = k === cur ? `${Math.min(100, (elapsed / AUTO_MS) * 100)}%` : '0%';
    });

    for (const k of ['c1', 'c2', 'c3']) {
      for (let c = 0; c < 3; c += 1) {
        col[k][c] += (tcol[k][c] - col[k][c]) * 0.06;
      }
    }
    refreshSprites();

    mx += (tmx - mx) * 0.04;
    my += (tmy - my) * 0.04;
    rot += dt * (prefersReducedMotion ? 0.00004 : 0.00017);
    const ry = rot + mx * 0.52;
    const rx = 0.28 + my * 0.3;
    const cy = Math.cos(ry);
    const sy = Math.sin(ry);
    const cx = Math.cos(rx);
    const sx = Math.sin(rx);
    const { T, NB } = SHAPES[shape];
    const FOV = 3.2;

    for (let i = 0; i < N; i += 1) {
      const i3 = i * 3;
      let tx = T[i3];
      let ty = T[i3 + 1];
      let tz = T[i3 + 2];
      if (shape === 4) ty += 0.07 * Math.sin(Math.hypot(tx, tz) * 13 - t * 2.4);
      tx += Math.sin(t * 1.05 + i * 1.7) * 0.011;
      ty += Math.cos(t * 1.25 + i) * 0.011;
      Vv[i3] = Vv[i3] * 0.86 + (tx - P[i3]) * K[i];
      Vv[i3 + 1] = Vv[i3 + 1] * 0.86 + (ty - P[i3 + 1]) * K[i];
      Vv[i3 + 2] = Vv[i3 + 2] * 0.86 + (tz - P[i3 + 2]) * K[i];
      P[i3] += Vv[i3];
      P[i3 + 1] += Vv[i3 + 1];
      P[i3 + 2] += Vv[i3 + 2];

      const x = P[i3];
      const y = P[i3 + 1];
      const z = P[i3 + 2];
      const x1 = x * cy - z * sy;
      const z1 = x * sy + z * cy;
      const y2 = y * cx - z1 * sx;
      const z2 = y * sx + z1 * cx;
      const s = FOV / (FOV + z2);
      let X = CX + x1 * R * s;
      let Y = CY + y2 * R * s;
      const dx = X - px;
      const dy = Y - py;
      const d2 = dx * dx + dy * dy;
      if (d2 < 14400) {
        const d = Math.sqrt(d2) || 1;
        const f = (1 - d / 120) * 24;
        X += (dx / d) * f;
        Y += (dy / d) * f;
      }
      SX[i] = X;
      SY[i] = Y;
      SS[i] = s;
    }

    ctx.setTransform(DPR, 0, 0, DPR, 0, 0);
    ctx.clearRect(0, 0, W, H);
    ctx.globalCompositeOperation = 'lighter';

    const g = ctx.createRadialGradient(CX, CY, 0, CX, CY, R * 1.25);
    g.addColorStop(0, `rgba(${rgbStr(col.c1)},0.2)`);
    g.addColorStop(1, `rgba(${rgbStr(col.c1)},0)`);
    ctx.fillStyle = g;
    ctx.fillRect(CX - R * 1.3, CY - R * 1.3, R * 2.6, R * 2.6);

    const maxL = R * 0.34;
    const maxL2 = maxL * maxL;
    ctx.beginPath();
    for (let i = 0; i < N; i += 1) {
      for (let k = 0; k < 2; k += 1) {
        const j = NB[i * 2 + k];
        if (j < 0) continue;
        const dx = SX[j] - SX[i];
        const dy = SY[j] - SY[i];
        if (dx * dx + dy * dy < maxL2) {
          ctx.moveTo(SX[i], SY[i]);
          ctx.lineTo(SX[j], SY[j]);
        }
      }
    }
    ctx.strokeStyle = `rgba(${rgbStr(col.c1)},0.18)`;
    ctx.lineWidth = 0.7;
    ctx.stroke();

    if (px > -1000) {
      ctx.beginPath();
      let n = 0;
      for (let i = 0; i < N && n < 8; i += 3) {
        const dx = SX[i] - px;
        const dy = SY[i] - py;
        if (dx * dx + dy * dy < 25600) {
          ctx.moveTo(px, py);
          ctx.lineTo(SX[i], SY[i]);
          n += 1;
        }
      }
      ctx.strokeStyle = `rgba(${rgbStr(col.c2)},0.24)`;
      ctx.lineWidth = 0.6;
      ctx.stroke();
    }

    const sc = Math.max(0.6, Math.min(1.25, R / 250));
    for (let i = 0; i < N; i += 1) {
      const s = SS[i];
      const hub = i % 23 === 0;
      const a = Math.max(0.14, Math.min(1, 0.25 + ((s - 0.76) / 0.55) * 0.75));
      const size = (hub ? 19 : 10) * s * sc;
      ctx.globalAlpha = hub ? Math.min(1, a + 0.2) : a;
      ctx.drawImage(hub ? sprB : sprA, SX[i] - size / 2, SY[i] - size / 2, size, size);
    }

    if (!prefersReducedMotion) {
      const targetPulses = N > 400 ? 30 : 18;
      while (pulses.length < targetPulses) {
        const a = (Math.random() * N) | 0;
        const b = NB[a * 2 + (Math.random() < 0.5 ? 0 : 1)];
        if (b >= 0) pulses.push({ a, b, p: 0, sp: rnd(0.012, 0.028), hops: (Math.random() * 5) | 0 });
      }
      ctx.globalAlpha = 1;
      for (let k = pulses.length - 1; k >= 0; k -= 1) {
        const q = pulses[k];
        q.p += (q.sp * dt) / 16;
        if (q.p >= 1) {
          if (q.hops > 0) {
            q.hops -= 1;
            const nb = NB[q.b * 2 + (Math.random() < 0.5 ? 0 : 1)];
            q.a = q.b;
            q.b = nb >= 0 ? nb : q.a;
            q.p = 0;
          } else {
            pulses.splice(k, 1);
            continue;
          }
        }
        const x = SX[q.a] + (SX[q.b] - SX[q.a]) * q.p;
        const y = SY[q.a] + (SY[q.b] - SY[q.a]) * q.p;
        const s = 13 * sc;
        ctx.drawImage(sprB, x - s / 2, y - s / 2, s, s);
      }
    }

    ctx.globalAlpha = 1;
    ctx.globalCompositeOperation = 'source-over';
    rafId = requestAnimationFrame(renderFrame);
  }

  function startSwarmLoop() {
    if (!rafId && stageVisible && ctx) {
      lastFrameTime = performance.now();
      rafId = requestAnimationFrame(renderFrame);
    }
  }

  const contentInner = $('#contentInner');
  function go(idx) {
    const next = (idx + MODULES.length) % MODULES.length;
    if (next === cur) return;
    cur = next;
    elapsed = 0;
    applyChrome(next);
    morphTo(next);
    if (!contentInner) {
      fillModule(next);
      return;
    }
    contentInner.classList.remove('is-in');
    contentInner.classList.add('is-out');
    setTimeout(() => {
      fillModule(next);
      contentInner.classList.remove('is-out');
      void contentInner.offsetWidth;
      contentInner.classList.add('is-in');
      scrambleName($('#name'), MODULES[next].name);
    }, 210);
  }

  if (stage && 'IntersectionObserver' in window) {
    const stageObs = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          stageVisible = entry.isIntersecting;
          if (stageVisible) startSwarmLoop();
        });
      },
      { threshold: 0.05 }
    );
    stageObs.observe(stage);
  }

  $('#prev')?.addEventListener('click', () => {
    go(cur - 1);
    playClick(560);
  });
  $('#next')?.addEventListener('click', () => {
    go(cur + 1);
    playClick(640);
  });

  if (visual) {
    let tsx = null;
    visual.addEventListener('touchstart', (e) => {
      tsx = e.touches[0].clientX;
    }, { passive: true });
    visual.addEventListener('touchend', (e) => {
      if (tsx === null) return;
      const d = e.changedTouches[0].clientX - tsx;
      if (Math.abs(d) > 45) go(cur + (d < 0 ? 1 : -1));
      tsx = null;
    });
  }

  [$('#content'), moduleNav].forEach((el) => {
    if (!el) return;
    el.addEventListener('mouseenter', () => { paused = true; });
    el.addEventListener('mouseleave', () => { paused = false; });
  });

  swatches.forEach((sw) => {
    sw.addEventListener('click', () => {
      const idx = Number(sw.getAttribute('data-module-idx'));
      if (!Number.isNaN(idx)) {
        go(idx);
        playClick(660);
      }
    });
  });

  /* Mobile Menu & Active Section Highlight */
  const mobileMenuBtn = $('#mobileMenuBtn');
  const mobileNav = $('#mobileNav');

  function setMobileMenu(open) {
    if (!mobileMenuBtn || !mobileNav) return;
    mobileNav.hidden = !open;
    mobileMenuBtn.setAttribute('aria-expanded', String(open));
  }

  if (mobileMenuBtn && mobileNav) {
    mobileMenuBtn.addEventListener('click', () => {
      setMobileMenu(mobileNav.hidden);
    });
    mobileNav.querySelectorAll('a').forEach((link) => {
      link.addEventListener('click', () => setMobileMenu(false));
    });
  }

  const navLinks = Array.from(document.querySelectorAll('.site-nav a'));
  const observedSections = navLinks
    .map((a) => document.querySelector(a.getAttribute('href')))
    .filter(Boolean);

  if ('IntersectionObserver' in window && observedSections.length > 0) {
    const navObserver = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (!entry.isIntersecting) return;
          const id = `#${entry.target.id}`;
          navLinks.forEach((a) => a.classList.toggle('active', a.getAttribute('href') === id));
        });
      },
      { rootMargin: '-35% 0px -55% 0px', threshold: 0 }
    );
    observedSections.forEach((sec) => navObserver.observe(sec));
  }

  /* Clipboard Helper */
  async function copyText(text, btn) {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text.trim());
      const prev = btn.textContent;
      btn.textContent = tr('Copied');
      btn.classList.add('copied');
      playClick(760);
      setTimeout(() => {
        btn.textContent = prev;
        btn.classList.remove('copied');
      }, 1600);
    } catch (err) {
      console.warn('Clipboard copy failed:', err);
      btn.textContent = tr('Select & copy');
    }
  }

  document.querySelectorAll('.code-block .copy-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      const pre = btn.closest('.code-block')?.querySelector('pre');
      if (pre) copyText(pre.innerText, btn);
    });
  });

  /* Quick Install Switcher */
  const quickInstallData = {
    binary: {
      code: 'curl -fLO https://github.com/danny19862025/ArchEasy/releases/latest/download/archeasy-0.1.2-x86_64-linux.tar.gz && curl -fLO https://github.com/danny19862025/ArchEasy/releases/latest/download/archeasy-0.1.2-x86_64-linux.tar.gz.sha256 && sha256sum -c archeasy-0.1.2-x86_64-linux.tar.gz.sha256 && tar -xzf archeasy-0.1.2-x86_64-linux.tar.gz && install -Dm755 archeasy-0.1.2-x86_64-linux/archeasy "$HOME/.local/bin/archeasy" && bash archeasy-0.1.2-x86_64-linux/scripts/install-desktop.sh',
      hint: tr('Downloads, verifies SHA-256, extracts, and installs the desktop launcher')
    },
    cargo: {
      code: 'git clone https://github.com/danny19862025/ArchEasy.git && cd ArchEasy && cargo install --path . --locked && bash scripts/install-desktop.sh',
      hint: tr('Clones source, builds the release binary with Cargo, and registers the launcher')
    },
    pkgbuild: {
      code: 'git clone https://github.com/danny19862025/ArchEasy.git && mkdir -p ~/archeasy-package && cp ArchEasy/scripts/PKGBUILD ~/archeasy-package/ && cd ~/archeasy-package && makepkg -si',
      hint: tr('Builds and installs a native Arch Linux package managed by Pacman')
    }
  };

  const heroInstallCode = $('#heroInstallCode');
  const heroInstallHint = $('#heroInstallHint');
  const heroCopyBtn = $('#heroCopyBtn');
  const quickTabs = document.querySelectorAll('[data-quick-install]');

  quickTabs.forEach((tab) => {
    tab.addEventListener('click', () => {
      const key = tab.getAttribute('data-quick-install');
      const data = quickInstallData[key];
      if (!data) return;
      quickTabs.forEach((t) => {
        const active = t === tab;
        t.classList.toggle('active', active);
        t.setAttribute('aria-selected', String(active));
      });
      const codeEl = heroInstallCode?.querySelector('code');
      if (codeEl) codeEl.textContent = data.code;
      if (heroInstallHint) heroInstallHint.textContent = data.hint;
      playClick(620);
    });
  });

  if (heroCopyBtn && heroInstallCode) {
    heroCopyBtn.addEventListener('click', () => copyText(heroInstallCode.innerText, heroCopyBtn));
  }

  /* Task Search Preview */
  const demoQueries = {
    video: [
      { name: 'kdenlive', desc: tr('Non-linear video editor (KDE)'), src: 'Pacman' },
      { name: 'shotcut', desc: tr('Cross-platform video editor'), src: 'Flatpak' },
      { name: 'davinci-resolve', desc: tr('Professional editing & colour grading'), src: 'AUR' }
    ],
    gaming: [
      { name: 'steam', desc: tr('Valve digital storefront & Proton runtime'), src: 'Pacman' },
      { name: 'heroic-games-launcher-bin', desc: tr('Epic, GOG & Amazon launcher'), src: 'AUR' },
      { name: 'mangohud', desc: tr('Vulkan & OpenGL performance overlay'), src: 'Pacman' }
    ],
    terminal: [
      { name: 'ghostty', desc: tr('GPU-accelerated native terminal'), src: 'Pacman' },
      { name: 'starship', desc: tr('Minimal, fast shell prompt'), src: 'Pacman' },
      { name: 'danny19862025/ArchEasy', desc: tr('Root PKGBUILD & verified release'), src: 'GitHub' }
    ]
  };

  const demoResults = $('#demoResults');
  const demoChips = document.querySelectorAll('[data-demo-query]');

  function renderDemoQuery(key) {
    const items = demoQueries[key];
    if (!items || !demoResults) return;
    demoResults.textContent = '';

    items.forEach((item) => {
      const row = document.createElement('div');
      row.className = 'demo-item';

      const info = document.createElement('div');
      const strong = document.createElement('strong');
      strong.textContent = item.name;
      const small = document.createElement('small');
      small.textContent = item.desc;
      info.append(strong, small);

      const src = document.createElement('span');
      src.className = 'demo-src';
      src.textContent = item.src;

      row.append(info, src);
      demoResults.appendChild(row);
    });
  }

  demoChips.forEach((chip) => {
    chip.addEventListener('click', () => {
      demoChips.forEach((c) => {
        const active = c === chip;
        c.classList.toggle('active', active);
        c.setAttribute('aria-selected', String(active));
      });
      renderDemoQuery(chip.getAttribute('data-demo-query'));
      playClick(620);
    });
  });
  renderDemoQuery('video');

  /* Screenshot Gallery & Lightbox */
  const screenshots = {
    software: {
      src: ASSETS + 'software-centre.png',
      alt: tr('ArchEasy Software Centre with integrated workbench sidebar and multi-source search'),
      caption: tr('Software Centre — unified Pacman, AUR, Flatpak, and GitHub search with the always-visible workbench sidebar')
    },
    configs: {
      src: ASSETS + 'configs-workbench.png',
      alt: tr('ArchEasy Configs page with built-in presets, dry-run preview, and backup controls'),
      caption: tr('Configs & Presets — preview changes before applying, back up to ZIP or Google Drive, and browse Config Timeline diffs')
    },
    installed: {
      src: ASSETS + 'installed.png',
      alt: tr('ArchEasy Installed tab showing source breakdown for Pacman, AUR, and Flatpak'),
      caption: tr('Installed Software — source breakdown for Pacman, AUR, and Flatpak with instant filtering and removal')
    }
  };

  const showcaseImg = $('#showcaseImg');
  const showcaseCaptionText = $('#showcaseCaptionText');
  const showcaseTabs = document.querySelectorAll('[data-shot]');
  const showcaseTrigger = $('#showcaseTrigger');

  showcaseTabs.forEach((btn) => {
    btn.addEventListener('click', () => {
      const item = screenshots[btn.getAttribute('data-shot')];
      if (!item || !showcaseImg) return;
      showcaseTabs.forEach((b) => {
        const active = b === btn;
        b.classList.toggle('active', active);
        b.setAttribute('aria-selected', String(active));
      });
      showcaseImg.src = item.src;
      showcaseImg.alt = item.alt;
      if (showcaseCaptionText) showcaseCaptionText.textContent = item.caption;
      playClick(600);
    });
  });

  const lightboxModal = $('#lightboxModal');
  const lightboxImg = $('#lightboxImg');
  const lightboxCaption = $('#lightboxCaption');
  const lightboxCloseBtn = $('#lightboxCloseBtn');
  const lightboxBackdrop = $('#lightboxBackdrop');

  function openLightbox(src, alt, caption) {
    if (!lightboxModal || !lightboxImg) return;
    lightboxImg.src = src;
    lightboxImg.alt = alt;
    if (lightboxCaption) lightboxCaption.textContent = caption;
    lightboxModal.hidden = false;
    lightboxCloseBtn?.focus();
    playClick(640);
  }

  function closeLightbox() {
    if (!lightboxModal) return;
    lightboxModal.hidden = true;
  }

  if (showcaseTrigger) {
    const triggerPayload = () => ({
      src: showcaseImg?.src || screenshots.software.src,
      alt: showcaseImg?.alt || screenshots.software.alt,
      caption: showcaseCaptionText?.textContent || screenshots.software.caption
    });
    showcaseTrigger.addEventListener('click', () => {
      const { src, alt, caption } = triggerPayload();
      openLightbox(src, alt, caption);
    });
    showcaseTrigger.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        const { src, alt, caption } = triggerPayload();
        openLightbox(src, alt, caption);
      }
    });
  }

  lightboxCloseBtn?.addEventListener('click', closeLightbox);
  lightboxBackdrop?.addEventListener('click', closeLightbox);

  /* Integrated Workbench Explorer */
  const wbModules = {
    updates: {
      title: tr('System Updates & Health'),
      badgeText: tr('Reviewed workflow'),
      badgeClass: 'reviewed',
      lead: tr('Inspect live system health metrics and run reviewed official Arch upgrades with pre-flight safety checks, optional snapshots, and persistent logs.'),
      points: [
        tr('Pre-flight lock, disk space, and repository checks'),
        tr('Fresh checkupdates preview before launching sudo pacman -Syu'),
        tr('Optional Timeshift or Snapper snapshot before upgrading'),
        tr('Follows up with paru or yay (-Sua) for AUR packages'),
        tr('Separate Flatpak update workflow & persistent private logs'),
        tr('Live CPU, memory, GPU, swap, disk, and failed-unit viewers')
      ],
      docLabel: tr('Read System Management Guide'),
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/system-management.md'
    },
    gaming: {
      title: tr('Gaming & Creator Studio'),
      badgeText: tr('Reviewed install'),
      badgeClass: 'reviewed',
      lead: tr('Prepare an x86_64 Arch Linux desktop for gaming or content creation with matching 64/32-bit Vulkan libraries, live logs, and graphical polkit auth.'),
      points: [
        tr('Steam, Heroic, Lutris, MangoHud, GameMode, and Vulkan tools'),
        tr('Explicit approval and backup for multilib repository changes'),
        tr('Prefers official Arch packages with approved Flathub fallbacks'),
        tr('Creator Studio for video, audio, 3D, and streaming workflows'),
        tr('Stage cancellation, retry incomplete tools, and summary reports'),
        tr('No third-party repos or hidden AUR helpers added automatically')
      ],
      docLabel: tr('Read Gaming Setup Guide'),
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/gaming.md'
    },
    developer: {
      title: tr('Developer Tools'),
      badgeText: tr('Reviewed install'),
      badgeClass: 'reviewed',
      lead: tr('Bootstrap languages, editors, containers, databases, Linux GUI toolkits, and AI coding tools with customizable presets and environment checks.'),
      points: [
        tr('Presets: Basic, Full Stack, Linux App, and AI Developer'),
        tr('Environment check reports tool versions and missing deps'),
        tr('Review exact operations and package sources before installing'),
        tr('Expandable live logs with interactive prompt response field'),
        tr('Retry only incomplete tools after an interrupted run'),
        tr('Never silently edits shell profiles, user groups, or services')
      ],
      docLabel: tr('Read Developer Tools Guide'),
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/developer-tools.md'
    },
    backups: {
      title: tr('Backup, Restore & Migration'),
      badgeText: tr('Reviewed & guided'),
      badgeClass: 'reviewed',
      lead: tr('Combine manual filesystem snapshots, encrypted Restic file backups, ZIP/Drive config archives, and portable setup-my-pc.sh exports.'),
      points: [
        tr('Filesystem and snapshot provider inspection (Timeshift / Snapper)'),
        tr('Encrypted Restic file backups to local-mounted repositories'),
        tr('Export my system: generates portable setup-my-pc.sh script'),
        tr('Config Timeline with dated versions and side-by-side diffs'),
        tr('Automatic Fish syntax validation and transaction rollback'),
        tr('Root restore and snapshot scheduling stay guided for safety')
      ],
      docLabel: tr('Read Backups & Recovery Guide'),
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/backups.md'
    },
    hardware: {
      title: tr('Hardware, Drivers & Laptop'),
      badgeText: tr('Read-only + reviewed'),
      badgeClass: 'readonly',
      lead: tr('Inspect your running kernel, GPU PCI devices, NVIDIA DKMS headers, power profiles, and display backlight without blind auto-configuration.'),
      points: [
        tr('Detects linux, linux-zen, linux-lts, and linux-hardened kernels'),
        tr('Inspects GPU PCI info and distinguishes DKMS vs kernel drivers'),
        tr('Verifies matching kernel headers for detected DKMS setups'),
        tr('Laptop Optimisation: review existing power profiles & backlight'),
        tr('Desktop Customisation: GNOME colour preference with revert'),
        tr('Direct links to Arch Wiki driver guides; no silent boot edits')
      ],
      docLabel: tr('Read Workbench Capability Matrix'),
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/workbench.md'
    },
    rescue: {
      title: tr('Disk, Network & System Rescue'),
      badgeText: tr('Read-only + guided'),
      badgeClass: 'guided',
      lead: tr('Diagnose storage health, network and firewall posture, orphan packages, and Pacman cache bloat while keeping destructive repairs guided and manual.'),
      points: [
        tr('Disk Manager & SMART hardware inspection (with smartmontools)'),
        tr('Network & Security read-only diagnostics for firewall & SSH'),
        tr('Find orphan packages (pacman -Qdt) with re-checked removal'),
        tr('Clean Pacman cache safely with paccache --remove --keep 3'),
        tr('AppCleaner scans app caches & moves selected paths to Trash'),
        tr('Boot/disk repair and hibernation remain guided, never risky')
      ],
      docLabel: tr('Read Workbench & Rescue Guide'),
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/workbench.md'
    }
  };

  const wbButtons = document.querySelectorAll('[data-wb]');
  const wbTitle = $('#wbTitle');
  const wbBadge = $('#wbBadge');
  const wbLead = $('#wbLead');
  const wbPoints = $('#wbPoints');
  const wbDocLink = $('#wbDocLink');

  function renderWorkbench(key) {
    const mod = wbModules[key];
    if (!mod) return;
    wbButtons.forEach((btn) => {
      const active = btn.getAttribute('data-wb') === key;
      btn.classList.toggle('active', active);
      btn.setAttribute('aria-selected', String(active));
    });
    if (wbTitle) wbTitle.textContent = mod.title;
    if (wbBadge) {
      wbBadge.textContent = mod.badgeText;
      wbBadge.className = `status-tag ${mod.badgeClass}`;
    }
    if (wbLead) wbLead.textContent = mod.lead;
    if (wbPoints) {
      wbPoints.textContent = '';
      mod.points.forEach((point) => {
        const li = document.createElement('li');
        li.textContent = point;
        wbPoints.appendChild(li);
      });
    }
    if (wbDocLink) {
      wbDocLink.textContent = `${mod.docLabel} ${document.dir === 'rtl' ? '←' : '→'}`;
      wbDocLink.href = mod.docUrl;
    }
  }

  wbButtons.forEach((btn) => {
    btn.addEventListener('click', () => {
      renderWorkbench(btn.getAttribute('data-wb'));
      playClick(600);
    });
  });
  renderWorkbench('updates');

  /* Interactive Fastfetch Gallery */
  const ffPresets = [
    {
      id: 'danny-ascii',
      source: 'danny',
      sourceLabel: tr('Danny’s presets'),
      name: 'Arch ASCII Compact',
      badge: tr('Built-in'),
      desc: tr('Arch ASCII art paired with kernel, Hyprland, Fish, memory, and disk telemetry.'),
      logo: null,
      url: 'https://github.com/danny19862025/ArchEasy/blob/main/presets/fastfetch-gallery.json',
      output: `<span class="ff-c-sky">       /\\</span>        <span class="ff-c-sky ff-b">danny</span><span class="ff-c-dim">@</span><span class="ff-c-mint ff-b">archlinux</span>
<span class="ff-c-sky">      /  \\</span>       <span class="ff-c-dim">────────────────────────</span>
<span class="ff-c-sky">     /\\   \\</span>      <span class="ff-c-sky">OS</span>       Arch Linux x86_64
<span class="ff-c-sky">    /      \\</span>     <span class="ff-c-sky">Kernel</span>   Linux 6.18.2-arch1-1
<span class="ff-c-sky">   /   ,,   \\</span>    <span class="ff-c-sky">WM</span>       Hyprland (Wayland)
<span class="ff-c-sky">  /   |  |  -\\</span>   <span class="ff-c-sky">Shell</span>    fish 4.0 · Ghostty
<span class="ff-c-sky"> /_-''    ''-_\\</span>  <span class="ff-c-sky">Memory</span>   4.12 GiB / 32.00 GiB (13%)
                 <span class="ff-c-coral">●</span> <span class="ff-c-amber">●</span> <span class="ff-c-mint">●</span> <span class="ff-c-sky">●</span> <span class="ff-c-lav">●</span> <span class="ff-c-pink">●</span>`
    },
    {
      id: 'nuclear-catppuccin',
      source: 'nuclear',
      sourceLabel: 'iamanuclearwarhead',
      name: 'Catppuccin Mocha',
      badge: tr('8 themes'),
      desc: tr('Box-framed Mocha palette from iamanuclearwarhead/fastfetch-configs (plus Tokyo Night, Gruvbox, and Nordic).'),
      logo: null,
      url: 'https://github.com/iamanuclearwarhead/fastfetch-configs',
      output: `<div class="ff-box"><span class="ff-box-title">Catppuccin Mocha</span><span class="ff-c-sky">OS</span>      Arch Linux x86_64
<span class="ff-c-mint">Kernel</span>  6.18.2-arch1-1
<span class="ff-c-amber">Pkgs</span>    942 (pacman), 18 (flatpak)
<span class="ff-c-pink">Term</span>    Ghostty 1.2 · Starship
<span class="ff-c-coral">CPU</span>     AMD Ryzen 7 · 16 Threads</div>`
    },
    {
      id: 'maheswara-01',
      source: 'maheswara',
      sourceLabel: 'Maheswara660',
      name: 'Maheswara660 · Preset 01',
      badge: tr('Git LFS'),
      desc: tr('One of 14 image-logo presets (01–14). Downloads its matching PNG via Git LFS with SHA-256 verification and rewrites paths cleanly.'),
      logo: '001.png · Kitty image logo',
      url: 'https://github.com/Maheswara660/fastfetch',
      output: `<span class="ff-c-pink ff-b">┌─ System</span>
<span class="ff-c-dim">│</span> <span class="ff-c-sky">distro</span>   Arch Linux
<span class="ff-c-dim">│</span> <span class="ff-c-sky">kernel</span>   6.18.2-arch1-1
<span class="ff-c-dim">│</span> <span class="ff-c-sky">wm</span>       Hyprland
<span class="ff-c-mint ff-b">├─ Hardware</span>
<span class="ff-c-dim">│</span> <span class="ff-c-mint">gpu</span>      AMD Radeon / NVIDIA
<span class="ff-c-dim">│</span> <span class="ff-c-mint">memory</span>   4.12 GiB / 32.00 GiB
<span class="ff-c-amber ff-b">└─ Theme</span>   <span class="ff-c-coral">██</span><span class="ff-c-amber">██</span><span class="ff-c-mint">██</span><span class="ff-c-sky">██</span><span class="ff-c-lav">██</span>`
    },
    {
      id: 'lierb-minimal',
      source: 'lierb',
      sourceLabel: 'LierB/fastfetch',
      name: 'LierB · Minimal',
      badge: tr('8 layouts'),
      desc: tr('Minimalist layout from LierB/fastfetch alongside small Arch logo, ASCII art, and ASCII cat presets.'),
      logo: null,
      url: 'https://github.com/LierB/fastfetch',
      output: `  <span class="ff-c-sky ff-b">os</span>      Arch Linux
  <span class="ff-c-sky ff-b">host</span>    ArchEasy Workstation
  <span class="ff-c-sky ff-b">kernel</span>  6.18.2-arch1-1
  <span class="ff-c-sky ff-b">uptime</span>  3 hours, 14 mins
  <span class="ff-c-sky ff-b">pkgs</span>    942 (pacman)
  <span class="ff-c-sky ff-b">shell</span>   fish
  <span class="ff-c-sky ff-b">memory</span>  4.12 GiB / 32.00 GiB`
    },
    {
      id: 'official-ex13',
      source: 'official',
      sourceLabel: tr('Official examples'),
      name: 'Official · Example 13',
      badge: tr('31 upstream'),
      desc: tr('All 31 upstream fastfetch example configs pinned to an exact commit from fastfetch-cli/fastfetch.'),
      logo: null,
      url: 'https://github.com/fastfetch-cli/fastfetch/tree/dev/presets/examples',
      output: `<span class="ff-c-mint ff-b">Hardware Information</span>
  <span class="ff-c-dim">├</span> <span class="ff-c-amber">Host</span>     ArchEasy Desktop
  <span class="ff-c-dim">├</span> <span class="ff-c-amber">CPU</span>      AMD Ryzen 7 @ 4.8 GHz
  <span class="ff-c-dim">└</span> <span class="ff-c-amber">Disk (/)</span> 148 GiB / 1.0 TiB (btrfs)
<span class="ff-c-sky ff-b">Software Information</span>
  <span class="ff-c-dim">├</span> <span class="ff-c-sky">OS</span>       Arch Linux x86_64
  <span class="ff-c-dim">└</span> <span class="ff-c-sky">DE / WM</span>  Hyprland · GTK4 / Libadwaita`
    }
  ];

  const ffFilterBtns = document.querySelectorAll('[data-ff-source]');
  const ffPresetList = $('#ffPresetList');
  const ffActiveName = $('#ffActiveName');
  const ffActiveDesc = $('#ffActiveDesc');
  const ffTerminalOutput = $('#ffTerminalOutput');
  const ffLogoCard = $('#ffLogoCard');
  const ffLogoCaption = $('#ffLogoCaption');
  const ffStatusText = $('#ffStatusText');
  const ffSourceLink = $('#ffSourceLink');
  const ffApplyBtn = $('#ffApplyBtn');
  const ffRestoreBtn = $('#ffRestoreBtn');
  let ffCurrentId = 'nuclear-catppuccin';

  function renderFfPreview(preset) {
    if (!preset) return;
    ffCurrentId = preset.id;
    if (ffActiveName) ffActiveName.textContent = preset.name;
    if (ffActiveDesc) ffActiveDesc.textContent = preset.desc;
    if (ffTerminalOutput) ffTerminalOutput.innerHTML = preset.output;
    if (ffLogoCard) {
      ffLogoCard.hidden = !preset.logo;
      if (preset.logo && ffLogoCaption) ffLogoCaption.textContent = preset.logo;
    }
    if (ffSourceLink) {
      ffSourceLink.href = preset.url;
      ffSourceLink.textContent = `${preset.sourceLabel} ↗`;
    }
    if (ffPresetList) {
      ffPresetList.querySelectorAll('.ff-card').forEach((card) => {
        const active = card.dataset.ffId === preset.id;
        card.classList.toggle('active', active);
        card.setAttribute('aria-selected', String(active));
      });
    }
  }

  function renderFfList(sourceKey) {
    if (!ffPresetList) return;
    const filtered = sourceKey === 'all' ? ffPresets : ffPresets.filter((p) => p.source === sourceKey);
    ffPresetList.textContent = '';

    filtered.forEach((preset) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `ff-card${preset.id === ffCurrentId ? ' active' : ''}`;
      btn.setAttribute('role', 'option');
      btn.setAttribute('aria-selected', String(preset.id === ffCurrentId));
      btn.dataset.ffId = preset.id;

      const top = document.createElement('div');
      top.className = 'ff-card-top';
      const strong = document.createElement('strong');
      strong.textContent = preset.name;
      const badge = document.createElement('span');
      badge.className = 'ff-card-badge';
      badge.textContent = preset.badge;
      top.append(strong, badge);

      const small = document.createElement('small');
      small.textContent = preset.sourceLabel;

      btn.append(top, small);
      btn.addEventListener('click', () => {
        renderFfPreview(preset);
        if (ffStatusText) {
          ffStatusText.textContent = tr('Previews render fastfetch’s real output on your machine, loaded 4 at a time');
        }
        playClick(620);
      });
      ffPresetList.appendChild(btn);
    });

    const activeInList = filtered.find((p) => p.id === ffCurrentId) || filtered[0];
    if (activeInList) renderFfPreview(activeInList);
  }

  ffFilterBtns.forEach((btn) => {
    btn.addEventListener('click', () => {
      const key = btn.getAttribute('data-ff-source');
      ffFilterBtns.forEach((b) => {
        const active = b === btn;
        b.classList.toggle('active', active);
        b.setAttribute('aria-selected', String(active));
      });
      renderFfList(key);
      playClick(600);
    });
  });

  ffApplyBtn?.addEventListener('click', () => {
    const found = ffPresets.find((p) => p.id === ffCurrentId);
    if (found && ffStatusText) {
      ffStatusText.textContent = tr('Applied {name} → ~/.config/fastfetch/config.jsonc (previous config backed up · Undo ready)').replace('{name}', found.name);
    }
    playClick(720);
  });

  ffRestoreBtn?.addEventListener('click', () => {
    if (ffStatusText) {
      ffStatusText.textContent = tr('Restored the fastfetch config from before your last Apply');
    }
    playClick(540);
  });

  renderFfList('all');

  /* Install Method Tabs */
  const installTabs = document.querySelectorAll('[data-install-tab]');
  const installPanels = document.querySelectorAll('[data-install-panel]');

  installTabs.forEach((tab) => {
    tab.addEventListener('click', () => {
      const target = tab.getAttribute('data-install-tab');
      installTabs.forEach((t) => {
        const active = t === tab;
        t.classList.toggle('active', active);
        t.setAttribute('aria-selected', String(active));
      });
      installPanels.forEach((p) => {
        p.classList.toggle('active', p.getAttribute('data-install-panel') === target);
      });
      playClick(620);
    });
  });

  /* Keyboard Shortcuts */
  document.addEventListener('keydown', (e) => {
    if (e.target.closest('input, textarea, select, [role="tab"], [role="option"]')) return;

    if (e.key === 'Escape') {
      if (lightboxModal && !lightboxModal.hidden) {
        closeLightbox();
      } else if (mobileNav && !mobileNav.hidden) {
        setMobileMenu(false);
      }
      return;
    }

    if (stageVisible && !e.metaKey && !e.ctrlKey && !e.altKey) {
      if (e.key === 'ArrowRight') go(cur + 1);
      if (e.key === 'ArrowLeft') go(cur - 1);
    }
  });

  /* Initialize Stage */
  fillModule(0);
  applyChrome(0);
  resizeStage();
  scrambleName($('#name'), MODULES[0].name);
  startSwarmLoop();
})();
