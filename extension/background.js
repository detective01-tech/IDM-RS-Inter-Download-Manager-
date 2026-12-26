const HOST_NAME = "com.idmrs.host";
const api = typeof browser !== "undefined" ? browser : chrome;

const DEFAULT_SETTINGS = {
  captureDownloads: true,
  showVideoPanel: true,
  excludedHosts: ["localhost", "127.0.0.1"],
};

const MEDIA_EXT_RE = /\.(mp4|mkv|webm|flv|mov|avi|m4v|mp3|m4a|aac|flac|ogg|opus|wav|m3u8|mpd)(\?|$)/i;
const MEDIA_MIME_RE = /^(video|audio)\/|mpegurl|dash\+xml/i;

// Per-tab detected media streams: Map<tabId, Array<{url, mime, size, label}>>
const tabMedia = new Map();

async function getSettings() {
  return new Promise((resolve) => {
    api.storage.local.get(DEFAULT_SETTINGS, (res) => {
      resolve({ ...DEFAULT_SETTINGS, ...(res || {}) });
    });
  });
}

function sendNative(payload) {
  return new Promise((resolve) => {
    try {
      api.runtime.sendNativeMessage(HOST_NAME, payload, (response) => {
        const lastErr = api.runtime.lastError;
        if (lastErr) {
          resolve({ ok: false, error: lastErr.message });
        } else {
          resolve(response || { ok: false, error: "Empty response from native host" });
        }
      });
    } catch (err) {
      resolve({ ok: false, error: String(err) });
    }
  });
}

async function getCookiesHeader(url) {
  return new Promise((resolve) => {
    try {
      api.cookies.getAll({ url }, (cookies) => {
        if (!cookies || !cookies.length) {
          resolve("");
          return;
        }
        resolve(cookies.map((c) => `${c.name}=${c.value}`).join("; "));
      });
    } catch {
      resolve("");
    }
  });
}

function isExcluded(urlStr, excludedHosts) {
  try {
    const u = new URL(urlStr);
    if (u.protocol !== "http:" && u.protocol !== "https:") return true;
    const host = u.hostname.toLowerCase();
    return excludedHosts.some((h) => {
      const clean = h.trim().toLowerCase();
      return clean && (host === clean || host.endsWith("." + clean));
    });
  } catch {
    return true;
  }
}

async function forwardDownload(opts) {
  const cookies = opts.cookies !== undefined ? opts.cookies : await getCookiesHeader(opts.url);
  const payload = {
    action: "add_download",
    url: opts.url,
    filename: opts.filename || null,
    referrer: opts.referrer || null,
    cookies: cookies || null,
    user_agent: navigator.userAgent || null,
    mime_type: opts.mimeType || null,
    total_size: typeof opts.totalSize === "number" && opts.totalSize > 0 ? opts.totalSize : null,
    media_format: opts.mediaFormat || null,
    title: opts.title || null,
  };
  return sendNative(payload);
}

function extractFilenameHint(urlStr) {
  try {
    const u = new URL(urlStr);
    const rcd =
      u.searchParams.get("response-content-disposition") ||
      u.searchParams.get("content-disposition");
    if (rcd) {
      const mStar = rcd.match(/filename\*=(?:UTF-8'')?([^;]+)/i);
      if (mStar && mStar[1]) {
        const raw = mStar[1].replace(/^"|"$/g, "").trim();
        try { return decodeURIComponent(raw); } catch { return raw; }
      }
      const m = rcd.match(/filename=([^;]+)/i);
      if (m && m[1]) {
        const raw = m[1].replace(/^["']|["']$/g, "").trim();
        try { return decodeURIComponent(raw); } catch { return raw; }
      }
    }
    const last = decodeURIComponent((u.pathname.split("/").pop() || "").trim());
    if (last && !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(last)) {
      return last;
    }
  } catch {}
  return null;
}

// Intercept browser downloads
api.downloads.onCreated.addListener(async (item) => {
  const settings = await getSettings();
  if (!settings.captureDownloads) return;

  const url = item.finalUrl || item.url;
  if (!url || isExcluded(url, settings.excludedHosts)) return;

  const itemName = item.filename ? item.filename.split(/[\\/]/).pop() : null;
  const bestName =
    itemName ||
    extractFilenameHint(item.finalUrl || "") ||
    extractFilenameHint(item.url || "") ||
    null;

  const res = await forwardDownload({
    url,
    filename: bestName,
    referrer: item.referrer || null,
    mimeType: item.mime || null,
    totalSize: item.fileSize > 0 ? item.fileSize : null,
  });

  // Cancel browser's built-in download ONLY if IDM-RS confirmed receipt!
  if (res && res.ok) {
    api.downloads.cancel(item.id, () => {
      api.downloads.erase({ id: item.id }, () => {});
    });
  }
});

// Right-click context menu
api.runtime.onInstalled.addListener(() => {
  api.contextMenus.removeAll(() => {
    api.contextMenus.create({
      id: "idmrs-download-link",
      title: "Download with IDM-RS",
      contexts: ["link", "image", "audio", "video"],
    });
    api.contextMenus.create({
      id: "idmrs-download-page-video",
      title: "Download video/audio from this page (IDM-RS)",
      contexts: ["page"],
      documentUrlPatterns: [
        "*://*.youtube.com/*",
        "*://youtu.be/*",
        "*://*.vimeo.com/*",
        "*://*.dailymotion.com/*",
        "*://*.tiktok.com/*",
        "*://*.twitch.tv/*",
        "*://*.soundcloud.com/*",
        "*://x.com/*",
        "*://twitter.com/*",
      ],
    });
  });
});

api.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId === "idmrs-download-link") {
    const target = info.linkUrl || info.srcUrl;
    if (target) {
      await forwardDownload({
        url: target,
        referrer: info.pageUrl || (tab && tab.url) || null,
      });
    }
  } else if (info.menuItemId === "idmrs-download-page-video") {
    const pageUrl = (tab && tab.url) || info.pageUrl;
    if (pageUrl) {
      await forwardDownload({
        url: pageUrl,
        title: (tab && tab.title) || null,
        mediaFormat: "video_best",
      });
    }
  }
});

// Passive media stream sniffer for direct HTML5 video/audio files
api.webRequest.onHeadersReceived.addListener(
  (details) => {
    if (details.tabId < 0 || !details.url) return;
    if (/googlevideo\.com/i.test(details.url)) return; // YouTube handled via yt-dlp page URL

    let mime = "";
    let size = 0;
    for (const h of details.responseHeaders || []) {
      const name = h.name.toLowerCase();
      if (name === "content-type" && h.value) mime = h.value.split(";")[0].trim();
      if (name === "content-length" && h.value) size = parseInt(h.value, 10) || 0;
    }
    const isMedia = MEDIA_MIME_RE.test(mime) || MEDIA_EXT_RE.test(details.url);
    if (!isMedia) return;
    if (size > 0 && size < 40 * 1024 && !/\.(m3u8|mpd)(\?|$)/i.test(details.url)) return;

    const list = tabMedia.get(details.tabId) || [];
    if (!list.some((m) => m.url === details.url)) {
      const rawName = (() => {
        try {
          const p = new URL(details.url).pathname;
          return decodeURIComponent(p.split("/").pop() || "media");
        } catch {
          return "media";
        }
      })();
      list.unshift({ url: details.url, mime, size, label: rawName });
      if (list.length > 20) list.pop();
      tabMedia.set(details.tabId, list);
    }
  },
  { urls: ["<all_urls>"] },
  ["responseHeaders"]
);

api.tabs.onRemoved.addListener((tabId) => {
  tabMedia.delete(tabId);
});

api.tabs.onUpdated.addListener((tabId, changeInfo) => {
  if (changeInfo.url) {
    tabMedia.delete(tabId);
  }
});

// Messages from popup & content script
api.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (!msg || !msg.type) return false;

  if (msg.type === "ping") {
    sendNative({ action: "ping" }).then(sendResponse);
    return true;
  }
  if (msg.type === "show_window") {
    sendNative({ action: "show_window" }).then(sendResponse);
    return true;
  }
  if (msg.type === "get_settings") {
    getSettings().then(sendResponse);
    return true;
  }
  if (msg.type === "get_tab_media") {
    const list = tabMedia.get(msg.tabId) || [];
    sendResponse({ media: list });
    return false;
  }
  if (msg.type === "get_my_tab_media") {
    const tabId = sender.tab ? sender.tab.id : -1;
    const list = tabId >= 0 ? tabMedia.get(tabId) || [] : [];
    sendResponse({ media: list });
    return false;
  }
  if (msg.type === "download_url") {
    forwardDownload({
      url: msg.url,
      filename: msg.filename || null,
      referrer: msg.referrer || (sender.tab && sender.tab.url) || null,
      mimeType: msg.mimeType || null,
      totalSize: msg.totalSize || null,
      mediaFormat: msg.mediaFormat || null,
      title: msg.title || (sender.tab && sender.tab.title) || null,
    }).then(sendResponse);
    return true;
  }
  return false;
});
