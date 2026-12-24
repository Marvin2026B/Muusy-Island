(function () {
  "use strict";

  const BRIDGE_REVISION = "background-v10";
  const previousBridge = window.__MUUSY_ISLAND_BRIDGE_LOADED__;
  if (previousBridge?.revision === BRIDGE_REVISION) return previousBridge.checkPlayback();
  previousBridge?.dispose?.();
  const playback = window.__MUUSY_PLAYBACK__;
  const listeners = [];
  let mainTimer = 0;
  function listen(target, type, callback, options) {
    target.addEventListener(type, callback, options);
    listeners.push(() => target.removeEventListener(type, callback, options));
  }

  const BRIDGE_BUILD = "1.5.9";
  let lastCommand = 0;
  let seekKey = "", seekSequence = 0;
  function seekToken() {
    const { title, artist } = getTrack();
    const key = JSON.stringify([title, artist, query("video")?.currentSrc]);
    if (key !== seekKey) { seekKey = key; seekSequence++; }
    return queuePage + ":seek:" + seekSequence;
  }
  let volumeAck = null;
  let inputVersion = 0;
  const queuePage = [...crypto.getRandomValues(new Uint8Array(8))].map(value => value.toString(16).padStart(2, "0")).join("");
  const queueTokens = new Map();
  let queueSequence = 0;
  let lastStateJson = "";
  let lastPublishAt = 0;
  let tickRunning = false;
  let playerObserver = null;
  let observedPlayer = null;
  let queueObserver = null;
  let observedQueue = null;
  let publishDebounce = 0;
  let continueWatchingObserver = null;
  let confirmedPrompt = null;
  const confirmedContinueButtons = new WeakMap();

  const clean = (value) => (value || "").replace(/\s+/g, " ").trim();
  const query = (selector, scope = document) => scope?.querySelector(selector) || null;
  function queryDeep(selector, root = document) {
    if (!root) return null;
    const direct = root.querySelector?.(selector);
    if (direct) return direct;
    if (root.shadowRoot) {
      const inRootShadow = queryDeep(selector, root.shadowRoot);
      if (inRootShadow) return inRootShadow;
    }
    const nodes = root.querySelectorAll?.("*") || [];
    for (const node of nodes) {
      if (!node.shadowRoot) continue;
      const match = queryDeep(selector, node.shadowRoot);
      if (match) return match;
    }
    return null;
  }
  function allDeep(selector, root) {
    if (!root) return [];
    const found = [...(root.querySelectorAll?.(selector) || [])];
    if (root.shadowRoot) found.push(...allDeep(selector, root.shadowRoot));
    for (const node of root.querySelectorAll?.("*") || []) {
      if (node.shadowRoot) found.push(...allDeep(selector, node.shadowRoot));
    }
    return found;
  }
  const normalize = (value) =>
    clean(value).toLocaleLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

  function isContinueWatchingPrompt(value) {
    const text = normalize(value);
    return (
      (/(?:video|musik|wiedergabe)(?:ist|wurde)?(?:angehalten|pausiert)/.test(text) &&
        (text.includes("wiedergabefortsetzen") ||
          text.includes("weiterschauen") ||
          text.includes("weiteransehen") ||
          text.includes("weiterabspielen") ||
          text.includes("weiterhören"))) ||
      (/(?:video|music|playback)(?:is|was|hasbeen)?paused/.test(text) &&
        (text.includes("continuewatching") ||
          text.includes("continueplaying") ||
          text.includes("continuelistening")))
    );
  }

  function isVisible(element) {
    if (!element?.isConnected || element.hidden || element.getAttribute("aria-hidden") === "true") return false;
    if (element.closest("[hidden], [aria-hidden='true']")) return false;
    const style = window.getComputedStyle(element);
    return style.display !== "none" && style.visibility !== "hidden" && element.getClientRects().length > 0;
  }

  const dialogSelector = "tp-yt-paper-dialog, [role='dialog'], yt-confirm-dialog-renderer";
  let knownDialogs = [];
  function touchesDialog(records) {
    for (const change of records) {
      if (change.attributeName === "role") return true;
      for (const dialog of knownDialogs) {
        if (!dialog.isConnected || dialog.contains(change.target) ||
            (change.type === "attributes" && change.target.contains(dialog))) return true;
      }
      if (change.type === "childList") {
        for (const node of change.addedNodes) {
          if (node.nodeType === 1 && (node.matches(dialogSelector) || node.querySelector(dialogSelector))) return true;
        }
      }
    }
    return false;
  }

  function confirmContinueWatchingPrompt() {
    playback?.check();
    knownDialogs = document.querySelectorAll(dialogSelector);
    for (const dialog of knownDialogs) {
      if (playback?.manuallyPaused) continue;
      if (!isVisible(dialog)) continue;
      if (!isContinueWatchingPrompt(dialog.innerText || dialog.textContent || "")) continue;

      const confirmButton = allDeep("button, tp-yt-paper-button, [role='button']", dialog).find((button) => {
        if (!isVisible(button) || button.disabled || button.getAttribute("aria-disabled") === "true") return false;
        const labels = [
          button.innerText,
          button.textContent,
          button.getAttribute("aria-label"),
          button.title
        ];
        return labels.some((label) => [
          "ja", "yes", "ok", "okay", "weiter", "fortsetzen", "continue",
          "weiterabspielen", "wiedergabefortsetzen", "continueplaying", "continuewatching"
        ].includes(normalize(label)));
      });
      if (!confirmButton) continue;

      // YouTube reuses dialogs; only suppress duplicate clicks briefly.
      const now = Date.now();
      if (now - (confirmedContinueButtons.get(confirmButton) ?? -Infinity) < 2000) continue;
      confirmedContinueButtons.set(confirmButton, now);
      confirmedPrompt = { dialog, confirmButton };
      playback?.intent(true, "inactivity-confirmed");
      confirmButton.click();
      queueMicrotask(() => playback?.check());
      return;
    }
  }

  function cancelContinuePlaybackOnInput(event) {
    if (!event.isTrusted) return;
    let value;
    if (event.type === "pointerdown") {
      if (event.button > 0) return;
      const nodes = event.composedPath();
      if (nodes.includes(getControl("play"))) value = !isPlaying();
      else if (nodes.some(n => n?.matches?.("ytmusic-play-button-renderer, #play-button, .ytp-play-button, #movie_player video")) && !isPlaying()) value = true;
      else if (nodes.includes(getControl("next")) || nodes.includes(getControl("prev"))) value = true;
      else return;
    } else {
      if (event.target?.isContentEditable || event.target?.closest?.("input, textarea")) return;
      if (["MediaPause", "MediaStop"].includes(event.code)) value = false;
      else if (["Space", "KeyK", "MediaPlayPause"].includes(event.code)) value = !isPlaying();
      else return;
    }
    confirmedPrompt = null;
    inputVersion++;
    playback?.intent(value, "user-input");
  }

  function ensureContinueWatchingObserver() {
    if (!document.documentElement || continueWatchingObserver) return;
    // Background timers may be throttled; confirm directly when the dialog changes.
    continueWatchingObserver = new MutationObserver(records => {
      if (touchesDialog(records)) confirmContinueWatchingPrompt();
    });
    continueWatchingObserver.observe(document.documentElement, {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true,
      attributeFilter: ["role", "hidden", "aria-hidden", "opened", "class", "style", "disabled", "aria-disabled"]
    });
    confirmContinueWatchingPrompt();
  }

  function getPlayer() {
    return query("ytmusic-player-bar");
  }

  function getTrack() {
    const metadata = navigator.mediaSession?.metadata;
    const mediaTitle = clean(metadata?.title);
    const mediaArtist = clean(metadata?.artist);
    const mediaCover = Array.isArray(metadata?.artwork)
      ? [...metadata.artwork].reverse().find((art) => /^https?:\/\//i.test(art?.src || ""))?.src || ""
      : "";

    if (mediaTitle && mediaTitle.toLowerCase() !== "youtube music") {
      return {
        title: mediaTitle,
        artist: mediaArtist || clean(metadata?.album) || "YouTube Music",
        cover: mediaCover
      };
    }

    const player = getPlayer();
    if (!player) {
      return { title: "YouTube Music", artist: "Warte auf Wiedergabe", cover: "" };
    }

    const title =
      clean(query("yt-formatted-string.title.ytmusic-player-bar", player)?.textContent) ||
      clean(query(".middle-controls .title", player)?.textContent) ||
      "YouTube Music";
    const rawArtist =
      clean(query("yt-formatted-string.byline.ytmusic-player-bar", player)?.textContent) ||
      clean(query(".middle-controls .byline", player)?.textContent) ||
      "YouTube Music";
    const artist = rawArtist
      .replace(/^[\u2022\u00b7]\s*/, "")
      .split(/[\u2022\u00b7]/)[0]
      .trim() || "YouTube Music";
    const coverCandidates = [
      query("img.image.ytmusic-player-bar", player)?.src,
      query(".thumbnail-image-wrapper img", player)?.src,
      query(".thumbnail img", player)?.src
    ];
    const cover = coverCandidates.find((src) => /^https?:\/\/.+\/.+/i.test(src || "")) || "";
    return { title, artist, cover };
  }

  function getTimes() {
    const video = query("video");
    return {
      current: Number.isFinite(video?.currentTime) ? video.currentTime : 0,
      duration: Number.isFinite(video?.duration) ? video.duration : 0
    };
  }

  function getRatingControl(kind) {
    const player = getPlayer();
    if (!player) return null;
    const rating = queryDeep("ytmusic-like-button-renderer", player) || player;
    const selectors = kind === "like"
      ? ["#like-button", "#button-shape-like button"]
      : ["#dislike-button", "#button-shape-dislike button"];
    for (const selector of selectors) {
      const button = queryDeep(selector, rating);
      if (button) return button;
    }
    const opposite = kind === "like" ? "dislike" : "like";
    const labels = kind === "like"
      ? [/^like(?:\s|$)/i, /^i like this/i, /^gefällt mir$/i, /^mag ich$/i]
      : [/^dislike(?:\s|$)/i, /^i dislike this/i, /^gefällt mir nicht$/i, /^mag ich nicht$/i];
    return allDeep("button, tp-yt-paper-icon-button", rating).find((button) => {
      const label = `${button.getAttribute("aria-label") || ""} ${button.title || ""} ${button.getAttribute("data-tooltip-text") || ""}`.trim();
      const normalized = label.toLocaleLowerCase();
      return !button.disabled && !normalized.includes(opposite) && labels.some((pattern) => pattern.test(label));
    }) || null;
  }

  function getControl(kind) {
    if (kind === "like" || kind === "dislike") return getRatingControl(kind);
    const player = getPlayer();
    if (!player) return null;
    const exactSelectors = {
      play: "#play-pause-button",
      prev: ".previous-button",
      next: ".next-button"
    };
    const exact = queryDeep(exactSelectors[kind], player);
    if (exact) return exact;
    const labels = {
      play: ["play", "pause", "abspielen", "pausieren"],
      prev: ["previous", "zur\u00fcck", "vorheriger"],
      next: ["next", "weiter", "n\u00e4chster"]
    }[kind] || [];
    return allDeep("button, tp-yt-paper-icon-button", player).find((button) => {
      const label = `${button.getAttribute("aria-label") || ""} ${button.title || ""}`.toLowerCase();
      return labels.some((candidate) => label.includes(candidate));
    }) || null;
  }

  function isPlaying() {
    const video = query("video");
    if (video) return !video.paused && !video.ended;
    if (navigator.mediaSession?.playbackState) {
      return navigator.mediaSession.playbackState === "playing";
    }
    const button = getControl("play");
    const label = `${button?.getAttribute("aria-label") || ""} ${button?.title || ""}`.toLowerCase();
    return label.includes("pause") || label.includes("pausieren");
  }

  function getRating() {
    const active = (button) =>
      !!button && (
        button.getAttribute("aria-pressed") === "true" ||
        button.getAttribute("aria-checked") === "true" ||
        button.hasAttribute("selected")
      );
    if (active(getRatingControl("like"))) return 1;
    if (active(getRatingControl("dislike"))) return -1;
    return 0;
  }

  function parseQueueRow(row) {
    const title = clean(
      query(".song-title", row)?.textContent ||
      query("yt-formatted-string.song-title", row)?.textContent ||
      query("#video-title", row)?.textContent ||
      query(".title", row)?.textContent
    );
    const rawArtist = clean(
      query(".byline", row)?.textContent ||
      query(".secondary-flex-columns", row)?.textContent ||
      query(".subtitle", row)?.textContent
    );
    return title
      ? { title, artist: rawArtist.split(/[\u2022\u00b7]/)[0].trim() }
      : null;
  }

  function getQueueVideoId(row) {
    const directId = row.getAttribute("video-id") || queryDeep("[video-id]", row)?.getAttribute("video-id");
    if (directId) return directId;
    const link = queryDeep('a[href*="watch?v="]', row);
    if (!link) return "";
    try {
      return new URL(link.href, location.href).searchParams.get("v") || "";
    } catch (_) {
      return "";
    }
  }

  function getQueueEntries() {
    const selector = [
      "ytmusic-player-queue ytmusic-player-queue-item",
      "ytmusic-player-queue ytmusic-playlist-panel-video-renderer",
      "ytmusic-player-queue-item",
      "ytmusic-playlist-panel-video-renderer"
    ].join(",");
    const seen = new Set();
    const rows = [...document.querySelectorAll(selector)].filter((row) => {
      if (seen.has(row)) return false;
      seen.add(row);
      return true;
    });
    const occurrences = new Map();
    const parsed = rows.map(row => {
      const item = parseQueueRow(row);
      if (!item) return null;
      const videoId = getQueueVideoId(row);
      const baseIdentity = videoId
        ? `video:${videoId}`
        : `${normalize(item.title)}\n${normalize(item.artist)}`;
      const occurrence = occurrences.get(baseIdentity) || 0;
      occurrences.set(baseIdentity, occurrence + 1);
      const identity = `${baseIdentity}\n${occurrence}`;
      let token = queueTokens.get(identity);
      if (!token) {
        token = `${queuePage}:${++queueSequence}`;
        queueTokens.set(identity, token);
        if (queueTokens.size > 4096) {
          const oldest = queueTokens.keys().next();
          if (!oldest.done) queueTokens.delete(oldest.value);
        }
      }
      return { ...item, queueToken: token, row };
    }).filter(Boolean);
    if (!parsed.length) return [];
    const currentTitle = normalize(getTrack().title);
    let currentIndex = parsed.findIndex(item => item.row.hasAttribute("selected") || item.row.getAttribute("aria-selected") === "true");
    if (currentIndex < 0) currentIndex = parsed.findIndex(item => normalize(item.title) === currentTitle);
    const candidates = currentIndex >= 0
      ? parsed.slice(currentIndex + 1)
      : parsed.filter((item) => normalize(item.title) !== currentTitle);
    return candidates.slice(0, 3);
  }

  // Cache only the visible preview. A click always resolves its token against fresh rows.
  let preview = null;
  function getQueue(track = getTrack()) {
    const now = performance.now();
    const root = observedQueue;
    if (root?.isConnected && preview && preview.root === root &&
        preview.title === track.title && preview.artist === track.artist &&
        preview.href === location.href && now - preview.at < 5000) return preview.items;
    const items = getQueueEntries().map(({ row, ...item }) => item);
    preview = root?.isConnected ? { root, title: track.title, artist: track.artist,
      href: location.href, at: now, items } : null;
    return items;
  }

  // Verify a transition before treating a synthetic click as a successful selection.
  async function activateQueueItem(item, command) {
    const input = inputVersion;
    const initialUrl = location.href;
    const initialTrack = getTrack().title;
    const expectedId = getQueueVideoId(item.row);
    const clicked = new Set();
    const selected = row => row.hasAttribute("selected") || row.getAttribute("aria-selected") === "true";
    const sleep = ms => new Promise(resolve => window.setTimeout(resolve, ms));
    for (const kind of ["button", "title", "row"]) {
      if (input !== inputVersion || Date.now() >= command.expiresAt || playback?.manuallyPaused) return false;
      const current = getQueueEntries().find(entry => entry.queueToken === command.queueToken);
      if (!current || !current.row.isConnected || current.title !== item.title) return false;
      const row = current.row;
      const control = kind === "row" ? row : kind === "title"
        ? queryDeep("#video-title", row) || queryDeep(".song-title", row)
        : queryDeep("#play-button", row) || allDeep("button, tp-yt-paper-icon-button", row).find(el =>
          /play|abspielen|wiedergeben/i.test(el.getAttribute("aria-label") || el.title || ""));
      if (!control || clicked.has(control) || control.disabled || control.getAttribute?.("aria-disabled") === "true") continue;
      clicked.add(control);
      control.click();
      for (let n = 0; n < 8; n++) {
        if (inputVersion !== input || Date.now() >= command.expiresAt || playback?.manuallyPaused) return false;
        const title = getTrack().title;
        const sameRow = row.isConnected && selected(row) &&
          (expectedId ? getQueueVideoId(row) === expectedId : parseQueueRow(row)?.title === item.title);
        const sameUrl = expectedId && location.href !== initialUrl && new URL(location.href).searchParams.get("v") === expectedId;
        if (sameRow || sameUrl || (title !== initialTrack && title === item.title)) {
          preview = null;
          if (!isPlaying()) await sleep(180);
          if (inputVersion !== input || playback?.manuallyPaused || Date.now() >= command.expiresAt) return false;
          const video = query("video");
          if (video?.paused && !video.ended && (getTrack().title === item.title || sameRow && row.isConnected && selected(row))) {
            try { await video.play(); } catch { return false; }
          }
          return isPlaying();
        }
        if (title !== initialTrack || location.href !== initialUrl) return false;
        await sleep(75);
      }
    }
    return false;
  }

  async function executeCommand(command) {
    if (command.queueToken?.endsWith?.(":control") &&
        (command.queueToken !== queuePage + ":control" || !(command.expiresAt > Date.now()))) return false;
    const action = command.action;
    if (action === "seek") {
      const video = query("video");
      if (command.queueToken !== seekToken() || !Number.isSafeInteger(command.expiresAt) ||
          command.expiresAt <= Date.now() || !Number.isFinite(command.seconds) || command.seconds < 0 ||
          !Number.isFinite(video?.duration) || video.duration <= 0 || command.seconds > video.duration ||
          query("#movie_player.ad-showing")) return false;
      try {
        video.currentTime = Math.min(command.seconds, Math.max(0, video.duration - 0.1));
        scheduleImmediatePublish(30);
        return true;
      } catch { return false; }
    }
    if (action === "volume") {
      if (command.queueToken !== queuePage + ":volume" || !Number.isSafeInteger(command.expiresAt) ||
          command.expiresAt <= Date.now() || !Number.isInteger(command.delta) || !command.delta || Math.abs(command.delta) > 20) return false;
      const reply = await sendMessage({ type: "YMDI_VOLUME", delta: command.delta, expiresAt: command.expiresAt });
      volumeAck = { id: command.id, value: reply?.ok ? reply.value : null };
      scheduleImmediatePublish(30);
      return !!reply?.ok;
    }
    if (action === "queue") {
      if (!/^[a-f0-9]{16}:[1-9][0-9]{0,8}$/.test(command.queueToken || "") ||
          !Number.isFinite(command.expiresAt) || command.expiresAt <= Date.now()) return false;
      if (!command.queueToken.startsWith(`${queuePage}:`)) return false;
      for (let attempt = 0; attempt < 8; attempt++) {
        const item = getQueueEntries().find(entry => entry.queueToken === command.queueToken);
        if (item?.row.isConnected) {
          confirmedPrompt = null;
          playback?.intent(true, "dock-queue");
          return activateQueueItem(item, command);
        }
        if (attempt < 7) await new Promise(resolve => window.setTimeout(resolve, 100));
      }
      return false;
    }
    if (action === "play") {
      const video = query("video");
      if (!video || !playback) return false;
      const wanted = !isPlaying();
      confirmedPrompt = null;
      const generation = playback.intent(wanted, wanted ? "dock-resume" : "dock-pause");
      const response = await sendMessage({ type: "YMDI_PLAYER", action: wanted ? "play" : "pause", generation });
      if (generation !== playback.generation || wanted !== playback.wanted || video !== query("video")) return false;
      if (response?.error === "Cancelled") return false;
      if (response?.applied) return true;
      try {
        if (wanted) await video.play(); else video.pause();
        return true;
      } catch (error) {
        document.dispatchEvent(new CustomEvent("muusy-playback-error", { detail: JSON.stringify({ generation, error: error?.name || "PlayerError" }) }));
        return false;
      }
    }
    if (!["prev", "next", "like", "dislike"].includes(action)) return false;
    for (let attempt = 0; attempt < 8; attempt++) {
      const control = getControl(action);
      if (control && !control.disabled) {
        if (["play", "prev", "next"].includes(action)) {
          confirmedPrompt = null;
          playback?.intent(action === "play" ? !isPlaying() : true, "dock-" + action);
        }
        control.click();
        return true;
      }
      await new Promise((resolve) => window.setTimeout(resolve, 150));
    }
    return false;
  }

  function sendMessage(message) {
    return new Promise((resolve) => {
      try {
        chrome.runtime.sendMessage({ ...message, revision: BRIDGE_REVISION }, (response) => {
          if (chrome.runtime.lastError) {
            resolve(null);
            return;
          }
          resolve(response || null);
        });
      } catch (_) {
        resolve(null);
      }
    });
  }

  async function publishState(force = false) {
    const now = Date.now();
    const track = getTrack();
    const times = getTimes();
    const payload = {
      title: track.title,
      artist: track.artist,
      cover: track.cover,
      playing: isPlaying(),
      current: times.current,
      duration: times.duration,
      queue: getQueue(track),
      queueSelection: true,
      liked: getRating(),
      sourceName: "YouTube Music",
      sourceKey: "youtube",
      bridgeBuild: BRIDGE_BUILD, volumePage: queuePage, volumeAck, seekToken: seekToken(),
      playbackDiagnostics: playback?.snapshot(),
      url: location.href,
      at: now
    };
    // Do not re-publish just because the diagnostic snapshot contains sub-second progress.
    const comparison = JSON.stringify({ ...payload, current: Math.floor(payload.current), at: 0,
      playbackDiagnostics: { ...payload.playbackDiagnostics, current: 0 } });
    const heartbeatDue = now - lastPublishAt >= 5000;
    if (!force && comparison === lastStateJson && !heartbeatDue) return;
    const response = await sendMessage({ type: "YMDI_STATE", payload });
    if (response?.ok) {
      lastStateJson = comparison;
      lastPublishAt = now;
    }
  }

  let pushedUntil = 0;
  let resyncAt = 0;
  let fetching = null;
  let again = false;
  function receiveCommands(force = false) {
    if (!force && performance.now() < Math.min(pushedUntil, resyncAt)) return;
    if (fetching) { if (force) again = true; return fetching; }
    fetching = drainCommands().finally(() => {
      fetching = null;
      if (again) { again = false; receiveCommands(true)?.catch(() => { pushedUntil = 0; }); }
    });
    return fetching;
  }
  function onWake(message, sender, sendResponse) {
    if (message?.type !== "MUUSY_WAKE" || message.revision !== BRIDGE_REVISION) return;
    sendResponse({ok:true});
    pushedUntil = message.signal === "offline" ? 0 : performance.now() + 16000;
    if (message.signal !== "alive") receiveCommands(true)?.catch(() => { pushedUntil = 0; });
    return false;
  }
  async function drainCommands() {
    const response = await sendMessage({ type: "YMDI_COMMANDS", queuePage, after: lastCommand });
    pushedUntil = response?.push ? performance.now() + 16000 : 0;
    resyncAt = performance.now() + 5000;
    const commands = Array.isArray(response?.commands) ? response.commands : [];
    for (const command of commands) {
      if (!Number.isSafeInteger(command.id) || command.id <= lastCommand) continue;
      const completed = await executeCommand(command);
      // A removed/reused row must never play a different song or block subsequent controls.
      if (!completed && command.action === "queue") {
        preview = null;
        console.warn("[Muusy Island] Queue selection could not be confirmed");
      }
      lastCommand = Math.max(lastCommand, Number(command.id) || 0);
    }
    if (commands.length) scheduleImmediatePublish(35);
  }

  function scheduleImmediatePublish(delay = 40) {
    window.clearTimeout(publishDebounce);
    publishDebounce = window.setTimeout(() => publishState(true), delay);
  }

  function ensurePlayerObserver() {
    const player = getPlayer();
    if (!player || player === observedPlayer) return;
    playerObserver?.disconnect();
    observedPlayer = player;
    playerObserver = new MutationObserver(() => scheduleImmediatePublish(35));
    playerObserver.observe(player, {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true,
      attributeFilter: ["src", "selected", "aria-pressed"]
    });
    scheduleImmediatePublish(0);
  }

  function ensureQueueObserver() {
    const queue = query("ytmusic-player-queue") || query("#queue");
    if (queue === observedQueue) return;
    preview = null;
    queueObserver?.disconnect();
    observedQueue = queue;
    if (!queue) { queueObserver = null; return; }
    queueObserver = new MutationObserver(() => {
      preview = null;
      scheduleImmediatePublish(60);
    });
    queueObserver.observe(queue, {
      subtree: true,
      childList: true,
      characterData: true,
      attributes: true,
      attributeFilter: ["selected", "aria-selected", "aria-pressed", "href", "video-id"]
    });
    scheduleImmediatePublish(0);
  }

  function start() {
    chrome.runtime.onMessage.addListener(onWake);
    listeners.push(() => chrome.runtime.onMessage.removeListener(onWake));
    publishState(true);
    ensureContinueWatchingObserver();
    ensurePlayerObserver();
    ensureQueueObserver();
    let nextStateCheck = 0;
    mainTimer = window.setInterval(async () => {
      if (tickRunning) return;
      tickRunning = true;
      try {
        // Poll the small command endpoint separately from the expensive player scan.
        if (performance.now() >= nextStateCheck) {
          nextStateCheck = performance.now() + 450;
          confirmContinueWatchingPrompt();
          ensurePlayerObserver();
          ensureQueueObserver();
          await Promise.allSettled([publishState(), receiveCommands()]);
        } else {
          await receiveCommands();
        }
      } catch (error) {
        console.warn("[Muusy Island] Bridge tick failed:", error?.name || "UnknownError");
      } finally {
        tickRunning = false;
      }
    }, 200);
    listen(window, "yt-navigate-finish", () => {
      window.setTimeout(() => publishState(true), 250);
    });
    listen(document, "play", () => publishState(true), true);
    listen(document, "pointerdown", cancelContinuePlaybackOnInput, true);
    listen(document, "keydown", cancelContinuePlaybackOnInput, true);
    listen(document, "playing", (event) => {
      if (query("video") === event.target) confirmedPrompt = null;
    }, true);
    listen(document, "seeked", () => scheduleImmediatePublish(0), true);
    listen(document, "pause", () => publishState(true), true);
    listen(document, "loadedmetadata", () => publishState(true), true);
    listen(document, "durationchange", () => scheduleImmediatePublish(20), true);
    listen(document, "emptied", () => scheduleImmediatePublish(20), true);
    listen(document, "visibilitychange", () => publishState(true));
    listen(window, "pageshow", () => publishState(true));
  }

  playback?.configure({
    request: (action, generation) => sendMessage({ type: "YMDI_PLAYER", action, generation }),
    hasConfirmedPrompt: () => !!confirmedPrompt,
    promptOpen: () => !!confirmedPrompt && isVisible(confirmedPrompt.dialog) && isVisible(confirmedPrompt.confirmButton)
  });
  window.__MUUSY_ISLAND_BRIDGE_LOADED__ = {
    revision: BRIDGE_REVISION,
    checkPlayback() {
      confirmContinueWatchingPrompt();
      if (!tickRunning) {
        tickRunning = true;
        publishState(true).then(() => receiveCommands(true))
          .catch(error => console.warn("[Muusy Island] Background bridge tick failed:", error?.name || "UnknownError"))
          .finally(() => { tickRunning = false; });
      }
      return playback?.check();
    },
    dispose() {
      clearInterval(mainTimer); clearTimeout(publishDebounce);
      playerObserver?.disconnect(); queueObserver?.disconnect(); continueWatchingObserver?.disconnect();
      for (const remove of listeners) remove();
    }
  };

  if (document.readyState === "loading") {
    listen(document, "DOMContentLoaded", start, { once: true });
  } else {
    start();
  }
  return playback?.check();
})();
