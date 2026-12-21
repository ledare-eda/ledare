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
  };
}
