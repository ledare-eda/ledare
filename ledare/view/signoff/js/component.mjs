// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Alpine component for the sign-off view (ledare/view/signoff).

import {
  animateHeightTo,
  createDetailsController,
  createSlideController,
  freezeElement,
  prefersReducedMotion,
} from "../../common/js/fold.mjs";
import { activateEmbeddedViews } from "../../common/js/shadow.mjs";
import {
  findTipTarget,
  hideTip,
  placeTip,
  tipStyle,
} from "../../common/js/tip.mjs";
import {
  EXIT_EVENT,
  PICK_EVENT,
  TIP_EVENT,
  hasStops,
  isPickClick,
  isStrip,
  setPick,
  strip as drawStrip,
  update as updateStrip,
} from "../../common/strip/js/strip.mjs";
import {
  activeFindingTabId,
  countLayoutItems,
  describeMissing,
  findLayoutItem,
  findLayoutItemInSections,
  groupExpandKey,
  groupMoreLabel,
  orderedVisibleIds,
  resolveLayoutSections,
  resolveLayoutUnplaced,
  visibleItemsOf,
  visibleLayoutGroups,
} from "./layout.mjs";
import {
  INITIAL_ITEMS_SHOWN,
  initialState,
  orderedRowIds,
  tableEntries,
} from "./state.mjs";

// Renders pre-parsed `RichText` runs (`[{ text, code? }, ...]`) into `node`
// via DOM nodes (never innerHTML and no duplicate backtick parsing in JS).
export function mountRich(node, runs) {
  if (!node) return;
  const list = Array.isArray(runs) ? runs : [];
  if (node._soRuns === list) return;
  node._soRuns = list;
  const doc = node.ownerDocument;
  node.textContent = "";
  for (const run of list) {
    if (!run || !run.text) continue;
    if (run.code) {
      const code = doc.createElement("code");
      code.textContent = run.text;
      node.append(code);
    } else {
      node.append(doc.createTextNode(run.text));
    }
  }
}

// Finds `tr.row` for `rowId` inside Shadow Root `sr`.
function findRow(sr, rowId) {
  if (!sr || !rowId) return null;
  for (const tr of sr.querySelectorAll("tr.row")) {
    if (tr.dataset.row === rowId) return tr;
  }
  return null;
}

// Accessible description placed on a row's disclosure button when its strip
// has reachable keyboard stops (`tabStop: false`, entered via ArrowRight).
const STRIP_ENTER_HINT = "Right arrow enters the strip";

// Finds a row's keyboard-reachable strip host, if any.
function rowStripHost(tr) {
  const host = tr ? tr.querySelector(".strip-slot > *") : null;
  return isStrip(host) && hasStops(host) ? host : null;
}

// Keeps the enclosing row disclosure's `aria-description` in sync with whether
// its mounted strip has reachable stops.
function syncRowStripHint(slot, host) {
  const tr =
    slot && typeof slot.closest === "function" ? slot.closest("tr.row") : null;
  const disc = tr ? tr.querySelector("button.disc") : null;
  if (!disc) return;
  if (hasStops(host)) {
    disc.setAttribute("aria-description", STRIP_ENTER_HINT);
  } else {
    disc.removeAttribute("aria-description");
  }
}

// Moves focus to the disclosure button of row `rowId` inside Shadow Root `sr`
// without scrolling the page.
function focusRowButton(sr, rowId) {
  const tr = findRow(sr, rowId);
  const btn = tr ? tr.querySelector("button.disc") : null;
  if (btn) btn.focus({ preventScroll: true });
}

// Brings `rowId` into view using the shared reduced-motion setting.
function scrollRowIntoView(sr, rowId, win) {
  const tr = findRow(sr, rowId);
  if (tr && typeof tr.scrollIntoView === "function") {
    tr.scrollIntoView({
      behavior: prefersReducedMotion(win) ? "auto" : "smooth",
      block: "start",
    });
  }
}

// Finds the detail `.dbox` for `rowId` inside Shadow Root `sr`.
function detailBoxOf(sr, rowId) {
  if (!sr || !rowId) return null;
  for (const tr of sr.querySelectorAll("tr.drow")) {
    if (tr.dataset.row === rowId) return tr.querySelector(".dbox");
  }
  return null;
}

// Finds the detail `.dwrap` for `rowId` inside Shadow Root `sr`.
function detailWrapOf(sr, rowId) {
  if (!sr || !rowId) return null;
  for (const tr of sr.querySelectorAll("tr.drow")) {
    if (tr.dataset.row === rowId) return tr.querySelector(".dwrap");
  }
  return null;
}

// Finds the live legend's inner pad (`.lwrap > .lpad`) inside Shadow Root `sr`.
function legendPadOf(sr) {
  return sr ? sr.querySelector(".lwrap > .lpad") : null;
}

// Moves focus to the top-bar Legend toggle button without scrolling.
function focusLegendButton(sr) {
  const btn = sr ? sr.querySelector('button[data-legend="toggle"]') : null;
  if (btn) btn.focus({ preventScroll: true });
}

// Finds `button.f-btn` for `findingId` inside Shadow Root `sr`.
function findFindingButton(sr, findingId) {
  if (!sr || !findingId) return null;
  for (const btn of sr.querySelectorAll("button.f-btn")) {
    if (btn.dataset.findingId === findingId) return btn;
  }
  return null;
}

// Runs `fn` once `panel` is no longer hidden by Alpine's `x-show` (which clears
// `display: none` on the next animation frame rather than inside `$nextTick`).
function whenPanelShown(panel, win, fn, retries = 3) {
  if (!panel || panel.style.display !== "none" || retries <= 0) {
    fn();
    return;
  }
  if (win && typeof win.requestAnimationFrame === "function") {
    win.requestAnimationFrame(() =>
      whenPanelShown(panel, win, fn, retries - 1),
    );
  } else {
    fn();
  }
}

// Finds the Lines tab's `.tab-panel` inside Shadow Root `sr`.
function linesPanelOf(sr) {
  return sr ? sr.querySelector(".tab-panel:not(.layout-panel)") : null;
}

// Finds the Layout tab's `.layout-panel` inside Shadow Root `sr`.
function layoutPanelOf(sr) {
  return sr ? sr.querySelector(".layout-panel") : null;
}

// Finds the closed-by-default "The rest" `<details>` inside Shadow Root `sr`.
function withinDetailsOf(sr) {
  return sr ? sr.querySelector("details.f-within") : null;
}

// Moves focus to a finding button inside the right-hand list and ensures it
// (or its enclosing `.f-entry`, including `"Open its line"`, when `wholeEntry`
// is true) is visible in the scrollable pane. Returns false when the button is
// not mounted in the DOM yet.
function focusFindingButton(
  sr,
  findingId,
  win,
  { block = "nearest", instant = false, wholeEntry = false } = {},
) {
  const btn = findFindingButton(sr, findingId);
  if (!btn) return false;
  const scrollTarget =
    (wholeEntry &&
      typeof btn.closest === "function" &&
      btn.closest(".f-entry")) ||
    btn;
  // Force layout when the Layout tab just un-hid (`display: none -> block`)
  // so `scrollIntoView` computes against `.fp-scroll`'s live geometry.
  void scrollTarget.offsetHeight;
  btn.focus({ preventScroll: true });
  if (typeof scrollTarget.scrollIntoView === "function") {
    scrollTarget.scrollIntoView({
      behavior: instant || prefersReducedMotion(win) ? "auto" : "smooth",
      block,
    });
  }
  return true;
}

// Normalizes an event target (possibly a Text node) to an Element.
function targetElement(event) {
  const raw =
    event && typeof event.composedPath === "function"
      ? event.composedPath()[0]
      : event && event.target;
  if (!raw) return null;
  return raw.nodeType === 1 ? raw : raw.parentElement || null;
}

// True when `event` originated inside an embedded view (such as `.layout-view`
// mounted in `.layout-slot`), using the retargeted `event.target` in our own
// shadow tree so events from inside `.layout-view`'s shadow root are detected.
function inEmbeddedEvent(event) {
  const raw = event && event.target;
  if (!raw) return false;
  const el = raw.nodeType === 1 ? raw : raw.parentElement || null;
  return Boolean(
    el &&
    typeof el.closest === "function" &&
    el.closest(".layout-slot, .layout-embed"),
  );
}

// True when `target` is inside a native interactive control that owns Enter /
// Space (everything interactive except a row's `.disc` button).
function ownsActivationKey(target) {
  if (!target || typeof target.closest !== "function") return false;
  if (target.closest("summary, a, input, select, textarea, tr.item-row")) {
    return true;
  }
  const btn = target.closest("button");
  return Boolean(btn && !btn.classList.contains("disc"));
}

// True when `target` is inside a native interactive control on the Layout tab
// that owns Enter / Space (everything interactive except a finding's `.f-btn`).
function ownsLayoutActivationKey(target) {
  if (!target || typeof target.closest !== "function") return false;
  if (target.closest("summary, a, input, select, textarea")) {
    return true;
  }
  const btn = target.closest("button");
  return Boolean(btn && !btn.classList.contains("f-btn"));
}

// True when `target` is inside an editable/select control that owns arrow keys.
function ownsArrowKey(target) {
  if (!target || typeof target.closest !== "function") return false;
  return Boolean(target.closest("input, select, textarea"));
}

// Builds the Alpine component bound to `.signoff`. Every reactive property is
// declared explicitly so an enclosing host `x-data` never leaks into it.
export function signoffComponent(data, sr, layoutView = null) {
  const init = initialState(data);
  const parts = Array.isArray(data.parts) ? data.parts : [];
  const tabs = Array.isArray(data.tabs) ? data.tabs : [];
  const leftOutOk = Array.isArray(data.left_out_ok) ? data.left_out_ok : [];
  const unimplemented = Array.isArray(data.unimplemented)
    ? data.unimplemented
    : [];
  const legendStrips = Array.isArray(data.legend_strips)
    ? data.legend_strips
    : [];
  const hasLayout = Boolean(data.has_layout);
  const layoutSections = hasLayout
    ? resolveLayoutSections(parts, data.layout_groups)
    : { shortfalls: [], within: [] };
  const layoutShortfalls = layoutSections.shortfalls;
  const layoutWithin = layoutSections.within;
  const layoutUnplaced = hasLayout
    ? resolveLayoutUnplaced(parts, data.layout_unplaced)
    : null;
  const withinItemCount = countLayoutItems(layoutWithin);
  const withinCountText =
    (hasLayout && data.layout_groups && data.layout_groups.within_count_text) ||
    String(withinItemCount);
  const layoutCountText =
    (hasLayout && data.layout_groups && data.layout_groups.count_text) || "";
  const firstIds = orderedRowIds(parts, init.order);

  // Unwatched mirror of `(open, pick)` so mounting a strip reads the current
  // pick without subscribing every row's strip to reactive open/pick changes.
  let activeOpen = init.open;
  let activePick = init.pick;
  // Item to scroll into view once its row's opening fold finishes animating.
  let pendingReveal = null;
  // Finding waiting to focus the layout view once `mountLayout` moves it into
  // `.layout-slot`.
  let pendingLayoutFocus = null;

  const getWin = () =>
    sr && sr.ownerDocument ? sr.ownerDocument.defaultView : null;
  const getReflowRoot = () => (sr ? sr.host : null);
  const slider = createSlideController({ getWin, getReflowRoot });
  const detailsFold = createDetailsController({ getWin });

  function layoutApi() {
    return layoutView &&
      layoutView._layoutView &&
      typeof layoutView._layoutView.focus === "function"
      ? layoutView._layoutView
      : null;
  }

  function revealItem(rowId, idx) {
    const box = detailBoxOf(sr, rowId);
    const itemRow = box
      ? box.querySelector(`tr.item-row[data-item-index="${idx}"]`)
      : null;
    if (!itemRow || typeof itemRow.scrollIntoView !== "function") return;
    const win = getWin();
    const r =
      typeof itemRow.getBoundingClientRect === "function"
        ? itemRow.getBoundingClientRect()
        : null;
    const vh = win && Number.isFinite(win.innerHeight) ? win.innerHeight : 0;
    const inView = r && vh > 0 && r.height > 0 && r.top >= 0 && r.bottom <= vh;
    if (!inView) {
      itemRow.scrollIntoView({
        behavior: prefersReducedMotion(win) ? "auto" : "smooth",
        block: "center",
      });
    }
  }

  // Leaves an inert snapshot inside `rowId`'s `.dbox` so it slides smoothly
  // closed after Alpine unmounts its live detail.
  function freezeRow(rowId) {
    if (!rowId || prefersReducedMotion(getWin())) return;
    const box = detailBoxOf(sr, rowId);
    if (!box) return;
    const live = box.querySelector(":scope > .dbody:not(.frozen)");
    if (live) freezeElement(live, box, { dropAttrs: ["data-row"] });
  }

  // Removes any leftover `.frozen` snapshot from `rowId`'s `.dbox` before it
  // re-opens.
  function clearFrozen(rowId) {
    const box = detailBoxOf(sr, rowId);
    if (!box) return;
    for (const f of box.querySelectorAll(":scope > .frozen")) f.remove();
  }

  // Leaves an inert snapshot of `.legend-box` inside `.lpad` so the legend
  // slides smoothly shut after Alpine unmounts its live DOM.
  function freezeLegend() {
    if (prefersReducedMotion(getWin())) return;
    const pad = legendPadOf(sr);
    if (!pad) return;
    const live = pad.querySelector(":scope > .legend-box:not(.frozen)");
    if (live) freezeElement(live, pad);
  }

  // Removes any leftover `.frozen` legend snapshot before re-opening.
  function clearFrozenLegend() {
    const pad = legendPadOf(sr);
    if (!pad) return;
    for (const f of pad.querySelectorAll(":scope > .frozen")) f.remove();
  }

  return {
    tab: init.tab,
    order: init.order,
    legendOpen: init.legendOpen,
    open: init.open,
    focus: init.focus,
    all: init.all,
    pick: init.pick,
    placesAll: init.placesAll,
    placesClosing: init.placesClosing,
    layoutVisited: init.layoutVisited,
    withinOpen: init.withinOpen,
    expandedGroups: init.expandedGroups,
    expandedFolds: init.expandedFolds,
    closingFolds: init.closingFolds,
    pickedFinding: init.pickedFinding,
    findingFocus: init.findingFocus,
    pickedMissing: init.pickedMissing,
    tip: { on: false, text: "", x: 0, y: 0 },
    badge: data.badge || "",
    label: data.label || "Sign-off",
    hasLayout,
    hasEstimates: Boolean(data.has_estimates),
    hasOwnTransients: Boolean(data.has_own_transients),
    legendStrips,
    tabs,
    parts,
    leftOutOk,
    unimplemented,
    layoutShortfalls,
    layoutWithin,
    withinItemCount,
    withinCountText,
    layoutCountText,
    layoutUnplaced,

    init() {
      this.$el.addEventListener(PICK_EVENT, (event) => this.onStripPick(event));
      this.$el.addEventListener(TIP_EVENT, (event) => this.onStripTip(event));
      this.$el.addEventListener(EXIT_EVENT, (event) => this.onStripExit(event));
      this.$el.addEventListener("ledare:focus", (event) =>
        this.onLayoutFocus(event),
      );
      this.$watch("open", () => {
        this.resetPlaces();
        this.$nextTick(() => this.syncStripPicks());
      });
      this.$watch("pick", () => {
        this.resetPlaces();
        this.$nextTick(() => this.syncStripPicks());
      });
      this.$watch("order", () => this.$nextTick(() => this.syncStripPicks()));
    },

    entries() {
      return tableEntries(this.parts, this.order);
    },

    mountRowStrip(slot, row) {
      if (!slot || !row || !row.share || !row.share.strip) return;
      const desc = row.share.strip;
      if (slot._soStrip === desc && isStrip(slot.firstElementChild)) {
        syncRowStripHint(slot, slot.firstElementChild);
        return;
      }
      slot._soStrip = desc;
      const stripDesc = {
        ...desc,
        keyboard: true,
        tabStop: false,
        label: row.check || null,
      };
      const chosen = activeOpen === row.id ? activePick : null;
      const existing = slot.firstElementChild;
      let host;
      if (isStrip(existing)) {
        updateStrip(existing, stripDesc);
        setPick(existing, chosen);
        host = existing;
      } else {
        host = drawStrip(stripDesc, chosen);
        slot.textContent = "";
        slot.append(host);
      }
      syncRowStripHint(slot, host);
    },

    mountStaticStrip(slot, desc) {
      if (!slot || !desc) return;
      if (slot._soStrip === desc && isStrip(slot.firstElementChild)) return;
      slot._soStrip = desc;
      const existing = slot.firstElementChild;
      if (isStrip(existing)) {
        updateStrip(existing, desc);
      } else {
        slot.textContent = "";
        slot.append(drawStrip(desc, null));
      }
    },

    syncStripPicks() {
      activeOpen = this.open;
      activePick = this.pick;
      if (!sr) return;
      for (const tr of sr.querySelectorAll("tr.row")) {
        const host = tr.querySelector(".strip-slot > *");
        if (isStrip(host)) {
          setPick(host, tr.dataset.row === this.open ? this.pick : null);
        }
      }
    },

    onStripPick(event) {
      const tr =
        event && event.target && typeof event.target.closest === "function"
          ? event.target.closest("tr.row")
          : null;
      const rowId = tr && tr.dataset.row ? tr.dataset.row : null;
      if (!rowId) return;
      const idx = Number(event.detail && event.detail.id);
      if (!Number.isInteger(idx) || idx < 0) return;
      const fromStrip = Boolean(
        event.target && sr && sr.activeElement === event.target,
      );
      if (fromStrip) hideTip(this.tip);
      event.stopPropagation();
      this.focus = rowId;
      const needAll = idx >= INITIAL_ITEMS_SHOWN;
      const opening = this.open !== rowId;
      const wrap = detailWrapOf(sr, rowId);
      const sliding = Boolean(wrap && wrap._stop);
      if (opening) {
        if (this.open !== null) freezeRow(this.open);
        clearFrozen(rowId);
        pendingReveal = { rowId, idx };
        this.resetPlaces();
        this.open = rowId;
        this.all = needAll;
        this.pick = idx;
      } else {
        pendingReveal = sliding ? { rowId, idx } : null;
        if (needAll && !this.all) this.all = true;
        if (this.pick !== idx) this.resetPlaces();
        this.pick = idx;
      }
      this.syncStripPicks();
      const afterPaint = () => {
        if (!fromStrip) focusRowButton(sr, rowId);
        if (!opening && !sliding) {
          revealItem(rowId, idx);
        }
      };
      if (typeof this.$nextTick === "function") {
        this.$nextTick(afterPaint);
      } else {
        afterPaint();
      }
    },

    onStripTip(event) {
      if (inEmbeddedEvent(event)) return;
      const detail = event && event.detail;
      const text = detail && detail.text ? String(detail.text) : "";
      if (!text) {
        hideTip(this.tip);
        return;
      }
      placeTip(
        this.tip,
        text,
        {
          clientX: Number.isFinite(detail.x) ? detail.x : 0,
          clientY: Number.isFinite(detail.y) ? detail.y : 0,
        },
        this.$el.querySelector(":scope > .tip"),
        getWin(),
        { placement: "below" },
      );
    },

    onStripExit(event) {
      if (inEmbeddedEvent(event)) return;
      const tr =
        event && event.target && typeof event.target.closest === "function"
          ? event.target.closest("tr.row")
          : null;
      const rowId = tr && tr.dataset.row ? tr.dataset.row : null;
      if (!rowId) return;
      event.preventDefault();
      event.stopPropagation();
      this.focus = rowId;
      focusRowButton(sr, rowId);
    },

    onClick(event) {
      if (inEmbeddedEvent(event)) return;
      const summary =
        event && event.target && typeof event.target.closest === "function"
          ? event.target.closest("summary")
          : null;
      if (
        summary &&
        summary.parentElement &&
        summary.parentElement.tagName === "DETAILS"
      ) {
        const details = summary.parentElement;
        // Where the focus is in what closes, it goes to the summary: a browser
        // that doesn't focus a clicked summary, or a reader that activates it
        // from elsewhere, would leave the focus on a hidden element, which
        // loses it to the page.
        const root =
          typeof details.getRootNode === "function"
            ? details.getRootNode()
            : null;
        const active = root ? root.activeElement : null;
        const focusInside = Boolean(
          active && active !== summary && details.contains(active),
        );
        const open = detailsFold.toggle(details, event);
        if (details.classList.contains("f-within")) {
          this.onWithinToggle(open);
        }
        if (!open && focusInside && typeof summary.focus === "function") {
          summary.focus({ preventScroll: true });
        }
      }
    },

    onFocusIn(event) {
      if (inEmbeddedEvent(event)) return;
      const target = targetElement(event);
      const tr =
        target && typeof target.closest === "function"
          ? target.closest("tr.row")
          : null;
      if (tr && tr.dataset.row) {
        this.focus = tr.dataset.row;
      }
      const fBtn =
        target && typeof target.closest === "function"
          ? target.closest("button.f-btn")
          : null;
      if (fBtn && fBtn.dataset.findingId) {
        this.findingFocus = fBtn.dataset.findingId;
      }
    },

    slideRow(wrap, rowId) {
      const openNow = this.open === rowId;
      const first = wrap._open === undefined;
      slider.slide(wrap, openNow, {
        instant: first,
        then: openNow
          ? () => {
              if (!pendingReveal || pendingReveal.rowId !== rowId) return;
              const { idx } = pendingReveal;
              pendingReveal = null;
              const run = () => revealItem(rowId, idx);
              if (typeof this.$nextTick === "function") {
                this.$nextTick(run);
              } else {
                run();
              }
            }
          : null,
      });
    },

    slideLegend(wrap) {
      const openNow = this.legendOpen;
      const first = wrap._open === undefined;
      slider.slide(wrap, openNow, { instant: first });
    },

    legendExpanded() {
      return String(this.legendOpen);
    },

    toggleLegend() {
      if (this.legendOpen) {
        freezeLegend();
        this.legendOpen = false;
      } else {
        clearFrozenLegend();
        this.legendOpen = true;
      }
    },

    closeLegend() {
      if (!this.legendOpen) return;
      freezeLegend();
      this.legendOpen = false;
      focusLegendButton(sr);
    },

    isTab(id) {
      return this.tab === id;
    },

    tabSelected(id) {
      return String(this.tab === id);
    },

    setTab(id) {
      if (this.tabs.some((t) => t.id === id)) {
        if (id === "layout") this.layoutVisited = true;
        this.tab = id;
      }
    },

    isOrder(value) {
      return this.order === value;
    },

    orderPressed(value) {
      return String(this.order === value);
    },

    setOrder(next) {
      if (next !== "table" && next !== "attention") return;
      this.order = next;
    },

    isOpen(rowId) {
      return this.open === rowId;
    },

    rowExpanded(rowId) {
      return String(this.open === rowId);
    },

    rowTabIndex(rowId) {
      const active = this.focus || firstIds[0] || null;
      return active === rowId ? 0 : -1;
    },

    rowFoldedAttr(row) {
      return row && row.folded ? "1" : null;
    },

    toggleRow(rowId, event) {
      if (isPickClick(event)) return;
      if (event && event.target && event.target.closest("a")) return;
      pendingReveal = null;
      this.focus = rowId;
      if (this.open === rowId) {
        freezeRow(rowId);
        this.resetPlaces();
        this.open = null;
      } else {
        if (this.open !== null) freezeRow(this.open);
        clearFrozen(rowId);
        this.resetPlaces();
        this.open = rowId;
        this.all = false;
        this.pick = null;
      }
      if (typeof this.$nextTick === "function") {
        this.$nextTick(() => focusRowButton(sr, rowId));
      }
    },

    openRow(rowId) {
      pendingReveal = null;
      this.focus = rowId;
      if (this.open !== rowId) {
        if (this.open !== null) freezeRow(this.open);
        clearFrozen(rowId);
        this.resetPlaces();
        this.open = rowId;
        this.all = false;
        this.pick = null;
      }
      const win = getWin();
      const run = () => {
        whenPanelShown(linesPanelOf(sr), win, () => {
          scrollRowIntoView(sr, rowId, win);
          focusRowButton(sr, rowId);
        });
      };
      if (typeof this.$nextTick === "function") {
        this.$nextTick(run);
      } else {
        run();
      }
    },

    visibleItems(row) {
      const items = row && Array.isArray(row.items) ? row.items : [];
      if (this.all || items.length <= INITIAL_ITEMS_SHOWN) return items;
      return items.slice(0, INITIAL_ITEMS_SHOWN);
    },

    onToggleAll(event) {
      if (event) event.stopPropagation();
      const win = getWin();
      const sec =
        event && event.target && typeof event.target.closest === "function"
          ? event.target.closest(".dsec")
          : null;
      const wrap = sec ? sec.querySelector(".items-wrap") : null;
      if (!wrap || prefersReducedMotion(win)) {
        this.all = !this.all;
        if (
          !this.all &&
          this.pick !== null &&
          this.pick >= INITIAL_ITEMS_SHOWN
        ) {
          this.resetPlaces();
          this.pick = null;
        }
        return;
      }
      const from = wrap.getBoundingClientRect().height;
      if (!this.all) {
        // Lock current height before Alpine inserts the extra rows so no
        // expanded frame flashes prior to starting the height transition.
        wrap.style.overflow = "clip";
        wrap.style.height = `${from}px`;
        this.all = true;
        const measureAndGrow = () => {
          const tbl = wrap.querySelector("table.items");
          const to = tbl ? tbl.getBoundingClientRect().height : from;
          animateHeightTo(wrap, from, to, { win });
        };
        if (typeof this.$nextTick === "function") {
          this.$nextTick(measureAndGrow);
        } else {
          measureAndGrow();
        }
      } else {
        const tbl = wrap.querySelector("table.items");
        const trs = tbl ? tbl.querySelectorAll("tbody tr") : [];
        const lastKept = trs[Math.min(INITIAL_ITEMS_SHOWN, trs.length) - 1];
        const to =
          tbl && lastKept
            ? Math.max(
                0,
                lastKept.getBoundingClientRect().bottom -
                  tbl.getBoundingClientRect().top,
              )
            : 0;
        animateHeightTo(wrap, from, to, {
          win,
          onFinish: () => {
            this.all = false;
            if (this.pick !== null && this.pick >= INITIAL_ITEMS_SHOWN) {
              this.resetPlaces();
              this.pick = null;
            }
          },
        });
      }
    },

    moreItemsLabel(row) {
      const items = row && Array.isArray(row.items) ? row.items : [];
      if (this.all) return `the worst ${INITIAL_ITEMS_SHOWN} alone`;
      let lastHeld = null;
      for (let i = items.length - 1; i >= 0; i--) {
        if (items[i].held && items[i].share_text) {
          lastHeld = items[i].share_text;
          break;
        }
      }
      return lastHeld
        ? `all ${items.length}, the least at ${lastHeld}`
        : `all ${items.length}`;
    },

    isPicked(index) {
      return this.pick === index;
    },

    resetPlaces() {
      this.placesAll = false;
      this.placesClosing = false;
      if (!sr) return;
      for (const wrap of sr.querySelectorAll(".ir-places-wrap")) {
        if (wrap._stopHeightAnim) wrap._stopHeightAnim();
        wrap.style.transition = "";
        wrap.style.height = "";
        wrap.style.overflow = "";
      }
    },

    showRestPlaces(item) {
      return Boolean(
        item && item.places_rest && (this.placesAll || this.placesClosing),
      );
    },

    placesExpandedAttr() {
      return String(this.placesAll);
    },

    placesToggleLabel(item) {
      if (!item) return "";
      return this.placesAll ? item.places_less_label : item.places_more_label;
    },

    onTogglePlaces(item, event) {
      if (event) event.stopPropagation();
      if (!item || !item.places_more_count) return;
      const win = getWin();
      const block =
        event && event.target && typeof event.target.closest === "function"
          ? event.target.closest(".ir-places")
          : null;
      const wrap = block
        ? block.querySelector(":scope > .ir-places-wrap")
        : null;
      if (!wrap || prefersReducedMotion(win)) {
        this.placesAll = !this.placesAll;
        this.placesClosing = false;
        return;
      }
      if (wrap._stopHeightAnim) wrap._stopHeightAnim();
      const from = wrap.getBoundingClientRect().height;
      if (!this.placesAll) {
        this.placesClosing = false;
        wrap.style.overflow = "clip";
        wrap.style.height = `${from}px`;
        this.placesAll = true;
        const measureAndGrow = () => {
          const rest = wrap.querySelector(":scope > .ir-places-rest");
          const to = rest ? rest.getBoundingClientRect().height : from;
          animateHeightTo(wrap, from, to, { win });
        };
        if (typeof this.$nextTick === "function") {
          this.$nextTick(measureAndGrow);
        } else {
          measureAndGrow();
        }
      } else {
        this.placesClosing = true;
        this.placesAll = false;
        animateHeightTo(wrap, from, 0, {
          win,
          onFinish: () => {
            this.placesClosing = false;
          },
        });
      }
    },

    onPickItem(event, index) {
      if (event) event.stopPropagation();
      this.resetPlaces();
      this.pick = this.pick === index ? null : index;
    },

    onItemKey(event, index) {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        event.stopPropagation();
        this.resetPlaces();
        this.pick = this.pick === index ? null : index;
      }
    },

    pickedItem(row) {
      if (this.pick === null) return null;
      const items = this.visibleItems(row);
      return items[this.pick] || null;
    },

    onHover(event) {
      if (inEmbeddedEvent(event)) {
        hideTip(this.tip);
        return;
      }
      const target = findTipTarget(event, sr);
      const text = target ? target.getAttribute("data-tip") : "";
      if (!text) {
        hideTip(this.tip);
        return;
      }
      placeTip(
        this.tip,
        text,
        event,
        this.$el.querySelector(":scope > .tip"),
        getWin(),
        { placement: "below" },
      );
    },

    onUnhover() {
      hideTip(this.tip);
    },

    tipStyle() {
      return tipStyle(this.tip);
    },

    onWithinToggle(open) {
      this.withinOpen = Boolean(open);
      if (!open) {
        this.closeAllFolds();
        if (
          this.pickedFinding !== null &&
          findLayoutItem(this.layoutWithin, this.pickedFinding)
        ) {
          this.clearFinding();
        }
        if (
          this.findingFocus !== null &&
          findLayoutItem(this.layoutWithin, this.findingFocus)
        ) {
          this.findingFocus = null;
        }
      }
    },

    isFoldExpanded(foldId) {
      return Boolean(this.expandedFolds && this.expandedFolds[foldId]);
    },

    isFoldMounted(foldId) {
      return Boolean(
        (this.expandedFolds && this.expandedFolds[foldId]) ||
        (this.closingFolds && this.closingFolds[foldId]),
      );
    },

    foldExpandedAttr(foldId) {
      return String(this.isFoldExpanded(foldId));
    },

    foldToggleLabel(fold) {
      if (!fold) return "";
      return this.isFoldExpanded(fold.id) ? fold.close_label : fold.open_label;
    },

    stopFoldWrapAnimations(container) {
      if (!container) return;
      for (const wrap of container.querySelectorAll(".f-fold-wrap")) {
        if (wrap._stopHeightAnim) wrap._stopHeightAnim();
        wrap.style.transition = "";
        wrap.style.height = "";
        wrap.style.overflow = "";
      }
    },

    closeAllFolds() {
      this.expandedFolds = {};
      this.closingFolds = {};
      this.stopFoldWrapAnimations(withinDetailsOf(sr));
    },

    closeFoldsForGroup(grp) {
      if (!grp || !Array.isArray(grp.items)) return;
      const toRemove = new Set();
      for (const entry of grp.items) {
        if (entry && entry.folded && entry.openable) toRemove.add(entry.id);
      }
      if (toRemove.size === 0) return;
      const nextExpanded = { ...this.expandedFolds };
      const nextClosing = { ...this.closingFolds };
      let changedExpanded = false;
      let changedClosing = false;
      for (const id of toRemove) {
        if (nextExpanded[id]) {
          delete nextExpanded[id];
          changedExpanded = true;
        }
        if (nextClosing[id]) {
          delete nextClosing[id];
          changedClosing = true;
        }
      }
      if (changedExpanded) this.expandedFolds = nextExpanded;
      if (changedClosing) this.closingFolds = nextClosing;
      if (sr) {
        for (const el of sr.querySelectorAll(".f-group")) {
          if (
            el.dataset.section === grp.section &&
            el.dataset.row === grp.row_id
          ) {
            this.stopFoldWrapAnimations(el);
          }
        }
      }
    },

    onToggleFold(fold, event) {
      if (event) event.stopPropagation();
      if (!fold || !fold.openable) return;
      const foldId = fold.id;
      const win = getWin();
      const entryEl =
        event && event.target && typeof event.target.closest === "function"
          ? event.target.closest(".f-entry.f-folded")
          : null;
      const wrap = entryEl
        ? entryEl.querySelector(":scope > .f-fold-wrap")
        : null;
      const open = this.isFoldExpanded(foldId);
      const clearClosedMemberState = () => {
        if (this.pickedFinding !== null) {
          const picked = findLayoutItem(this.layoutWithin, this.pickedFinding);
          if (picked && picked.fold && picked.fold.id === foldId) {
            this.clearFinding();
          }
        }
        if (this.findingFocus !== null) {
          const focused = findLayoutItem(this.layoutWithin, this.findingFocus);
          if (focused && focused.fold && focused.fold.id === foldId) {
            this.findingFocus = foldId;
          }
        }
      };
      if (!wrap || prefersReducedMotion(win)) {
        const next = { ...this.expandedFolds };
        const nextClosing = { ...this.closingFolds };
        delete nextClosing[foldId];
        this.closingFolds = nextClosing;
        if (open) {
          delete next[foldId];
          this.expandedFolds = next;
          clearClosedMemberState();
        } else {
          next[foldId] = true;
          this.expandedFolds = next;
        }
        return;
      }
      if (wrap._stopHeightAnim) wrap._stopHeightAnim();
      const from = wrap.getBoundingClientRect().height;
      if (!open) {
        const nextClosing = { ...this.closingFolds };
        delete nextClosing[foldId];
        this.closingFolds = nextClosing;
        wrap.style.overflow = "clip";
        wrap.style.height = `${from}px`;
        this.expandedFolds = { ...this.expandedFolds, [foldId]: true };
        const measureAndGrow = () => {
          const list = wrap.querySelector(":scope > .f-fold-list");
          const to = list ? list.getBoundingClientRect().height : from;
          animateHeightTo(wrap, from, to, { win });
        };
        if (typeof this.$nextTick === "function") {
          this.$nextTick(measureAndGrow);
        } else {
          measureAndGrow();
        }
      } else {
        const nextExpanded = { ...this.expandedFolds };
        delete nextExpanded[foldId];
        this.closingFolds = { ...this.closingFolds, [foldId]: true };
        this.expandedFolds = nextExpanded;
        clearClosedMemberState();
        animateHeightTo(wrap, from, 0, {
          win,
          onFinish: () => {
            const nc = { ...this.closingFolds };
            delete nc[foldId];
            this.closingFolds = nc;
          },
        });
      }
    },

    isGroupExpanded(groupKey) {
      return Boolean(this.expandedGroups && this.expandedGroups[groupKey]);
    },

    visibleGroupItems(grp) {
      return visibleItemsOf(grp, this.expandedGroups, INITIAL_ITEMS_SHOWN);
    },

    moreGroupItemsLabel(grp) {
      return groupMoreLabel(
        grp,
        this.isGroupExpanded(groupExpandKey(grp)),
        INITIAL_ITEMS_SHOWN,
      );
    },

    onToggleGroupAll(grp, event) {
      if (event) event.stopPropagation();
      const groupKey = groupExpandKey(grp);
      if (!groupKey) return;
      const win = getWin();
      const groupEl =
        event && event.target && typeof event.target.closest === "function"
          ? event.target.closest(".f-group")
          : null;
      const wrap = groupEl ? groupEl.querySelector(".f-list-wrap") : null;
      const expanded = this.isGroupExpanded(groupKey);
      const clearHiddenState = () => {
        this.closeFoldsForGroup(grp);
        if (this.pickedFinding !== null) {
          const picked = findLayoutItemInSections(
            this.layoutShortfalls,
            this.layoutWithin,
            this.pickedFinding,
          );
          if (
            picked &&
            groupExpandKey(picked.group) === groupKey &&
            (picked.pos >= INITIAL_ITEMS_SHOWN || picked.fold !== null)
          ) {
            this.clearFinding();
          }
        }
        if (this.findingFocus !== null) {
          const focused = findLayoutItemInSections(
            this.layoutShortfalls,
            this.layoutWithin,
            this.findingFocus,
          );
          if (
            focused &&
            groupExpandKey(focused.group) === groupKey &&
            (focused.pos >= INITIAL_ITEMS_SHOWN || focused.fold !== null)
          ) {
            this.findingFocus = null;
          }
        }
      };
      if (!wrap || prefersReducedMotion(win)) {
        this.expandedGroups = { ...this.expandedGroups, [groupKey]: !expanded };
        if (expanded) clearHiddenState();
        return;
      }
      const from = wrap.getBoundingClientRect().height;
      if (!expanded) {
        wrap.style.overflow = "clip";
        wrap.style.height = `${from}px`;
        this.expandedGroups = { ...this.expandedGroups, [groupKey]: true };
        const measureAndGrow = () => {
          const list = wrap.querySelector(".f-list");
          const to = list ? list.getBoundingClientRect().height : from;
          animateHeightTo(wrap, from, to, { win });
        };
        if (typeof this.$nextTick === "function") {
          this.$nextTick(measureAndGrow);
        } else {
          measureAndGrow();
        }
      } else {
        const list = wrap.querySelector(".f-list");
        const entries = list ? list.querySelectorAll(":scope > .f-entry") : [];
        const keptCount = Math.min(INITIAL_ITEMS_SHOWN, entries.length);
        const lastKept = entries[keptCount - 1];
        // Subtract any open folded sub-lists within the kept first 8 entries
        // since collapsing the group also closes its open folded entries.
        let openFoldsHeight = 0;
        for (let i = 0; i < keptCount; i++) {
          const fw = entries[i].querySelector(":scope > .f-fold-wrap");
          if (fw) openFoldsHeight += fw.getBoundingClientRect().height;
        }
        const to =
          list && lastKept
            ? Math.max(
                0,
                lastKept.getBoundingClientRect().bottom -
                  list.getBoundingClientRect().top -
                  openFoldsHeight,
              )
            : 0;
        animateHeightTo(wrap, from, to, {
          win,
          onFinish: () => {
            this.expandedGroups = { ...this.expandedGroups, [groupKey]: false };
            clearHiddenState();
          },
        });
      }
    },

    mountLayout(slot) {
      // Read `this.tab` unconditionally so Alpine re-runs this effect when
      // switching to the "On the layout" tab.
      const active = this.tab === "layout";
      if (!active || !layoutView || !slot) return;
      if (layoutView.parentElement !== slot) {
        if (!layoutView._layoutView && layoutView.parentElement) {
          activateEmbeddedViews(layoutView.parentElement);
        }
        const api = layoutApi();
        if (api && typeof api.configure === "function") {
          api.configure({ hideTitle: true, slimInspector: true });
        }
        layoutView.style.height = "100%";
        slot.append(layoutView);
      }
      if (pendingLayoutFocus) {
        const finding = pendingLayoutFocus;
        pendingLayoutFocus = null;
        this.applyFindingFocus(finding);
      }
    },

    applyFindingFocus(finding) {
      const api = layoutApi();
      if (!finding || !finding.focus) {
        if (api) api.focus(null);
        this.pickedMissing = "";
        return;
      }
      if (!api) {
        this.pickedMissing = "";
        return;
      }
      const spec = JSON.parse(JSON.stringify(finding.focus));
      const result = api.focus(spec);
      this.pickedMissing = describeMissing(result, finding);
    },

    toggleFinding(finding) {
      if (!finding) return;
      this.findingFocus = finding.id;
      if (this.pickedFinding === finding.id) {
        this.clearFinding();
        return;
      }
      this.pickedFinding = finding.id;
      this.applyFindingFocus(finding);
    },

    clearFinding() {
      pendingLayoutFocus = null;
      this.pickedFinding = null;
      this.pickedMissing = "";
      const api = layoutApi();
      if (api) api.focus(null);
    },

    onLayoutFocus(event) {
      if (!event || !layoutView) return;
      const src = event.target;
      if (src !== layoutView && (!src || !layoutView.contains(src))) return;
      if (event.detail === null) {
        pendingLayoutFocus = null;
        this.pickedFinding = null;
        this.pickedMissing = "";
      }
    },

    isFindingPicked(id) {
      return this.pickedFinding === id;
    },

    findingPressed(id) {
      return String(this.pickedFinding === id);
    },

    findingTabIndex(id) {
      const groups = visibleLayoutGroups(
        this.layoutShortfalls,
        this.layoutWithin,
        this.withinOpen,
      );
      const active = activeFindingTabId(
        groups,
        this.expandedGroups,
        this.findingFocus,
        INITIAL_ITEMS_SHOWN,
        this.expandedFolds,
      );
      return active === id ? 0 : -1;
    },

    showItemOnLayout(rowId, itemIndex, event) {
      if (event) event.stopPropagation();
      if (!this.hasLayout || !rowId || !Number.isInteger(itemIndex)) return;
      const id = `${rowId}:${itemIndex}`;
      const found = findLayoutItemInSections(
        this.layoutShortfalls,
        this.layoutWithin,
        id,
      );
      if (!found) return;
      const { section, group, item, pos, fold } = found;
      const needWithin = section === "within";
      const groupKey = groupExpandKey(group);
      this.layoutVisited = true;
      if (needWithin) {
        this.withinOpen = true;
      }
      if (pos >= INITIAL_ITEMS_SHOWN && !this.isGroupExpanded(groupKey)) {
        this.expandedGroups = {
          ...this.expandedGroups,
          [groupKey]: true,
        };
      }
      if (fold && !this.isFoldExpanded(fold.id)) {
        const nextClosing = { ...this.closingFolds };
        delete nextClosing[fold.id];
        this.closingFolds = nextClosing;
        this.expandedFolds = {
          ...this.expandedFolds,
          [fold.id]: true,
        };
      }
      this.pickedFinding = item.id;
      this.findingFocus = item.id;
      const alreadyOnLayout = this.tab === "layout";
      if (!alreadyOnLayout) {
        pendingLayoutFocus = item;
        this.tab = "layout";
      }
      const win = getWin();
      const reveal = (retries) => {
        if (needWithin) {
          const det = withinDetailsOf(sr);
          if (det) detailsFold.show(det, true);
        }
        if (pendingLayoutFocus === item) {
          pendingLayoutFocus = null;
          this.applyFindingFocus(item);
        } else if (alreadyOnLayout) {
          this.applyFindingFocus(item);
        }
        whenPanelShown(layoutPanelOf(sr), win, () => {
          if (needWithin) {
            const det = withinDetailsOf(sr);
            if (det) detailsFold.show(det, true);
          }
          const focused = focusFindingButton(sr, item.id, win, {
            block: "center",
            instant: !alreadyOnLayout,
            wholeEntry: true,
          });
          if (!focused && retries > 0) {
            if (typeof this.$nextTick === "function") {
              this.$nextTick(() => reveal(retries - 1));
            } else {
              reveal(retries - 1);
            }
          }
        });
      };
      if (typeof this.$nextTick === "function") {
        this.$nextTick(() => reveal(2));
      } else {
        reveal(0);
      }
    },

    openLineFromSummary(rowId, event) {
      if (event) event.stopPropagation();
      if (!rowId) return;
      this.tab = "lines";
      this.openRow(rowId);
    },

    openFindingLine(finding, event) {
      if (event) event.stopPropagation();
      if (!finding || !finding.row_id) return;
      const rowId = finding.row_id;
      const idx = finding.item_index;
      const needAll = Number.isInteger(idx) && idx >= INITIAL_ITEMS_SHOWN;
      this.tab = "lines";
      this.focus = rowId;
      const opening = this.open !== rowId;
      if (opening) {
        if (this.open !== null) freezeRow(this.open);
        clearFrozen(rowId);
        pendingReveal = Number.isInteger(idx) ? { rowId, idx } : null;
        this.resetPlaces();
        this.open = rowId;
        this.all = needAll;
        this.pick = Number.isInteger(idx) ? idx : null;
      } else {
        pendingReveal = null;
        if (needAll && !this.all) this.all = true;
        const nextPick = Number.isInteger(idx) ? idx : null;
        if (this.pick !== nextPick) this.resetPlaces();
        this.pick = nextPick;
      }
      this.syncStripPicks();
      const win = getWin();
      const afterPaint = () => {
        whenPanelShown(linesPanelOf(sr), win, () => {
          scrollRowIntoView(sr, rowId, win);
          focusRowButton(sr, rowId);
          if (!opening && Number.isInteger(idx)) {
            revealItem(rowId, idx);
          }
        });
      };
      if (typeof this.$nextTick === "function") {
        this.$nextTick(afterPaint);
      } else {
        afterPaint();
      }
    },

    onKey(event) {
      if (inEmbeddedEvent(event)) return;
      const key = event.key;
      const target = targetElement(event);
      if (this.tab === "layout") {
        if (key === "Escape") {
          if (this.pickedFinding !== null) {
            event.preventDefault();
            const cur = this.pickedFinding;
            this.clearFinding();
            focusFindingButton(sr, cur, getWin());
          }
          return;
        }
        if (
          key !== "ArrowDown" &&
          key !== "ArrowUp" &&
          key !== "Home" &&
          key !== "End" &&
          key !== "Enter" &&
          key !== " "
        ) {
          return;
        }
        if (
          (key === "Enter" || key === " ") &&
          ownsLayoutActivationKey(target)
        ) {
          return;
        }
        if (ownsArrowKey(target)) {
          return;
        }
        const groups = visibleLayoutGroups(
          this.layoutShortfalls,
          this.layoutWithin,
          this.withinOpen,
        );
        const ids = orderedVisibleIds(
          groups,
          this.expandedGroups,
          INITIAL_ITEMS_SHOWN,
          this.expandedFolds,
        );
        if (ids.length === 0) return;
        const btn =
          target && typeof target.closest === "function"
            ? target.closest("button.f-btn")
            : null;
        const current = (btn && btn.dataset.findingId) || this.findingFocus;
        const idx = ids.indexOf(current);
        if (key === "ArrowDown") {
          event.preventDefault();
          const next = ids[idx < 0 ? 0 : Math.min(idx + 1, ids.length - 1)];
          this.findingFocus = next;
          focusFindingButton(sr, next, getWin());
        } else if (key === "ArrowUp") {
          event.preventDefault();
          const prev = ids[idx <= 0 ? 0 : idx - 1];
          this.findingFocus = prev;
          focusFindingButton(sr, prev, getWin());
        } else if (key === "Home") {
          event.preventDefault();
          this.findingFocus = ids[0];
          focusFindingButton(sr, ids[0], getWin());
        } else if (key === "End") {
          event.preventDefault();
          this.findingFocus = ids[ids.length - 1];
          focusFindingButton(sr, ids[ids.length - 1], getWin());
        } else if (key === "Enter" || key === " ") {
          event.preventDefault();
          const curId = current || ids[0];
          const found = findLayoutItem(groups, curId);
          if (found) this.toggleFinding(found.item);
        }
        return;
      }
      if (this.tab !== "lines") return;
      if (
        key === "Tab" &&
        !event.altKey &&
        !event.ctrlKey &&
        !event.metaKey &&
        isStrip(target)
      ) {
        // Move focus back to this row's disclosure without preventing default
        // so both Tab and Shift+Tab advance from the row's roving tab stop
        // (leaving the table rather than Shift+Tab landing on this row's disc).
        const tr =
          typeof target.closest === "function"
            ? target.closest("tr.row")
            : null;
        const disc = tr ? tr.querySelector("button.disc") : null;
        if (disc) disc.focus({ preventScroll: true });
        return;
      }
      if (
        key === "ArrowRight" &&
        !event.altKey &&
        !event.ctrlKey &&
        !event.metaKey
      ) {
        const disc =
          target && typeof target.closest === "function"
            ? target.closest("button.disc")
            : null;
        if (disc) {
          const tr = disc.closest("tr.row");
          const stripHost = rowStripHost(tr);
          if (stripHost) {
            event.preventDefault();
            if (tr && tr.dataset.row) this.focus = tr.dataset.row;
            stripHost.focus({ preventScroll: true });
          }
        }
        return;
      }
      if (key === "Escape") {
        if (
          this.legendOpen &&
          target &&
          typeof target.closest === "function" &&
          target.closest(".lwrap, .legend-seg")
        ) {
          event.preventDefault();
          this.closeLegend();
          return;
        }
        if (this.open !== null) {
          event.preventDefault();
          pendingReveal = null;
          const closedId = this.open;
          freezeRow(closedId);
          this.resetPlaces();
          this.open = null;
          this.focus = closedId;
          focusRowButton(sr, closedId);
        }
        return;
      }
      if (
        key !== "ArrowDown" &&
        key !== "ArrowUp" &&
        key !== "Home" &&
        key !== "End" &&
        key !== "Enter" &&
        key !== " "
      ) {
        return;
      }
      if ((key === "Enter" || key === " ") && ownsActivationKey(target)) {
        return;
      }
      if (ownsArrowKey(target)) {
        return;
      }
      const ids = orderedRowIds(this.parts, this.order);
      if (ids.length === 0) return;
      const focusedRow =
        target && typeof target.closest === "function"
          ? target.closest("tr.row")
          : null;
      const currentFocus = (focusedRow && focusedRow.dataset.row) || this.focus;
      const idx = ids.indexOf(currentFocus);
      if (key === "ArrowDown") {
        event.preventDefault();
        const next = ids[idx < 0 ? 0 : Math.min(idx + 1, ids.length - 1)];
        this.focus = next;
        focusRowButton(sr, next);
      } else if (key === "ArrowUp") {
        event.preventDefault();
        const prev = ids[idx <= 0 ? 0 : idx - 1];
        this.focus = prev;
        focusRowButton(sr, prev);
      } else if (key === "Home") {
        event.preventDefault();
        this.focus = ids[0];
        focusRowButton(sr, ids[0]);
      } else if (key === "End") {
        event.preventDefault();
        this.focus = ids[ids.length - 1];
        focusRowButton(sr, ids[ids.length - 1]);
      } else if (key === "Enter" || key === " ") {
        if (
          target &&
          typeof target.closest === "function" &&
          target.closest("button.disc")
        ) {
          // Clicking the disclosure button already handles Enter/Space natively.
          return;
        }
        event.preventDefault();
        const cur = this.focus || ids[0];
        this.toggleRow(cur, null);
      }
    },

    mountRich,
  };
}
