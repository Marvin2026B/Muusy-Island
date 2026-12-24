"use strict";
const BRIDGE = "http://127.0.0.1:8765";
const BRIDGE_VERSION = "1.5";
const REVISION = "firefox-v8";
const YOUTUBE_MUSIC_TABS = { url: ["https://music.youtube.com/*"] };
const protectedTabs = new Map();
let diagnosticsQueue = Promise.resolve();
let commandQueue = Promise.resolve();

function isMusicUrl(value) {
  try { return new URL(value).origin === "https://music.youtube.com"; }
  catch { return false; }
}
async function bridgeFetch(path, options = {}) {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 2500);
  try {
    return await fetch(`${BRIDGE}${path}`, { ...options,
      headers: { "X-YMDI-Bridge": BRIDGE_VERSION, ...(options.headers || {}) },
      signal: controller.signal, cache: "no-store" });
  } finally { clearTimeout(timeout); }
}
async function postState(payload) {
  const body = JSON.stringify(payload);
  const response = await bridgeFetch("/state", { method: "POST",
    headers: { "Content-Type": "application/json", "X-YMDI-Body-Chars": String(body.length) }, body });
  if (!response.ok) throw new Error(`Bridge returned ${response.status}`);
}
// Direct delivery with the HTTP log retained for reconnects.
const startedAt = Date.now();
let pushed = [];
let retryWake;
const eventTabs = new Set();
let events = null;
let retryAt = 0;
let readyAt = 0;
function notifyTabs(signal) {
  for (const id of eventTabs) {
    browser.tabs.sendMessage(id, { type: "MUUSY_WAKE", revision: REVISION, signal })
      .catch(() => eventTabs.delete(id));
  }
}
function connectEvents(id) {
  if (typeof WebSocket !== "function") return;
  eventTabs.add(id);
  if (events || Date.now() < retryAt) return;
  retryAt = Date.now() + 5000;
  let socket;
  try { socket = new WebSocket("ws://127.0.0.1:8765/events", "muusy.v2"); }
  catch { return; }
  events = socket;
  socket.onmessage = ({ data }) => {
    if (events !== socket || typeof data !== "string") return;
    if (data.startsWith("{") && data.length <= 32768) {
      let batch;
      try { batch = JSON.parse(data).commands; } catch { return; }
      if (!Array.isArray(batch) || !batch.length || batch.length > 20 ||
          batch.some(c => !Number.isSafeInteger(c?.id) || !Number.isSafeInteger(c.expiresAt))) return;
      pushed = pushed.concat(batch).slice(-20);
      // Retry only when a wake did not lead to a drain. Never repeat a player action.
      clearTimeout(retryWake);
      retryWake = setTimeout(() => {
        if (events === socket && pushed.length) notifyTabs("changed");
      }, 120);
      data = "changed";
    }
    if (!["ready", "changed", "alive"].includes(data)) return;
    if (!eventTabs.size) { socket.close(); return; }
    readyAt = Date.now();
    notifyTabs(data);
  };
  socket.onclose = () => {
    if (events !== socket) return;
    pushed = [];
    events = null;
    readyAt = 0;
    notifyTabs("offline");
  };
}
let pendingRows = [];
// Only the serialized delivery chain mutates this value. A worker restart
// reloads the durable cursor. Never advance on a failed storage write.
let durableCursor;
let refreshCursorAt = 0;
function takeCommands(queuePage) {
  const delivery = commandQueue.then(async () => {
    if (durableCursor === undefined || Date.now() >= refreshCursorAt) {
      durableCursor = (await browser.storage.local.get("muusyCommandCursor")).muusyCommandCursor;
      refreshCursorAt = Date.now() + 5000;
    }
    const saved = durableCursor;
    const initialized = Number.isSafeInteger(saved) && saved >= 0;
    const cursor = initialized ? saved : 0;
    let payload;
    if (pushed.length && initialized) {
      clearTimeout(retryWake);
      payload = pushed;
      pushed = [];
    } else {
      const response = await bridgeFetch(`/commands?after=${cursor}`);
      if (!response.ok) throw new Error("Bridge request failed");
      payload = await response.json();
      if (Array.isArray(payload) && pushed.length) {
        const ids = new Set(payload.map(c => c?.id));
        pushed = pushed.filter(c => !ids.has(c.id));
      }
    }
    if (!Array.isArray(payload)) throw new Error("Invalid commands");
    const commands = payload.filter(command => Number.isSafeInteger(command?.id) && command.id > cursor);
    const nextCursor = commands.reduce((latest, command) => Math.max(latest, command.id), cursor);
    // Persist before delivery: toggles and skips must not replay after a tab or worker reload.
    if (!initialized || nextCursor > cursor) await browser.storage.local.set({ muusyCommandCursor: nextCursor });
    durableCursor = nextCursor;

    // A background worker serves multiple tabs. Never let the wrong tab eat a queue click.
    const all = [...pendingRows, ...commands.filter(c => initialized || c.id >= startedAt)];
    const valid = all.filter(c => (c.action !== "queue" && c.action !== "volume" && c.action !== "seek" && !c.queueToken?.endsWith?.(":control")) || c.expiresAt > Date.now());
    const owned = c => (c.action !== "queue" && c.action !== "volume" && c.action !== "seek" && !c.queueToken?.endsWith?.(":control")) || (/^[a-f0-9]{16}$/.test(queuePage) &&
      typeof c.queueToken === "string" && c.queueToken.startsWith(queuePage + ":"));
    pendingRows = valid.filter(c => !owned(c)).slice(-20);
    return valid.filter(owned);
  });
  commandQueue = delivery.catch(() => {});
  return delivery;
}
function trace(event, details = {}) {
  const diagnostic = { revision: REVISION, sequence: Date.now(), event, ...details };
  diagnosticsQueue = diagnosticsQueue.then(async () => {
    try {
      const stored = await browser.storage.local.get("muusyPlaybackLog");
      const entries = Array.isArray(stored.muusyPlaybackLog) ? stored.muusyPlaybackLog : [];
      await browser.storage.local.set({ muusyPlaybackLog: [...entries.slice(-49), diagnostic] });
    } catch { console.warn("[Muusy Island] Diagnostic storage failed"); }
    // Technical diagnostics remain inside Firefox; only player data leaves the browser.
  });
  return diagnosticsQueue;
}
async function protectMusicTab(tab, wanted) {
  if (typeof tab.autoDiscardable !== "boolean") return;
  if (wanted && !protectedTabs.has(tab.id)) {
    const original = tab.autoDiscardable !== false;
    protectedTabs.set(tab.id, original);
    try {
      await browser.tabs.update(tab.id, { autoDiscardable: false });
      if (browser.storage.session) await browser.storage.session.set({ muusyProtectedTabs: Object.fromEntries(protectedTabs) });
    } catch (error) {
      protectedTabs.delete(tab.id);
      await trace("protection-failed", { tabId: tab.id, error: error?.name || "Error" });
    }
  } else if (!wanted && protectedTabs.has(tab.id)) {
    const original = protectedTabs.get(tab.id);
    await browser.tabs.update(tab.id, { autoDiscardable: original });
    protectedTabs.delete(tab.id);
    if (browser.storage.session) await browser.storage.session.set({ muusyProtectedTabs: Object.fromEntries(protectedTabs) });
  }
}
async function reconnectYouTubeMusicTabs() {
  const tabs = await browser.tabs.query(YOUTUBE_MUSIC_TABS);
  await Promise.all(tabs.map(async (tab) => {
    if (!Number.isInteger(tab.id) || !isMusicUrl(tab.url)) return;
    let stage = "Probe";
    try {
      let results = await browser.scripting.executeScript({ target: { tabId: tab.id }, injectImmediately: true,
        func: (revision) => {
          const bridge = window.__MUUSY_ISLAND_BRIDGE_LOADED__;
          return bridge?.revision === revision ? bridge.checkPlayback() : null;
        }, args: [REVISION] });
      let state = results.find(result => result.frameId === 0)?.result;
      if (state?.revision !== REVISION) {
        try {
          await browser.scripting.executeScript({ target: { tabId: tab.id }, injectImmediately: true,
            world: "MAIN", files: ["page-player.js"] });
        } catch (error) {
          await trace("player-hook-failed", { tabId: tab.id, error: scriptError(error, "Main") });
        }
        stage = "Content";
        results = await browser.scripting.executeScript({ target: { tabId: tab.id }, injectImmediately: true,
          files: ["playback.js", "content.js"] });
        state = results.find(result => result.frameId === 0)?.result;
      }
      if (state?.revision === REVISION) await protectMusicTab(tab, !!state.wanted);
      await trace(state?.revision === REVISION ? "background-wake" : "legacy-code", {
        tabId: tab.id, active: !!tab.active, discarded: !!tab.discarded,
        frozen: tab.frozen ?? null, protected: protectedTabs.has(tab.id), wanted: !!state?.wanted });
    } catch (error) {
      await trace("injection-failed", { tabId: tab.id, error: scriptError(error, stage),
        active: !!tab.active, discarded: !!tab.discarded, frozen: tab.frozen ?? null });
    }
  }));
}
function scriptError(error, stage) {
  const message = String(error?.message || "").toLowerCase();
  const reason = /permission|cannot access/.test(message) ? "AccessDenied" :
    /frame|no tab/.test(message) ? "NoFrame" :
    /context invalidated/.test(message) ? "ContextInvalidated" : "Error";
  return stage + "-" + reason;
}
async function scheduleReconnect() {
  if (browser.storage.session) {
    const saved = await browser.storage.session.get("muusyProtectedTabs");
    for (const [id, value] of Object.entries(saved.muusyProtectedTabs || {})) {
      if (typeof value === "boolean") protectedTabs.set(Number(id), value);
    }
  }
  const alarm = await browser.alarms.get("muusy-reconnect");
  if (!alarm || alarm.periodInMinutes !== 0.5) await browser.alarms.create("muusy-reconnect", { periodInMinutes: 0.5 });
  await reconnectYouTubeMusicTabs();
}
const start = () => scheduleReconnect().catch(error => trace("worker-start-failed", { error: error?.name || "Error" }));
browser.runtime.onInstalled.addListener(start);
browser.runtime.onStartup.addListener(start);
browser.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === "muusy-reconnect") reconnectYouTubeMusicTabs().catch(error => trace("worker-wake-failed", { error: error?.name || "Error" }));
});
browser.tabs.onUpdated.addListener((tabId, changeInfo, tab) => {
  if (changeInfo.url && !isMusicUrl(changeInfo.url) && protectedTabs.has(tabId)) {
    protectMusicTab(tab, false).catch(error => trace("restore-failed", { tabId, error: error?.name || "Error" }));
  }
  if (changeInfo.status === "complete" && isMusicUrl(tab.url)) {
    reconnectYouTubeMusicTabs().catch(error => trace("tab-wake-failed", { error: error?.name || "Error" }));
  }
});
browser.tabs.onRemoved.addListener((tabId) => {
  eventTabs.delete(tabId);
  protectedTabs.delete(tabId);
  if (browser.storage.session) browser.storage.session.set({ muusyProtectedTabs: Object.fromEntries(protectedTabs) })
    .catch(error => trace("restore-storage-failed", { tabId, error: error?.name || "Error" }));
});
browser.runtime.onMessage.addListener((message, sender, sendResponse) => {
  if (!message || message.revision !== REVISION || !Number.isInteger(sender.tab?.id) ||
      !isMusicUrl(sender.url || sender.tab.url)) return false;
  if (message.type === "YMDI_STATE") {
    if (!message.payload || typeof message.payload !== "object") return false;
    const wanted = message.payload.playbackDiagnostics?.wanted;
    if (typeof wanted === "boolean") protectMusicTab(sender.tab, wanted).catch(error =>
      trace("protection-failed", { tabId: sender.tab.id, error: error?.name || "Error" }));
    connectEvents(sender.tab.id);
    const { playbackDiagnostics, ...playerState } = message.payload;
    postState(playerState).then(() => {
      sendResponse({ ok: true });
    }).catch(error => sendResponse({ ok: false, error: error.name }));
  } else if (message.type === "YMDI_COMMANDS") {
    connectEvents(sender.tab.id);
    takeCommands(message.queuePage)
      .then(commands => sendResponse({ ok: true, commands, push: !!readyAt && Date.now() - readyAt < 16000 }))
      .catch(error => {
        sendResponse({ ok: false, commands: [], error: error.name });
        trace("commands-failed", { error: scriptError(error, "Commands") });
      });
  } else if (message.type === "YMDI_VOLUME") {
    const { delta, expiresAt } = message;
    if (!Number.isInteger(delta) || !delta || Math.abs(delta) > 20 || !Number.isSafeInteger(expiresAt) ||
        expiresAt <= Date.now() || expiresAt > Date.now() + 3000) return false;
    browser.scripting.executeScript({ target: { tabId: sender.tab.id }, world: "MAIN", injectImmediately: true,
      func: changeMusicVolume, args: [delta, expiresAt] })
      .then(results => {
        const value = results.find(item => item.frameId === 0)?.result;
        sendResponse(Number.isInteger(value) && value >= 0 && value <= 100 ? { ok: true, value } : { ok: false });
      }).catch(() => sendResponse({ ok: false }));
  } else if (message.type === "YMDI_PLAYER") {
    if (!["play", "pause"].includes(message.action) || !Number.isSafeInteger(message.generation)) return false;
    browser.scripting.executeScript({ target: { tabId: sender.tab.id }, world: "MAIN", injectImmediately: true,
      func: (action, generation) => window.__MUUSY_PAGE_PLAYER__?.apply(action, generation) || { applied: false },
      args: [message.action, message.generation] })
      .then(results => sendResponse({ ok: true, ...(results.find(result => result.frameId === 0)?.result || { applied: false }) }))
      .catch(error => { trace("player-api-failed", { tabId: sender.tab.id, error: scriptError(error, "Player") }); sendResponse({ ok: false, applied: false }); });
  } else return false;
  return true;
});
start();


// Executed only in the sending YouTube Music tab. Never change device or browser gain.
function changeMusicVolume(delta, expiresAt) {
  if (location.origin !== "https://music.youtube.com" || Date.now() >= expiresAt) return null;
  const player = document.querySelector("#movie_player");
  const slider = document.querySelector("ytmusic-player-bar #volume-slider");
  const valid = n => Number.isFinite(n) && n >= 0 && n <= 100;
  const clamp = n => Math.max(0, Math.min(100, Math.round(n) + delta));
  if (typeof player?.getVolume === "function" && typeof player.setVolume === "function") {
    const old = player.getVolume();
    if (!valid(old) || player.isMuted?.()) return null;
    const target = clamp(old);
    player.setVolume(target);
    const actual = player.getVolume();
    return valid(actual) && Math.abs(actual - target) < 1 ? Math.round(actual) : null;
  }
  if (!slider || slider.disabled || Number(slider.max) !== 100 || !valid(Number(slider.value))) return null;
  const target = clamp(Number(slider.value));
  slider.value = target;
  for (const type of ["input", "change"]) slider.dispatchEvent(new Event(type, { bubbles: true, composed: true }));
  return Number(slider.value) === target ? target : null;
}
