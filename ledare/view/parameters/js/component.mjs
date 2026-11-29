// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Alpine component for Ledare's Parameters & Requirements view
// (`ledare/view/parameters`).

import {
  createDetailsController,
  createSlideController,
  freezeElement,
  prefersReducedMotion,
} from "../../common/js/fold.mjs";
import { announceProbe, probeGroupOf } from "../../common/js/probe.mjs";
import {
  findTipTarget,
  hideTip,
  placeTip,
  tipStyle,
} from "../../common/js/tip.mjs";
import { INITIAL_VIAS_SHOWN, initialState } from "./state.mjs";

const SVG_NS = "http://www.w3.org/2000/svg";

function svgEl(doc, tag, attrs, text) {
  const el = doc.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) {
    el.setAttribute(k, String(v));
  }
  if (text !== undefined) el.textContent = text;
  return el;
}

// Binary min-heap helpers for O(N log N) interval-end row packing on dense
// EdgePin rulers (ordered by smallest interval right end, breaking ties by row).
function rowLess(a, b) {
  return a.right < b.right || (a.right === b.right && a.row < b.row);
}

function heapPush(heap, entry) {
  heap.push(entry);
  let i = heap.length - 1;
  while (i > 0) {
    const p = (i - 1) >> 1;
    if (!rowLess(heap[i], heap[p])) break;
    const tmp = heap[p];
    heap[p] = heap[i];
    heap[i] = tmp;
    i = p;
  }
}

function heapReplaceMin(heap, entry) {
  heap[0] = entry;
  let i = 0;
  const n = heap.length;
  for (;;) {
    const l = (i << 1) + 1;
    const r = l + 1;
    let smallest = i;
    if (l < n && rowLess(heap[l], heap[smallest])) smallest = l;
    if (r < n && rowLess(heap[r], heap[smallest])) smallest = r;
    if (smallest === i) break;
    const tmp = heap[i];
    heap[i] = heap[smallest];
    heap[smallest] = tmp;
    i = smallest;
  }
}

// Maximum characters rendered inside a 320-unit EdgePin SVG viewBox
// (`[4, 316]` inner span; 50 * 5.5 + 8 = 283 <= 312, leaving margin even for
// slightly wider monospace fonts so long port names never clip at either end).
const MAX_RULER_LABEL_CHARS = 50;

function fitRulerLabel(tk) {
  const full = String(tk.label || "");
  const chars = Array.from(full);
  if (chars.length <= MAX_RULER_LABEL_CHARS) {
    return { text: full, charLen: chars.length, truncated: false, full };
  }
  const coord = typeof tk.coord_text === "string" ? tk.coord_text : "";
  const suffix = coord ? ` ${coord}` : "";
  const suffixChars = Array.from(suffix);
  if (suffix && suffixChars.length + 2 <= MAX_RULER_LABEL_CHARS) {
    const keep = MAX_RULER_LABEL_CHARS - suffixChars.length - 1;
    const text = `${chars.slice(0, keep).join("")}\u2026${suffix}`;
    return { text, charLen: MAX_RULER_LABEL_CHARS, truncated: true, full };
  }
  const text = `${chars.slice(0, MAX_RULER_LABEL_CHARS - 1).join("")}\u2026`;
  return { text, charLen: MAX_RULER_LABEL_CHARS, truncated: true, full };
}

function buildRulerSvg(doc, ruler) {
  const zx = Number.isFinite(ruler.zero_x) ? ruler.zero_x : 160;
  const ticks = Array.isArray(ruler.ticks) ? ruler.ticks : [];
  const nearZero = ticks.some((t) => Math.abs(t.x - zx) < 28);

  // Fit overlong labels inside the 320-unit viewBox, sort label intervals by
  // left edge, then greedily pack rows in O(N log N) via a min-heap keyed by
  // each active row's rightmost occupied x coordinate. Row 0 is checked first
  // (respecting the "0" tick reservation when !nearZero) so well-spaced pins
  // remain a single 33 px row while dense clusters never overlap or scan
  // linearly across occupied rows.
  const items = ticks.map((tk, idx) => {
    const fitted = fitRulerLabel(tk);
    const halfW = Math.max(18, fitted.charLen * 5.5 + 8) / 2;
    const minX = halfW + 4;
    const maxX = 316 - halfW;
    const lx = Math.max(minX, Math.min(maxX, tk.x));
    return {
      tk,
      idx,
      lx,
      left: lx - halfW,
      right: lx + halfW,
      label: fitted.text,
      fullLabel: fitted.full,
      truncated: fitted.truncated,
    };
  });
  items.sort((a, b) => a.left - b.left || a.right - b.right || a.idx - b.idx);

  const rowHeight = 12;
  const baseLabelY = 29;
  // Reserve bottom padding below the last baseline so 9 px monospace
  // descenders (`g`, `p`, `y`, `µ`) are never clipped by the SVG viewport.
  const descenderPad = 4;
  let row0Right = -Infinity;
  const heap = [];
  let nextRow = 1;
  const placed = [];
  for (const item of items) {
    const hitsZero = !nearZero && item.left < zx + 10 && item.right > zx - 10;
    let row;
    if (row0Right <= item.left && !hitsZero) {
      row = 0;
      row0Right = item.right;
    } else if (heap.length > 0 && heap[0].right <= item.left) {
      row = heap[0].row;
      heapReplaceMin(heap, { right: item.right, row });
    } else {
      row = nextRow;
      nextRow += 1;
      heapPush(heap, { right: item.right, row });
    }
    placed.push({
      tk: item.tk,
      lx: item.lx,
      row,
      y: baseLabelY + row * rowHeight,
      label: item.label,
      fullLabel: item.fullLabel,
      truncated: item.truncated,
    });
  }
  const numRows = nextRow;
  const svgHeight = baseLabelY + (numRows - 1) * rowHeight + descenderPad;

  const svg = svgEl(doc, "svg", {
    class: "pin-svg",
    viewBox: `0 0 320 ${svgHeight}`,
    role: "img",
    "aria-label": ruler.aria_label || "Edge pins",
  });
  svg.style.height = `${svgHeight}px`;

  svg.append(
    svgEl(doc, "line", {
      x1: 16,
      y1: 13,
      x2: 304,
      y2: 13,
      stroke: "currentColor",
      "stroke-opacity": "0.28",
      "stroke-width": "1.2",
    }),
  );
  svg.append(
    svgEl(doc, "line", {
      x1: zx,
      y1: 4,
      x2: zx,
      y2: 21,
      stroke: "currentColor",
      "stroke-opacity": "0.35",
      "stroke-width": "1",
      "stroke-dasharray": "2 2",
    }),
  );
  if (!nearZero) {
    svg.append(
      svgEl(
        doc,
        "text",
        {
          x: zx,
          y: baseLabelY,
          "text-anchor": "middle",
          "font-size": "8.5",
          fill: "currentColor",
          "fill-opacity": "0.55",
          "font-family": "ui-monospace,monospace",
        },
        "0",
      ),
    );
  }
  // Draw tick marks and staggered leader lines beneath label text so labels
  // stay crisp and legible even in tight pin clusters.
  for (const item of placed) {
    svg.append(
      svgEl(doc, "line", {
        x1: item.tk.x.toFixed(1),
        y1: 7,
        x2: item.tk.x.toFixed(1),
        y2: 19,
        stroke: "var(--pv-info)",
        "stroke-width": "2.5",
        "stroke-linecap": "round",
      }),
    );
    if (item.row > 0 || Math.abs(item.lx - item.tk.x) > 2) {
      svg.append(
        svgEl(doc, "line", {
          x1: item.tk.x.toFixed(1),
          y1: 19,
          x2: item.lx.toFixed(1),
          y2: (item.y - 8.5).toFixed(1),
          stroke: "var(--pv-info)",
          "stroke-opacity": "0.4",
          "stroke-width": "0.9",
          "stroke-dasharray": "1.5 1.5",
        }),
      );
    }
  }
  for (const item of placed) {
    const attrs = {
      x: item.lx.toFixed(1),
      y: item.y,
      "text-anchor": "middle",
      "font-size": "9",
      "font-weight": "600",
      fill: "var(--pv-info)",
      "font-family": "ui-monospace,monospace",
    };
    if (item.truncated) {
      attrs["data-tip"] = item.fullLabel;
      const grp = svgEl(doc, "g", {});
      grp.append(svgEl(doc, "title", {}, item.fullLabel));
      grp.append(svgEl(doc, "text", attrs, item.label));
      svg.append(grp);
    } else {
      svg.append(svgEl(doc, "text", attrs, item.label));
    }
  }
  return svg;
}

// Renders one or more per-edge ruler SVGs for an `EdgePinsModel` into `slot`
// using `createElementNS` (works identically in browsers and jsdom with no
// `innerHTML`).
export function mountPinRuler(slot, ep) {
  if (!slot || !ep) return;
  if (slot._pvPins === ep) return;
  slot._pvPins = ep;
  const doc = slot.ownerDocument;
  slot.textContent = "";
  if (ep.is_cleared || !Array.isArray(ep.rulers) || ep.rulers.length === 0) {
    return;
  }
  for (const ruler of ep.rulers) {
    if (!Array.isArray(ruler.ticks) || ruler.ticks.length === 0) continue;
    const svg = buildRulerSvg(doc, ruler);
    if (ruler.edge_label) {
      const group = doc.createElement("div");
      group.className = "pin-ruler-group";
      const lbl = doc.createElement("div");
      lbl.className = "pin-ruler-edge";
      lbl.textContent = ruler.edge_label;
      group.append(lbl, svg);
      slot.append(group);
    } else {
      slot.append(svg);
    }
  }
}

// Finds the expandable row for `fieldId` inside Shadow Root `sr`.
function findFieldRow(sr, fieldId) {
  if (!sr || !fieldId) return null;
  for (const el of sr.querySelectorAll(".pv-row[data-field]")) {
    if (el.dataset.field === fieldId) return el;
  }
  return null;
}

// Moves HTML focus to the disclosure button of `fieldId` inside Shadow Root
// `sr` without scrolling the page.
function focusFieldButton(sr, fieldId) {
  const row = findFieldRow(sr, fieldId);
  const btn = row ? row.querySelector("button.pv-disc") : null;
  if (btn) btn.focus({ preventScroll: true });
}

// Finds the `.dbox` for `fieldId` inside Shadow Root `sr`.
function detailBoxOf(sr, fieldId) {
  if (!sr || !fieldId) return null;
  for (const el of sr.querySelectorAll(".dwrap[data-field]")) {
    if (el.dataset.field === fieldId) return el.querySelector(".dbox");
  }
  return null;
}

// Builds the Alpine component bound to `.pv-root`.
export function parametersComponent(data, sr, root) {
  const init = initialState(data);
  const getWin = () =>
    sr && sr.ownerDocument ? sr.ownerDocument.defaultView : null;
  const getReflowRoot = () => (sr ? sr.host : null);
  const slider = createSlideController({ getWin, getReflowRoot });
  const detailsFold = createDetailsController({ getWin });

  function freezeDrawer(fieldId) {
    if (!fieldId || prefersReducedMotion(getWin())) return;
    const box = detailBoxOf(sr, fieldId);
    if (!box) return;
    const live = box.querySelector(":scope > .dbody:not(.frozen)");
    if (live) freezeElement(live, box, { dropAttrs: ["data-field"] });
  }

  function clearFrozen(fieldId) {
    const box = detailBoxOf(sr, fieldId);
    if (!box) return;
    for (const f of box.querySelectorAll(":scope > .frozen")) f.remove();
  }

  return {
    tab: init.tab,
    open: init.open,
    allVias: init.allVias,
    tip: { on: false, text: "", x: 0, y: 0 },
    badge: data.badge || "",
    label: data.label || "Parameters and requirements",
    variantReadout: data.variant_readout || "",
    variantOf: data.variant_of || "",
    variantOfName: data.variant_of_name || "",
    tabs: Array.isArray(data.tabs) ? data.tabs : [],
    parameters: data.parameters || null,
    requirements: data.requirements || null,
    diffs: Array.isArray(data.diffs) ? data.diffs : [],
    diffSummary: data.diff_summary || "",

    isTab(id) {
      return this.tab === id;
    },

    tabSelected(id) {
      return String(this.tab === id);
    },

    tabTabIndex(id) {
      return this.tab === id ? 0 : -1;
    },

    setTab(id) {
      if (this.tabs.some((t) => t.id === id)) {
        this.tab = id;
      }
    },

    onTabKey(id, event) {
      if (event.altKey || event.ctrlKey || event.metaKey) return;
      const idx = this.tabs.findIndex((t) => t.id === id);
      if (idx < 0 || this.tabs.length <= 1) return;
      let nextIdx = null;
      if (event.key === "ArrowRight") nextIdx = (idx + 1) % this.tabs.length;
      else if (event.key === "ArrowLeft")
        nextIdx = (idx - 1 + this.tabs.length) % this.tabs.length;
      else if (event.key === "Home") nextIdx = 0;
      else if (event.key === "End") nextIdx = this.tabs.length - 1;
      if (nextIdx === null) return;
      event.preventDefault();
      const nextId = this.tabs[nextIdx].id;
      this.tab = nextId;
      const focusTab = () => {
        const btn = sr ? sr.querySelector(`#pv-tab-${nextId}`) : null;
        if (btn) btn.focus({ preventScroll: true });
      };
      if (typeof this.$nextTick === "function") {
        this.$nextTick(focusTab);
      } else {
        focusTab();
      }
    },

    isOpen(fieldId) {
      return this.open === fieldId;
    },

    expandedAttr(fieldId) {
      return String(this.open === fieldId);
    },

    toggle(fieldId, event) {
      if (
        event &&
        event.target &&
        typeof event.target.closest === "function" &&
        event.target.closest("button.part-chip, button.show-vias, a")
      ) {
        return;
      }
      if (this.open === fieldId) {
        freezeDrawer(fieldId);
        this.open = null;
      } else {
        if (this.open !== null) freezeDrawer(this.open);
        clearFrozen(fieldId);
        this.open = fieldId;
      }
      if (typeof this.$nextTick === "function") {
        this.$nextTick(() => focusFieldButton(sr, fieldId));
      } else {
        focusFieldButton(sr, fieldId);
      }
    },

    slideDrawer(wrap, fieldId) {
      const openNow = this.open === fieldId;
      const first = wrap._open === undefined;
      slider.slide(wrap, openNow, { instant: first });
    },

    visibleVias(entry) {
      const vias = entry && Array.isArray(entry.at_vias) ? entry.at_vias : [];
      if (this.allVias[entry.id] || vias.length <= INITIAL_VIAS_SHOWN) {
        return vias;
      }
      return vias.slice(0, INITIAL_VIAS_SHOWN);
    },

    hasHiddenVias(entry) {
      const vias = entry && Array.isArray(entry.at_vias) ? entry.at_vias : [];
      return vias.length > INITIAL_VIAS_SHOWN;
    },

    viasToggleLabel(entry) {
      const total =
        entry && Array.isArray(entry.at_vias) ? entry.at_vias.length : 0;
      return this.allVias[entry.id]
        ? `Show first ${INITIAL_VIAS_SHOWN}`
        : `Show all ${total} vias`;
    },

    toggleVias(entryId, event) {
      if (event) event.stopPropagation();
      this.allVias = { ...this.allVias, [entryId]: !this.allVias[entryId] };
    },

    probeTarget(target, event) {
      if (event) event.stopPropagation();
      const win = getWin();
      if (!win || !root || !target || !target.name) return;
      const kind = target.kind || "part";
      const group = target.group || probeGroupOf(root, data.probe_group || "");
      announceProbe(win, root, { kind, name: target.name, group });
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

    onKey(event) {
      if (event.key !== "Escape") return;
      if (this.open === null) return;
      event.preventDefault();
      const closedId = this.open;
      freezeDrawer(closedId);
      this.open = null;
      focusFieldButton(sr, closedId);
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

    mountPinRuler,
  };
}
