/* IDM-RS Official Website Config & Interactive Logic */

const SITE_CONFIG = {
  repoOwner: "detective01-tech",
  repoName: "IDM-RS-Inter-Download-Manager-",
  fallbackVersion: "0.9.7",

  // Optional Google AdSense monetization (leave client empty until approved).
  // Once approved, set client to "ca-pub-XXXXXXXXXXXXXXX" and fill slot IDs.
  adsense: {
    client: "",
    slots: {
      afterDownloads: "",
      beforeFaq: "",
    },
  },

  // Optional donation / sponsorship links (buttons auto-hide if left blank).
  donations: {
    githubSponsors: "",
    buyMeACoffee: "",
    kofi: "",
  },
};

const REPO_URL = `https://github.com/${SITE_CONFIG.repoOwner}/${SITE_CONFIG.repoName}`;
const REPO_API = `https://api.github.com/repos/${SITE_CONFIG.repoOwner}/${SITE_CONFIG.repoName}`;
const RELEASES_API = `${REPO_API}/releases/latest`;
const ALL_RELEASES_API = `${REPO_API}/releases?per_page=20`;

const ICON_SUN = `<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2"/><path d="M12 20v2"/><path d="m4.93 4.93 1.41 1.41"/><path d="m17.66 17.66 1.41 1.41"/><path d="M2 12h2"/><path d="M20 12h2"/><path d="m6.34 17.66-1.41 1.41"/><path d="m19.07 4.93-1.41 1.41"/></svg>`;
const ICON_MOON = `<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>`;

function formatSize(bytes) {
  if (!bytes || bytes <= 0) return "";
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${bytes} B`;
}

function formatReleaseDate(iso) {
  if (!iso) return "";
  try {
    return new Date(iso).toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric" });
  } catch (_) {
    return "";
  }
}

function detectPlatform() {
  const ua = (navigator.userAgent || "").toLowerCase();
  if (ua.includes("win")) return "windows";
  if (ua.includes("linux")) return "linux";
  return "other";
}

function fallbackAssets(ver) {
  const base = `${REPO_URL}/releases/download/v${ver}`;
  return {
    winSetup: { url: `${base}/IDM-RS-${ver}-Setup-x64.exe`, size: "", name: `IDM-RS-${ver}-Setup-x64.exe` },
    winZip: { url: `${base}/idm-rs-${ver}-windows-x64.zip`, size: "", name: `idm-rs-${ver}-windows-x64.zip` },
    winDebug: { url: `${base}/idm-rs-${ver}-windows-x64-debug.zip`, size: "", name: `idm-rs-${ver}-windows-x64-debug.zip` },
    linuxDeb: { url: `${base}/idm-rs_${ver}_amd64.deb`, size: "", name: `idm-rs_${ver}_amd64.deb` },
    linuxTar: { url: `${base}/idm-rs-${ver}-linux-x86_64.tar.gz`, size: "", name: `idm-rs-${ver}-linux-x86_64.tar.gz` },
    linuxDebug: { url: `${base}/idm-rs-${ver}-linux-x86_64-debug.tar.gz`, size: "", name: `idm-rs-${ver}-linux-x86_64-debug.tar.gz` },
    pkgbuild: { url: `${base}/PKGBUILD`, size: "", name: "PKGBUILD" },
    shaLinux: { url: `${base}/SHA256SUMS.txt`, size: "SHA-256", name: "SHA256SUMS.txt" },
    shaWin: { url: `${base}/SHA256SUMS-windows.txt`, size: "SHA-256", name: "SHA256SUMS-windows.txt" },
  };
}

function applyAssets(ver, map, publishedAt) {
  document.querySelectorAll("[data-version]").forEach((el) => {
    el.textContent = `v${ver}`;
  });
  document.querySelectorAll("[data-ver-raw]").forEach((el) => {
    el.textContent = ver;
  });

  const miniApt = document.getElementById("mini-apt-cmd");
  if (miniApt && map.linuxDeb) {
    miniApt.textContent = `sudo apt install ./${map.linuxDeb.name}`;
  }

  const dateEl = document.getElementById("stat-release-date");
  if (dateEl && publishedAt) {
    const formatted = formatReleaseDate(publishedAt);
    if (formatted) dateEl.textContent = `Released ${formatted}`;
  }

  const bind = (id, asset) => {
    const el = document.getElementById(id);
    if (el && asset) el.href = asset.url;
    const sz = document.getElementById(`${id}-size`);
    if (sz && asset) {
      sz.textContent = asset.size ? `${asset.name} (${asset.size})` : asset.name;
    }
  };

  bind("dl-win-setup", map.winSetup);
  bind("dl-win-zip", map.winZip);
  bind("dl-win-debug", map.winDebug);
  bind("dl-linux-deb", map.linuxDeb);
  bind("dl-linux-tar", map.linuxTar);
  bind("dl-linux-debug", map.linuxDebug);
  bind("dl-pkgbuild", map.pkgbuild);
  bind("dl-sha-linux", map.shaLinux);
  bind("dl-sha-win", map.shaWin);

  // Smart hero CTA matched to visitor's OS
  const primaryBtn = document.getElementById("hero-primary-dl");
  const primaryLabel = document.getElementById("hero-primary-label");
  const primaryMeta = document.getElementById("hero-primary-meta");
  if (primaryBtn) {
    const os = detectPlatform();
    const setLabel = (txt) => {
      if (primaryLabel) primaryLabel.textContent = txt;
      else primaryBtn.textContent = txt;
    };
    if (os === "windows" && map.winSetup) {
      primaryBtn.href = map.winSetup.url;
      setLabel(`Download for Windows (v${ver})`);
      if (primaryMeta) {
        const sz = map.winSetup.size ? ` (${map.winSetup.size})` : "";
        primaryMeta.textContent = `All-in-One Setup .exe${sz} • Bundled ffmpeg & yt-dlp • No Admin Needed`;
      }
    } else if (os === "linux" && map.linuxDeb) {
      primaryBtn.href = map.linuxDeb.url;
      setLabel(`Download for Linux .deb (v${ver})`);
      if (primaryMeta) {
        const sz = map.linuxDeb.size ? ` (${map.linuxDeb.size})` : "";
        primaryMeta.textContent = `All-in-One .deb${sz} • Debian, Ubuntu, Zorin, Mint • Arch & Fedora below`;
      }
    } else {
      primaryBtn.href = "#downloads";
      setLabel(`Download IDM-RS v${ver}`);
      if (primaryMeta) {
        primaryMeta.textContent = `Free & Open Source (MIT) • Windows 10/11 & All Linux Distros • ffmpeg + yt-dlp bundled`;
      }
    }
  }
}

async function hydrateLatestRelease() {
  const fb = fallbackAssets(SITE_CONFIG.fallbackVersion);
  applyAssets(SITE_CONFIG.fallbackVersion, fb, null);

  // Fetch latest release assets & metadata
  try {
    const res = await fetch(RELEASES_API);
    if (res.ok) {
      const data = await res.json();
      const ver = (data.tag_name || "").replace(/^v/, "") || SITE_CONFIG.fallbackVersion;
      const find = (pred) => {
        const a = (data.assets || []).find((x) => pred(x.name || ""));
        return a ? { url: a.browser_download_url, size: formatSize(a.size), name: a.name } : null;
      };
      const next = {
        winSetup: find((n) => n.endsWith(".exe") && n.toLowerCase().includes("setup")) || fb.winSetup,
        winZip: find((n) => n.endsWith(".zip") && n.includes("windows") && !n.includes("debug")) || fb.winZip,
        winDebug: find((n) => n.endsWith(".zip") && n.includes("windows") && n.includes("debug")) || fb.winDebug,
        linuxDeb: find((n) => n.endsWith(".deb")) || fb.linuxDeb,
        linuxTar: find((n) => n.endsWith(".tar.gz") && n.includes("linux") && !n.includes("debug")) || fb.linuxTar,
        linuxDebug: find((n) => n.endsWith(".tar.gz") && n.includes("linux") && n.includes("debug")) || fb.linuxDebug,
        pkgbuild: find((n) => n === "PKGBUILD") || fb.pkgbuild,
        shaLinux: find((n) => n === "SHA256SUMS.txt") || fb.shaLinux,
        shaWin: find((n) => n === "SHA256SUMS-windows.txt") || fb.shaWin,
      };
      applyAssets(ver, next, data.published_at);
    }
  } catch (_) {}

  // Fetch live repository stars
  try {
    const res = await fetch(REPO_API);
    if (res.ok) {
      const repo = await res.json();
      if (typeof repo.stargazers_count === "number") {
        const starText = repo.stargazers_count.toLocaleString();
        const statStars = document.getElementById("stat-stars");
        if (statStars) statStars.textContent = `★ ${starText}`;
        const navStars = document.getElementById("nav-stars");
        if (navStars && repo.stargazers_count > 0) navStars.textContent = `★ ${starText}`;
      }
    }
  } catch (_) {}

  // Fetch cumulative release download counts
  try {
    const res = await fetch(ALL_RELEASES_API);
    if (res.ok) {
      const releases = await res.json();
      let total = 0;
      for (const r of releases) {
        for (const a of r.assets || []) total += a.download_count || 0;
      }
      const stat = document.getElementById("stat-downloads");
      if (stat) stat.textContent = total > 0 ? total.toLocaleString() : "Open";
    }
  } catch (_) {}
}

function initTheme() {
  const saved = localStorage.getItem("idmrs-theme");
  const prefersDark = window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
  const applyIcon = (theme) => {
    document.querySelectorAll("[data-theme-toggle]").forEach((b) => {
      b.innerHTML = theme === "dark" ? ICON_SUN : ICON_MOON;
      b.setAttribute("aria-label", theme === "dark" ? "Switch to light mode" : "Switch to dark mode");
    });
  };
  const theme = saved || (prefersDark ? "dark" : "light");
  document.documentElement.setAttribute("data-theme", theme);
  applyIcon(theme);

  document.querySelectorAll("[data-theme-toggle]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const next = document.documentElement.getAttribute("data-theme") === "dark" ? "light" : "dark";
      document.documentElement.setAttribute("data-theme", next);
      localStorage.setItem("idmrs-theme", next);
      applyIcon(next);
    });
  });
}

function initMobileMenu() {
  const toggle = document.getElementById("menu-toggle");
  const links = document.getElementById("nav-links");
  if (!toggle || !links) return;
  toggle.addEventListener("click", () => {
    const open = links.classList.toggle("open");
    toggle.setAttribute("aria-expanded", open ? "true" : "false");
  });
  links.querySelectorAll("a").forEach((a) => {
    a.addEventListener("click", () => {
      links.classList.remove("open");
      toggle.setAttribute("aria-expanded", "false");
    });
  });
}

function initScrollSpyAndTop() {
  const topBtn = document.getElementById("back-to-top");
  if (topBtn) {
    window.addEventListener("scroll", () => {
      topBtn.classList.toggle("visible", window.scrollY > 420);
    }, { passive: true });
    topBtn.addEventListener("click", () => {
      window.scrollTo({ top: 0, behavior: "smooth" });
    });
  }

  const navLinks = Array.from(document.querySelectorAll(".nav-links a[href^='#']"));
  if (!navLinks.length || !("IntersectionObserver" in window)) return;
  const sections = navLinks
    .map((a) => document.querySelector(a.getAttribute("href")))
    .filter(Boolean);

  const obs = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) {
          const id = `#${entry.target.id}`;
          navLinks.forEach((a) => a.classList.toggle("active", a.getAttribute("href") === id));
        }
      }
    },
    { rootMargin: "-30% 0px -60% 0px", threshold: 0.01 }
  );
  sections.forEach((s) => obs.observe(s));
}

function initTabs() {
  const btns = document.querySelectorAll(".tab-btn");
  const panels = document.querySelectorAll(".tab-panel");
  if (!btns.length) return;
  const activate = (name) => {
    btns.forEach((b) => b.classList.toggle("active", b.dataset.tab === name));
    panels.forEach((p) => p.classList.toggle("active", p.dataset.panel === name));
  };
  btns.forEach((b) => b.addEventListener("click", () => activate(b.dataset.tab)));
  if (detectPlatform() === "windows") activate("windows");
}

function initCopyButtons() {
  const flash = (btn) => {
    const old = btn.textContent;
    btn.textContent = "Copied!";
    setTimeout(() => (btn.textContent = old), 1400);
  };

  document.querySelectorAll("[data-copy]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const target = btn.closest(".code-box")?.querySelector("pre");
      if (!target) return;
      try {
        await navigator.clipboard.writeText(target.innerText.trim());
        flash(btn);
      } catch (_) {}
    });
  });

  document.querySelectorAll("[data-copy-text]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const el = document.getElementById(btn.dataset.copyText);
      if (!el) return;
      try {
        await navigator.clipboard.writeText(el.innerText.trim());
        flash(btn);
      } catch (_) {}
    });
  });
}

/* Interactive Multi-Segment & Work-Stealing Engine Simulator */
function initEngineDemo() {
  const bar = document.getElementById("sim-idm-bar");
  const browserBar = document.getElementById("sim-browser-bar");
  const browserPct = document.getElementById("sim-browser-pct");
  const idmPct = document.getElementById("sim-idm-pct");
  const idmDesc = document.getElementById("sim-idm-desc");
  const statusEl = document.getElementById("sim-status");
  const verifyEl = document.getElementById("sim-verify-badge");
  const replayBtn = document.getElementById("sim-replay");
  const modeBtns = document.querySelectorAll("[data-sim-mode]");
  if (!bar || !browserBar) return;

  let mode = "file";
  let rafId = null;
  let startedOnce = false;
  let segments = [];
  let browserProg = 0;
  let splitDone = false;
  let finished = false;
  let lastTs = 0;

  const buildSegments = () => {
    if (mode === "media") {
      // 6 Video segments (0..78%) + 2 Audio segments (78..100%) running simultaneously
      const vW = 78 / 6;
      const aW = 22 / 2;
      segments = [
        { width: vW, p: 0, speed: 34, audio: false },
        { width: vW, p: 0, speed: 29, audio: false },
        { width: vW, p: 0, speed: 37, audio: false },
        { width: vW, p: 0, speed: 15, audio: false }, // slower connection -> gets dynamically split!
        { width: vW, p: 0, speed: 33, audio: false },
        { width: vW, p: 0, speed: 31, audio: false },
        { width: aW, p: 0, speed: 44, audio: true },
        { width: aW, p: 0, speed: 39, audio: true },
      ];
      if (idmDesc) idmDesc.textContent = "(6 Video + 2 Audio parallel HTTP/1.1 sockets)";
    } else {
      const w = 100 / 8;
      segments = [
        { width: w, p: 0, speed: 35, audio: false },
        { width: w, p: 0, speed: 31, audio: false },
        { width: w, p: 0, speed: 14, audio: false }, // slow peer -> triggers ETA dynamic re-split
        { width: w, p: 0, speed: 38, audio: false },
        { width: w, p: 0, speed: 29, audio: false },
        { width: w, p: 0, speed: 34, audio: false },
        { width: w, p: 0, speed: 27, audio: false },
        { width: w, p: 0, speed: 36, audio: false },
      ];
      if (idmDesc) idmDesc.textContent = "(8 HTTP/1.1 sockets + ETA work-stealing)";
    }
  };

  const renderDom = () => {
    bar.innerHTML = "";
    segments.forEach((seg) => {
      const wrap = document.createElement("div");
      wrap.className = `sim-seg${seg.audio ? " is-audio" : ""}`;
      wrap.style.width = `${seg.width}%`;
      const fill = document.createElement("div");
      fill.className = "sim-seg-fill";
      fill.style.width = `${Math.min(100, seg.p)}%`;
      wrap.appendChild(fill);
      bar.appendChild(wrap);
      seg.el = fill;
      seg.wrap = wrap;
    });
  };

  const start = () => {
    if (rafId) cancelAnimationFrame(rafId);
    buildSegments();
    renderDom();
    browserProg = 0;
    splitDone = false;
    finished = false;
    lastTs = performance.now();
    browserBar.style.width = "0%";
    if (browserPct) browserPct.textContent = "0%";
    if (idmPct) idmPct.textContent = "0%";
    if (verifyEl) {
      verifyEl.classList.remove("is-shown", "is-done");
      verifyEl.textContent = "Verifying exact byte cover + SHA-256...";
    }
    if (statusEl) {
      statusEl.textContent =
        mode === "media"
          ? "Downloading Video (6 sockets) & Audio (2 sockets) simultaneously across 100% of the bar..."
          : "Downloading across 8 dedicated HTTP/1.1 sockets with 256 KiB RAM write buffering...";
    }

    const step = (now) => {
      const dt = Math.min(0.08, (now - lastTs) / 1000);
      lastTs = now;

      browserProg = Math.min(100, browserProg + dt * 11.5);
      browserBar.style.width = `${browserProg.toFixed(1)}%`;
      if (browserPct) browserPct.textContent = `${Math.round(browserProg)}%`;

      let totalDone = 0;
      let anyDone = false;
      for (const s of segments) {
        if (s.p < 100) {
          s.p = Math.min(100, s.p + dt * s.speed);
          if (s.el) s.el.style.width = `${s.p.toFixed(1)}%`;
        }
        if (s.p >= 100) anyDone = true;
        totalDone += (s.width * s.p) / 100;
      }

      // Dynamic ETA work-stealing: when a fast thread finishes, split the slowest remaining chunk in half!
      if (anyDone && !splitDone) {
        let slowIdx = -1;
        let maxEta = 0;
        segments.forEach((s, i) => {
          const rem = ((100 - s.p) / 100) * s.width;
          if (rem > 4 && !s.audio) {
            const eta = rem / s.speed;
            if (eta > maxEta) {
              maxEta = eta;
              slowIdx = i;
            }
          }
        });
        if (slowIdx >= 0) {
          splitDone = true;
          const slow = segments[slowIdx];
          const doneWidth = (slow.width * slow.p) / 100;
          const remWidth = slow.width - doneWidth;
          const halfRem = remWidth / 2;
          const firstTotal = doneWidth + halfRem;
          const firstNewPct = (doneWidth / firstTotal) * 100;

          slow.width = firstTotal;
          slow.p = firstNewPct;
          slow.speed = 26;
          segments.splice(slowIdx + 1, 0, {
            width: halfRem,
            p: 0,
            speed: 44,
            audio: false,
          });
          renderDom();
          if (statusEl) {
            statusEl.textContent =
              "Dynamic Re-split triggered! An idle fast worker split the slowest remaining segment in half.";
          }
        }
      }

      const pct = Math.min(100, Math.round(totalDone));
      if (idmPct) idmPct.textContent = pct >= 100 ? "100% — Complete" : `${pct}%`;

      if (totalDone >= 99.9 && !finished) {
        finished = true;
        if (verifyEl) {
          verifyEl.classList.add("is-shown", "is-done");
          verifyEl.textContent =
            mode === "media"
              ? "✓ Streams merged + exact byte cover & SHA-256 ready"
              : "✓ Exact 0..total byte cover verified + SHA-256 ready";
        }
        if (statusEl) {
          statusEl.textContent =
            mode === "media"
              ? "IDM-RS finished both Video & Audio in parallel — ready for instant ffmpeg remux."
              : "IDM-RS finished ~3× faster than a single browser stream with zero missing bytes.";
        }
      }

      if (browserProg < 100 || totalDone < 99.9) {
        rafId = requestAnimationFrame(step);
      }
    };
    rafId = requestAnimationFrame(step);
  };

  modeBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      mode = btn.dataset.simMode || "file";
      modeBtns.forEach((b) => b.classList.toggle("active", b === btn));
      startedOnce = true;
      start();
    });
  });

  if (replayBtn) {
    replayBtn.addEventListener("click", () => {
      startedOnce = true;
      start();
    });
  }

  if ("IntersectionObserver" in window) {
    const obs = new IntersectionObserver(
      (entries) => {
        if (!startedOnce && entries.some((e) => e.isIntersecting)) {
          startedOnce = true;
          start();
        }
      },
      { threshold: 0.25 }
    );
    obs.observe(bar);
  } else {
    start();
  }
}

function initLightbox() {
  const lb = document.getElementById("lightbox");
  if (!lb) return;
  const img = document.getElementById("lightbox-img");
  const cap = document.getElementById("lightbox-caption");
  const triggers = Array.from(document.querySelectorAll("[data-lightbox]"));
  let idx = 0;

  const show = (i) => {
    idx = (i + triggers.length) % triggers.length;
    const t = triggers[idx];
    img.src = t.dataset.src;
    img.alt = t.dataset.caption || "IDM-RS Screenshot";
    cap.textContent = t.dataset.caption || "";
    lb.classList.add("open");
    document.body.style.overflow = "hidden";
  };

  const close = () => {
    lb.classList.remove("open");
    document.body.style.overflow = "";
  };

  triggers.forEach((t, i) => t.addEventListener("click", () => show(i)));
  lb.querySelector(".lightbox-close")?.addEventListener("click", close);
  lb.querySelector(".lightbox-prev")?.addEventListener("click", (e) => { e.stopPropagation(); show(idx - 1); });
  lb.querySelector(".lightbox-next")?.addEventListener("click", (e) => { e.stopPropagation(); show(idx + 1); });
  lb.addEventListener("click", (e) => { if (e.target === lb) close(); });
  document.addEventListener("keydown", (e) => {
    if (!lb.classList.contains("open")) return;
    if (e.key === "Escape") close();
    if (e.key === "ArrowLeft") show(idx - 1);
    if (e.key === "ArrowRight") show(idx + 1);
  });
}

function initAdSenseAndDonations() {
  const d = SITE_CONFIG.donations;
  const map = [
    ["donate-github", d.githubSponsors],
    ["donate-bmc", d.buyMeACoffee],
    ["donate-kofi", d.kofi],
  ];
  map.forEach(([id, url]) => {
    const el = document.getElementById(id);
    if (el && url) {
      el.href = url;
      el.style.display = "inline-flex";
    }
  });

  const ad = SITE_CONFIG.adsense;
  if (!ad.client) return;
  const s = document.createElement("script");
  s.async = true;
  s.src = `https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js?client=${encodeURIComponent(ad.client)}`;
  s.crossOrigin = "anonymous";
  document.head.appendChild(s);

  document.querySelectorAll("[data-ad-slot]").forEach((wrap) => {
    const slotId = ad.slots[wrap.dataset.adSlot];
    if (!slotId) return;
    const ins = document.createElement("ins");
    ins.className = "adsbygoogle";
    ins.style.display = "block";
    ins.setAttribute("data-ad-client", ad.client);
    ins.setAttribute("data-ad-slot", slotId);
    ins.setAttribute("data-ad-format", "auto");
    ins.setAttribute("data-full-width-responsive", "true");
    wrap.appendChild(ins);
    wrap.classList.add("is-active");
    (window.adsbygoogle = window.adsbygoogle || []).push({});
  });
}

function initScrollReveal() {
  const reduced = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  if (reduced || !("IntersectionObserver" in window)) return;

  const groups = [
    ".section-head",
    ".dl-grid > .dl-card",
    ".sub-downloads",
    ".engine-demo",
    ".arch-grid > .arch-card",
    ".feature-grid > .feature-card",
    ".gallery-grid > .shot-card",
    ".table-wrap",
    ".changelog-grid > .changelog-card",
    ".sec-grid > .sec-card",
    ".specs-strip > .spec-item",
    ".support-banner",
    ".faq-list > details",
  ];

  const targets = [];
  groups.forEach((selector) => {
    const els = document.querySelectorAll(selector);
    els.forEach((el, idx) => {
      el.classList.add("reveal");
      if (els.length > 1) {
        el.style.setProperty("--reveal-delay", `${Math.min(idx * 55, 240)}ms`);
      }
      targets.push(el);
    });
  });

  if (!targets.length) return;
  document.documentElement.classList.add("js-anim");

  const obs = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("is-visible");
          obs.unobserve(entry.target);
        }
      });
    },
    { threshold: 0.08, rootMargin: "0px 0px -36px 0px" }
  );

  targets.forEach((el) => {
    const rect = el.getBoundingClientRect();
    if (rect.top < window.innerHeight * 0.96) {
      el.classList.add("is-visible");
    } else {
      obs.observe(el);
    }
  });
}

document.addEventListener("DOMContentLoaded", () => {
  initTheme();
  initMobileMenu();
  initScrollSpyAndTop();
  initScrollReveal();
  initTabs();
  initCopyButtons();
  initEngineDemo();
  initLightbox();
  initAdSenseAndDonations();
  if (document.getElementById("downloads")) hydrateLatestRelease();
});
