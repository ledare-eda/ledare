// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Shared height-slide and `<details>` fold animations for Ledare views
// (`ledare/view/spec`, `ledare/view/signoff`).
//
// Reads timing from `--lv-fold-duration` and `--lv-fold-easing` defined on
// `:host` in `ledare/view/common/fold/fold.css` so CSS transitions and JS
// height animations stay in lockstep from one source of truth, and disables
// height animation whenever the reader prefers reduced motion
// (`prefers-reduced-motion: reduce`) or the duration is zero.

export const DEFAULT_FOLD_DURATION = 180;
export const DEFAULT_FOLD_EASING = "ease-out";

// Whether nothing should move: the reader asks for less motion, or the host
// cannot report a preference.
export function prefersReducedMotion(win) {
  return (
    !win ||
    typeof win.matchMedia !== "function" ||
    win.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

// Parses a CSS `<time>` value (`"180ms"`, `"0.18s"`, `"0s"`) into
// milliseconds, returning `fallback` when empty or invalid.
export function parseCssDurationMs(raw, fallback = DEFAULT_FOLD_DURATION) {
  if (typeof raw !== "string") return fallback;
  const s = raw.trim();
  if (!s) return fallback;
  if (s.endsWith("ms")) {
    const n = Number.parseFloat(s.slice(0, -2));
    return Number.isFinite(n) && n >= 0 ? n : fallback;
  }
  if (s.endsWith("s")) {
    const n = Number.parseFloat(s.slice(0, -1));
    return Number.isFinite(n) && n >= 0 ? Math.round(n * 1000) : fallback;
  }
  return fallback;
}

// Reads `--lv-fold-duration` and `--lv-fold-easing` computed on `el`, falling
// back to `DEFAULT_FOLD_DURATION` and `DEFAULT_FOLD_EASING` where CSS custom
// properties are unavailable (such as headless jsdom without full cascade).
export function foldTiming(el, win) {
  if (!el || !win || typeof win.getComputedStyle !== "function") {
    return { duration: DEFAULT_FOLD_DURATION, easing: DEFAULT_FOLD_EASING };
  }
  const cs = win.getComputedStyle(el);
  if (!cs || typeof cs.getPropertyValue !== "function") {
    return { duration: DEFAULT_FOLD_DURATION, easing: DEFAULT_FOLD_EASING };
  }
  const duration = parseCssDurationMs(
    cs.getPropertyValue("--lv-fold-duration"),
    DEFAULT_FOLD_DURATION,
  );
  const easing =
    cs.getPropertyValue("--lv-fold-easing").trim() || DEFAULT_FOLD_EASING;
  return { duration, easing };
}

// Leaves an inert, directive-free snapshot of `source` inside `container` so
// a closing row can animate smoothly out after its live Alpine content moves
// or unmounts. `dropAttrs` lists host-specific attributes to strip from the
// cloned root (such as `data-line` or `data-row`).
export function freezeElement(source, container, { dropAttrs = [] } = {}) {
  if (!source || !container) return null;
  const copy = source.cloneNode(true);
  for (const node of [copy, ...copy.querySelectorAll("*")]) {
    for (const attr of Array.from(node.attributes)) {
      if (attr.name.indexOf("x-") === 0) node.removeAttribute(attr.name);
    }
  }
  copy.classList.add("frozen");
  for (const attr of dropAttrs) copy.removeAttribute(attr);
  copy.setAttribute("inert", "");
  copy.setAttribute("aria-hidden", "true");
  container.appendChild(copy);
  return copy;
}

// Creates a batched height-slide controller for `.dwrap` / `.fwrap` wrappers.
// Concurrent slides requested during one reactive flush start together after
// two microtasks: every height read, then every start height written, one
// reflow forced between, and every CSS transition begun at once.
export function createSlideController({
  getWin,
  getReflowRoot,
  onFinish = null,
}) {
  const starting = new Map();
  let startQueued = false;

  function startSoon() {
    if (startQueued) return;
    const win = getWin();
    if (!win) return;
    startQueued = true;
    win.queueMicrotask(() =>
      win.queueMicrotask(() => {
        startQueued = false;
        const all = Array.from(starting.values());
        starting.clear();
        const read = all.map((s) => s.read());
        const to = all.map((s, i) => s.write(read[i]));
        const reflow = getReflowRoot ? getReflowRoot() : null;
        if (all.length && reflow) void reflow.offsetHeight;
        all.forEach((s, i) => s.run(to[i]));
      }),
    );
  }

  function slide(wrap, open, { instant = false, then = null } = {}) {
    if (!wrap) return;
    if (wrap._open === open && !instant) return;
    wrap._open = open;
    if (wrap._stop) wrap._stop();
    const win = getWin();
    const inner = wrap.firstElementChild;
    let ro = null;
    let timer = null;
    const stop = () => {
      if (ro) ro.disconnect();
      if (timer && win) win.clearTimeout(timer);
      wrap.removeEventListener("transitionend", ended);
      starting.delete(wrap);
      wrap._stop = null;
    };
    const finish = () => {
      stop();
      wrap.style.transition = "";
      wrap.style.height = "";
      wrap.classList.toggle("shut", !open);
      if (!open) {
        for (const f of wrap.querySelectorAll(".frozen")) f.remove();
      }
      if (onFinish) onFinish(wrap, open);
      if (then) then();
    };
    function ended(event) {
      if (event.target === wrap && event.propertyName === "height") finish();
    }
    wrap._stop = stop;
    const { duration, easing } = foldTiming(wrap, win);
    if (instant || prefersReducedMotion(win) || duration <= 0) {
      finish();
      return;
    }
    const target = () =>
      open && inner ? inner.getBoundingClientRect().height : 0;
    const later = () => {
      if (timer && win) win.clearTimeout(timer);
      if (win) timer = win.setTimeout(finish, duration + 80);
    };
    starting.set(wrap, {
      read: () => [wrap.getBoundingClientRect().height, target()],
      write: ([from, to]) => {
        wrap.classList.remove("shut");
        wrap.style.transition = "none";
        wrap.style.height = `${from}px`;
        return to;
      },
      run: (to) => {
        wrap.style.transition = `height ${duration}ms ${easing}`;
        wrap.style.height = `${to}px`;
        wrap.addEventListener("transitionend", ended);
        later();
        if (open && inner && win && typeof win.ResizeObserver === "function") {
          ro = new win.ResizeObserver(() => {
            wrap.style.height = `${target()}px`;
            later();
          });
          ro.observe(inner);
        }
      },
    });
    later();
    startSoon();
  }

  return { slide };
}

// Creates an animated `<details>` disclosure controller. Opens `<details>`
// before growing its height, keeps it open with `.closing` while shrinking so
// its triangle rotates immediately and its content stays visible until shut,
// reverses smoothly on mid-flight clicks, and snaps under reduced motion.
export function createDetailsController({
  getWin,
  onToggle = null,
  onFinish = null,
}) {
  const folding = new WeakMap();

  function finishAll(pane) {
    if (!pane) return;
    for (const details of pane.querySelectorAll("details")) {
      folding.get(details)?.finish();
    }
  }

  function show(details, open) {
    if (!details) return;
    const moving = folding.get(details);
    if (moving?.open === open) return;
    moving?.finish();
    details.open = open;
  }

  function toggle(details, event) {
    if (!details) return false;
    if (event) event.preventDefault();
    const win = getWin();
    const was = folding.get(details);
    const open = was ? !was.open : !details.open;
    const { duration, easing } = foldTiming(details, win);
    if (prefersReducedMotion(win) || duration <= 0) {
      show(details, open);
      if (onToggle) onToggle(details, open, null);
      if (onFinish) onFinish(details, open);
      return open;
    }
    if (was) was.stop();
    const style = details.style;
    const height = () => details.getBoundingClientRect().height;
    const from = height();
    style.transition = "none";
    style.height = "";
    details.open = open;
    details.classList.toggle("closing", !open);
    const to = height();
    details.open = true;
    style.boxSizing = "border-box";
    style.overflow = "clip";
    style.height = `${from}px`;
    void details.offsetHeight;
    style.transition = `height ${duration}ms ${easing}`;
    style.height = `${to}px`;
    let timer = null;
    const stop = () => {
      if (timer && win) win.clearTimeout(timer);
      details.removeEventListener("transitionend", ended);
      folding.delete(details);
    };
    const finish = () => {
      stop();
      style.transition = "";
      style.height = "";
      style.overflow = "";
      style.boxSizing = "";
      details.classList.remove("closing");
      details.open = open;
      if (onFinish) onFinish(details, open);
    };
    function ended(e) {
      if (e.target === details && e.propertyName === "height") finish();
    }
    details.addEventListener("transitionend", ended);
    if (win) timer = win.setTimeout(finish, duration + 80);
    folding.set(details, { open, stop, finish });
    if (onToggle) onToggle(details, open, finish);
    return open;
  }

  return { show, toggle, finishAll };
}

// Smoothly animates an in-place element `el` from `fromHeight` to `toHeight`
// using the shared fold timing, clearing inline styles and invoking `onFinish`
// at rest (or snapping immediately under reduced motion).
export function animateHeightTo(
  el,
  fromHeight,
  toHeight,
  { win, onFinish = null } = {},
) {
  if (!el) {
    if (onFinish) onFinish();
    return;
  }
  if (el._stopHeightAnim) el._stopHeightAnim();
  const { duration, easing } = foldTiming(el, win);
  if (prefersReducedMotion(win) || duration <= 0) {
    el.style.transition = "";
    el.style.height = "";
    el.style.overflow = "";
    if (onFinish) onFinish();
    return;
  }
  let timer = null;
  const stop = () => {
    if (timer && win) win.clearTimeout(timer);
    el.removeEventListener("transitionend", ended);
    el._stopHeightAnim = null;
  };
  const finish = () => {
    stop();
    el.style.transition = "";
    el.style.height = "";
    el.style.overflow = "";
    if (onFinish) onFinish();
  };
  function ended(event) {
    if (event.target === el && event.propertyName === "height") finish();
  }
  el._stopHeightAnim = stop;
  el.style.overflow = "clip";
  el.style.transition = "none";
  el.style.height = `${fromHeight}px`;
  void el.offsetHeight;
  el.style.transition = `height ${duration}ms ${easing}`;
  el.style.height = `${toHeight}px`;
  el.addEventListener("transitionend", ended);
  if (win) timer = win.setTimeout(finish, duration + 80);
}
