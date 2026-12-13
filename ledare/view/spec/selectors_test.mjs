// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Selectors and the hash, and the page's `ledare:select`: what a link,
// `--focus` and the hash open, the roles that a selection lights.
// Of js/selectors.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  BENCH,
  FACTS,
  GROUP,
  RESULTS,
  button,
  cells,
  chosen,
  click,
  load,
  pane,
  row,
  specView,
  tick,
  unitView,
  view,
  viewOf,
} from "./testing.mjs";

test("a dot chooses its line and condition, and the page's hash names them", async () => {
  const dom = await load(specView("a", "", true));
  const root = viewOf(dom.window.document, "a");
  await click(
    dom,
    row(root, "response/gain").querySelectorAll(".lv-strip .dot")[2],
  );
  assert.equal(chosen(root), "response/gain");
  assert.equal(dom.window.location.hash, "#result:response/gain@2");
  const detail = pane(root).querySelector(".rdetail");
  // No title: the row above names the line; its claim on one line, the
  // chosen condition's sentence the readout's hover text.
  assert.equal(detail.querySelector("h3"), null);
  assert.equal(
    detail.querySelector("code.claim").textContent,
    "gain.gain at least r().min_gain = 30 dB",
  );
  assert.equal(
    detail.querySelector(".readout").title,
    "ss, −40 °C, after layout: 32.01 dB, margin +2.01 (≈ +26.0%). The worst is 30.07 dB at tt, 125 °C. Before layout: 33 dB.",
  );
  // Corners by temperatures: a grid, the chosen condition outlined, the
  // worst marked.
  const grid = detail.querySelector("table.cgrid");
  assert.ok(!grid.classList.contains("list"));
  assert.equal(grid.querySelectorAll(":scope > tbody > tr").length, 2);
  assert.equal(grid.querySelector("td.pick").dataset.cond, "2");
  assert.equal(grid.querySelector("td.w").dataset.cond, "1");
  // A row chooses its line's worst.
  await click(dom, cells(row(root, "sweep/level"))[1]);
  assert.equal(dom.window.location.hash, "#result:sweep/level");
  assert.ok(
    pane(root)
      .querySelector(".rdetail .readout")
      .title.includes("the worst of its 3 conditions"),
  );
});

test("a net of the block's port is the page's selection, both ways", async () => {
  const dom = await load(view("a", "fixture:follower", false));
  const root = viewOf(dom.window.document, "a");
  // A fixture's selector: the first line that it measures, under "How it
  // is measured".
  const heard = [];
  dom.window.addEventListener("ledare:select", (event) =>
    heard.push(JSON.parse(JSON.stringify(event.detail))),
  );
  const fixture = root.querySelector(".slot > .schematic-view");
  const out = fixture.querySelector('svg.schematic [data-net="out"]');
  const inp = fixture.querySelector('svg.schematic [data-net="inp"]');
  await click(dom, out);
  assert.deepEqual(heard.at(-1), {
    kind: "net",
    name: "out",
    source: fixture.id,
    group: GROUP,
    local: { kind: "net", name: "out" },
  });
  assert.ok(out.classList.contains("is-sel"));
  // A testbench's own net has no counterpart: it clears the others.
  await click(dom, inp);
  assert.deepEqual(heard.at(-1), {
    kind: null,
    name: null,
    source: fixture.id,
    group: GROUP,
    local: { kind: "net", name: "inp" },
  });
  assert.ok(inp.classList.contains("is-sel"));
  // Another view's selection of the port's net lights the fixture's.
  dom.window.dispatchEvent(
    new dom.window.CustomEvent("ledare:select", {
      detail: { kind: "net", name: "out", source: "other", group: GROUP },
    }),
  );
  await tick(dom);
  assert.ok(out.classList.contains("is-sel"));
  assert.ok(!inp.classList.contains("is-sel"));
});

test("what a fixture's view selects lights the roles that bind it", async () => {
  const dom = await load(view("a", "fixture:follower", false));
  const root = viewOf(dom.window.document, "a");
  const fixture = root.querySelector(".slot > .schematic-view");
  const role = (name) =>
    root.querySelector(`.slot[data-card] tr[data-role="${name}"]`);
  await click(dom, fixture.querySelector('svg.schematic [data-part="VIN"]'));
  assert.ok(role("source").classList.contains("hl"), "gain's source is VIN");
  assert.ok(!role("output").classList.contains("hl"));
  await click(dom, fixture.querySelector('svg.schematic [data-net="out"]'));
  assert.ok(role("output").classList.contains("hl"), "gain's output is out");
  // Another view's selection of the block's port names the fixture's net.
  dom.window.dispatchEvent(
    new dom.window.CustomEvent("ledare:select", {
      detail: { kind: null, name: null, source: "other", group: GROUP },
    }),
  );
  await tick(dom);
  assert.ok(!role("output").classList.contains("hl"));
  dom.window.dispatchEvent(
    new dom.window.CustomEvent("ledare:select", {
      detail: { kind: "net", name: "out", source: "other", group: GROUP },
    }),
  );
  await tick(dom);
  assert.ok(role("output").classList.contains("hl"));
  // A view placed later follows the selection that came before it.
  await click(dom, cells(row(root, "response/high"))[0]);
  const placed = root.querySelector(".slot > .schematic-view");
  assert.ok(placed !== fixture);
  assert.ok(
    placed
      .querySelector('svg.schematic [data-net="out"]')
      .classList.contains("is-sel"),
  );
});

test("a probe lights by the block's net that it names, and a probe of a terminal or a pin by the net that it is on", async () => {
  // A probe of a net inside a child's instance, `DUT/XBUF/mid`, lights where
  // the block's views select the net `XBUF.mid`; a probe of a device's
  // terminal, `DUT/M1.g`, where they select the net that it is on (`on`,
  // proposals/done/names_and_terminals.md, step 5), its port `a`, and not a net
  // named as the terminal.
  const lit = async (roles, name) => {
    const data = JSON.parse(JSON.stringify(BENCH));
    data.measurements.gain.roles = roles;
    const dom = await load(view("a", "fixture:follower", false, data));
    const root = viewOf(dom.window.document, "a");
    dom.window.dispatchEvent(
      new dom.window.CustomEvent("ledare:select", {
        detail: { kind: "net", name, source: "other", group: GROUP },
      }),
    );
    await tick(dom);
    return root
      .querySelector('.slot[data-card] tr[data-role="output"]')
      .classList.contains("hl");
  };
  const nested = [["output", "probe", ["DUT/XBUF/mid"]]];
  assert.ok(await lit(nested, "XBUF.mid"));
  assert.ok(!(await lit(nested, "XBUF.n")));
  assert.ok(!(await lit(nested, "mid")));
  const terminal = [
    ["output", "probe", ["DUT/M1.g", "DUT/XBUF.i"], ["a", "mid"]],
  ];
  assert.ok(await lit(terminal, "a"));
  assert.ok(await lit(terminal, "mid"));
  assert.ok(!(await lit(terminal, "M1.g")));
  assert.ok(!(await lit(terminal, "XBUF.i")));
});

test("the selectors of the removed sections name the nearest thing of the one view", async () => {
  const open = async (focus, hash = "") => {
    const dom = await load(view("a", focus, true), hash);
    return [dom, viewOf(dom.window.document, "a")];
  };
  // A measurement and a fixture: the first line that it measures, under
  // "How it is measured".
  for (const focus of ["measurement:gain", "fixture:follower", "gain"]) {
    const [dom, root] = await open(focus);
    assert.equal(chosen(root), "response/gain", focus);
    assert.equal(
      button(root, "tab", "how").getAttribute("aria-pressed"),
      "true",
    );
    assert.equal(dom.window.location.hash, "#result:response/gain");
  }
  // A test: its heading open.
  {
    const [, root] = await open("test:sweep");
    assert.ok(pane(root).querySelector('tr.facts.open[data-test="sweep"]'));
  }
  // The hooks and the opening page: what the bench rests on, open.
  for (const focus of ["state:follower", "activity:none", "overview"]) {
    const [, root] = await open(focus);
    assert.ok(pane(root).querySelector("details.rnotes").open, focus);
  }
  // An expectation's: its line; and the hash before the focus.
  {
    const [, root] = await open("results", "#expect:response/high");
    assert.equal(chosen(root), "response/high");
  }
  {
    const [, root] = await open("expect:response/high", "#elsewhere");
    assert.equal(chosen(root), "response/high");
  }
});

test("the files and the nominal supply in what the results rest on, and a DC state's or activity's bare name in the hash", async () => {
  const data = {
    ...RESULTS,
    fl: "amp.spec · amp.bench · nominal supply 1.8 V",
    hk: ["balanced", "slewing"],
  };
  for (const hash of ["#slewing", "#balanced"]) {
    const dom = await load(view("a", "", true, data), hash);
    const root = viewOf(dom.window.document, "a");
    assert.equal(pane(root).querySelector("p.files").textContent, data.fl);
    assert.ok(pane(root).querySelector("details.rnotes").open, hash);
  }
  // A name of nothing in the view opens on the results.
  const dom = await load(view("a", "", true, data), "#nothing");
  assert.ok(
    !pane(viewOf(dom.window.document, "a")).querySelector("details.rnotes")
      .open,
  );
  // Without the line, nothing under the header.
  const bare = await load(view("b", "", false, RESULTS));
  assert.equal(
    pane(viewOf(bare.window.document, "b")).querySelector("p.files").style
      .display,
    "none",
  );
});

test("a selector opens exactly the line that it names, at its condition and tab; the hash names the line last opened or changed", async () => {
  const opened = async (focus, hash = "") => {
    const dom = await load(specView("a", focus, true), hash);
    const root = viewOf(dom.window.document, "a");
    return [dom, root];
  };
  {
    const [, root] = await opened("results");
    assert.equal(chosen(root), null);
    assert.equal(pane(root).querySelectorAll("tr.row.open").length, 0);
  }
  {
    const [, root] = await opened("how:sweep/level");
    assert.equal(chosen(root), "sweep/level");
    assert.equal(pane(root).querySelectorAll("tr.row.open").length, 1);
    assert.equal(
      button(root, "tab", "how").getAttribute("aria-pressed"),
      "true",
    );
  }
  {
    const [dom, root] = await opened("", "#result:response/gain@2");
    assert.equal(chosen(root), "response/gain");
    assert.equal(
      pane(root).querySelector(".rdetail .cgrid td.pick").dataset.cond,
      "2",
    );
    // Closed, the hash still names it; another opened names that one.
    await click(dom, cells(row(root, "response/gain"))[0]);
    assert.equal(chosen(root), null);
    assert.equal(dom.window.location.hash, "#result:response/gain@2");
    await click(dom, cells(row(root, "sweep/level"))[0]);
    assert.equal(dom.window.location.hash, "#result:sweep/level");
  }
});

test("a selection of another probe group lights nothing, and a view that left the page listens to none", async () => {
  const dom = await load(view("a", "fixture:follower", false));
  const root = viewOf(dom.window.document, "a");
  const role = (name) =>
    root.querySelector(`.slot[data-card] tr[data-role="${name}"]`);
  const tell = async (group) => {
    dom.window.dispatchEvent(
      new dom.window.CustomEvent("ledare:select", {
        detail: { kind: "net", name: "out", source: "other", group },
      }),
    );
    await tick(dom);
  };
  await tell("//another:circuit@test");
  assert.ok(!role("output").classList.contains("hl"));
  await tell(GROUP);
  assert.ok(role("output").classList.contains("hl"));
  // Removed from the page, its listeners leave with it, though no event
  // comes after.
  const removed = [];
  const remove = dom.window.removeEventListener.bind(dom.window);
  dom.window.removeEventListener = (type, ...rest) => {
    removed.push(type);
    return remove(type, ...rest);
  };
  root.host.remove();
  await tick(dom);
  assert.ok(removed.includes("ledare:select"), String(removed));
  assert.ok(removed.includes("resize"), String(removed));
});

// A view inside an outer shadow root, as a host page may hold it
// (common/js/shadow.mjs, `findMountHost`): its listeners leave when it
// leaves that root, or when the outer host leaves the page, though no event
// comes after.
async function nested() {
  const dom = await load(view("a", "fixture:follower", false));
  const root = viewOf(dom.window.document, "a");
  const doc = dom.window.document;
  const outer = doc.createElement("div");
  doc.body.appendChild(outer);
  outer.attachShadow({ mode: "open" }).appendChild(root.host);
  await tick(dom);
  assert.ok(root.host.isConnected);
  const removed = [];
  const remove = dom.window.removeEventListener.bind(dom.window);
  dom.window.removeEventListener = (type, ...rest) => {
    removed.push(type);
    return remove(type, ...rest);
  };
  return { dom, root, outer, removed };
}

test("a view in an outer shadow root that leaves it listens to none, with no event after", async () => {
  const { dom, root, removed } = await nested();
  root.host.remove();
  await tick(dom);
  assert.ok(removed.includes("ledare:select"), String(removed));
  assert.ok(removed.includes("resize"), String(removed));
});

test("a view that leaves the page disconnects its observers", async () => {
  const { dom, root } = await nested();
  const disconnected = [];
  const proto = dom.window.MutationObserver.prototype;
  const disconnect = proto.disconnect;
  proto.disconnect = function () {
    disconnected.push(this);
    return disconnect.call(this);
  };
  root.host.remove();
  await tick(dom);
  proto.disconnect = disconnect;
  assert.equal(disconnected.length, 1, "its one observer, disconnected");
});

test("a view whose outer host leaves the page listens to none, with no event after", async () => {
  const { dom, outer, removed } = await nested();
  outer.remove();
  await tick(dom);
  assert.ok(removed.includes("ledare:select"), String(removed));
  assert.ok(removed.includes("resize"), String(removed));
});

// Every form of a selector, and what isn't one, on the spec view's data.
unitView(FACTS);
const { resolve } = await import("./js/selectors.mjs");

test("a selector in every form names exactly its key; what names nothing is null", () => {
  const worst = FACTS.results.x.lines.find(
    (l) => l.t === "response" && l.l === "gain",
  ).w;
  const table = [
    ["", null],
    ["   ", null],
    ["results", "results"],
    ["#results", "results"],
    ["rest", "rest"],
    ["overview", "rest"],
    ["list:spec", "results"],
    ["list:bench", "results"],
    ["list:other", null],
    ["response/gain", "result:response/gain"],
    ["result:response/gain", "result:response/gain"],
    ["expect:response/gain", "result:response/gain"],
    ["#result:response/gain", "result:response/gain"],
    // Split at its delimiters as written: encoded, they are a name's.
    ["result%3Aresponse%2Fgain", null],
    ["result:response/nothing", null],
    ["response/gain@3", "result:response/gain@3"],
    ["response/gain@ss,125", "result:response/gain@3"],
    ["response/gain@ss, 125 °C", "result:response/gain@3"],
    ["response/gain@worst", "result:response/gain@" + worst],
    ["response/gain@99", null],
    ["response/gain@ss", null],
    ["response/gain@", null],
    ["nothing/x@1", null],
    ["how:response/gain", "how:response/gain"],
    ["how:nothing/x", null],
    ["test:response", "test:response"],
    ["response", "test:response"],
    ["test:nothing", null],
    ["measurement:gain", "how:response/gain"],
    ["gain", "how:response/gain"],
    ["fixture:follower", "how:response/gain"],
    ["follower", "how:response/gain"],
    ["state:anything", "rest"],
    ["activity:anything", "rest"],
    ["bogus:x", null],
    ["nothing", null],
    ["%E0%A4%A", null],
  ];
  for (const [selector, key] of table)
    assert.equal(resolve(selector), key, JSON.stringify(selector));
  assert.equal(resolve(null), null);
  assert.equal(resolve(undefined), null);
});
