const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { spawnSync } = require("node:child_process");
const { test } = require("node:test");

const root = path.resolve(__dirname, "..");
const sources = ["Chrome Bridge", "Opera Bridge", "Opera GX Bridge"].map((bridge) =>
  fs.readFileSync(process.env.MUUSY_TEST_CONTENT_SOURCE || path.join(root, bridge, "content.js"), "utf8")
);
test("all browser bridges use the same content script", () => {
  for (const source of sources) assert.equal(source, sources[0]);
});

async function browserChecks() {
  const results = [];
  const fixture = document.querySelector("main");
  Object.defineProperty(document, "hidden", { configurable: true, value: true });
  let now = 10000;
  Date.now = () => now;
  const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const expect = (condition, message) => { if (!condition) throw new Error(message); };
  const check = async (name, run) => {
    fixture.replaceChildren();
    Object.defineProperty(document, "hidden", { configurable: true, value: true });
    window.__MUUSY_ISLAND_BRIDGE_LOADED__?.dispose?.();
    window.__MUUSY_PLAYBACK__?.dispose?.();
    delete window.__MUUSY_ISLAND_BRIDGE_LOADED__;
    delete window.__MUUSY_PLAYBACK__;
    now += 3000;
    window.eval(window.bridgeUnderTest);
    try { await run(); results.push({ name, ok: true }); }
    catch (error) { results.push({ name, ok: false, error: error.message }); }
  };
  function prompt(text, label = "Ja", tag = "tp-yt-paper-dialog") {
    const dialog = document.createElement(tag);
    const message = document.createElement("p");
    message.textContent = text;
    const button = document.createElement("button");
    button.textContent = label;
    let clicks = 0;
    button.addEventListener("click", () => { clicks++; });
    dialog.append(message, button);
    fixture.append(dialog);
    return { dialog, button, clicks: () => clicks };
  }
  const confirm = () => window.promptTest.confirmContinueWatchingPrompt();
  function media() {
    const video = document.createElement("video");
    let paused = true;
    let ended = false;
    let source = "https://example.invalid/current-track";
    let failure = "";
    let calls = 0;
    let pauseCalls = 0;
    let readyState = 4;
    Object.defineProperties(video, {
      paused: { get: () => paused },
      ended: { get: () => ended },
      readyState: { get: () => readyState },
      currentSrc: { get: () => source }
    });
    video.play = async () => {
      calls++;
      if (failure) throw new DOMException("test playback failure", failure);
      paused = false;
    };
    video.pause = () => { pauseCalls++; paused = true; video.dispatchEvent(new Event("pause")); };
    fixture.append(video);
    return { video, calls: () => calls, paused: () => paused, pauseCalls: () => pauseCalls,
      setReady: (value) => { readyState = value; },
      setPaused: (value) => { paused = value; }, setEnded: (value) => { ended = value; },
      setSource: (value) => { source = value; }, setFailure: (value) => { failure = value; } };
  }
  const settle = async () => { for (let i = 0; i < 12; i++) await Promise.resolve(); };
  for (const [text, label] of [
    ["Video angehalten. Wiedergabe fortsetzen?", "Ja"],
    ["Video paused. Continue watching?", "Yes"],
    ["Musik angehalten. Weiter abspielen?", "OK"],
    ["Wiedergabe pausiert. Wiedergabe fortsetzen?", "Okay"],
    ["Music paused. Continue listening?", "Continue"],
    ["Playback paused. Continue playing?", "OK"]
  ]) {
    await check(`${text} / ${label}`, () => {
      const item = prompt(text, label);
      confirm();
      expect(item.clicks() === 1, "confirmation was not clicked");
    });
  }
  await check("reused dialogs are confirmed on subsequent appearances", () => {
    const item = prompt("Video angehalten. Wiedergabe fortsetzen?");
    confirm();
    item.dialog.hidden = true;
    confirm();
    now += 3000;
    item.dialog.hidden = false;
    confirm();
    expect(item.clicks() === 2, "reused dialog was permanently skipped");
  });
  await check("duplicate scans are limited, failed confirmations can retry", () => {
    const item = prompt("Video angehalten. Wiedergabe fortsetzen?");
    confirm(); confirm();
    expect(item.clicks() === 1, "duplicate scan clicked twice");
    now += 3000;
    confirm();
    expect(item.clicks() === 2, "still-visible prompt cannot retry");
  });
  await check("nested dialog renderers only click once", () => {
    const item = prompt("Video paused. Continue watching?", "Yes", "yt-confirm-dialog-renderer");
    const outer = document.createElement("tp-yt-paper-dialog");
    item.dialog.before(outer);
    outer.append(item.dialog);
    confirm(); confirm();
    expect(item.clicks() === 1, "nested renderer caused duplicate clicks");
  });
  await check("button accessible labels are supported", () => {
    const item = prompt("Musik angehalten. Weiter abspielen?", "");
    item.button.setAttribute("aria-label", "OK");
    confirm();
    expect(item.clicks() === 1, "accessible confirmation label ignored");
  });
  for (const reason of ["hidden", "aria-hidden", "disabled", "aria-disabled", "cancel"]) {
    await check(`${reason} controls are left alone`, () => {
      const item = prompt("Video paused. Continue watching?", "Yes");
      if (reason === "hidden") item.dialog.hidden = true;
      if (reason === "aria-hidden") fixture.setAttribute("aria-hidden", "true");
      if (reason === "disabled") item.button.disabled = true;
      if (reason === "aria-disabled") item.button.setAttribute("aria-disabled", "true");
      if (reason === "cancel") item.button.textContent = "No";
      try { confirm(); expect(item.clicks() === 0, "ineligible control clicked"); }
      finally { fixture.removeAttribute("aria-hidden"); }
    });
  }
  await check("unrelated confirmation dialogs are left alone", () => {
    const item = prompt("Playlist löschen?", "OK");
    confirm();
    expect(item.clicks() === 0, "unrelated dialog confirmed");
  });
  await check("popup containers cannot combine different dialogs", () => {
    const popup = document.createElement("ytmusic-popup-container");
    fixture.append(popup);
    const unrelated = prompt("Playlist löschen?", "Yes");
    const paused = prompt("Video paused. Continue watching?", "No");
    popup.append(unrelated.dialog, paused.dialog);
    confirm();
    expect(unrelated.clicks() === 0 && paused.clicks() === 0, "wrong dialog was confirmed");
  });
  await check("dismissing the inactivity dialog also resumes the same media", async () => {
    const player = media();
    const item = prompt("Video paused. Continue watching?", "Yes");
    item.button.addEventListener("click", () => { item.dialog.hidden = true; });
    confirm();
    await settle();
    expect(item.clicks() === 1 && player.calls() === 1 && !player.paused(), "dialog disappeared but music remained paused");
  });
  await check("resume waits for the confirmed dialog to close", async () => {
    const player = media();
    const item = prompt("Video paused. Continue watching?", "Yes");
    confirm(); await settle();
    expect(player.calls() === 0, "media resumed before the dialog closed");
    item.dialog.hidden = true;
    confirm(); await settle();
    expect(player.calls() === 1 && !player.paused(), "media did not resume after the dialog closed");
  });
  await check("manual pauses without an inactivity dialog are preserved", async () => {
    const player = media();
    confirm(); await settle();
    expect(player.calls() === 0 && player.paused(), "a manual pause was overridden");
  });
  await check("a dismissed renderer inside a still-visible container resumes", async () => {
    const player = media();
    const item = prompt("Video paused. Continue watching?", "Yes");
    item.button.addEventListener("click", () => { item.button.hidden = true; });
    confirm(); await settle();
    expect(player.calls() === 1 && !player.paused(), "visible container prevented playback after dismissal");
  });
  await check("YouTube's own successful resume is never toggled back to pause", async () => {
    const player = media();
    const bar = document.createElement("ytmusic-player-bar");
    const button = document.createElement("button");
    button.id = "play-pause-button";
    let toggles = 0;
    button.addEventListener("click", () => { toggles++; player.setPaused(!player.paused()); });
    bar.append(button); fixture.append(bar);
    const item = prompt("Video paused. Continue watching?", "Yes");
    item.button.addEventListener("click", () => { item.dialog.hidden = true; player.setPaused(false); });
    confirm(); await settle();
    expect(toggles === 0 && !player.paused(), "successful YouTube resume was toggled back to pause");
  });
  for (const change of ["removed", "ended"]) {
    await check(`pending resume stops when the media is ${change}`, async () => {
      const player = media();
      const item = prompt("Video paused. Continue watching?", "Yes");
      item.button.addEventListener("click", () => { item.dialog.hidden = true; });
      confirm();
      if (change === "removed") player.video.remove();
      if (change === "source") player.setSource("https://example.invalid/different-track");
      if (change === "ended") player.setEnded(true);
      if (change === "expired") now += 91000;
      await settle(); confirm(); await settle();
      expect(player.calls() === 0, "stale resume affected a different or finished session");
    });
  }
  await check("an explicit dock pause cancels pending auto-resume", async () => {
    const player = media();
    const bar = document.createElement("ytmusic-player-bar");
    const button = document.createElement("button");
    button.id = "play-pause-button";
    button.addEventListener("click", () => { player.setPaused(true); });
    bar.append(button); fixture.append(bar);
    const item = prompt("Video paused. Continue watching?", "Yes");
    item.button.addEventListener("click", () => { item.dialog.hidden = true; player.setPaused(false); });
    confirm();
    await window.promptTest.executeCommand({ action: "play" });
    await settle(); confirm(); await settle();
    expect(player.calls() === 0 && player.paused(), "dock pause was overridden");
  });
  await check("transient playback failures retry on the background extension wake", async () => {
    const player = media();
    player.setFailure("AbortError");
    const item = prompt("Video paused. Continue watching?", "Yes");
    item.button.addEventListener("click", () => { item.dialog.hidden = true; });
    confirm(); await settle();
    expect(player.calls() === 1 && player.paused(), "failed play was not handled");
    now += 30000;
    player.setFailure("");
    const originalTimeout = window.setTimeout;
    window.setTimeout = () => 1;
    try { window.eval(window.bridgeUnderTest); await settle(); }
    finally { window.setTimeout = originalTimeout; }
    expect(player.calls() === 2 && !player.paused(), "background extension wake did not retry playback");
  });
  await check("persistent playback failures have a bounded retry count", async () => {
    const player = media();
    player.setFailure("AbortError");
    const item = prompt("Video paused. Continue watching?", "Yes");
    item.button.addEventListener("click", () => { item.dialog.hidden = true; });
    confirm(); await settle();
    for (let attempt = 0; attempt < 5; attempt++) { now += 3000; confirm(); await settle(); }
    expect(player.calls() === 3, "playback retry loop did not stop after three attempts");
  });
  for (const input of ["pointerdown", "Space", "KeyK", "MediaPause"]) {
    await check(`${input} manual pause cancels pending resume`, async () => {
      const player = media();
      const bar = document.createElement("ytmusic-player-bar");
      const button = document.createElement("button");
      button.id = "play-pause-button";
      bar.append(button); fixture.append(bar);
      const item = prompt("Video paused. Continue watching?", "Yes");
      item.button.addEventListener("click", () => { item.dialog.hidden = true; });
      confirm();
      player.setPaused(false);
      window.promptTest.cancelContinuePlaybackOnInput({ isTrusted: true,
        type: input === "pointerdown" ? input : "keydown", code: input,
        target: button, composedPath: () => [button, bar] });
      player.setPaused(true);
      await settle(); confirm(); await settle();
      expect(player.calls() === 0 && player.paused(), "manual playback input was overridden");
    });
  }
  await check("autoplay rejection stops retrying", async () => {
    const player = media();
    player.setFailure("NotAllowedError");
    const item = prompt("Video paused. Continue watching?", "Yes");
    item.button.addEventListener("click", () => { item.dialog.hidden = true; });
    confirm(); await settle();
    now += 3000; confirm(); await settle();
    expect(player.calls() === 1 && player.paused(), "browser autoplay rejection was ignored or retried forever");
  });
  await check("an existing dialog opening via attributes is detected", async () => {
    const item = prompt("Video paused. Continue watching?", "Yes");
    item.dialog.hidden = true;
    window.promptTest.ensureContinueWatchingObserver();
    await delay(180);
    item.dialog.hidden = false;
    await delay(180);
    expect(item.clicks() === 1, "attribute-only opening was missed");
  });
  await check("continuous page updates cannot postpone confirmation forever", async () => {
    window.promptTest.ensureContinueWatchingObserver();
    const item = prompt("Video paused. Continue watching?", "Yes");
    const ticker = document.createElement("span");
    fixture.append(ticker);
    let updates = 0;
    const timer = setInterval(() => { ticker.textContent = String(++updates); }, 25);
    try { await delay(200); expect(item.clicks() === 1, "page updates starved the confirmation timer"); }
    finally { clearInterval(timer); }
  });
  await check("dialog changes are handled even when background timers cannot run", async () => {
    window.promptTest.ensureContinueWatchingObserver();
    const item = prompt("Video paused. Continue watching?", "Yes");
    item.dialog.hidden = true;
    await Promise.resolve();
    const originalTimeout = window.setTimeout;
    window.setTimeout = () => 1;
    try {
      item.dialog.hidden = false;
      await Promise.resolve();
      expect(item.clicks() === 1, "confirmation depends on a background timer");
    } finally { window.setTimeout = originalTimeout; }
  });
  await check("an unexpected background pause resumes without any dialog", async () => {
    const player = media();
    player.setPaused(false);
    player.video.dispatchEvent(new Event("playing"));
    player.setPaused(true);
    player.video.dispatchEvent(new Event("pause"));
    await settle();
    expect(!player.paused() && player.calls() === 1, "background pause without a dialog was not repaired");
  });
  await check("source replacement preserves a running playback session", async () => {
    const player = media();
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    player.setSource("https://example.invalid/next-track"); player.setPaused(true);
    player.video.dispatchEvent(new Event("loadedmetadata"));
    await settle();
    expect(!player.paused() && player.calls() === 1, "new media source lost playback intent");
  });
  await check("a long background session does not expire playback intent", async () => {
    const player = media();
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    now += 3600000;
    player.setPaused(true);
    window.__MUUSY_ISLAND_BRIDGE_LOADED__.checkPlayback();
    await settle();
    expect(!player.paused(), "long-running background session lost its playback intent");
  });
  await check("hardware/media-session pause remains paused", async () => {
    const player = media();
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    document.dispatchEvent(new CustomEvent("muusy-media-intent", { detail: "pause" }));
    player.setPaused(true); player.video.dispatchEvent(new Event("pause"));
    now += 30000; confirm(); await settle();
    expect(player.paused() && player.calls() === 0, "hardware pause was overridden");
  });
  await check("automatic recovery never clicks Next at a natural track end", async () => {
    const player = media();
    const bar = document.createElement("ytmusic-player-bar");
    const next = document.createElement("button"); next.className = "next-button";
    let nextClicks = 0;
    next.addEventListener("click", () => { nextClicks++; });
    bar.append(next); fixture.append(bar);
    const queue = document.createElement("ytmusic-player-queue");
    queue.innerHTML = '<ytmusic-playlist-panel-video-renderer selected><yt-formatted-string class="song-title">Current</yt-formatted-string></ytmusic-playlist-panel-video-renderer><ytmusic-playlist-panel-video-renderer><yt-formatted-string class="song-title">Next</yt-formatted-string></ytmusic-playlist-panel-video-renderer>';
    fixture.append(queue);
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    player.setEnded(true); player.setPaused(true); player.video.dispatchEvent(new Event("ended"));
    await settle(); now += 30000; confirm(); await settle();
    expect(nextClicks === 0 && player.calls() === 0, "recovery issued an extra Next alongside YouTube's queue");
  });
  await check("a visible natural track end does not become a manual pause", async () => {
    Object.defineProperty(document, "hidden", { configurable: true, value: false });
    const player = media();
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    player.setEnded(true); player.setPaused(true); player.video.dispatchEvent(new Event("pause"));
    player.video.dispatchEvent(new Event("ended"));
    player.setEnded(false); player.setSource("https://example.invalid/successor");
    player.video.dispatchEvent(new Event("loadedmetadata"));
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    await settle();
    expect(window.__MUUSY_PLAYBACK__.wanted && !window.__MUUSY_PLAYBACK__.manuallyPaused,
      "a natural end disabled wanted playback");
    expect(!player.paused() && player.pauseCalls() === 0, "extension paused YouTube's next song");
  });
  await check("an automatic loading pause in a visible tab is not a user command", async () => {
    Object.defineProperty(document, "hidden", { configurable: true, value: false });
    const player = media();
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    player.setReady(0); player.setPaused(true); player.video.dispatchEvent(new Event("pause"));
    player.setReady(4); player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    expect(player.pauseCalls() === 0 && window.__MUUSY_PLAYBACK__.wanted,
      "extension stopped a healthy automatic transition");
  });
  await check("normal buffering never triggers a play request while media is already playing", async () => {
    const player = media();
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    now += 12000;
    player.video.dispatchEvent(new Event("waiting")); await settle();
    expect(player.calls() === 0, "buffering was treated as a playback pause");
  });
  await check("source loading is allowed to finish before recovery", async () => {
    const player = media();
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    player.setSource("https://example.invalid/loading"); player.setReady(0); player.setPaused(true);
    player.video.dispatchEvent(new Event("pause")); await settle();
    expect(player.calls() === 0, "recovery interrupted loading before metadata existed");
    player.setReady(1); player.video.dispatchEvent(new Event("loadedmetadata")); await settle();
    expect(player.calls() === 1 && !player.paused(), "ready media did not recover");
  });
  await check("a transient failure can recover after a bounded retry cooldown", async () => {
    const player = media();
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    player.setFailure("AbortError"); player.setPaused(true); player.video.dispatchEvent(new Event("pause"));
    await settle();
    for (let attempt = 0; attempt < 3; attempt++) { now += 3000; confirm(); await settle(); }
    expect(player.calls() === 3, "retry burst was not bounded");
    player.setFailure(""); now += 60000; confirm(); await settle();
    expect(!player.paused() && player.calls() === 4, "temporary failure permanently disabled recovery");
  });
  await check("a manual pause persists across media replacement", async () => {
    const player = media();
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    document.dispatchEvent(new CustomEvent("muusy-media-intent", { detail: "pause" }));
    player.setSource("https://example.invalid/reloaded-track"); player.setPaused(true);
    player.video.dispatchEvent(new Event("loadedmetadata")); await settle();
    expect(player.paused() && player.calls() === 0, "source replacement overrode a manual pause");
  });
  await check("manual pause survives a tab switch even while browser user activation remains active", async () => {
    const player = media();
    player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    document.dispatchEvent(new CustomEvent("muusy-media-intent", { detail: "pause" }));
    player.setPaused(true); player.video.dispatchEvent(new Event("pause"));
    Object.defineProperty(navigator, "userActivation", { configurable: true, value: { isActive: true } });
    try {
      document.dispatchEvent(new Event("visibilitychange"));
      player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
      await settle();
      expect(player.paused() && !window.__MUUSY_PLAYBACK__.wanted && window.__MUUSY_PLAYBACK__.manuallyPaused,
        "recent unrelated user activation cleared the deliberate pause");
    } finally { delete navigator.userActivation; }
  });
  await check("explicit Play after a manual pause is still allowed in the background", async () => {
    const player = media();
    document.dispatchEvent(new CustomEvent("muusy-media-intent", { detail: "pause" }));
    document.dispatchEvent(new CustomEvent("muusy-media-intent", { detail: "play" }));
    player.setPaused(false); player.video.dispatchEvent(new Event("playing")); await settle();
    expect(!player.paused() && window.__MUUSY_PLAYBACK__.wanted, "a fresh explicit Play remained blocked");
  });
  await check("dock play and pause control the hidden video even when player buttons are disabled", async () => {
    const player = media();
    const bar = document.createElement("ytmusic-player-bar");
    const button = document.createElement("button"); button.id = "play-pause-button"; button.disabled = true;
    let clicks = 0; button.addEventListener("click", () => { clicks++; });
    bar.append(button); fixture.append(bar);
    const timeout = window.setTimeout; window.setTimeout = (callback) => { callback(); return 1; };
    try {
      player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
      const paused = await window.promptTest.executeCommand({ action: "play" });
      expect(paused && player.paused() && !window.__MUUSY_PLAYBACK__.wanted, "dock Pause relied on the inactive UI button");
      const played = await window.promptTest.executeCommand({ action: "play" });
      expect(played && !player.paused() && window.__MUUSY_PLAYBACK__.wanted, "dock Play could not resume the hidden video");
      expect(clicks === 0, "a direct media action also clicked the toggle");
    } finally { window.setTimeout = timeout; }
  });
  await check("manual pause controls inside a shadow root are recognized", async () => {
    const player = media(); player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
    const bar = document.createElement("ytmusic-player-bar");
    const shadow = bar.attachShadow({ mode: "open" });
    const button = document.createElement("button"); button.id = "play-pause-button";
    shadow.append(button); fixture.append(bar);
    window.promptTest.cancelContinuePlaybackOnInput({ isTrusted: true, type: "pointerdown", composedPath: () => [button, shadow, bar, document] });
    player.setPaused(true); player.video.dispatchEvent(new Event("pause")); await settle();
    expect(player.paused() && window.__MUUSY_PLAYBACK__.manuallyPaused, "shadow-root manual pause was treated as automatic");
  });
  if (window.__MUUSY_PLAYBACK__.revision.startsWith("firefox-")) {
    await check("a visible settled pause survives hiding even without a recognized button", async () => {
      Object.defineProperty(document, "hidden", { configurable: true, value: false });
      const player = media(); player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
      player.setPaused(true); player.video.dispatchEvent(new Event("pause"));
      Object.defineProperty(document, "hidden", { configurable: true, value: true });
      document.dispatchEvent(new Event("visibilitychange")); await settle();
      expect(player.paused() && player.calls() === 0 && window.__MUUSY_PLAYBACK__.manuallyPaused,
        "an unrecognized visible pause was resumed on tab hide");
    });
    await check("tab hide preserves a settled pause before its media event arrives", async () => {
      Object.defineProperty(document, "hidden", { configurable: true, value: false });
      const player = media(); player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
      player.setPaused(true);
      Object.defineProperty(document, "hidden", { configurable: true, value: true });
      document.dispatchEvent(new Event("visibilitychange"));
      player.video.dispatchEvent(new Event("pause")); await settle();
      expect(player.paused() && player.calls() === 0 && window.__MUUSY_PLAYBACK__.manuallyPaused,
        "tab hide raced ahead of the pause event and resumed playback");
    });
    await check("a pause at the duration boundary does not stop the next title", async () => {
      Object.defineProperty(document, "hidden", { configurable: true, value: false });
      const player = media();
      Object.defineProperty(player.video, "duration", { value: 180 }); player.video.currentTime = 180;
      player.setPaused(false); player.video.dispatchEvent(new Event("playing"));
      player.setPaused(true); player.video.dispatchEvent(new Event("pause"));
      player.setSource("https://example.invalid/next-title"); player.video.currentTime = 0;
      player.video.dispatchEvent(new Event("loadedmetadata"));
      player.setPaused(false); player.video.dispatchEvent(new Event("playing")); await settle();
      expect(!player.paused() && !window.__MUUSY_PLAYBACK__.manuallyPaused,
        "pause before ended at the duration boundary blocked the next title");
    });
  }
  await check("visible browser play after pause is not cancelled by bridge", async () => {
    Object.defineProperty(document,"hidden",{configurable:true,value:false});
    const p=media(); p.setPaused(false); p.video.dispatchEvent(new Event("playing"));
    p.video.pause();
    p.setPaused(false); p.video.dispatchEvent(new Event("play")); p.video.dispatchEvent(new Event("playing"));
    expect(!p.paused() && window.__MUUSY_PLAYBACK__.wanted, "browser play was paused again");
  });
  function makeQueue(n=5){
    const q=document.createElement("ytmusic-player-queue");
    for(let i=0;i<n;i++){
      const row=document.createElement("ytmusic-player-queue-item");
      row.innerHTML='<button id="play-button"></button><span class="song-title">Song '+i+'</span><span class="byline">Artist</span>';
      row.setAttribute('video-id','vid'+i);if(!i)row.setAttribute('selected','');q.append(row);
    }
    fixture.append(q);return q;
  }
  for(const slot of [0,1,2]){
    await check("queue fallback selects and starts slot "+slot,async()=>{
      const p=media(), q=makeQueue(), row=q.children[slot+1];
      let activated=0;
      row.querySelector(".song-title").addEventListener("click",()=>{
        activated++;q.firstChild.removeAttribute("selected");row.setAttribute("selected","");
        p.setPaused(false);p.video.dispatchEvent(new Event("playing"));
      });
      const {queueToken}=window.promptTest.getQueue()[slot];
      const ok=await window.promptTest.executeCommand({action:"queue",queueToken,expiresAt:Date.now()+20000});
      expect(ok&&activated===1&&!p.paused()&&row.hasAttribute("selected"),"inert button reported success");
    });
  }
  await check("removed queue row never plays its replacement",async()=>{
    media();const q=makeQueue(),{queueToken}=window.promptTest.getQueue()[1];
    let clicks=0;q.onclick=()=>clicks++;q.children[2].remove();
    const ok=await window.promptTest.executeCommand({action:"queue",queueToken,expiresAt:Date.now()+20000});
    expect(!ok&&!clicks,"replacement received click");
  });
  await check("queue changes, reordering and container replacement invalidate preview",async()=>{
    const q=makeQueue();const api=window.promptTest;api.ensureQueueObserver();
    const token=api.getQueue()[0].queueToken;
    q.children[1].querySelector(".song-title").textContent="Edited";await Promise.resolve();
    expect(api.getQueue()[0].title==="Edited","stale title");
    q.append(q.children[1]);await Promise.resolve();expect(api.getQueue()[0].queueToken!==token,"stale order");
    q.remove();makeQueue();api.ensureQueueObserver();expect(api.getQueue()[0].title==="Song 1","stale root");
  });

  await check("delayed queue transition triggers no second click",async()=>{
    const p=media(), q=makeQueue(), row=q.children[2];
    let clicks=0;
    row.onclick=()=>{clicks++;window.setTimeout(()=>{q.firstChild.removeAttribute("selected");row.setAttribute("selected","");p.setPaused(false);},275)};
    const {queueToken}=window.promptTest.getQueue()[1];
    const ok=await window.promptTest.executeCommand({action:"queue",queueToken,expiresAt:Date.now()+20000});
    expect(ok&&clicks===1,"slow transition clicked twice");
  });
  await check("queue selection with no effect returns failure",async()=>{
    media();makeQueue();const {queueToken}=window.promptTest.getQueue()[1];
    expect(!await window.promptTest.executeCommand({action:"queue",queueToken,expiresAt:Date.now()+20000}),"false success");
  });
  await check("new dialog nested in an inserted container is detected immediately",async()=>{
    window.promptTest.ensureContinueWatchingObserver();
    const box=document.createElement("section");
    const item=prompt("Video paused. Continue watching?", "Yes");
    box.append(item.dialog);fixture.append(box);
    await Promise.resolve();
    expect(item.clicks()===1,"missed nested confirmation");
  });
  await check("ancestor visibility change wakes a dialog without a timer",async()=>{
    const box=document.createElement("div");box.hidden=true;
    const item=prompt("Video paused. Continue watching?", "Yes");
    box.append(item.dialog);fixture.append(box);window.promptTest.ensureContinueWatchingObserver();
    await Promise.resolve();expect(item.clicks()===0,"hidden ancestor ignored");
    box.hidden=false;await Promise.resolve();expect(item.clicks()===1,"ancestor visibility missed");
  });
  await check("adding the dialog role to an existing container wakes confirmation",async()=>{
    const item=prompt("Video paused. Continue watching?", "Yes","section");
    window.promptTest.ensureContinueWatchingObserver();
    item.dialog.setAttribute("role","dialog");await Promise.resolve();
    expect(item.clicks()===1,"role change missed");
  });
  document.querySelector("pre").textContent = JSON.stringify(results);
}

const edge = process.env.MUUSY_TEST_BROWSER || "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
assert.ok(fs.existsSync(edge), "Set MUUSY_TEST_BROWSER to an installed Chromium browser");
const workRoot = path.resolve(process.env.MUUSY_TEST_WORK_DIR || path.join(process.cwd(), "work"));
fs.mkdirSync(workRoot, { recursive: true });
const scratch = fs.mkdtempSync(path.join(workRoot, "muusy-dialog-test-"));
try {
  const boundary = sources[0].indexOf('  if (document.readyState === "loading")');
  assert.ok(boundary > 0, "continue prompt helper section was not found");
  const helpers = fs.readFileSync(process.env.MUUSY_TEST_PLAYBACK_SOURCE || path.join(root, "Opera GX Bridge/playback.js"), "utf8") + "\n" + sources[0].slice(0, boundary) +
    "window.promptTest = { getQueue, ensureQueueObserver, confirmContinueWatchingPrompt, ensureContinueWatchingObserver, executeCommand, cancelContinuePlaybackOnInput }; })();";
  const encodedHelpers = JSON.stringify(helpers).replace(/</g, "\\u003c");
  const html = path.join(scratch, "test.html");
  fs.writeFileSync(html, `<!doctype html><meta charset="utf-8"><style>
    tp-yt-paper-dialog, yt-confirm-dialog-renderer, ytmusic-popup-container { display: block; }
    [hidden] { display: none !important; }</style><main></main><pre id="results"></pre>
    <script>window.bridgeUnderTest = ${encodedHelpers}; window.eval(window.bridgeUnderTest); (${browserChecks.toString()})();</script>`);
  const run = spawnSync(edge, ["--headless", "--disable-gpu", "--no-first-run",
    `--user-data-dir=${path.join(scratch, "profile")}`, "--dump-dom", "--virtual-time-budget=13000",
    new URL(`file:///${html.replace(/\\/g, "/")}`).href],
  { encoding: "utf8", windowsHide: true, timeout: 30000, maxBuffer: 2 * 1024 * 1024 });
  assert.equal(run.status, 0, run.error?.message || run.stderr);
  const match = run.stdout.match(/<pre id="results">([^<]+)<\/pre>/);
  assert.ok(match, `Browser did not report results: ${run.stdout.slice(-1500)}`);
  for (const result of JSON.parse(match[1].replace(/&quot;/g, '"').replace(/&amp;/g, "&"))) {
    test(result.name, () => assert.ok(result.ok, result.error));
  }
} finally {
  assert.equal(path.dirname(path.resolve(scratch)), workRoot);
  assert.ok(path.basename(scratch).startsWith("muusy-dialog-test-"));
  fs.rmSync(scratch, { recursive: true, force: true });
}
