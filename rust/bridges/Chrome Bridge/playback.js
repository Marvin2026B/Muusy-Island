(function () {
  "use strict";
  const REVISION = "background-v10";
  const previous = window.__MUUSY_PLAYBACK__;
  if (previous?.revision === REVISION) return previous.check();
  previous?.dispose?.();

  const videoNow = () => document.querySelector("video");
  let wanted = !!videoNow() && !videoNow().paused && !videoNow().ended;
  let manuallyPaused = false;
  let generation = 0;
  let sequence = 0;
  let lastEvent = "loaded";
  let lastError = "";
  let attempts = 0;
  let lastAttempt = -Infinity;
  let inFlight = false;
  let inFlightAt = 0;
  let observedVideo = null;
  let observedSource = "";
  let progress = 0;
  let adapter = null;
  const listeners = [];
  const record = (event, error = "") => { lastEvent = event; lastError = error; sequence++; };

  function syncPageIntent() {
    document.dispatchEvent(new CustomEvent("muusy-playback-state", {
      detail: JSON.stringify({ wanted, generation })
    }));
  }

  function intent(value, reason) {
    wanted = !!value;
    manuallyPaused = !wanted;
    generation++;
    attempts = 0;
    lastAttempt = -Infinity;
    inFlight = false;
    record(reason);
    syncPageIntent();
    return generation;
  }

  function snapshot() {
    const video = videoNow();
    return { revision: REVISION, sequence, event: lastEvent, error: lastError,
      wanted, visibility: document.hidden ? "hidden" : "visible", paused: video?.paused ?? true,
      ended: video?.ended ?? false, readyState: video?.readyState ?? 0,
      networkState: video?.networkState ?? 0, current: video?.currentTime || 0,
      duration: Number.isFinite(video?.duration) ? video.duration : 0, attempts };
  }

  async function recover(video) {
    const token = generation;
    inFlight = true;
    inFlightAt = lastAttempt = Date.now();
    attempts++;
    record("resume-requested");
    try {
      const response = await adapter.request("play", token);
      if (!wanted || token !== generation || videoNow() !== video) return;
      if (!video.paused || video.ended || video.seeking || video.readyState === 0) return;
      if (response?.error === "Cancelled") return;
      if (response?.error) throw new DOMException("Player request failed", response.error);
      if (!response?.applied) await video.play();
      // A request being accepted does not prove that audio progressed.
    } catch (error) {
      if (token !== generation) return;
      record("resume-failed", error?.name || "UnknownError");
      if (lastError === "NotAllowedError" || lastError === "NotSupportedError") attempts = 3;
    } finally {
      if (token === generation) inFlight = false;
    }
  }

  function check() {
    const video = videoNow();
    if (!video) return snapshot();
    const source = video.currentSrc || video.src || "";
    if (video !== observedVideo || source !== observedSource) {
      observedVideo = video; observedSource = source;
      generation++; attempts = 0; lastAttempt = -Infinity; inFlight = false;
      progress = video.currentTime || 0;
      record("media-changed"); syncPageIntent();
    }
    if (Math.abs((video.currentTime || 0) - progress) > 0.05) {
      progress = video.currentTime || 0;
      attempts = 0;
    }
    if (!adapter || !wanted || (!document.hidden && !adapter.hasConfirmedPrompt())) return snapshot();
    if (inFlight && Date.now() - inFlightAt < 10000) return snapshot();
    if (Date.now() - lastAttempt < 2000 || video.error) return snapshot();
    if (attempts >= 3) {
      if (Date.now() - lastAttempt < 30000) return snapshot();
      attempts = 0;
    }
    if (adapter.promptOpen()) return snapshot();
    // YouTube owns track advancement; buffering and loading are not pause commands.
    if (video.paused && !video.ended && !video.seeking && video.readyState > 0) recover(video);
    return snapshot();
  }

  function preserveVisiblePause() {
    const video = videoNow();
    if (!wanted || manuallyPaused || !video?.paused || video.ended || video.seeking || video.readyState < 2) return;
    if (video !== observedVideo || (video.currentSrc || video.src || "") !== observedSource) return;
    // Some players dispatch pause before ended at the duration boundary.
    if (Number.isFinite(video.duration) && video.duration > 0 && video.currentTime >= video.duration - 0.5) return;
    if (adapter?.hasConfirmedPrompt()) return;
    // A visible, loaded pause wins even when the page changed its controls.
    intent(false, "visible-pause-preserved");
  }

  function mediaEvent(event) {
    if (event.target !== videoNow()) return;
    // A real start in the foreground can come from the song list, keyboard or native controls.
    // Keep rejecting stale background resumes after a deliberate pause.
    if (event.type === "play" && !document.hidden && manuallyPaused && !event.target.paused) {
      intent(true, "foreground-play");
    }
    if (event.type === "pause" && !document.hidden) preserveVisiblePause();
    if (event.type === "playing") {
      if (manuallyPaused) {
        event.target.pause();
        record("manual-pause-preserved"); syncPageIntent();
        return;
      }
      wanted = true;
      attempts = 0;
      progress = event.target.currentTime || 0;
      record("playing"); syncPageIntent();
    } else if (event.type !== "timeupdate") record(event.type);
    check();
  }

  function listen(type, callback) {
    document.addEventListener(type, callback, true);
    listeners.push(() => document.removeEventListener(type, callback, true));
  }
  for (const type of ["play", "playing", "pause", "ended", "loadedmetadata", "canplay", "waiting", "stalled", "timeupdate"]) {
    listen(type, mediaEvent);
  }
  listen("muusy-media-intent", (event) => {
    if (!["play", "pause", "stop", "nexttrack", "previoustrack"].includes(event.detail)) return;
    intent(event.detail !== "pause" && event.detail !== "stop", "media-" + event.detail);
  });
  listen("muusy-playback-error", (event) => {
    try {
      const error = JSON.parse(event.detail);
      if (error.generation !== generation) return;
      record("resume-failed", String(error.error || "UnknownError").slice(0, 64));
      if (lastError === "NotAllowedError" || lastError === "NotSupportedError") attempts = 3;
    } catch { record("invalid-player-error"); }
  });
  listen("freeze", () => record("freeze"));
  listen("resume", () => { record("unfreeze"); check(); });
  listen("visibilitychange", () => {
    // The media pause event can be queued behind the tab visibility change.
    if (document.hidden) preserveVisiblePause();
    record(document.hidden ? "hidden" : "visible"); check();
  });
  window.__MUUSY_PLAYBACK__ = { revision: REVISION, intent, check, snapshot,
    get generation() { return generation; }, get wanted() { return wanted; }, get manuallyPaused() { return manuallyPaused; },
    configure(value) { adapter = value; syncPageIntent(); return check(); },
    dispose() { generation++; wanted = false; for (const remove of listeners) remove(); } };
  return snapshot();
})();
