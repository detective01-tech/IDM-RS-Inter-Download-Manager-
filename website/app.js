/* IDM-RS Official Website Config & Interactive Logic */

const SITE_CONFIG = {
  repoOwner: "detective01-tech",
  repoName: "IDM-RS-Inter-Download-Manager-",
  fallbackVersion: "0.8.3",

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
const RELEASES_API = `https://api.github.com/repos/${SITE_CONFIG.repoOwner}/${SITE_CONFIG.repoName}/releases/latest`;
const ALL_RELEASES_API = `https://api.github.com/repos/${SITE_CONFIG.repoOwner}/${SITE_CONFIG.repoName}/releases?per_page=20`;

function formatSize(bytes) {
  if (!bytes || bytes <= 0) return "";
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} KB`;
  return `${bytes} B`;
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
    winSetup: { url: `${base}/IDM-RS-${ver}-Setup-x64.exe`, size: "74.0 MB", name: `IDM-RS-${ver}-Setup-x64.exe` },
    winZip: { url: `${base}/idm-rs-${ver}-windows-x64.zip`, size: "93.8 MB", name: `idm-rs-${ver}-windows-x64.zip` },
    winDebug: { url: `${base}/idm-rs-${ver}-windows-x64-debug.zip`, size: "34.4 MB", name: `idm-rs-${ver}-windows-x64-debug.zip` },
    linuxDeb: { url: `${base}/idm-rs_${ver}_amd64.deb`, size: "63.8 MB", name: `idm-rs_${ver}_amd64.deb` },
    linuxTar: { url: `${base}/idm-rs-${ver}-linux-x86_64.tar.gz`, size: "79.8 MB", name: `idm-rs-${ver}-linux-x86_64.tar.gz` },
    linuxDebug: { url: `${base}/idm-rs-${ver}-linux-x86_64-debug.tar.gz`, size: "73.8 MB", name: `idm-rs-${ver}-linux-x86_64-debug.tar.gz` },
    pkgbuild: { url: `${base}/PKGBUILD`, size: "2 KB", name: "PKGBUILD" },
    shaLinux: { url: `${base}/SHA256SUMS.txt`, size: "SHA-256", name: "SHA256SUMS.txt" },
    shaWin: { url: `${base}/SHA256SUMS-windows.txt`, size: "SHA-256", name: "SHA256SUMS-windows.txt" },
  };
}

function applyAssets(ver, map) {
  document.querySelectorAll("[data-version]").forEach((el) => {
    el.textContent = `v${ver}`;
  });
  document.querySelectorAll("[data-ver-raw]").forEach((el) => {
    el.textContent = ver;
  });

  const bind = (id, asset) => {
    const el = document.getElementById(id);
    if (el && asset) el.href = asset.url;
    const sz = document.getElementById(`${id}-size`);
    if (sz && asset && asset.size) sz.textContent = `${asset.name} (${asset.size})`;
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

  // Smart hero button matched to visitor's OS
  const primaryBtn = document.getElementById("hero-primary-dl");
  const primaryMeta = document.getElementById("hero-primary-meta");
  if (primaryBtn) {
    const os = detectPlatform();
    if (os === "windows" && map.winSetup) {
      primaryBtn.href = map.winSetup.url;
      primaryBtn.textContent = `Download for Windows (v${ver})`;
      if (primaryMeta) primaryMeta.textContent = `All-in-One Setup .exe (${map.winSetup.size}) • Includes ffmpeg & yt-dlp • MIT Open Source`;
    } else if (os === "linux" && map.linuxDeb) {
      primaryBtn.href = map.linuxDeb.url;
      primaryBtn.textContent = `Download for Linux .deb (v${ver})`;
      if (primaryMeta) primaryMeta.textContent = `All-in-One .deb (${map.linuxDeb.size}) • Debian, Ubuntu, Zorin, Mint • Arch & Fedora below`;
    } else {
      primaryBtn.href = "#downloads";
      primaryBtn.textContent = `Download IDM-RS v${ver}`;
      if (primaryMeta) primaryMeta.textContent = `Free & Open Source (MIT) • Windows 10/11 & All Linux Distros • ffmpeg + yt-dlp bundled`;
    }
  }
}

async function hydrateLatestRelease() {
  const fb = fallbackAssets(SITE_CONFIG.fallbackVersion);
  applyAssets(SITE_CONFIG.fallbackVersion, fb);

  try {
    const res = await fetch(RELEASES_API);
    if (!res.ok) return;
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
    applyAssets(ver, next);
  } catch (_) {
    // Graceful offline/rate-limit fallback already applied
  }

  try {
    const res = await fetch(ALL_RELEASES_API);
    if (!res.ok) return;
    const releases = await res.json();
    let total = 0;
    for (const r of releases) {
      for (const a of r.assets || []) total += a.download_count || 0;
    }
    const stat = document.getElementById("stat-downloads");
    if (stat) stat.textContent = total.toLocaleString();
  } catch (_) {}
}

function initTheme() {
  const saved = localStorage.getItem("idmrs-theme");
  const prefersDark = window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches;
  const theme = saved || (prefersDark ? "dark" : "light");
  document.documentElement.setAttribute("data-theme", theme);
  document.querySelectorAll("[data-theme-toggle]").forEach((btn) => {
    btn.textContent = theme === "dark" ? "☀" : "☾";
    btn.addEventListener("click", () => {
      const next = document.documentElement.getAttribute("data-theme") === "dark" ? "light" : "dark";
      document.documentElement.setAttribute("data-theme", next);
      localStorage.setItem("idmrs-theme", next);
      document.querySelectorAll("[data-theme-toggle]").forEach((b) => {
        b.textContent = next === "dark" ? "☀" : "☾";
      });
    });
  });
}

function initMobileMenu() {
  const toggle = document.getElementById("menu-toggle");
  const links = document.getElementById("nav-links");
  if (!toggle || !links) return;
  toggle.addEventListener("click", () => {
    links.classList.toggle("open");
  });
  links.querySelectorAll("a").forEach((a) => {
    a.addEventListener("click", () => links.classList.remove("open"));
  });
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
  document.querySelectorAll("[data-copy]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const target = btn.closest(".code-box")?.querySelector("pre");
      if (!target) return;
      try {
        await navigator.clipboard.writeText(target.innerText.trim());
        const old = btn.textContent;
        btn.textContent = "Copied!";
        setTimeout(() => (btn.textContent = old), 1400);
      } catch (_) {}
    });
  });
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
  // Donations: show only configured links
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

  // Google AdSense: activates cleanly only after client ID + slot IDs are configured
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

document.addEventListener("DOMContentLoaded", () => {
  initTheme();
  initMobileMenu();
  initTabs();
  initCopyButtons();
  initLightbox();
  initAdSenseAndDonations();
  if (document.getElementById("downloads")) hydrateLatestRelease();
});
