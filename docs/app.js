(() => {
  'use strict';

  const root = document.documentElement;
  const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  /* ========================================================================
     Subtle Optional Click Sound
     ======================================================================== */
  let audioCtx = null;
  let soundEnabled = localStorage.getItem('archeasy-site-sound') === 'true';
  const soundToggleBtn = document.getElementById('soundToggleBtn');
  const soundToggleLabel = document.getElementById('soundToggleLabel');

  function updateSoundUI() {
    if (!soundToggleBtn) return;
    soundToggleBtn.setAttribute('aria-pressed', String(soundEnabled));
    if (soundToggleLabel) {
      soundToggleLabel.textContent = soundEnabled ? 'Click sound on' : 'Click sound off';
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

  /* ========================================================================
     Theme & Live Accent Swatches
     ======================================================================== */
  const themeToggle = document.getElementById('themeToggle');
  const swatches = Array.from(document.querySelectorAll('.swatch'));
  let activeSwatch = swatches.find((s) => s.classList.contains('active')) || swatches[0] || null;

  function hexToRgba(hex, alpha) {
    const clean = hex.replace('#', '');
    const num = parseInt(clean, 16);
    const r = (num >> 16) & 255;
    const g = (num >> 8) & 255;
    const b = num & 255;
    return `rgba(${r}, ${g}, ${b}, ${alpha})`;
  }

  function applyAccentForTheme(swatchEl, theme) {
    if (!swatchEl) return;
    const isLight = theme === 'light';
    const accent = swatchEl.getAttribute(isLight ? 'data-accent-light' : 'data-accent-dark');
    const hover = swatchEl.getAttribute(isLight ? 'data-accent-light-hover' : 'data-accent-dark-hover');
    const text = swatchEl.getAttribute(isLight ? 'data-accent-light-text' : 'data-accent-dark-text');
    const ink = swatchEl.getAttribute(isLight ? 'data-accent-light-ink' : 'data-accent-dark-ink');
    if (!accent || !hover || !text || !ink) return;

    root.style.setProperty('--accent', accent);
    root.style.setProperty('--accent-hover', hover);
    root.style.setProperty('--accent-text', text);
    root.style.setProperty('--accent-ink', ink);
    root.style.setProperty('--accent-soft', hexToRgba(accent, isLight ? 0.1 : 0.12));
    root.style.setProperty('--accent-border', hexToRgba(accent, isLight ? 0.28 : 0.34));
  }

  function applyTheme(theme) {
    root.setAttribute('data-theme', theme);
    localStorage.setItem('archeasy-site-theme', theme);
    const metaTheme = document.querySelector('meta[name="theme-color"]');
    if (metaTheme) {
      metaTheme.setAttribute('content', theme === 'light' ? '#f6f7f9' : '#0c1017');
    }
    if (activeSwatch) {
      applyAccentForTheme(activeSwatch, theme);
    }
  }

  const savedTheme = localStorage.getItem('archeasy-site-theme');
  applyTheme(savedTheme === 'light' || savedTheme === 'dark' ? savedTheme : 'dark');

  function toggleTheme() {
    const next = root.getAttribute('data-theme') === 'dark' ? 'light' : 'dark';
    applyTheme(next);
    playClick(540);
  }

  if (themeToggle) {
    themeToggle.addEventListener('click', toggleTheme);
  }

  swatches.forEach((sw) => {
    sw.addEventListener('click', () => {
      activeSwatch = sw;
      swatches.forEach((s) => {
        const isCurrent = s === sw;
        s.classList.toggle('active', isCurrent);
        s.setAttribute('aria-checked', String(isCurrent));
      });
      applyAccentForTheme(sw, root.getAttribute('data-theme') || 'dark');
      playClick(660);
    });
  });

  /* ========================================================================
     Mobile Menu & Active Section Highlight
     ======================================================================== */
  const mobileMenuBtn = document.getElementById('mobileMenuBtn');
  const mobileNav = document.getElementById('mobileNav');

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

  /* ========================================================================
     Reveal Effects Engine
     1. Hero headline word-by-word fade & slide up on load
     2. Sections fade in as they scroll into view
     3. Cards appear one after another (staggered)
     4. Images unmask with a smooth wipe
     ======================================================================== */
  function initHeroWordReveal() {
    const headline = document.querySelector('[data-reveal-words]');
    if (!headline) return;

    const text = headline.textContent.trim();
    const words = text.split(/\s+/);
    headline.setAttribute('aria-label', text);
    headline.textContent = '';

    words.forEach((word, idx) => {
      const mask = document.createElement('span');
      mask.className = 'word-mask';
      mask.setAttribute('aria-hidden', 'true');

      const inner = document.createElement('span');
      inner.className = 'word';
      inner.style.setProperty('--word-index', String(idx));
      inner.textContent = word;

      mask.appendChild(inner);
      headline.appendChild(mask);
      if (idx < words.length - 1) {
        headline.appendChild(document.createTextNode(' '));
      }
    });

    if (prefersReducedMotion) {
      headline.classList.add('is-revealed');
      return;
    }

    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        headline.classList.add('is-revealed');
      });
    });
  }

  function initScrollReveals() {
    const sections = Array.from(document.querySelectorAll('[data-reveal="section"]'));
    const grids = Array.from(document.querySelectorAll('[data-stagger-grid]'));
    const wipes = Array.from(document.querySelectorAll('[data-reveal-wipe]'));

    grids.forEach((grid) => {
      const items = grid.querySelectorAll('[data-stagger-item]');
      items.forEach((item, index) => {
        item.style.setProperty('--stagger-index', String(Math.min(index, 8)));
      });
    });

    if (prefersReducedMotion || !('IntersectionObserver' in window)) {
      sections.forEach((el) => el.classList.add('is-visible'));
      grids.forEach((el) => el.classList.add('is-visible'));
      wipes.forEach((el) => el.classList.add('is-unmasked'));
      return;
    }

    const sectionObserver = new IntersectionObserver(
      (entries, observer) => {
        entries.forEach((entry) => {
          if (!entry.isIntersecting) return;
          entry.target.classList.add('is-visible');
          observer.unobserve(entry.target);
        });
      },
      { threshold: 0.08, rootMargin: '0px 0px -32px 0px' }
    );
    sections.forEach((sec) => sectionObserver.observe(sec));

    const gridObserver = new IntersectionObserver(
      (entries, observer) => {
        entries.forEach((entry) => {
          if (!entry.isIntersecting) return;
          entry.target.classList.add('is-visible');
          observer.unobserve(entry.target);
        });
      },
      { threshold: 0.1, rootMargin: '0px 0px -24px 0px' }
    );
    grids.forEach((grid) => gridObserver.observe(grid));

    const wipeObserver = new IntersectionObserver(
      (entries, observer) => {
        entries.forEach((entry) => {
          if (!entry.isIntersecting) return;
          const target = entry.target;
          // Give the hero headline words a brief head start before wiping the hero screenshot
          const delay = target.id === 'heroShotTrigger' ? 240 : 0;
          setTimeout(() => target.classList.add('is-unmasked'), delay);
          observer.unobserve(target);
        });
      },
      { threshold: 0.12 }
    );
    wipes.forEach((wipe) => wipeObserver.observe(wipe));
  }

  function replayWipe(frameEl) {
    if (!frameEl || prefersReducedMotion) return;
    frameEl.classList.remove('is-unmasked');
    frameEl.classList.add('is-rewiping');
    // Force reflow so the instant reset takes effect before the smooth wipe plays
    void frameEl.offsetWidth;
    frameEl.classList.remove('is-rewiping');
    requestAnimationFrame(() => {
      frameEl.classList.add('is-unmasked');
    });
  }

  initHeroWordReveal();
  initScrollReveals();

  /* ========================================================================
     Copy to Clipboard Helper
     ======================================================================== */
  async function copyText(text, btn) {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text.trim());
      const prev = btn.textContent;
      btn.textContent = 'Copied';
      btn.classList.add('copied');
      playClick(760);
      setTimeout(() => {
        btn.textContent = prev;
        btn.classList.remove('copied');
      }, 1600);
    } catch (err) {
      console.warn('Clipboard copy failed:', err);
      btn.textContent = 'Select & copy';
    }
  }

  document.querySelectorAll('.code-block .copy-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      const pre = btn.closest('.code-block')?.querySelector('pre');
      if (pre) copyText(pre.innerText, btn);
    });
  });

  /* ========================================================================
     Hero Quick Install Switcher
     ======================================================================== */
  const quickInstallData = {
    binary: {
      code: `curl -fLO https://github.com/danny19862025/ArchEasy/releases/latest/download/archeasy-0.1.2-x86_64-linux.tar.gz && curl -fLO https://github.com/danny19862025/ArchEasy/releases/latest/download/archeasy-0.1.2-x86_64-linux.tar.gz.sha256 && sha256sum -c archeasy-0.1.2-x86_64-linux.tar.gz.sha256 && tar -xzf archeasy-0.1.2-x86_64-linux.tar.gz && install -Dm755 archeasy-0.1.2-x86_64-linux/archeasy "$HOME/.local/bin/archeasy" && bash archeasy-0.1.2-x86_64-linux/scripts/install-desktop.sh`,
      hint: 'Downloads, verifies SHA-256, extracts, and installs the desktop launcher'
    },
    cargo: {
      code: `git clone https://github.com/danny19862025/ArchEasy.git && cd ArchEasy && cargo install --path . --locked && bash scripts/install-desktop.sh`,
      hint: 'Clones source, builds the release binary with Cargo, and registers the launcher'
    },
    pkgbuild: {
      code: `git clone https://github.com/danny19862025/ArchEasy.git && mkdir -p ~/archeasy-package && cp ArchEasy/scripts/PKGBUILD ~/archeasy-package/ && cd ~/archeasy-package && makepkg -si`,
      hint: 'Builds and installs a native Arch Linux package managed by Pacman'
    }
  };

  const heroInstallCode = document.getElementById('heroInstallCode');
  const heroInstallHint = document.getElementById('heroInstallHint');
  const heroCopyBtn = document.getElementById('heroCopyBtn');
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

  /* ========================================================================
     Section 2: Interactive Live Task Search Preview
     ======================================================================== */
  const demoQueries = {
    video: [
      { name: 'kdenlive', desc: 'Non-linear video editor (KDE)', src: 'Pacman' },
      { name: 'shotcut', desc: 'Cross-platform video editor', src: 'Flatpak' },
      { name: 'davinci-resolve', desc: 'Professional editing & colour grading', src: 'AUR' }
    ],
    gaming: [
      { name: 'steam', desc: 'Valve digital storefront & Proton runtime', src: 'Pacman' },
      { name: 'heroic-games-launcher-bin', desc: 'Epic, GOG & Amazon launcher', src: 'AUR' },
      { name: 'mangohud', desc: 'Vulkan & OpenGL performance overlay', src: 'Pacman' }
    ],
    terminal: [
      { name: 'ghostty', desc: 'GPU-accelerated native terminal', src: 'Pacman' },
      { name: 'starship', desc: 'Minimal, fast shell prompt', src: 'Pacman' },
      { name: 'danny19862025/ArchEasy', desc: 'Root PKGBUILD & verified release', src: 'GitHub' }
    ]
  };

  const demoResults = document.getElementById('demoResults');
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

  /* ========================================================================
     Section 3: Screenshot Gallery & Lightbox (with Smooth Wipe)
     ======================================================================== */
  const screenshots = {
    software: {
      src: 'assets/software-centre.png',
      alt: 'ArchEasy Software Centre with integrated workbench sidebar and multi-source search',
      caption: 'Software Centre — unified Pacman, AUR, Flatpak, and GitHub search with the always-visible workbench sidebar'
    },
    configs: {
      src: 'assets/configs-workbench.png',
      alt: 'ArchEasy Configs page with built-in presets, dry-run preview, and backup controls',
      caption: 'Configs & Presets — preview changes before applying, back up to ZIP or Google Drive, and browse Config Timeline diffs'
    },
    installed: {
      src: 'assets/installed.png',
      alt: 'ArchEasy Installed tab showing source breakdown for Pacman, AUR, and Flatpak',
      caption: 'Installed Software — source breakdown for Pacman, AUR, and Flatpak with instant filtering and removal'
    }
  };

  const showcaseImg = document.getElementById('showcaseImg');
  const showcaseCaptionText = document.getElementById('showcaseCaptionText');
  const showcaseTabs = document.querySelectorAll('[data-shot]');
  const showcaseTrigger = document.getElementById('showcaseTrigger');
  const heroShotTrigger = document.getElementById('heroShotTrigger');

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
      replayWipe(showcaseTrigger);
      playClick(600);
    });
  });

  const lightboxModal = document.getElementById('lightboxModal');
  const lightboxImg = document.getElementById('lightboxImg');
  const lightboxCaption = document.getElementById('lightboxCaption');
  const lightboxCloseBtn = document.getElementById('lightboxCloseBtn');
  const lightboxBackdrop = document.getElementById('lightboxBackdrop');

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

  function bindLightboxTrigger(el, getPayload) {
    if (!el) return;
    el.addEventListener('click', () => {
      const { src, alt, caption } = getPayload();
      openLightbox(src, alt, caption);
    });
    el.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        const { src, alt, caption } = getPayload();
        openLightbox(src, alt, caption);
      }
    });
  }

  bindLightboxTrigger(heroShotTrigger, () => ({
    src: screenshots.software.src,
    alt: screenshots.software.alt,
    caption: screenshots.software.caption
  }));

  bindLightboxTrigger(showcaseTrigger, () => ({
    src: showcaseImg?.src || screenshots.software.src,
    alt: showcaseImg?.alt || screenshots.software.alt,
    caption: showcaseCaptionText?.textContent || screenshots.software.caption
  }));

  if (lightboxCloseBtn) lightboxCloseBtn.addEventListener('click', closeLightbox);
  if (lightboxBackdrop) lightboxBackdrop.addEventListener('click', closeLightbox);

  /* ========================================================================
     Section 4: Integrated Workbench Explorer
     ======================================================================== */
  const wbModules = {
    updates: {
      title: 'System Updates & Health',
      badgeText: 'Reviewed workflow',
      badgeClass: 'reviewed',
      lead: 'Inspect live system health metrics and run reviewed official Arch upgrades with pre-flight safety checks, optional snapshots, and persistent logs.',
      points: [
        'Pre-flight lock, disk space, and repository checks',
        'Fresh checkupdates preview before launching sudo pacman -Syu',
        'Optional Timeshift or Snapper snapshot before upgrading',
        'Follows up with paru or yay (-Sua) for AUR packages',
        'Separate Flatpak update workflow & persistent private logs',
        'Live CPU, memory, GPU, swap, disk, and failed-unit viewers'
      ],
      docLabel: 'Read System Management Guide',
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/system-management.md'
    },
    gaming: {
      title: 'Gaming & Creator Studio',
      badgeText: 'Reviewed install',
      badgeClass: 'reviewed',
      lead: 'Prepare an x86_64 Arch Linux desktop for gaming or content creation with matching 64/32-bit Vulkan libraries, live logs, and graphical polkit auth.',
      points: [
        'Steam, Heroic, Lutris, MangoHud, GameMode, and Vulkan tools',
        'Explicit approval and backup for multilib repository changes',
        'Prefers official Arch packages with approved Flathub fallbacks',
        'Creator Studio for video, audio, 3D, and streaming workflows',
        'Stage cancellation, retry incomplete tools, and summary reports',
        'No third-party repos or hidden AUR helpers added automatically'
      ],
      docLabel: 'Read Gaming Setup Guide',
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/gaming.md'
    },
    developer: {
      title: 'Developer Tools',
      badgeText: 'Reviewed install',
      badgeClass: 'reviewed',
      lead: 'Bootstrap languages, editors, containers, databases, Linux GUI toolkits, and AI coding tools with customizable presets and environment checks.',
      points: [
        'Presets: Basic, Full Stack, Linux App, and AI Developer',
        'Environment check reports tool versions and missing deps',
        'Review exact operations and package sources before installing',
        'Expandable live logs with interactive prompt response field',
        'Retry only incomplete tools after an interrupted run',
        'Never silently edits shell profiles, user groups, or services'
      ],
      docLabel: 'Read Developer Tools Guide',
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/developer-tools.md'
    },
    backups: {
      title: 'Backup, Restore & Migration',
      badgeText: 'Reviewed & guided',
      badgeClass: 'reviewed',
      lead: 'Combine manual filesystem snapshots, encrypted Restic file backups, ZIP/Drive config archives, and portable setup-my-pc.sh exports.',
      points: [
        'Filesystem and snapshot provider inspection (Timeshift / Snapper)',
        'Encrypted Restic file backups to local-mounted repositories',
        'Export my system: generates portable setup-my-pc.sh script',
        'Config Timeline with dated versions and side-by-side diffs',
        'Automatic Fish syntax validation and transaction rollback',
        'Root restore and snapshot scheduling stay guided for safety'
      ],
      docLabel: 'Read Backups & Recovery Guide',
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/backups.md'
    },
    hardware: {
      title: 'Hardware, Drivers & Laptop',
      badgeText: 'Read-only + reviewed',
      badgeClass: 'readonly',
      lead: 'Inspect your running kernel, GPU PCI devices, NVIDIA DKMS headers, power profiles, and display backlight without blind auto-configuration.',
      points: [
        'Detects linux, linux-zen, linux-lts, and linux-hardened kernels',
        'Inspects GPU PCI info and distinguishes DKMS vs kernel drivers',
        'Verifies matching kernel headers for detected DKMS setups',
        'Laptop Optimisation: review existing power profiles & backlight',
        'Desktop Customisation: GNOME colour preference with revert',
        'Direct links to Arch Wiki driver guides; no silent boot edits'
      ],
      docLabel: 'Read Workbench Capability Matrix',
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/workbench.md'
    },
    rescue: {
      title: 'Disk, Network & System Rescue',
      badgeText: 'Read-only + guided',
      badgeClass: 'guided',
      lead: 'Diagnose storage health, network and firewall posture, orphan packages, and Pacman cache bloat while keeping destructive repairs guided and manual.',
      points: [
        'Disk Manager & SMART hardware inspection (with smartmontools)',
        'Network & Security read-only diagnostics for firewall & SSH',
        'Find orphan packages (pacman -Qdt) with re-checked removal',
        'Clean Pacman cache safely with paccache --remove --keep 3',
        'AppCleaner scans app caches & moves selected paths to Trash',
        'Boot/disk repair and hibernation remain guided, never risky'
      ],
      docLabel: 'Read Workbench & Rescue Guide',
      docUrl: 'https://github.com/danny19862025/ArchEasy/blob/main/docs/workbench.md'
    }
  };

  const wbButtons = document.querySelectorAll('[data-wb]');
  const wbTitle = document.getElementById('wbTitle');
  const wbBadge = document.getElementById('wbBadge');
  const wbLead = document.getElementById('wbLead');
  const wbPoints = document.getElementById('wbPoints');
  const wbDocLink = document.getElementById('wbDocLink');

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
      wbDocLink.textContent = `${mod.docLabel} →`;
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

  /* ========================================================================
     Section 5: Interactive Fastfetch Gallery (164 Configs)
     ======================================================================== */
  const ffPresets = [
    {
      id: 'danny-ascii',
      source: 'danny',
      sourceLabel: 'Danny’s presets',
      name: 'Arch ASCII Compact',
      badge: 'Built-in',
      desc: 'Arch ASCII art paired with kernel, Hyprland, Fish, memory, and disk telemetry.',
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
      badge: '8 themes',
      desc: 'Box-framed Mocha palette from iamanuclearwarhead/fastfetch-configs (plus Tokyo Night, Gruvbox, and Nordic).',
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
      badge: 'Git LFS',
      desc: 'One of 14 image-logo presets (01–14). Downloads its matching PNG via Git LFS with SHA-256 verification and rewrites paths cleanly.',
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
      badge: '8 layouts',
      desc: 'Minimalist layout from LierB/fastfetch alongside small Arch logo, ASCII art, and ASCII cat presets.',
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
      sourceLabel: 'Official examples',
      name: 'Official · Example 13',
      badge: '31 upstream',
      desc: 'All 31 upstream fastfetch example configs pinned to an exact commit from fastfetch-cli/fastfetch.',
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
  const ffPresetList = document.getElementById('ffPresetList');
  const ffActiveName = document.getElementById('ffActiveName');
  const ffActiveDesc = document.getElementById('ffActiveDesc');
  const ffTerminalOutput = document.getElementById('ffTerminalOutput');
  const ffLogoCard = document.getElementById('ffLogoCard');
  const ffLogoCaption = document.getElementById('ffLogoCaption');
  const ffStatusText = document.getElementById('ffStatusText');
  const ffSourceLink = document.getElementById('ffSourceLink');
  const ffApplyBtn = document.getElementById('ffApplyBtn');
  const ffRestoreBtn = document.getElementById('ffRestoreBtn');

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
    const filtered = sourceKey === 'all'
      ? ffPresets
      : ffPresets.filter((p) => p.source === sourceKey);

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
          ffStatusText.textContent = 'Previews render fastfetch’s real output on your machine, loaded 4 at a time';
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

  if (ffApplyBtn) {
    ffApplyBtn.addEventListener('click', () => {
      const found = ffPresets.find((p) => p.id === ffCurrentId);
      if (found && ffStatusText) {
        ffStatusText.textContent = `Applied ${found.name} → ~/.config/fastfetch/config.jsonc (previous config backed up · Undo ready)`;
      }
      playClick(720);
    });
  }

  if (ffRestoreBtn) {
    ffRestoreBtn.addEventListener('click', () => {
      if (ffStatusText) {
        ffStatusText.textContent = 'Restored the fastfetch config from before your last Apply';
      }
      playClick(540);
    });
  }

  renderFfList('all');

  /* ========================================================================
     Section 8: Install Method Tabs
     ======================================================================== */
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

  /* ========================================================================
     Keyboard Shortcuts (Escape closes Lightbox/Menu, T toggles theme)
     ======================================================================== */
  document.addEventListener('keydown', (e) => {
    if (e.target.closest('input, textarea, select')) return;

    if (e.key === 'Escape') {
      if (lightboxModal && !lightboxModal.hidden) {
        closeLightbox();
      } else if (mobileNav && !mobileNav.hidden) {
        setMobileMenu(false);
      }
      return;
    }

    if ((e.key === 't' || e.key === 'T') && (!lightboxModal || lightboxModal.hidden)) {
      toggleTheme();
    }
  });
})();
