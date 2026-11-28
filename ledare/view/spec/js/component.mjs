// The Alpine component of the view's results pane: the selection's state,
// which its markup binds (live.rs), and the functions that fill the panes
// that are computation.

import { gridModel } from "./conditions.mjs";
import {
  data,
  inEmbedded,
  judged,
  layoutView,
  limitOfLine,
  results,
  root,
  setResults,
  sr,
  stages,
  win,
} from "./context.mjs";
import { samplesOf } from "./data.mjs";
import {
  closeLine,
  openLine,
  placeDetail,
  showDetails,
  slideFacts,
  slideMore,
  toggleDetails,
} from "./detail.mjs";
import { fillIn } from "./dom.mjs";
import { blockView, placeBlock } from "./embedded.mjs";
import { claimForms, fitForms, followDetail, readoutForms } from "./fit.mjs";
import { chosenRow, measuredBy, ordered, pickOf, rows } from "./model.mjs";
import { fillPane, saidOf } from "./panes.mjs";
import { crosshair } from "../../common/figure/js/figure.mjs";
import { findTipTarget, hideTip, placeTip } from "../../common/js/tip.mjs";
import { PICK_EVENT, isPickClick } from "../../common/strip/js/strip.mjs";
import { changed, resolve, show, toggleLine } from "./selectors.mjs";
import { R, setDetail, setR, setUnwatched, unwatchedState } from "./state.mjs";
import { fillStrip, markPick } from "./strip.mjs";
import { hasSampleView, sampleFigures } from "./tab_samples.mjs";
import { opModel } from "./tab_schematic.mjs";
import {
  factsOf,
  figuresOf,
  itemsOf,
  legendOf,
  carryName,
  nameCell,
  problemsOf,
  followPane,
  fitWholeName,
  refitTable,
  sharedNames,
  tableTextOf,
  verdictOf,
  widthsOf,
} from "./table.mjs";
import { tabShown, tabsOf } from "./tabs.mjs";
import { wholeSoon } from "./whole_pixels.mjs";

// The browser's focus given to a row's disclosure by a click on the row,
// without scrolling to it: the row's focus marker shows while it holds
// the focus, and a click elsewhere takes it away.
function focusRow(tr) {
  const disc = tr && tr.querySelector("button.disc");
  if (disc) disc.focus({ preventScroll: true });
}

// The component of the view's results pane: the selection's state, which
// its markup binds (live.rs), and the functions that fill the panes that
// are computation. The page's data stays a plain object that it reads.
export function component() {
  setUnwatched({
    stage: judged(),
    sort: "spec",
    sel: null,
    focus: null,
    cond: null,
    tab: null,
    vec: null,
    cview: "figure",
    ov: null,
    opm: null,
    dev: null,
    member: null,
    open: new Set(),
    rest: false,
    more: false,
    read: false,
    squeeze: 0,
    fitWidth: 0,
    cut: false,
    tip: { on: false, text: "", x: 0, y: 0 },
    // The pill, as the other views write it, and the view's name.
    badge: data.bd || [data.block, data.pdk].filter(Boolean).join(" · "),
    label:
      [data.block, data.pdk].filter(Boolean).join(" on ") +
      (stages.length ? ": spec results" : ": bench and spec"),
    files: data.fl || "",
    stages,
    init() {
      setR(this);
      setResults(this.$el);
      results.addEventListener(PICK_EVENT, (event) => this.stripPick(event));
      const hold = results.querySelector(":scope > .dhold");
      setDetail(hold && hold.querySelector(".rdetail"), hold);
      followDetail();
      this.$watch("sel", () => this.$nextTick(markPick));
      this.$watch("cond", () => this.$nextTick(markPick));
      this.$watch("stage", () => this.$nextTick(markPick));
      // The table fitted to its frame, as laid out, of each order and stage.
      this.$watch("stage", refitTable);
      this.$watch("sort", refitTable);
      followPane();
      refitTable();
      show(
        resolve(win.location.hash) || resolve(root.dataset.focus) || "results",
      );
      this.$nextTick(markPick);
      wholeSoon();
    },
    verdict: () => verdictOf(),
    legend: () => legendOf(),
    problems: () => problemsOf(),
    widths: () => widthsOf(),
    columns: () => (widthsOf().test ? 1 : 0) + (stages.length ? 7 : 3),
    items: () => itemsOf(),
    placeDetail: (wrap, line) => placeDetail(wrap, line),
    slideFacts: (wrap, open) => slideFacts(wrap, open),
    slideMore: (wrap, open, line) => slideMore(wrap, open, line),
    showRest: showDetails,
    isOpen(test) {
      return this.open.has(test);
    },
    toggleOpen(test) {
      if (this.open.has(test)) this.open.delete(test);
      else this.open.add(test);
      changed();
    },
    chosen: () => chosenRow(),
    hasLimit() {
      return !!limitOfLine(this.sel);
    },
    // The chosen line's account of its limit, the server's, copied.
    limitAccount(target) {
      const account = limitOfLine(this.sel);
      fillIn(target, ...(account ? [account.cloneNode(true)] : []));
    },
    chosenTest: () => (chosenRow() || {}).test || "",
    facts: (test) => factsOf(test),
    testCell(target, row) {
      const w = widthsOf();
      if (!w.test) return;
      const made = nameCell("test", row.test, w.testMost);
      carryName(target, made);
      fillIn(target, Array.from(made.childNodes));
    },
    nameCell(target, row) {
      const w = widthsOf();
      const shared = sharedNames(rows());
      const made = nameCell(
        "line",
        row.label,
        w.lineMost,
        w.test || R.sort === "spec" ? null : row.test,
        !w.test && shared(row) ? row.test : null,
      );
      carryName(target, made);
      fillIn(target, Array.from(made.childNodes));
    },
    tableText: tableTextOf,
    limitTip: (row) =>
      row.mode === "margin" && row.spec ? row.spec.claim : null,
    stripCell(target, row) {
      if (!stages.length) return;
      fillStrip(target, row);
    },
    stripPick(event) {
      if (inEmbedded(event.target)) return;
      const tr = event.target.closest && event.target.closest("tr.row");
      const line = tr && tr.dataset.line ? tr.dataset.line : this.sel;
      if (line === null || line === undefined) return;
      event.stopPropagation();
      openLine(line, { cond: Number(event.detail.id), user: true });
      changed();
      focusRow(tr);
    },
    valueCell(target, row) {
      if (stages.length) fillIn(target, figuresOf(row)[0]);
    },
    marginCell(target, row) {
      if (stages.length) fillIn(target, figuresOf(row)[1]);
    },
    // The open line's claim as its spec reads, and what measures it.
    claimText() {
      const row = chosenRow();
      return row ? (row.spec ? row.spec.claim : row.label) : "";
    },
    // The claim on its line, and whether it stands shortened there: its
    // whole words under "more" then, and not twice where it fits.
    fitClaim(target) {
      const form = fitForms(target, claimForms(this.claimText()));
      if (form !== null)
        this.cut = form > 0 || target.scrollWidth > target.clientWidth;
    },
    fitReadout(target) {
      const r = saidOf().readout;
      if (r.shown) fitForms(target, readoutForms(r));
      else fillIn(target);
    },
    measuredText() {
      const row = chosenRow();
      return row ? measuredBy(row) : "";
    },
    said: () => saidOf(),
    tabs: () => tabsOf().options,
    tabOf: () => tabShown(),
    grid: () => gridModel(),
    op: () => opModel(),
    pane: (target, name) => fillPane(target, name),
    placeBlock: (target) => placeBlock(target),
    sampleFigures(target) {
      const row = chosenRow();
      if (!row || !row.c || tabShown() !== "samples") return fillIn(target);
      const pick = pickOf(row);
      const found = samplesOf(row, pick);
      const cell = row.c.cells[pick];
      const activeEl =
        (sr && sr.activeElement) ||
        (target.ownerDocument && target.ownerDocument.activeElement);
      const keepFocus = !!(
        activeEl &&
        target.contains(activeEl) &&
        activeEl.matches &&
        activeEl.matches("select[data-member-select]")
      );
      fillIn(
        target,
        hasSampleView(cell, found) ? sampleFigures(row, pick, found) : null,
      );
      if (keepFocus) {
        const next = target.querySelector("select[data-member-select]");
        if (next) next.focus({ preventScroll: true });
      }
    },
    layout(target) {
      if (layoutView && layoutView.parentElement !== target)
        target.appendChild(layoutView);
    },
    // A device chosen in the device table, the block's: where the block's
    // drawing shows an instance's, it goes back to the block's first.
    pickDevice(part) {
      if (!part) return;
      const next = part === this.dev ? null : part;
      if (blockView && blockView.path && blockView.path().length)
        blockView.goTo(0);
      if (blockView && blockView.choose)
        blockView.choose(next ? { kind: "part", name: next } : null);
      this.dev = next;
    },
    set(key, value) {
      this[key] = value;
      changed();
    },
    click(event) {
      if (inEmbedded(event.target) || isPickClick(event)) return;
      // A disclosure's summary: opened or closed with its height animated.
      const summary = event.target.closest("summary");
      if (summary && summary.parentElement.tagName === "DETAILS") {
        const details = summary.parentElement;
        const open = toggleDetails(details, event);
        if (details.matches("details.rnotes")) this.rest = open;
        if (details.matches("details.howread")) this.read = open;
      }
      const link = event.target.closest("[data-go]");
      if (link) {
        event.preventDefault();
        show(resolve(link.dataset.go), true);
        return;
      }
      const set = event.target.closest("[data-set]");
      if (set) {
        this.set(set.dataset.set, set.dataset.v);
        return;
      }
      const memberReset = event.target.closest("[data-member-reset]");
      if (memberReset) {
        this.member = null;
        changed();
        return;
      }
      const memberPick = event.target.closest("[data-member]");
      if (memberPick) {
        this.pickMember(memberPick.dataset.member);
        return;
      }
      // A condition: a cell of the conditions, a switch or a plot's point.
      const cond = event.target.closest("[data-cond]");
      if (cond) {
        const host = cond.closest("[data-line]");
        const line = host ? host.dataset.line : this.sel;
        if (line === null || line === undefined) return;
        openLine(line, { cond: Number(cond.dataset.cond), user: true });
        changed();
        focusRow(cond.closest("tr.row"));
        return;
      }
      // A line's row: its detail opened, or closed where it is open.
      const tr = event.target.closest("tr.row");
      if (tr && tr.closest(".results") === results && tr.dataset.line) {
        toggleLine(tr.dataset.line);
        focusRow(tr);
      }
    },
    pickMember(key) {
      const row = chosenRow();
      const cell = row && row.c ? row.c.cells[pickOf(row)] : null;
      const judged = cell && typeof cell.ek === "string" ? cell.ek : null;
      this.member = key === judged ? null : key;
      changed();
    },
    select(event) {
      if (inEmbedded(event.target)) return;
      const member =
        event.target.closest &&
        event.target.closest("select[data-member-select]");
      if (member) {
        this.pickMember(member.value);
        return;
      }
      const chosen =
        event.target.closest && event.target.closest("select[data-vec]");
      if (chosen) this.set("vec", chosen.value);
    },
    // The arrows move the focus over the lines' rows, the browser's own
    // focus with it, to each row's disclosure; Enter or Space opens the
    // focused line's detail or closes it, a disclosure's by its own click;
    // and Escape closes the open one.
    key(event) {
      if (inEmbedded(event.target)) return;
      const disc = event.target.closest && event.target.closest("button.disc");
      const plain =
        !!disc ||
        !/^(INPUT|SELECT|TEXTAREA|BUTTON|SUMMARY|A)$/.test(
          event.target.tagName || "",
        );
      if (
        (event.key === "ArrowDown" || event.key === "ArrowUp") &&
        !event.altKey &&
        plain
      ) {
        const keys = ordered(rows()).map((r) => r.key);
        const at = keys.indexOf(this.focus);
        const i =
          at < 0
            ? event.key === "ArrowDown"
              ? 0
              : keys.length - 1
            : at + (event.key === "ArrowDown" ? 1 : -1);
        if (i >= 0 && i < keys.length) {
          event.preventDefault();
          this.focus = keys[i];
          const line = keys[i];
          this.$nextTick(() => {
            const button = Array.from(results.querySelectorAll("tr.row")).find(
              (tr) => tr.dataset.line === line,
            );
            const target = button && button.querySelector("button.disc");
            if (target) target.focus();
          });
        }
      } else if (
        (event.key === "Enter" || event.key === " ") &&
        plain &&
        !disc &&
        this.focus !== null
      ) {
        event.preventDefault();
        toggleLine(this.focus);
      } else if (event.key === "Escape" && this.sel !== null) {
        event.preventDefault();
        const line = this.sel;
        closeLine(true);
        this.focus = line;
        changed({ closed: true });
      }
    },
    hover(event) {
      const name = event.target.closest?.("td[data-whole]");
      if (name?.getRootNode() === sr) fitWholeName(name);
      const t = findTipTarget(event, sr);
      const read = t ? null : crosshair(event);
      if (!t && !read) {
        hideTip(this.tip);
        return;
      }
      placeTip(
        this.tip,
        read || t.getAttribute("data-tip"),
        event,
        this.$el.querySelector(":scope > .tip"),
        win,
      );
    },
    unhover() {
      hideTip(this.tip);
    },
  });
  return unwatchedState;
}
