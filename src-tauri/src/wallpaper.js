// Preserve a page's own paused state when the desktop resumes.
(() => {
  const animations = new Set(),
    media = new Set(),
    frames = new Map();
  const request = window.requestAnimationFrame.bind(window),
    cancel = window.cancelAnimationFrame.bind(window);
  let serial = 0;
  const schedule = (id, cb) => {
    const token = request((time) => {
      if (!window.driftPaused) {
        frames.delete(id);
        cb(time);
      }
    });
    frames.set(id, { token, cb });
  };
  window.requestAnimationFrame = (cb) => {
    const id = ++serial;
    if (window.driftPaused) frames.set(id, { cb });
    else schedule(id, cb);
    return id;
  };
  window.cancelAnimationFrame = (id) => {
    const f = frames.get(id);
    if (f?.token !== undefined) cancel(f.token);
    frames.delete(id);
  };
  const stop = (m) => {
    if (!m.paused) {
      media.add(m);
      m.pause();
    }
  };
  document.addEventListener(
    "play",
    (e) => {
      e.target.muted = true;
      if (window.driftPaused) stop(e.target);
    },
    true,
  );
  window.__driftPause = (paused) => {
    window.driftPaused = paused;
    if (paused) {
      for (const a of document.getAnimations()) {
        if (a.playState === "running") {
          animations.add(a);
          a.pause();
        }
      }
      document.querySelectorAll("video,audio").forEach(stop);
      for (const f of frames.values()) {
        if (f.token !== undefined) cancel(f.token);
        delete f.token;
      }
    } else {
      for (const a of animations) if (a.playState === "paused") a.play();
      for (const m of media) if (m.isConnected) m.play().catch(() => {});
      animations.clear();
      media.clear();
      for (const [id, f] of frames)
        if (f.token === undefined) schedule(id, f.cb);
    }
    window.dispatchEvent(new CustomEvent("drift-pause", { detail: paused }));
  };
  document.addEventListener("DOMContentLoaded", () => {
    if (window.driftPaused) window.__driftPause(true);
  });
})();
