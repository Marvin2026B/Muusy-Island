(function () {
  "use strict";
  const REVISION = "firefox-v8";
  const previous = window.__MUUSY_PAGE_PLAYER__;
  if (previous?.revision === REVISION) return;
  previous?.dispose?.();
  let wanted = false;
  let generation = 0;
  const updateIntent = (event) => {
    try {
      const state = JSON.parse(event.detail);
      if (typeof state.wanted === "boolean" && Number.isSafeInteger(state.generation)) {
        wanted = state.wanted; generation = state.generation;
      }
    } catch { /* Ignore malformed messages from the page. */ }
  };
  document.addEventListener("muusy-playback-state", updateIntent);
  const session = navigator.mediaSession;
  const originalSetActionHandler = session?.setActionHandler;
  let wrappedSetActionHandler;
  if (session?.setActionHandler) {
    const setActionHandler = session.setActionHandler.bind(session);
    wrappedSetActionHandler = session.setActionHandler = function (action, handler) {
      const tracked = ["play", "pause", "stop", "nexttrack", "previoustrack"].includes(action);
      return setActionHandler(action, tracked && typeof handler === "function" ? function (details) {
        document.dispatchEvent(new CustomEvent("muusy-media-intent", { detail: action }));
        return handler.call(this, details);
      } : handler);
    };
  }
  window.__MUUSY_PAGE_PLAYER__ = {
    revision: REVISION,
    apply(action, token) {
      if (!["play", "pause"].includes(action) || wanted !== (action === "play") || token !== generation) {
        return { applied: false, error: "Cancelled" };
      }
      const video = document.querySelector("video");
      if (!video || (action === "play" && (video.ended || video.seeking || video.readyState === 0))) {
        return { applied: false, error: "Cancelled" };
      }
      if (video.paused === (action === "pause")) return { applied: true };
      const player = document.querySelector("#movie_player");
      const method = action === "play" ? "playVideo" : "pauseVideo";
      if (typeof player?.[method] !== "function") return { applied: false };
      try {
        player[method]();
        return { applied: true };
      } catch (error) {
        return { applied: false, error: error?.name || "PlayerError" };
      }
    },
    dispose() {
      document.removeEventListener("muusy-playback-state", updateIntent);
      if (session?.setActionHandler === wrappedSetActionHandler) session.setActionHandler = originalSetActionHandler;
    }
  };
})();
