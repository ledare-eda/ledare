// Alpine component for the sign-off view (ledare/view/signoff).

import {
  animateHeightTo,
  createDetailsController,
  createSlideController,
  freezeElement,
  prefersReducedMotion,
} from "../../common/js/fold.mjs";
import {
  findTipTarget,
  hideTip,
  placeTip,
  tipStyle,
} from "../../common/js/tip.mjs";
import {
  PICK_EVENT,
  isPickClick,
  isStrip,
  setPick,
  strip as drawStrip,
  update as updateStrip,
} from "../../common/strip/js/strip.mjs";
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

// Normalizes an event target (possibly a Text node) to an Element.
function targetElement(event) {
  const raw =
    event && typeof event.composedPath === "function"
      ? event.composedPath()[0]
      : event && event.target;
  if (!raw) return null;
  return raw.nodeType === 1 ? raw : raw.parentElement || null;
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

// True when `target` is inside an editable/select control that owns arrow keys.
function ownsArrowKey(target) {
  if (!target || typeof target.closest !== "function") return false;
  return Boolean(target.closest("input, select, textarea"));
}

// Builds the Alpine component bound to `.signoff`. Every reactive property is
// declared explicitly so an enclosing host `x-data` never leaks into it.
export function signoffComponent(data, sr) {
  const init = initialState(data);
  const parts = Array.isArray(data.parts) ? data.parts : [];
  const tabs = Array.isArray(data.tabs) ? data.tabs : [];
  const leftOutOk = Array.isArray(data.left_out_ok) ? data.left_out_ok : [];
  const legendStrips = Array.isArray(data.legend_strips)
    ? data.legend_strips
    : [];
  const firstIds = orderedRowIds(parts, init.order);

  // Unwatched mirror of `(open, pick)` so mounting a strip reads the current
  // pick without subscribing every row's strip to reactive open/pick changes.
  let activeOpen = init.open;
  let activePick = init.pick;
  // Item to scroll into view once its row's opening fold finishes animating.
  let pendingReveal = null;

  const getWin = () =>
    sr && sr.ownerDocument ? sr.ownerDocument.defaultView : null;
  const getReflowRoot = () => (sr ? sr.host : null);
  const slider = createSlideController({ getWin, getReflowRoot });
  const detailsFold = createDetailsController({ getWin });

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
    tip: { on: false, text: "", x: 0, y: 0 },
    badge: data.badge || "",
    label: data.label || "Sign-off",
    hasEstimates: Boolean(data.has_estimates),
    hasOwnTransients: Boolean(data.has_own_transients),
    legendStrips,
    tabs,
    parts,
    leftOutOk,

    init() {
      this.$el.addEventListener(PICK_EVENT, (event) => this.onStripPick(event));
      this.$watch("open", () => this.$nextTick(() => this.syncStripPicks()));
      this.$watch("pick", () => this.$nextTick(() => this.syncStripPicks()));
      this.$watch("order", () => this.$nextTick(() => this.syncStripPicks()));
    },

    entries() {
      return tableEntries(this.parts, this.order);
    },

    mountRowStrip(slot, row) {
      if (!slot || !row || !row.share || !row.share.strip) return;
      const desc = row.share.strip;
      if (slot._soStrip === desc && isStrip(slot.firstElementChild)) return;
      slot._soStrip = desc;
      const chosen = activeOpen === row.id ? activePick : null;
      const existing = slot.firstElementChild;
      if (isStrip(existing)) {
        updateStrip(existing, desc);
        setPick(existing, chosen);
      } else {
        slot.textContent = "";
        slot.append(drawStrip(desc, chosen));
      }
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
        this.open = rowId;
        this.all = needAll;
        this.pick = idx;
      } else {
        pendingReveal = sliding ? { rowId, idx } : null;
        if (needAll && !this.all) this.all = true;
        this.pick = idx;
      }
      this.syncStripPicks();
      const afterPaint = () => {
        focusRowButton(sr, rowId);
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

    onClick(event) {
      const summary =
        event && event.target && typeof event.target.closest === "function"
          ? event.target.closest("summary")
          : null;
      if (
        summary &&
        summary.parentElement &&
        summary.parentElement.tagName === "DETAILS"
      ) {
        detailsFold.toggle(summary.parentElement, event);
      }
    },

    onFocusIn(event) {
      const target = targetElement(event);
      const tr =
        target && typeof target.closest === "function"
          ? target.closest("tr.row")
          : null;
      if (tr && tr.dataset.row) {
        this.focus = tr.dataset.row;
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
        this.open = null;
      } else {
        if (this.open !== null) freezeRow(this.open);
        clearFrozen(rowId);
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
        this.open = rowId;
        this.all = false;
        this.pick = null;
      }
      const run = () => {
        scrollRowIntoView(sr, rowId, getWin());
        focusRowButton(sr, rowId);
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

    onPickItem(event, index) {
      if (event) event.stopPropagation();
      this.pick = this.pick === index ? null : index;
    },

    onItemKey(event, index) {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        event.stopPropagation();
        this.pick = this.pick === index ? null : index;
      }
    },

    pickedItem(row) {
      if (this.pick === null) return null;
      const items = this.visibleItems(row);
      return items[this.pick] || null;
    },

    onHover(event) {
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

    onKey(event) {
      if (this.tab !== "lines") return;
      const key = event.key;
      const target = targetElement(event);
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
