// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Text that fits its line: the claim's and the readout's shorter forms.

import { resize as resizeFigure } from "../../common/figure/js/figure.mjs";
import { listen, win } from "./context.mjs";
import { el, fillIn } from "./dom.mjs";
import { R, detailEl } from "./state.mjs";

// `el` showing the first of `forms` that it shows whole, else the last;
// each form a string or the nodes to fill it with. A hidden element
// has no measurement yet.
export function fitForms(el, forms) {
  for (let i = 0; i < forms.length; i++) {
    const form = forms[i];
    if (typeof form === "string") el.textContent = form;
    else fillIn(el, form);
    const room = el.clientWidth;
    const width = el.scrollWidth;
    if (!room && !width) return null;
    if (width <= room) return i;
  }
  return forms.length - 1;
}

// A claim's forms, the longest first: whole; its limit's expression left
// out; then its value's expression shortened in its middle; its
// comparison and its value always at its end ("3 * sigma(offsets.offset)
// at most … = 10.8 mV").
export function claimForms(text) {
  const forms = [text];
  const eq = text.lastIndexOf(" = ");
  const value = eq >= 0 ? text.slice(eq) : "";
  const head = eq >= 0 ? text.slice(0, eq) : text;
  const m =
    /^(.*?)( at most | at least | between | within | holds| is )(.*)$/.exec(
      head,
    );
  const expr = m ? m[1] : head;
  const comp = m ? m[2] + (m[3] ? "…" : "") : "";
  if (m && m[3]) forms.push(expr + comp + value);
  for (let keep = expr.length - 2; keep >= 6; keep -= 2)
    forms.push(
      expr.slice(0, Math.ceil(keep / 2)) +
        "…" +
        expr.slice(expr.length - Math.floor(keep / 2)) +
        comp +
        value,
    );
  return forms;
}

// The readout's forms, the longest first: the condition, the value, the
// margin and its relative figure, and the other check's value; then
// without the relative figure, then without the other check's value,
// then the condition in short, then the value and margin alone; never a
// number cut.
export function readoutForms(r) {
  const form = (cond, margin, other) => [
    cond ? el("span", { class: "rc" }, cond + " ") : null,
    el("b", { class: r.bad ? "bad" : null }, r.value),
    margin ? el("span", { class: r.bad ? "bad" : null }, " " + margin) : null,
    other ? el("span", { class: "dim" }, " · " + other) : null,
  ];
  const withFrac = r.margin + (r.frac ? " (" + r.frac + ")" : "");
  return [
    form(r.cond, withFrac, r.other),
    form(r.cond, r.margin, r.other),
    form(r.cond, r.margin, ""),
    form(r.short, r.margin, ""),
    form("", r.margin, ""),
  ];
}

// The open detail's claim, readout and figures fitted again once it has a
// width, and whenever the space available to it changes.
export function refit() {
  if (!detailEl || !R.fitClaim) return;
  const claim = detailEl.querySelector("code.claim");
  const readout = detailEl.querySelector(".readout");
  if (claim) R.fitClaim(claim);
  if (readout) R.fitReadout(readout);
  for (const fig of detailEl.querySelectorAll(".lv-figure")) resizeFigure(fig);
}

let refitPending = false;
function scheduleRefit() {
  if (refitPending) return;
  refitPending = true;
  win.setTimeout(() => {
    refitPending = false;
    refit();
  }, 0);
}

export function followDetail() {
  if (!detailEl || typeof win.ResizeObserver !== "function") return;
  let width = 0;
  new win.ResizeObserver(() => {
    const next = detailEl.clientWidth;
    if (next === width) return;
    width = next;
    if (width) scheduleRefit();
  }).observe(detailEl);
}

// The page's width followed by the open detail's claim and readout.
export function listenWidth() {
  listen("resize", () => refit());
}
