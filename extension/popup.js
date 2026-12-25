const api = typeof browser !== "undefined" ? browser : chrome;

function isVideoPage(urlStr) {
  if (!urlStr) return false;
  return /(youtube\.com\/(watch|shorts|live)|youtu\.be\/|vimeo\.com\/\d+|tiktok\.com\/.*\/video|dailymotion\.com\/video|twitch\.tv\/videos|soundcloud\.com\/)/i.test(
    urlStr
  );
}

function sendDownload(url, mediaFormat, title) {
  api.runtime.sendMessage({
    type: "download_url",
    url,
    mediaFormat: mediaFormat || null,
    title: title || null,
  });
}

document.addEventListener("DOMContentLoaded", () => {
  const dot = document.getElementById("status-dot");
  const statusText = document.getElementById("status-text");
  const chkCapture = document.getElementById("chk-capture");
  const chkPanel = document.getElementById("chk-panel");
  const ytSection = document.getElementById("yt-section");
  const mediaList = document.getElementById("media-list");

  api.runtime.sendMessage({ type: "ping" }, (res) => {
    if (res && res.ok) {
      dot.className = "dot online";
      statusText.textContent = `Connected to IDM-RS v${res.version || "0.3.0"}`;
    } else if (res && res.error && /forbidden/i.test(res.error)) {
      dot.className = "dot offline";
      statusText.textContent = `Run: ./install.sh --chrome-ext-id ${api.runtime.id}`;
    } else {
      dot.className = "dot offline";
      statusText.textContent = "IDM-RS not running (will auto-launch on download)";
    }
  });

  api.storage.local.get({ captureDownloads: true, showVideoPanel: true }, (s) => {
    chkCapture.checked = s.captureDownloads;
    chkPanel.checked = s.showVideoPanel;
  });

  chkCapture.addEventListener("change", () => {
    api.storage.local.set({ captureDownloads: chkCapture.checked });
  });
  chkPanel.addEventListener("change", () => {
    api.storage.local.set({ showVideoPanel: chkPanel.checked });
  });

  document.getElementById("btn-open").addEventListener("click", () => {
    api.runtime.sendMessage({ type: "show_window" });
  });

  api.tabs.query({ active: true, currentWindow: true }, (tabs) => {
    const tab = tabs && tabs[0];
    if (!tab) return;

    if (isVideoPage(tab.url)) {
      ytSection.style.display = "block";
      const title = (tab.title || "")
        .replace(/^\(\d+\)\s*/, "")
        .replace(/\s*-\s*YouTube$/i, "")
        .trim();
      document.getElementById("btn-yt-best").addEventListener("click", () => {
        sendDownload(tab.url, "video_best", title);
      });
      document.getElementById("btn-yt-2160").addEventListener("click", () => {
        sendDownload(tab.url, "video_2160", title);
      });
      document.getElementById("btn-yt-1080").addEventListener("click", () => {
        sendDownload(tab.url, "video_1080", title);
      });
      document.getElementById("btn-yt-720").addEventListener("click", () => {
        sendDownload(tab.url, "video_720", title);
      });
      document.getElementById("btn-yt-mp3").addEventListener("click", () => {
        sendDownload(tab.url, "audio_mp3", title);
      });
      document.getElementById("btn-yt-m4a").addEventListener("click", () => {
        sendDownload(tab.url, "audio_m4a", title);
      });
    }

    api.runtime.sendMessage({ type: "get_tab_media", tabId: tab.id }, (res) => {
      const items = (res && res.media) || [];
      if (!items.length) return;
      mediaList.innerHTML = "";
      for (const m of items) {
        const row = document.createElement("div");
        row.className = "media-item";
        const name = document.createElement("span");
        name.className = "media-name";
        name.title = m.url;
        name.textContent = m.label || "media";
        const btn = document.createElement("button");
        btn.textContent = "Get";
        btn.addEventListener("click", () => sendDownload(m.url, null, m.label));
        row.appendChild(name);
        row.appendChild(btn);
        mediaList.appendChild(row);
      }
    });
  });
});
