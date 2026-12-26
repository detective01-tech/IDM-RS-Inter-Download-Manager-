(() => {
  const api = typeof browser !== "undefined" ? browser : chrome;
  let showPanel = true;
  let activePanel = null;
  let activeTarget = null;
  let activeUrl = "";
  let activeIsMediaPage = false;
  let activeMenuOpen = false;
  let dismissedUrls = new Set();
  let hideTimer = null;
  let rafScheduled = false;
  let cachedTabMedia = [];
  let lastMediaPoll = 0;

  const MEDIA_FORMATS = [
    { key: "video_best", label: "Video — Best Quality (MP4)" },
    { key: "video_2160", label: "Video — 2160p 4K UHD (MP4)" },
    { key: "video_1440", label: "Video — 1440p 2K QHD (MP4)" },
    { key: "video_1080", label: "Video — 1080p Full HD (MP4)" },
    { key: "video_720", label: "Video — 720p HD (MP4)" },
    { key: "video_480", label: "Video — 480p SD (MP4)" },
    { key: "video_360", label: "Video — 360p (MP4)" },
    { sep: true },
    { key: "audio_mp3", label: "Audio only — MP3 (Best 320k)" },
    { key: "audio_m4a", label: "Audio only — M4A (Original)" },
  ];

  function isVideoPage(urlStr) {
    try {
      const u = new URL(urlStr);
      const h = u.hostname.toLowerCase();
      const p = u.pathname;
      if (h === "youtu.be" || h === "fb.watch" || h === "vm.tiktok.com") {
        return p.length > 1;
      }
      if (h === "youtube.com" || h.endsWith(".youtube.com")) {
        return p === "/watch" || p.startsWith("/shorts/") || p.startsWith("/live/");
      }
      if (h === "facebook.com" || h.endsWith(".facebook.com")) {
        return (
          p.startsWith("/watch") ||
          p.startsWith("/reel/") ||
          p.startsWith("/reels/") ||
          p.includes("/videos/") ||
          p.startsWith("/share/v/") ||
          p.startsWith("/share/r/")
        );
      }
      if (h === "instagram.com" || h.endsWith(".instagram.com")) {
        return (
          p.startsWith("/reel/") ||
          p.startsWith("/reels/") ||
          p.startsWith("/p/") ||
          p.startsWith("/tv/")
        );
      }
      if (h === "tiktok.com" || h.endsWith(".tiktok.com")) {
        return p.includes("/video/") || p.startsWith("/t/");
      }
      if (h === "x.com" || h.endsWith(".x.com") || h === "twitter.com" || h.endsWith(".twitter.com")) {
        return p.includes("/status/");
      }
      if (h === "reddit.com" || h.endsWith(".reddit.com") || h === "v.redd.it") {
        return p.includes("/comments/") || h === "v.redd.it";
      }
      if (
        (h.endsWith("vimeo.com") && /^\/\d+/.test(p)) ||
        (h.endsWith("dailymotion.com") && p.includes("/video/")) ||
        (h.endsWith("twitch.tv") && (p.includes("/videos/") || p.includes("/clip/"))) ||
        (h.endsWith("soundcloud.com") && p.split("/").filter(Boolean).length >= 2)
      ) {
        return true;
      }
      return false;
    } catch {
      return false;
    }
  }

  function isKnownSocialFeedHost(urlStr) {
    try {
      const h = new URL(urlStr).hostname.toLowerCase();
      return (
        h.endsWith("facebook.com") ||
        h.endsWith("instagram.com") ||
        h.endsWith("tiktok.com") ||
        h.endsWith("x.com") ||
        h.endsWith("twitter.com") ||
        h.endsWith("reddit.com") ||
        h.endsWith("youtube.com")
      );
    } catch {
      return false;
    }
  }

  function getOverlayHost() {
    return document.fullscreenElement || document.body;
  }

  function cleanTitle() {
    return document.title
      .replace(/^\(\d+\)\s*/, "")
      .replace(/\s*-\s*YouTube$/i, "")
      .replace(/\s*\|\s*Facebook$/i, "")
      .replace(/\s*on Instagram$/i, "")
      .trim();
  }

  function showToast(text) {
    const host = getOverlayHost();
    if (!host) return;
    const el = document.createElement("div");
    el.className = "idmrs-toast";
    el.textContent = text;
    if (activePanel) {
      const pr = activePanel.getBoundingClientRect();
      el.style.top = `${Math.min(window.innerHeight - 44, Math.max(12, pr.bottom + 8))}px`;
      el.style.left = `${Math.min(window.innerWidth - 220, Math.max(12, pr.left))}px`;
      el.style.right = "auto";
    }
    host.appendChild(el);
    setTimeout(() => el.remove(), 2600);
  }

  function sendDownload(url, mediaFormat, title) {
    if (!api.runtime || !api.runtime.id) {
      showToast("Extension updated — please refresh this page");
      return;
    }
    try {
      api.runtime.sendMessage(
        {
          type: "download_url",
          url,
          mediaFormat: mediaFormat || null,
          title: title || cleanTitle(),
        },
        (res) => {
          if (api.runtime.lastError) {
            showToast("Extension updated — please refresh this page");
            return;
          }
          if (res && res.ok) {
            showToast("Sent to IDM-RS!");
          } else {
            showToast("Could not reach IDM-RS (" + ((res && res.error) || "not installed") + ")");
          }
        }
      );
    } catch {
      showToast("Extension updated — please refresh this page");
    }
  }

  function findPermalinkForMedia(el) {
    if (!el || !el.closest) return null;
    const container =
      el.closest("article") ||
      el.closest('[role="article"]') ||
      el.closest('[data-e2e="recommend-list-item-container"]') ||
      el.closest("ytd-reel-video-renderer");
    if (!container) return null;
    const links = container.querySelectorAll('a[href]');
    for (const a of links) {
      const href = a.href;
      if (href && isVideoPage(href)) return href;
    }
    return null;
  }

  function findPrimaryYouTubePlayer() {
    const p = document.querySelector("#movie_player");
    if (p) {
      const r = p.getBoundingClientRect();
      if (r.width >= 200 && r.height >= 120) return p;
    }
    return null;
  }

  function isHlsOrDashUrl(u) {
    return /\.(m3u8|mpd)(\?|$)/i.test(u || "");
  }

  function refreshTabMedia(cb) {
    if (!api.runtime || !api.runtime.id) return;
    const now = Date.now();
    if (now - lastMediaPoll < 1200) {
      if (cb) cb();
      return;
    }
    lastMediaPoll = now;
    try {
      api.runtime.sendMessage({ type: "get_my_tab_media" }, (res) => {
        if (!api.runtime.lastError && res && Array.isArray(res.media)) {
          cachedTabMedia = res.media;
        }
        if (cb) cb();
      });
    } catch {}
  }

  function isLikelyDecorativeVideo(v) {
    if (!v || v.tagName !== "VIDEO") return false;
    const dur = v.duration;
    // Skip tiny ambient/background looping hero clips with no controls
    if (v.loop && v.muted && !v.controls && (!Number.isFinite(dur) || dur < 20)) {
      return true;
    }
    return false;
  }

  function findBestVideoOnPage(allowDecorative = false) {
    // Prefer YouTube's main player container so the pill tracks the video edge even during ads/controls
    const ytPlayer = findPrimaryYouTubePlayer();
    if (ytPlayer) return ytPlayer;

    const videos = Array.from(document.querySelectorAll("video"));
    let best = null;
    let bestScore = 0;

    for (const v of videos) {
      if (!allowDecorative && isLikelyDecorativeVideo(v)) continue;
      const r = v.getBoundingClientRect();
      if (r.width < 200 || r.height < 120) continue;
      // Compute visible overlap with viewport
      const visW = Math.max(0, Math.min(r.right, window.innerWidth) - Math.max(r.left, 0));
      const visH = Math.max(0, Math.min(r.bottom, window.innerHeight) - Math.max(r.top, 0));
      const area = visW * visH;
      if (area < 20000) continue;

      const playingBonus = !v.paused && !v.ended ? 2.5 : 1.0;
      const controlsBonus = v.controls ? 1.3 : 1.0;
      const score = area * playingBonus * controlsBonus;
      if (score > bestScore) {
        bestScore = score;
        best = v;
      }
    }
    return best;
  }

  function findDirectSrc(mediaEl) {
    if (!mediaEl) return "";
    const direct = mediaEl.currentSrc || mediaEl.src || "";
    if (direct && !direct.startsWith("blob:") && !direct.startsWith("data:")) {
      return direct;
    }
    const sources = mediaEl.querySelectorAll ? mediaEl.querySelectorAll("source[src]") : [];
    for (const s of sources) {
      const src = s.src || s.getAttribute("src") || "";
      if (src && !src.startsWith("blob:") && !src.startsWith("data:")) {
        return src;
      }
    }
    return "";
  }

  function resolveUrlForTarget(target) {
    if (isVideoPage(location.href)) {
      return { url: location.href, isMediaPage: true };
    }
    const permalink = findPermalinkForMedia(target);
    if (permalink) {
      return { url: permalink, isMediaPage: true };
    }
    const mediaEl =
      target && (target.tagName === "VIDEO" || target.tagName === "AUDIO")
        ? target
        : target && target.querySelector
          ? target.querySelector("video, audio")
          : null;
    const directSrc = findDirectSrc(mediaEl);
    if (directSrc) {
      return { url: directSrc, isMediaPage: isHlsOrDashUrl(directSrc) };
    }
    // Modern random websites (Video.js, JWPlayer, Plyr, hls.js) often use blob: URLs —
    // fall back to passively sniffed .m3u8/.mpd/.mp4/.webm streams for this tab!
    if (cachedTabMedia.length > 0) {
      const best =
        cachedTabMedia.find((m) => isHlsOrDashUrl(m.url)) ||
        cachedTabMedia.find((m) => (m.mime || "").startsWith("video/")) ||
        cachedTabMedia[0];
      if (best && best.url) {
        return { url: best.url, isMediaPage: isHlsOrDashUrl(best.url) };
      }
    }
    if (isKnownSocialFeedHost(location.href)) {
      return { url: location.href, isMediaPage: true };
    }
    return null;
  }

  function positionPanel() {
    if (!activePanel || !activeTarget) return;

    const host = getOverlayHost();
    if (host && activePanel.parentElement !== host) {
      host.appendChild(activePanel);
    }

    if (!activeTarget.isConnected) {
      removePanel();
      return;
    }

    const r = activeTarget.getBoundingClientRect();
    const visW = Math.max(0, Math.min(r.right, window.innerWidth) - Math.max(r.left, 0));
    const visH = Math.max(0, Math.min(r.bottom, window.innerHeight) - Math.max(r.top, 0));
    if (r.width < 180 || r.height < 110 || visW < 100 || visH < 60) {
      activePanel.style.display = "none";
      return;
    }
    activePanel.style.display = "flex";

    // Default: anchored cleanly inside the top-right corner of the active video player
    let topPx = Math.max(8, r.top + 12);
    let rightEdge = Math.min(window.innerWidth - 8, r.right - 12);

    // Smart YouTube ⓘ info-button avoidance: sit right beside the 'i' button with a neat 8px gap
    if (activeTarget.id === "movie_player" || (location.hostname.endsWith("youtube.com") && location.pathname === "/watch")) {
      const infoBtn = document.querySelector("#movie_player .ytp-cards-button, #movie_player .iv-branding, #movie_player .ytp-cards-button-icon");
      let placedBesideInfo = false;
      if (infoBtn) {
        const ir = infoBtn.getBoundingClientRect();
        if (ir.width > 8 && ir.height > 8 && ir.top < r.top + 90 && ir.right > r.right - 120) {
          rightEdge = Math.min(rightEdge, ir.left - 8);
          topPx = Math.max(8, ir.top + Math.round((ir.height - (activePanel.offsetHeight || 28)) / 2));
          placedBesideInfo = true;
        }
      }
      if (!placedBesideInfo && activeTarget.id === "movie_player") {
        // Reserve clean breathing room so appearing 'i' button never collides
        rightEdge = Math.min(window.innerWidth - 8, r.right - 56);
      }
    }

    const panelW = activePanel.offsetWidth || 175;
    // Clamp so it never clips off the left edge of narrow portrait players
    const minLeft = Math.max(8, r.left + 8);
    const maxLeft = Math.max(minLeft, rightEdge - panelW);
    const leftPx = Math.min(Math.max(minLeft, rightEdge - panelW), maxLeft);

    activePanel.style.top = `${Math.round(topPx)}px`;
    activePanel.style.left = `${Math.round(leftPx)}px`;
    activePanel.style.right = "auto";
  }

  function schedulePosition() {
    if (rafScheduled) return;
    rafScheduled = true;
    requestAnimationFrame(() => {
      rafScheduled = false;
      positionPanel();
    });
  }

  function removePanel() {
    if (activePanel) {
      activePanel.remove();
      activePanel = null;
    }
    activeTarget = null;
    activeUrl = "";
    activeIsMediaPage = false;
    activeMenuOpen = false;
  }

  function buildPanel(label, url, showFormats) {
    const panel = document.createElement("div");
    panel.className = "idmrs-panel";

    const mainBtn = document.createElement("button");
    mainBtn.className = "idmrs-btn-main";
    mainBtn.type = "button";
    mainBtn.innerHTML = `<span class="idmrs-arrow-icon"></span><span>${label}</span>`;
    mainBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      e.preventDefault();
      sendDownload(activeUrl || url, showFormats ? "video_best" : null);
    });
    panel.appendChild(mainBtn);

    let menu = null;
    if (showFormats) {
      const dropBtn = document.createElement("button");
      dropBtn.className = "idmrs-btn-drop";
      dropBtn.type = "button";
      dropBtn.title = "Choose video quality or audio format";
      dropBtn.textContent = "▾";

      menu = document.createElement("div");
      menu.className = "idmrs-menu";
      menu.style.display = "none";

      for (const item of MEDIA_FORMATS) {
        if (item.sep) {
          const sep = document.createElement("div");
          sep.className = "idmrs-menu-sep";
          menu.appendChild(sep);
          continue;
        }
        const b = document.createElement("button");
        b.type = "button";
        b.className = "idmrs-menu-item";
        b.textContent = item.label;
        b.addEventListener("click", (e) => {
          e.stopPropagation();
          e.preventDefault();
          menu.style.display = "none";
          activeMenuOpen = false;
          panel.classList.remove("idmrs-open");
          sendDownload(activeUrl || url, item.key);
        });
        menu.appendChild(b);
      }

      dropBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        e.preventDefault();
        const willOpen = menu.style.display === "none";
        menu.style.display = willOpen ? "block" : "none";
        activeMenuOpen = willOpen;
        panel.classList.toggle("idmrs-open", willOpen);
      });

      panel.appendChild(dropBtn);
      panel.appendChild(menu);
    }

    const closeBtn = document.createElement("button");
    closeBtn.className = "idmrs-btn-close";
    closeBtn.type = "button";
    closeBtn.title = "Hide panel for this video";
    closeBtn.textContent = "×";
    closeBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      e.preventDefault();
      dismissedUrls.add(activeUrl || url);
      removePanel();
    });
    panel.appendChild(closeBtn);

    panel.addEventListener("mouseenter", () => {
      clearTimeout(hideTimer);
      panel.classList.add("idmrs-hover");
    });
    panel.addEventListener("mouseleave", () => {
      panel.classList.remove("idmrs-hover");
    });

    return panel;
  }

  function showForTarget(target, labelOverride) {
    if (!showPanel || !target) return;
    const resolved = resolveUrlForTarget(target);
    if (!resolved || dismissedUrls.has(resolved.url)) {
      if (activePanel && !activeMenuOpen && resolved && dismissedUrls.has(resolved.url)) {
        removePanel();
      }
      return;
    }

    const sameState =
      activePanel &&
      activeTarget === target &&
      activeUrl === resolved.url &&
      activeIsMediaPage === resolved.isMediaPage;
    if (sameState) {
      positionPanel();
      return;
    }

    removePanel();
    activeTarget = target;
    activeUrl = resolved.url;
    activeIsMediaPage = resolved.isMediaPage;

    const label =
      labelOverride ||
      (target.tagName === "AUDIO" ? "Download this audio" : "Download this video");
    activePanel = buildPanel(label, resolved.url, resolved.isMediaPage);
    const host = getOverlayHost();
    if (host) host.appendChild(activePanel);
    positionPanel();
  }

  function syncActiveVideo() {
    if (!showPanel) {
      removePanel();
      return;
    }
    if (activeMenuOpen && activePanel) {
      positionPanel();
      return;
    }

    if (isVideoPage(location.href)) {
      const target = findBestVideoOnPage();
      if (target) {
        showForTarget(target);
      } else if (!dismissedUrls.has(location.href)) {
        // Fallback if a video page hasn't mounted <video> yet
        if (!activePanel || activeUrl !== location.href) {
          removePanel();
          activeUrl = location.href;
          activeIsMediaPage = true;
          activePanel = buildPanel("Download this video", location.href, true);
          activePanel.style.top = "68px";
          activePanel.style.right = "16px";
          activePanel.style.left = "auto";
          const host = getOverlayHost();
          if (host) host.appendChild(activePanel);
        }
      }
      return;
    }

    // For feeds AND generic random websites, auto-detect visible videos (including blob:/HLS players!)
    refreshTabMedia();
    const detected = findBestVideoOnPage(false);
    if (detected) {
      showForTarget(detected);
    } else if (activeTarget && activeTarget.isConnected) {
      positionPanel();
    } else if (activePanel) {
      removePanel();
    }
  }

  function attachListeners() {
    document.addEventListener("click", () => {
      if (activePanel && activeMenuOpen) {
        const menu = activePanel.querySelector(".idmrs-menu");
        if (menu) menu.style.display = "none";
        activeMenuOpen = false;
        activePanel.classList.remove("idmrs-open");
      }
    });

    document.addEventListener(
      "mouseover",
      (e) => {
        if (!showPanel) return;
        const target = e.target;
        if (!target || !target.tagName) return;

        if (target.tagName === "VIDEO" || target.tagName === "AUDIO") {
          const r = target.getBoundingClientRect();
          if (r.width >= 180 && r.height >= 110) {
            clearTimeout(hideTimer);
            const anchor =
              target.closest && target.closest("#movie_player")
                ? target.closest("#movie_player")
                : target;
            showForTarget(anchor);
          }
        } else if (isVideoPage(location.href)) {
          const player = target.closest && target.closest("#movie_player");
          if (player) {
            clearTimeout(hideTimer);
            showForTarget(player);
          }
        } else if (document.elementsFromPoint && typeof e.clientX === "number") {
          // Pierces transparent custom player overlays (Video.js, Plyr, JWPlayer, etc.)
          const stack = document.elementsFromPoint(e.clientX, e.clientY);
          const vid = stack.find((el) => el.tagName === "VIDEO" || el.tagName === "AUDIO");
          if (vid) {
            const r = vid.getBoundingClientRect();
            if (r.width >= 180 && r.height >= 110) {
              clearTimeout(hideTimer);
              refreshTabMedia(() => showForTarget(vid));
            }
          }
        }
      },
      true
    );

    // Keep panel smoothly glued to the video during scroll, resize, theater mode & fullscreen
    window.addEventListener("scroll", schedulePosition, { passive: true, capture: true });
    window.addEventListener("resize", schedulePosition, { passive: true });
    document.addEventListener("fullscreenchange", schedulePosition);

    // Re-check periodically for SPA navigation (YouTube, Instagram, Facebook, TikTok, X)
    setInterval(syncActiveVideo, 500);
  }

  if (api.runtime && api.runtime.id) {
    try {
      api.runtime.sendMessage({ type: "get_settings" }, (s) => {
        if (s && s.showVideoPanel === false) showPanel = false;
        syncActiveVideo();
        attachListeners();
      });
    } catch {
      syncActiveVideo();
      attachListeners();
    }
  }
})();
