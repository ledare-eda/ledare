// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// A line's detail opening and closing in its row, one at a time: each
// line's state kept while closed, the old detail's copy while it closes,
// the height's animation, and the opened row brought into view.

import { results, root, win } from "./context.mjs";
import { setCaptionOpen } from "../../common/figure/js/figure.mjs";
import {
  createDetailsController,
  createSlideController,
  freezeElement,
} from "../../common/js/fold.mjs";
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
  member: null,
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
// A copy of the open detail as it is drawn, left in its row while the
// row closes: static, with no directive for Alpine and nothing to click.
function freeze() {
  const box = detailEl && detailEl.parentElement;
  if (!box || !box.classList.contains("dbox")) return;
  freezeElement(detailEl, box, { dropAttrs: ["data-line"] });
}

// Height-slide controller shared via `view_common` (`fold.mjs`), with the
// spec view's finish hooks: embedded schematic views measured at rest, and
// the page's height settled to a whole pixel.
const { slide } = createSlideController({
  getWin: () => win,
  getReflowRoot: () => root,
  onFinish(wrap, open) {
    if (open) {
      for (const v of wrap.querySelectorAll(".schematic-view")) {
        if (v._schematicView && v._schematicView.zoom) {
          v._schematicView.zoom.resize();
        }
      }
    }
    wholeSoon();
  },
});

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

// Disclosure (`<details>`) fold controller shared via `view_common`
// (`fold.mjs`), with the spec view's figure-caption and whole-pixel hooks.
const detailsFold = createDetailsController({
  getWin: () => win,
  onToggle(details, open, finish) {
    if (finish && details.matches("details.howread")) {
      setCaptionOpen(details, open, finish);
    }
  },
  onFinish(details, open) {
    if (details.matches("details.howread")) setCaptionOpen(details, open);
    wholeSoon();
  },
});

export function finishFoldouts(pane) {
  detailsFold.finishAll(pane);
}

// The rest panel can also open from a link. A matching animation is
// already taking it to the requested state.
export function showDetails(details, open) {
  detailsFold.show(details, open);
}

// Animate a summary's click and return the intended state immediately.
// A click while it moves turns it round from where it stands.
export function toggleDetails(details, event) {
  return detailsFold.toggle(details, event);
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
