// Runs in the overlay page (never in the game). It exposes media controls to
// the native app and reports Interact-mode gestures back over window.ipc.
(() => {
  if (window.__glasstab) return;

  const SEEK_SECONDS = 10;
  const ACTIVITY_REPORT_MS = 1000;
  const KEY_CODES = { ArrowDown: 40, ArrowUp: 38 };

  let volume = 0.5;
  let interact = false;
  let lastActivityReport = 0;
  let outline = null;

  const post = (message) => window.ipc.postMessage(message);

  const area = (el) => {
    const r = el.getBoundingClientRect();
    return Math.max(0, r.width) * Math.max(0, r.height);
  };

  // The playing element, else the largest visible one (feeds keep off-screen videos loaded).
  function activeMedia() {
    const media = [...document.querySelectorAll('video, audio')];
    return media.find((m) => !m.paused) ?? media.sort((a, b) => area(b) - area(a))[0];
  }

  function pressKey(key) {
    const target = document.activeElement ?? document.body;
    for (const type of ['keydown', 'keyup']) {
      const event = new KeyboardEvent(type, { key, code: key, bubbles: true, cancelable: true });
      Object.defineProperty(event, 'keyCode', { get: () => KEY_CODES[key] });
      target.dispatchEvent(event);
    }
  }

  function step(direction, navigation) {
    if (navigation === 'arrow-keys') {
      pressKey(direction === 'next' ? 'ArrowDown' : 'ArrowUp');
    } else if (navigation === 'youtube-player') {
      if (direction === 'next') document.querySelector('.ytp-next-button')?.click();
      else history.back();
    }
  }

  function applyVolume(media) {
    if (media) media.volume = volume;
  }

  const actions = {
    playPause: () => {
      const m = activeMedia();
      if (m) m.paused ? m.play() : m.pause();
    },
    pause: () => document.querySelectorAll('video, audio').forEach((m) => m.pause()),
    seekForward: () => { const m = activeMedia(); if (m) m.currentTime += SEEK_SECONDS; },
    seekBack: () => { const m = activeMedia(); if (m) m.currentTime -= SEEK_SECONDS; },
    next: (navigation) => step('next', navigation),
    previous: (navigation) => step('previous', navigation),
  };

  function setInteract(on) {
    interact = on;
    if (on && !outline && document.body) {
      outline = document.createElement('div');
      outline.style.cssText =
        'position:fixed;inset:0;border:3px solid #4a9eff;pointer-events:none;z-index:2147483647';
      document.body.appendChild(outline);
    } else if (!on && outline) {
      outline.remove();
      outline = null;
    }
  }

  // New feed items create new media elements, so the chosen volume is re-applied on each.
  document.addEventListener('play', (e) => applyVolume(e.target), true);
  document.addEventListener('loadedmetadata', (e) => applyVolume(e.target), true);

  addEventListener('keydown', (e) => {
    if (interact && e.key === 'Escape') post('exit-interact');
  }, true);

  // Alt+drag moves the overlay, Alt+Shift+drag resizes it from the bottom-right corner.
  addEventListener('mousedown', (e) => {
    if (!interact || !e.altKey || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    post(e.shiftKey ? 'resize' : 'drag');
  }, true);

  for (const type of ['mousemove', 'mousedown', 'keydown', 'wheel']) {
    addEventListener(type, () => {
      const now = Date.now();
      if (interact && now - lastActivityReport > ACTIVITY_REPORT_MS) {
        lastActivityReport = now;
        post('activity');
      }
    }, { capture: true, passive: true });
  }

  window.__glasstab = {
    act: (name, navigation) => actions[name]?.(navigation),
    setVolume: (value) => {
      volume = value;
      document.querySelectorAll('video, audio').forEach(applyVolume);
    },
    setInteract,
  };
})();
