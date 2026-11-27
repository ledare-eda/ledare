// A line's detail opening and closing in its row, one at a time: each
// line's state kept while closed, the old detail's copy while it closes,
// the height's animation, and the opened row brought into view.

import { results, root, win } from "./context.mjs";
import { setCaptionOpen } from "../../common/figure/js/figure.mjs";
import { refit } from "./fit.mjs";
import { R, detailEl, detailHold } from "./state.mjs";
import { wholeSoon } from "./whole_pixels.mjs";

// What each line's detail was left as, by its line: its condition, tab,
// vector, figure or vectors, overlay, device and disclosures, which it
// shows again when it opens again. The stage and the order are the
// page's.
const DETAIL = {
  cond: null,
  tab: null,
  vec: null,
  cview: "figure",
  ov: null,
  opm: null,
  dev: null,
  more: false,
  read: false,
};
const leftAs = new Map();
function remember() {
  if (R.sel === null) return;
  const kept = {};
  for (const k of Object.keys(DETAIL)) kept[k] = R[k];
  leftAs.set(R.sel, kept);
}
function recall(line) {
  const kept = leftAs.get(line) || DETAIL;
  for (const k of Object.keys(DETAIL)) R[k] = kept[k];
}

// The line whose detail the reader opened last, which is brought into
// view once it has opened.
let revealing = null;

// A line's detail opened, the one open before closed, at `cond` and
// `tab` where they are given, else as it was left; `user` where the
// reader opened it, whose closing detail stays drawn while it closes.
export function openLine(line, { cond, tab, user = false } = {}) {
  if (line !== R.sel) {
    if (user) freeze();
    remember();
    recall(line);
    R.sel = line;
    if (user) revealing = line;
  }
  if (cond !== undefined) R.cond = cond;
  if (tab !== undefined) R.tab = tab;
  R.focus = line;
}

// The open detail closed, as it was left.
export function closeLine(user = false) {
  if (R.sel === null) return;
  if (user) freeze();
  remember();
  R.sel = null;
}
const DURATION = 180;
// Whether nothing should move: the reader asks for less motion, or the
// host can't say.
const still = () =>
  typeof win.matchMedia !== "function" ||
  win.matchMedia("(prefers-reduced-motion: reduce)").matches;

// A copy of the open detail as it is drawn, left in its row while the
// row closes: static, with no directive for Alpine and nothing to click.
function freeze() {
  const box = detailEl && detailEl.parentElement;
  if (!box || !box.classList.contains("dbox")) return;
  const copy = detailEl.cloneNode(true);
  for (const node of [copy, ...copy.querySelectorAll("*")])
    for (const a of Array.from(node.attributes))
      if (a.name.indexOf("x-") === 0) node.removeAttribute(a.name);
  copy.classList.add("frozen");
  copy.removeAttribute("data-line");
  copy.setAttribute("inert", "");
  copy.setAttribute("aria-hidden", "true");
  box.appendChild(copy);
}

// `wrap` opened to its content's height or closed to none, its height
// animated (DURATION, ease-out) unless `instant` or the reader asks for
// less motion; at rest its height is its content's (`auto`) or none, and
// the page's a whole pixel, however an animation ended. It is no scroll
// container: its overflow is clipped. Animations start together once
// Alpine has drawn the change (`startSlides`), so that the old detail's
// closing and the new one's opening run at once, measured in one layout.
const starting = new Map();
function slide(wrap, open, { instant = false, then = null } = {}) {
  if (wrap._open === open && !instant) return;
  wrap._open = open;
  if (wrap._stop) wrap._stop();
  const inner = wrap.firstElementChild;
  let ro = null;
  let timer = null;
  const stop = () => {
    if (ro) ro.disconnect();
    if (timer) win.clearTimeout(timer);
    wrap.removeEventListener("transitionend", ended);
    starting.delete(wrap);
    wrap._stop = null;
  };
  const finish = () => {
    stop();
    wrap.style.transition = "";
    wrap.style.height = "";
    wrap.classList.toggle("shut", !open);
    if (!open) for (const f of wrap.querySelectorAll(".frozen")) f.remove();
    // Its views measured at their size at rest.
    if (open)
      for (const v of wrap.querySelectorAll(".schematic-view"))
        if (v._schematicView && v._schematicView.zoom)
          v._schematicView.zoom.resize();
    wholeSoon();
    if (then) then();
  };
  function ended(event) {
    if (event.target === wrap && event.propertyName === "height") finish();
  }
  wrap._stop = stop;
  if (instant || still()) {
    finish();
    return;
  }
  const target = () =>
    open && inner ? inner.getBoundingClientRect().height : 0;
  // Its end however the transition ends, or doesn't (no change, or one
  // cancelled).
  const later = () => {
    if (timer) win.clearTimeout(timer);
    timer = win.setTimeout(finish, DURATION + 80);
  };
  starting.set(wrap, {
    // Read: where it stands and where it goes.
    read: () => [wrap.getBoundingClientRect().height, target()],
    // Then written, from there to there.
    write: ([from, to]) => {
      wrap.classList.remove("shut");
      wrap.style.transition = "none";
      wrap.style.height = from + "px";
      return to;
    },
    run: (to) => {
      wrap.style.transition = "height " + DURATION + "ms ease-out";
      wrap.style.height = to + "px";
      wrap.addEventListener("transitionend", ended);
      later();
      // Content that grows while it opens (a view placed, a plot
      // drawn) is followed.
      if (open && inner && typeof win.ResizeObserver === "function") {
        ro = new win.ResizeObserver(() => {
          wrap.style.height = target() + "px";
          later();
        });
        ro.observe(inner);
      }
    },
  });
  later();
  startSoon();
}

// The animations asked for in a change started together after Alpine's
// effects (two microtasks on): every height read, then every one
// written, one layout forced between, and each transition begun.
let startQueued = false;
function startSoon() {
  if (startQueued) return;
  startQueued = true;
  win.queueMicrotask(() =>
    win.queueMicrotask(() => {
      startQueued = false;
      const all = Array.from(starting.values());
      starting.clear();
      const read = all.map((s) => s.read());
      const to = all.map((s, i) => s.write(read[i]));
      if (all.length) void root.offsetHeight;
      all.forEach((s, i) => s.run(to[i]));
    }),
  );
}

// A line's detail row: the detail moved in where its line is the open
// one, and animated open; moved out where it isn't any more, the row
// animated closed with the copy that `freeze` left. The first time, at
// once.
export function placeDetail(wrap, line) {
  const open = R.sel === line;
  const box = wrap.querySelector(".dbox");
  const first = wrap._open === undefined;
  if (!detailEl || !box) return;
  const here = detailEl.parentElement === box;
  if (open && !here) {
    const from = detailEl.parentElement;
    for (const f of box.querySelectorAll(":scope > .frozen")) f.remove();
    box.appendChild(detailEl);
    refit();
    if (from && from.classList.contains("dbox")) {
      const was = from.closest(".dwrap");
      if (was) slide(was, false);
    }
    slide(wrap, true, { instant: first, then: () => reveal(line) });
  } else if (!open && here) {
    detailHold.appendChild(detailEl);
    slide(wrap, false, { instant: !box.querySelector(".frozen") });
  } else if (!open) {
    slide(wrap, false, { instant: first });
  }
}

// A test's facts under its heading, animated open and closed.
export function slideFacts(wrap, open) {
  slide(wrap, open, { instant: wrap._open === undefined });
}

// The detail moves to the next line with that line's fold-out state.
export function slideMore(wrap, open, line) {
  const instant = wrap._line !== line;
  wrap._line = line;
  slide(wrap, open, { instant });
}

const folding = new WeakMap();
export function finishFoldouts(pane) {
  for (const details of pane.querySelectorAll("details"))
    folding.get(details)?.finish();
}

// The rest panel can also open from a link. A matching animation is
// already taking it to the requested state.
export function showDetails(details, open) {
  const moving = folding.get(details);
  if (moving?.open === open) return;
  moving?.finish();
  details.open = open;
}

// Animate a summary's click and return the intended state immediately.
// A click while it moves turns it round from where it stands.
export function toggleDetails(details, event) {
  event.preventDefault();
  const was = folding.get(details);
  const open = was ? !was.open : !details.open;
  if (still()) {
    showDetails(details, open);
    if (details.matches("details.howread")) setCaptionOpen(details, open);
    return open;
  }
  if (was) was.stop();
  const style = details.style;
  const height = () => details.getBoundingClientRect().height;
  const from = height();
  style.transition = "none";
  style.height = "";
  // Where it goes: its height open, or closed, as its own rules give it.
  details.open = open;
  details.classList.toggle("closing", !open);
  const to = height();
  details.open = true;
  style.boxSizing = "border-box";
  style.overflow = "clip";
  style.height = from + "px";
  void details.offsetHeight;
  style.transition = "height " + DURATION + "ms ease-out";
  style.height = to + "px";
  let timer = null;
  const stop = () => {
    win.clearTimeout(timer);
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
    if (details.matches("details.howread")) setCaptionOpen(details, open);
    wholeSoon();
  };
  function ended(e) {
    if (e.target === details && e.propertyName === "height") finish();
  }
  details.addEventListener("transitionend", ended);
  timer = win.setTimeout(finish, DURATION + 80);
  folding.set(details, { open, stop, finish });
  if (details.matches("details.howread")) setCaptionOpen(details, open, finish);
  return open;
}

// The row that the reader opened and the top of its detail brought into
// the host's view where the row isn't wholly in it, once the detail has
// opened: the row, then the detail's title, each to the nearer edge, so
// that both show whether they were above the view or below it. A frame's
// own view is all of a page of its natural height, so the host's is
// asked for: an observer without a root, which a frame's is clipped by.
function reveal(line) {
  if (revealing !== line) return;
  revealing = null;
  const tr = rowOf(line);
  if (!tr || typeof tr.scrollIntoView !== "function") return;
  const bring = () => tr.scrollIntoView({ block: "nearest" });
  if (typeof win.IntersectionObserver !== "function") {
    const box = tr.getBoundingClientRect();
    if (box.top < 0 || box.bottom > win.innerHeight) bring();
    return;
  }
  const io = new win.IntersectionObserver(
    (entries) => {
      io.disconnect();
      if (entries[0] && entries[0].intersectionRatio < 1) bring();
    },
    { threshold: [0, 1] },
  );
  io.observe(tr);
}

// A line's row in the table.
function rowOf(line) {
  if (!results) return null;
  for (const tr of results.querySelectorAll("tr.row"))
    if (tr.dataset.line === line) return tr;
  return null;
}
