// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The bench and spec views' tests' fixtures and helpers (ledare/view/spec):
// views written by hand in the shape that html.rs writes, a shadow host
// each, run with the script, the schematic view's and Alpine in jsdom, and
// the data of a bench and of a spec's results that the views show.
import { Buffer } from "node:buffer";
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { createCanvas } from "@napi-rs/canvas";
import { JSDOM } from "jsdom";

export const script = fs.readFileSync(
  path.join(import.meta.dirname, "bench_view.bundle.js"),
  "utf8",
);

// The schematic view's script, which a page holds once for its fixtures'
// views (schematic_view::html::shared).
export const SCHEMATIC = fs.readFileSync(
  path.join(import.meta.dirname, "..", "schematic", "schematic_view.bundle.js"),
  "utf8",
);

// What the view's shadow root's style holds, as html.rs writes it
// (`shadow_style`): the views' shared chrome and the view's own stylesheet.
export const STYLE = fs.readFileSync(
  path.join(import.meta.dirname, "live_style.css"),
  "utf8",
);

// The view's component markup, as html.rs writes it (live.rs), and Alpine,
// which the views' shared frame provides after the fragments.
export const LIVE = fs.readFileSync(
  path.join(import.meta.dirname, "live.html"),
  "utf8",
);

export const ALPINE = fs.readFileSync(
  createRequire(import.meta.url).resolve("alpinejs/dist/cdn.min.js"),
  "utf8",
);

// The probe group of the block's views, which the fixtures' views share.
export const GROUP = "//amp:amp@test";

export const PICTURE = `<svg class="schematic" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 400">
<rect class="bg" x="0" y="0" width="600" height="400"/>
<g class="wires"><polyline class="wire" data-net="out" points="100,100 200,100"/>
<polyline class="wire" data-net="inp" points="10,10 50,10"/></g>
<g class="parts"><g class="part" data-part="VIN"><path class="outline" d="M0 0"/></g>
<g class="part" data-part="CL"><path class="outline" d="M0 0"/></g></g></svg>`;

// A fixture's view in the shape that the schematic view writes of a scene
// alone, under the id that the page gives it, without its script.
export const FIXTURE_VIEW = `<div id="FIXTURE-ID" class="ledare-view schematic-view" tabindex="-1" data-probe-group="${GROUP}">
<style>#FIXTURE-ID svg.schematic .wire{stroke:gray}</style>
<div class="body"><div class="frame"><div class="scroller"><div class="content">${PICTURE}
<svg class="marks" viewBox="0 0 600 400"></svg><svg class="notes" viewBox="0 0 600 400"></svg>
</div></div><div class="seg zoom float"><button class="zoom-out">-</button><button class="fit">Fit</button><button class="zoom-in">+</button></div></div></div>
<script type="application/json">${JSON.stringify({
  parts: ["VIN", "CL"],
  nets: ["out", "inp"],
  intents: [],
  anchors: {
    "net:out": [150, 100],
    "net:inp": [30, 10],
    "part:VIN": [40, 60],
    "part:CL": [300, 200],
  },
  outside: { "net:out": ["net:out"] },
})}</script></div>`;

export const DATA = {
  fixtures: {
    follower: {
      v: "FIXTURE-ID",
      p: { out: ["out"] },
      g: "gnd",
      doc: "The amplifier as a follower of its input.",
      // Each element's values as the page tags them (html.rs, `el`).
      el: [
        [
          "VIN",
          "vsource",
          "0.9 V, ac 1 V",
          'dc = half_supply; ac = q("1 V")',
          0,
          [
            ["p", "inp"],
            ["n", "gnd"],
          ],
        ],
        ["CL", "capacitor", "1 pF", "value = r().load", 0, []],
        ["DUT", "dut", "", "", 0, []],
      ],
    },
  },
  measurements: {
    gain: {
      fixture: "follower",
      roles: [
        ["output", "net", ["out"]],
        ["source", "source", ["VIN"]],
      ],
    },
    noise: { fixture: "follower", roles: [["output", "net", ["out"]]] },
  },
};

// A view as html.rs writes it, a shadow host: in its shadow root, its
// results pane, which the script fills, the measurements' accounts and
// `extra` (the lines' limits' accounts); in its light DOM, the fixtures'
// views, its data and its script, bound to its host.
export function view(id, focus, page, data = BENCH, extra = "") {
  return `<div id="${id}" class="ledare-view bench-view" style="display:block" data-focus="${focus}"${page ? ' data-page="1"' : ""} data-probe-group="${GROUP}"><template shadowrootmode="open"><div class="shell">
<div class="static"><p class="needs">lines</p></div>${LIVE}
<template class="cards"><div class="mcard" data-card="gain">probe on follower<table class="roles"><tr data-role="output"><td>output</td></tr><tr data-role="source"><td>source</td></tr></table></div><div class="mcard" data-card="noise">probe<table class="roles"><tr data-role="output"><td>output</td></tr></table></div></template>${extra}</div></template>
<div class="schematic-views" hidden><template>${FIXTURE_VIEW}</template><script>(function(__ledareHost,__ledareHostId){${SCHEMATIC}
})(this&&this.nodeType===1?this:null,null);</script></div>
<script type="application/json">${JSON.stringify(data)}</script>
<script>(function(__ledareHost,__ledareHostId){${script}
})(this&&this.nodeType===1?this:null,${JSON.stringify(id)});</script></div>`.replaceAll(
    "FIXTURE-ID",
    id + "-fixture-0",
  );
}

// The shadow root of the view `id` of `doc`, where its elements are; its
// host's light DOM, its data and the views that it holds, is `.host`'s.
export const viewOf = (doc, id) => doc.getElementById(id).shadowRoot;

// A page of `body` with Alpine after it, as the frame gives it, or without
// it, once Alpine has started and the views have drawn.
// `motion`, where given, is what the page's `prefers-reduced-motion` says
// ("reduce" or "no-preference"); without it the page has no matchMedia,
// and nothing moves, as jsdom draws no transition.
export async function load(
  body,
  hash = "",
  { alpine = true, motion = null, observers = false } = {},
) {
  const dom = new JSDOM(
    `<!DOCTYPE html><html><body>${body}${alpine ? `<script>${ALPINE}</script>` : ""}</body></html>`,
    {
      runScripts: "dangerously",
      url: "https://example.test/view.html" + hash,
      beforeParse(window) {
        if (motion)
          window.matchMedia = (query) => ({
            matches: query.includes("reduce") && motion === "reduce",
            media: query,
          });
        // A ResizeObserver that a test fires by hand (`window.resizeObservers`,
        // each with its callback `cb` and its `targets`): jsdom has none.
        if (observers) {
          window.resizeObservers = [];
          window.ResizeObserver = class {
            constructor(cb) {
              this.cb = cb;
              this.targets = [];
              window.resizeObservers.push(this);
            }
            observe(target) {
              this.targets.push(target);
            }
            unobserve(target) {
              this.targets = this.targets.filter((t) => t !== target);
            }
            disconnect() {
              this.targets = [];
            }
          };
        }
      },
    },
  );
  await tick(dom);
  return dom;
}

// Alpine's updates done: its effects and their next ticks.
export async function tick(dom) {
  for (let i = 0; i < 3; i++)
    await new Promise((resolve) => dom.window.setTimeout(resolve, 0));
}

export const click = async (dom, el) => {
  el.dispatchEvent(
    new dom.window.MouseEvent("click", { bubbles: true, cancelable: true }),
  );
  await tick(dom);
};

// The conditions of the spec view's tests: corners by temperatures, an axis
// of the block's own with a supply, and the nominal one.
export const PVT = [
  ["tt, −40 °C", "tt", "", -40, 1, 1.8, ""],
  ["tt, 125 °C", "tt", "", 125, 1, 1.8, ""],
  ["ss, −40 °C", "ss", "", -40, 1, 1.8, ""],
  ["ss, 125 °C", "ss", "", 125, 1, 1.8, ""],
];

export const SWEEP = [
  ["tt, 27 °C, iin 5 uA", "tt", "", 27, 1, 1.8, "iin=5 uA"],
  ["tt, 27 °C, iin 20 uA", "tt", "", 27, 1, 1.8, "iin=20 uA"],
  ["tt, 27 °C, 1.1x supply, iin 5 uA", "tt", "", 27, 1.1, 1.98, "iin=5 uA"],
];

export const NOMINAL = [["tt, 27 °C", "tt", "", 27, 1, 1.8, ""]];

// A measured cell against `lo` and `hi`, its margin the nearer bound's.
export function cell(v, lo, hi, extra = {}) {
  const mg = Math.min(
    lo === null ? Infinity : v - lo,
    hi === null ? Infinity : hi - v,
  );
  const sign = mg >= 0 ? "+" : "";
  return {
    v,
    t: String(Number(v.toPrecision(4))),
    lo,
    hi,
    mg,
    mt: sign + Number(mg.toPrecision(4)),
    rm: null,
    rt: sign + Number(mg.toPrecision(4)),
    ok: mg >= 0 ? 1 : 0,
    ...extra,
  };
}

export const relative = (c, rm) => ({
  ...c,
  rm,
  rt: (rm >= 0 ? "+" : "") + (rm * 100).toFixed(1) + "%",
});

// Each measured cell's place in the report's order, `or`, as results.rs's
// `worst_first` ranks a line's measurements (by relative margin where
// every one has one, else by margin; a failure before a pass at one
// figure; ties in their order); and the worst, the first.
function reportRanked(cells) {
  const at = cells.map((c, i) => i).filter((i) => "v" in cells[i]);
  const byMargin = at.some(
    (i) => cells[i].rm === null || cells[i].rm === undefined,
  );
  const figure = (c) => (byMargin ? c.mg : c.rm);
  at.sort((a, b) => {
    const [x, y] = [figure(cells[a]), figure(cells[b])];
    if (Number.isNaN(x) !== Number.isNaN(y)) return Number.isNaN(x) ? -1 : 1;
    if (cells[a].ok !== cells[b].ok) return cells[a].ok ? 1 : -1;
    return x - y || a - b;
  });
  at.forEach((i, rank) => {
    if (cells[i].or === undefined) cells[i].or = rank + 1;
  });
  return at.length ? at[0] : -1;
}

export function line(t, l, cells, extra = {}) {
  const measured = cells.filter((c) => "v" in c);
  const w = reportRanked(cells);
  return {
    t,
    l,
    e: l,
    u: "",
    du: "",
    lim: "",
    w,
    p: measured.every((c) => c.ok) && measured.length === cells.length ? 1 : 0,
    k: 1,
    bm: 0,
    f: measured.filter((c) => !c.ok).length,
    n: cells.length,
    c: cells,
    ...extra,
  };
}

// The decibels a decade of the ratio that a level's unit says, as
// results.rs's `ratio_of` has them of the fixtures' levels.
const LEVELS = { dBm: 10, dBW: 10, dBV: 20 };

// The lines ranked tightest first, as results.rs's `tightest_first` writes
// them: each measured cell's tightness, its relative margin or of a margin
// in dB the ratio that it stands for less 1, written where a level's unit
// says it and of plain dB an amplitude's, unwritten; each line's group, an
// error's 0, a failure's without a tightness 1, those with one 2, a pass's
// without one 3, the unchecked 4, and its rank.
export function ranked(lines) {
  for (const l of lines)
    for (const c of l.c) {
      if (!("v" in c)) continue;
      if (c.rm !== null && c.rm !== undefined) c.tg = c.rm;
      else if (l.du === "dB") {
        const level = LEVELS[l.u];
        c.tg = 10 ** (c.mg / (level || 20)) - 1;
        if (level) c.td = 1;
      }
    }
  const group = (l) => {
    if (!l.k) return 4;
    if (l.c.some((c) => !("v" in c))) return 0;
    if (l.w >= 0 && "tg" in l.c[l.w]) return 2;
    return l.p ? 3 : 1;
  };
  lines
    .map((l, i) => [
      group(l),
      l.w >= 0 && "tg" in l.c[l.w] ? l.c[l.w].tg : 0,
      i,
      l,
    ])
    .sort((a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2])
    .forEach(([g, , , l], rank) => {
      l.rk = rank;
      l.rg = g;
    });
  return lines;
}

// Before layout and after it: gain at the four corners by temperatures,
// passing; high, its limit by condition, one condition's measurement
// failed; level over the sweep, failing at one condition; spread, a
// statistic of samples; area, of the layout; settled, a functional check.
export function check(after) {
  const k = after ? 0.97 : 1;
  const samples = [];
  for (let i = 0; i < 30; i++) samples.push(0.04 + (0.06 * i) / 29);
  return {
    lines: ranked([
      line(
        "response",
        "gain",
        [34, 31, 33, 32.5].map((v) => cell(v * k, 30, null)),
        { u: "dB", du: "dB", lim: "≥ 30 dB", bm: 1 },
      ),
      line(
        "response",
        "high",
        [
          relative(cell(1.7, 1.62, null), 0.05),
          relative(cell(1.65, 1.62, null), 0.02),
          relative(cell(1.6 * k, 1.5, null), 0.07),
          { e: "the solver didn't converge" },
        ],
        { u: "V", du: "V", p: 0 },
      ),
      line(
        "sweep",
        "level",
        [
          relative(cell(0.9, 0.8, 1.0), 0.5),
          relative(cell(1.01, 0.8, 1.0), -0.1),
          relative(cell(0.95 * k, 0.8, 1.0), 0.25),
        ],
        { u: "V", du: "V", lim: "0.8 V to 1 V" },
      ),
      line(
        "sweep",
        "settled",
        [cell(1, 1, null), cell(1, 1, null), cell(after ? 0 : 1, 1, null)],
        { lim: "≥ 1" },
      ),
      line(
        "mismatch",
        "spread",
        [
          relative(
            cell(0.08 * k, null, 0.1, {
              est: 0.066,
              estt: "0.066 V/V",
              ns: 30,
              conf: 0.95,
              sa: "the 95% confidence bound of an estimate of 0.066 V/V from 30 samples",
            }),
            0.2,
          ),
        ],
        { u: "V/V", du: "V/V", lim: "≤ 0.1 V/V" },
      ),
      line("area", "area", [relative(cell(277, null, 415), 0.33)], {
        u: "um^2",
        du: "um^2",
        lim: "≤ 415 um^2",
      }),
    ]),
    smp: {
      "mismatch/spread@0": {
        s: "3 * sigma(gains.gain)",
        v: samples,
        m: 0.07,
        sd: 0.018,
        mt: "0.07 V/V",
        sdt: "0.018 V/V",
        u: "V/V",
        e: "",
        ax: "spread",
      },
    },
    err: [["response", "ss, 125 °C", "the solver didn't converge"]],
    notes: ["without the PDK's stress"],
  };
}

export const expectation = (m, k, claim, extra = {}) => ({
  m,
  v: "",
  k,
  claim,
  h: "",
  rl: 0,
  ...extra,
});

export const RESULTS = {
  ...DATA,
  measurements: {
    gain: { ...DATA.measurements.gain, type: "probe" },
    noise: { ...DATA.measurements.noise, type: "probe" },
  },
  block: "amp",
  pdk: "test",
  tests: {
    response: {
      c: PVT,
      g: ["corner", "temperature"],
      nom: -1,
      e: {
        gain: expectation(
          ["gain"],
          "at_least",
          "gain.gain at least r().min_gain = 30 dB",
        ),
        high: expectation(["gain"], "at_least", "gain.high at least r().high"),
      },
      m: { gain: ["gain", "", 0] },
    },
    sweep: {
      c: SWEEP,
      nom: -1,
      e: {
        level: expectation(
          ["gain"],
          "between",
          "gain.level between 0.8 V and 1 V",
        ),
        settled: expectation(["gain"], "is_true", "gain.settled holds true"),
      },
      m: { gain: ["gain", "", 0] },
    },
    mismatch: {
      c: NOMINAL,
      nom: 0,
      e: {
        spread: expectation(
          ["gains"],
          "at_most",
          "3 * sigma(gains.gain) at most 0.1 V/V",
        ),
      },
      m: { gains: ["gain", "monte_carlo", 30] },
    },
    area: {
      c: NOMINAL,
      nom: 0,
      e: {
        area: expectation([], "at_most", "layout().area at most 415 um^2", {
          rl: 1,
        }),
      },
      m: {},
    },
  },
  results: { s: check(false), x: check(true) },
};

export function specView(id, focus, page, results = RESULTS) {
  return view(id, focus, page, results);
}

// RESULTS with response's gain held as a level in dBV, an amplitude's, as
// results.rs writes it: each measured cell's tightness the same, and
// written beside its margin as the ratio that the level's unit says.
export function levelGain() {
  const data = JSON.parse(JSON.stringify(RESULTS));
  for (const stage of Object.values(data.results)) {
    const gain = stage.lines.find((l) => l.l === "gain");
    gain.u = "dBV";
    gain.lim = "≥ 30 dBV";
    for (const c of gain.c) if ("v" in c) c.td = 1;
  }
  return data;
}

// The view of a block without results: its bench and spec alone.
export const BENCH = (() => {
  const found = JSON.parse(JSON.stringify(RESULTS));
  delete found.results;
  for (const test of Object.values(found.tests)) {
    for (const e of Object.values(test.e)) e.lim = "≥ 30 dB";
    test.d = "The response's gain.";
    test.cw = "pvt";
    test.cs = "4 conditions: tt, ss × −40, 125 °C";
    test.ms = [["gain := bench().gain", "probe", "follower", ""]];
  }
  found.un = [["noise", "probe", "follower"]];
  found.as = [
    "DC state follower, the typical one, on follower",
    "no_activity: biased at DC",
  ];
  return found;
})();

export const pane = (root) => root.querySelector(".results");

// What an element shows: its children that Alpine hasn't hidden, without
// its templates.
export const shownOf = (list) =>
  Array.from(list).filter(
    (c) => c.tagName !== "TEMPLATE" && c.style.display !== "none",
  );

// A row's cells that show, but its chevron's.
export const cells = (tr) =>
  shownOf(tr.children).filter((c) => !c.classList.contains("chev"));

// The next element after `el` that isn't a template.
export const nextOf = (el) => {
  let next = el.nextElementSibling;
  while (next && next.tagName === "TEMPLATE") next = next.nextElementSibling;
  return next;
};

export const rows = (root) =>
  Array.from(pane(root).querySelectorAll("tr.row")).map((r) => r.dataset.line);

// The line whose detail is open, or null.
export const chosen = (root) => {
  const open = pane(root).querySelector("tr.row.open");
  return open ? open.dataset.line : null;
};

// The line that the focus marker is on, or null.
export const focusOf = (root) => {
  const f = pane(root).querySelector("tr.row.focus");
  return f ? f.dataset.line : null;
};

export const row = (root, key) =>
  pane(root).querySelector(`tr.row[data-line="${key}"]`);

export const button = (root, set, value) =>
  pane(root).querySelector(`[data-set="${set}"][data-v="${value}"]`);

// Curves as curves.rs writes them: numbers in base64, float32 or uint16,
// of uint16 0 to 65534 between the ends and 65535 a gap (`series`, `GAP`).
export const f32 = (values) =>
  Buffer.from(new Float32Array(values).buffer).toString("base64");

export const q16 = (values) => {
  const finite = values.filter((v) => isFinite(v));
  const low = Math.min(...finite);
  const high = Math.max(...finite);
  const q = values.map((v) =>
    isFinite(v) ? Math.round(((v - low) / (high - low)) * 65534) : 65535,
  );
  return [
    "q",
    low,
    high,
    Buffer.from(new Uint16Array(q).buffer).toString("base64"),
  ];
};

export const FREQUENCY = [1, 10, 100, 1000, 10000, 100000];

// Of a check, scaled by `k`: response's AC at each of its four conditions,
// the gain's v(out) and i(VIN) and an unnamed v(x), by the labels that a
// solve program writes; sweep's noise at its
// first condition alone, as where the budget kept only some.
export function curves(k) {
  const calls = {};
  for (let i = 0; i < 4; i++) {
    const db = FREQUENCY.map((f, j) => k * (30 + i) - 20 * j);
    calls["response/" + i + "/gain"] = {
      e: "",
      a: [
        {
          k: "ac",
          t: "AC analysis",
          xn: "frequency",
          xu: "Hz",
          x: 0,
          s: [
            ["v(out)", "dBV", "db", ...q16(db)],
            [
              "v(out)",
              "°",
              "phase",
              ...q16(FREQUENCY.map((f, j) => -15 * j - i)),
            ],
            ["i(VIN)", "dBA", "db", "f", f32(db.map((v) => v - 100))],
            ["i(VIN)", "°", "phase", "c", 0],
            ["v(x)", "dBV", "db", "c", -20],
            ["v(x)", "°", "phase", "c", 0],
          ],
        },
      ],
    };
  }
  calls["sweep/0/gain"] = {
    e: "",
    a: [
      {
        k: "noise",
        t: "Noise analysis",
        xn: "frequency",
        xu: "Hz",
        x: 0,
        s: [
          // The input's density first, which the tab passes over for the
          // output's.
          [
            "input_noise_spectrum",
            "V/√Hz",
            "",
            "f",
            f32(FREQUENCY.map(() => 1e-8)),
          ],
          [
            "input_noise_spectrum",
            "V",
            "sum",
            "f",
            f32(FREQUENCY.map((f, j) => 2e-8 * j)),
          ],
          [
            "output_noise_spectrum",
            "V/√Hz",
            "",
            "f",
            f32(FREQUENCY.map((f) => 1e-8 / Math.sqrt(f))),
          ],
          [
            "output_noise_spectrum",
            "V",
            "sum",
            "f",
            f32(FREQUENCY.map((f, j) => 1e-8 * j)),
          ],
        ],
      },
    ],
  };
  return {
    axes: [f32(FREQUENCY)],
    calls,
    dr: { "sweep/gain": [1, 2] },
    bg: "1 MB",
    note: "Curves are kept for each line's worst and nominal conditions only: all of them would pass the page's budget of 1 MB.",
  };
}

export const CURVES = {
  ...RESULTS,
  results: {
    s: { ...check(false), cv: curves(1) },
    x: { ...check(true), cv: curves(0.97) },
  },
};

export const curveTab = (root) => pane(root).querySelector(".rdetail .curves");

export const mains = (root) =>
  Array.from(curveTab(root).querySelectorAll("polyline.main")).map((p) =>
    p.getAttribute("points"),
  );

// Figures as figures.rs writes them: response's gain in dB above its
// high in V, its fields gain and high on their panels' y axes; sweep's
// level, its field level on its y axis; response's last condition's an
// error.
export function figures(k) {
  const calls = {};
  for (let i = 0; i < 3; i++) {
    calls["response/" + i + "/gain"] = {
      e: "",
      sx: 1,
      cap: "gain is the gain at the lowest frequency.",
      f: [
        ["gain", 0, "y"],
        ["high", 1, "y"],
      ],
      p: [
        {
          x: ["frequency", "Hz", 1],
          y: ["gain", "dB", 0],
          c: [
            ["gain", 0, ...q16(FREQUENCY.map((f, j) => k * (34 - i) - 5 * j))],
          ],
          m: [[1, k * (34 - i), "gain", "gain"]],
          r: [["y", 0, "0 dB"]],
        },
        {
          x: ["frequency", "Hz", 1],
          y: ["high", "V", 0],
          c: [["high", 0, ...q16(FREQUENCY.map((f, j) => 1.7 - 0.01 * j))]],
          m: [],
          r: [],
        },
      ],
    };
  }
  calls["response/3/gain"] = { e: "ValueError: no gain" };
  for (let i = 0; i < 3; i++)
    calls["sweep/" + i + "/gain"] = {
      e: "",
      sx: 0,
      cap: "level is the output's level.",
      f: [["level", 0, "y"]],
      p: [
        {
          x: ["frequency", "Hz", 1],
          y: ["level", "V", 0],
          c: [["level", 0, ...q16(FREQUENCY.map((f, j) => 0.9 + 0.01 * j))]],
          m: [[1, 0.9, "level", "level"]],
          r: [],
        },
      ],
    };
  return { ax: [f32(FREQUENCY)], calls };
}

export function withFigures(stage, k) {
  const found = { ...stage, fg: figures(k) };
  found.lines = stage.lines.map((l) => {
    if (l.l === "gain")
      return {
        ...l,
        fl: placedLimits(
          "gain",
          "gain",
          [30, 30, 30, null],
          [null, null, null, null],
          0,
          "y",
        ),
      };
    if (l.l === "high")
      return {
        ...l,
        fl: placedLimits(
          "gain",
          "high",
          [1.62, 1.62, 1.5, null],
          [null, null, null, null],
          1,
          "y",
        ),
      };
    if (l.l === "level")
      return {
        ...l,
        fl: placedLimits("gain", "level", [0.8, 0.8, 0.8], [1, 1, 1], 0, "y"),
      };
    return l;
  });
  return found;
}

export const FIGURES = {
  ...CURVES,
  results: {
    s: withFigures(CURVES.results.s, 1),
    x: withFigures(CURVES.results.x, 0.97),
  },
};

export const figureTab = (root) => pane(root).querySelector(".rdetail .curves");

export const texts = (node, selector) =>
  Array.from(node.querySelectorAll(selector)).map((t) => t.textContent);

// A label's box as the page estimates it (common/figure/js/labels.mjs, `textBox`): 6.2
// px a character, 12 px a line, from its baseline.
export function labelBox(text) {
  const x = Number(text.getAttribute("x"));
  const y = Number(text.getAttribute("y"));
  const w = text.textContent.length * 6.2;
  const anchor = text.getAttribute("text-anchor");
  const left = anchor === "end" ? x - w : anchor === "middle" ? x - w / 2 : x;
  return [left, y - 10, left + w, y + 3];
}

// Whether the segment from p to q passes through `box`, sampled finely.
export function through(box, p, q) {
  const steps = Math.ceil(Math.hypot(q[0] - p[0], q[1] - p[1]) * 4) + 1;
  for (let i = 0; i <= steps; i++) {
    const x = p[0] + ((q[0] - p[0]) * i) / steps;
    const y = p[1] + ((q[1] - p[1]) * i) / steps;
    if (x > box[0] && x < box[2] && y > box[1] && y < box[3]) return true;
  }
  return false;
}

export const points = (polyline) =>
  polyline
    .getAttribute("points")
    .trim()
    .split(/\s+/)
    .map((pair) => pair.split(",").map(Number));

// A figure whose highlighted curve rises through where a marker's label
// would first go, above it to its right, with a reference line through the
// marker and the line's limit near it.
export function crowded(stage) {
  const found = withFigures(stage, 1);
  const rising = FREQUENCY.map((f, j) => 12 * j);
  for (let i = 0; i < 3; i++) {
    found.fg.calls["response/" + i + "/gain"] = {
      e: "",
      sx: 0,
      cap: "gain is read where the curve crosses its reference.",
      f: [["gain", 0, "y"]],
      p: [
        {
          x: ["frequency", "Hz", 1],
          y: ["gain", "dB", 0],
          c: [["gain", 0, ...q16(rising)]],
          m: [[100, 24, "gain", "gain"]],
          r: [["y", 24, "half the gain"]],
        },
      ],
    };
  }
  return found;
}

// A spec view that holds a layout's view, in the shape that the layout
// viewer's fragment has, with tabs of its own.
export const LAYOUT = `<div class="layout-embed" hidden><div id="lv" class="layout-view">
<div class="tabs"><button data-tab="nets">Nets</button></div><canvas></canvas></div></div>`;

export const withLayout = (id, focus) =>
  specView(id, focus, false).replace(
    '<script type="application/json">{"fixtures"',
    LAYOUT + '<script type="application/json">{"fixtures"',
  );

// Conditions of a full product, in the runner's order, the last axis
// fastest: corners, temperatures, supplies and a swept current, each its
// values where given.
export function productOf({
  corner = ["tt"],
  temperature = [27],
  supply = [1],
  iin = [""],
}) {
  const out = [];
  for (const k of corner)
    for (const t of temperature)
      for (const s of supply)
        for (const w of iin)
          out.push([
            [k, t + " °C", s !== 1 ? s + "x supply" : "", w ? "iin " + w : ""]
              .filter(Boolean)
              .join(", "),
            k,
            "",
            t,
            s,
            1.8 * s,
            w ? "iin=" + w : "",
          ]);
  return out;
}

// A spec view of one line, grid/x, at `conditions`, each of `margin`'s
// margin, its limit 0 V.
export function gridData(conditions, margin, g = ["corner", "temperature"]) {
  return {
    ...RESULTS,
    tests: {
      grid: {
        c: conditions,
        g,
        nom: -1,
        e: { x: expectation([], "at_least", "x at least 0 V") },
        m: {},
      },
    },
    results: {
      s: {
        ...check(false),
        lines: ranked([
          line(
            "grid",
            "x",
            conditions.map((c) => cell(margin(c), 0, null)),
            { u: "V", du: "V", lim: "≥ 0 V" },
          ),
        ]),
        cv: undefined,
        fg: undefined,
      },
    },
  };
}

// Corner, temperature and supply each lower the margin: the worst is ss,
// 125 °C at 0.9 of the supply.
export const lowered = (c) =>
  ({ tt: 3, ss: 1, ff: 2 })[c[1]] +
  (c[3] > 30 ? -0.5 : 0) +
  (c[4] < 0.95 ? -0.2 : c[4] > 1.05 ? -0.1 : 0) +
  (c[6] === "iin=20 uA" ? -0.05 : 0);

export const gridOfPage = (root) => {
  const grid = pane(root).querySelector(".dleft table.cgrid:not(.list)");
  return grid
    ? {
        cols: Array.from(grid.querySelectorAll(":scope > thead th.n")).map(
          (t) => t.textContent,
        ),
        rows: Array.from(grid.querySelectorAll(":scope > tbody th")).map(
          (t) => t.textContent,
        ),
        worst: Array.from(grid.querySelectorAll("td.w")).map(
          (t) => t.dataset.cond,
        ),
      }
    : null;
};

// Each switch of the conditions' caption row: its axis, on hover, and its
// buttons.
export const switchesOf = (root) =>
  Array.from(pane(root).querySelectorAll(".ccap .switch")).map((s) => [
    s.title,
    Array.from(s.querySelectorAll("button")).map(
      (b) =>
        b.textContent +
        (b.getAttribute("aria-pressed") === "true" ? " on" : "") +
        (b.classList.contains("w") ? " worst" : ""),
    ),
  ]);

// The block's own schematic, as the page holds it beside the fixtures'.
export const BLOCK_VIEW = `<div id="BLOCK-ID" class="ledare-view schematic-view" tabindex="-1" data-probe-group="${GROUP}">
<div class="body"><div class="frame"><div class="scroller"><div class="content"><svg class="schematic" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">
<g class="wires"><polyline class="wire" data-net="out" points="0,0 10,0"/><polyline class="wire" data-net="tail" points="0,50 10,50"/>
<polyline class="wire" data-net="inp" points="0,90 10,90"/></g>
<g class="parts"><g class="part" data-part="M1"><path class="outline" d="M0 0"/></g><g class="part" data-part="M2"><path class="outline" d="M0 0"/></g></g></svg>
<svg class="marks" viewBox="0 0 400 300"></svg><svg class="notes" viewBox="0 0 400 300"></svg>
</div></div><div class="seg zoom float"><button class="zoom-out">-</button><button class="fit">Fit</button><button class="zoom-in">+</button></div></div></div>
<script type="application/json">${JSON.stringify({
  parts: ["M1", "M2"],
  nets: ["out", "tail", "inp"],
  intents: [],
  anchors: {
    "net:out": [5, 0],
    "net:tail": [5, 50],
    "net:inp": [5, 90],
    "part:M1": [100, 100],
    "part:M2": [200, 100],
  },
})}</script></div>`;

// A check's operating points as op.rs writes them: response's calls at
// tt, −40 °C, of M1 two fingers and M2 within 50 mV of leaving saturation,
// and at tt, 125 °C a failed solve; sweep's with noise totals.
export function opPoints(scale) {
  return {
    k: ["out", "inp", "xdut.tail"],
    q: ["vvin"],
    p: ["M1", "M2"],
    u: ["m.xdut.x9.m0"],
    s: [
      {
        n: [0.9 * scale, 0.5, 0.2],
        i: [-1e-6],
        d: [
          [1, 2, 1e-5, 0.7, 0.3, 0.1, 0.5, 1e-4, 1e-6, 0.01],
          [1, 1, 1e-5, 0.7, 0.12, 0.1, 0.5, 1e-4, 1e-6, 0],
        ],
      },
      { e: "no operating point" },
      {
        n: [0.8, 0.5, 0.25],
        i: [-2e-6],
        d: [null, null],
        z: [
          1e-8,
          1e-3,
          [
            [0, 6e-9, 5e-9, 1e-9],
            [1, 3e-9, 3e-9, 0],
          ],
          1e-9,
        ],
      },
    ],
    c: {
      "response/0/gain": [0, -1, ""],
      "response/1/gain": [1, -1, ""],
      "sweep/0/gain": [2, 2, ""],
    },
    note: "",
  };
}

// The view of the check's operating points, its data first given to `edit`.
export function opView(edit = () => {}) {
  const data = JSON.parse(JSON.stringify(RESULTS));
  data.fixtures.follower = { ...data.fixtures.follower, d: "DUT", g: "gnd" };
  data.bv = "a-block";
  data.bp = {
    M1: ["nmos", "2/1", { d: "out", g: "inp", s: "tail" }],
    M2: ["nmos", "2/1", { d: "out", g: "inp", s: "tail" }],
  };
  data.results.x.op = opPoints(1);
  data.results.s.op = opPoints(1.1);
  edit(data);
  return specView("a", "", false, data).replace(
    `${FIXTURE_VIEW.replaceAll("FIXTURE-ID", "a-fixture-0")}</template>`,
    `${FIXTURE_VIEW.replaceAll("FIXTURE-ID", "a-fixture-0")}${BLOCK_VIEW.replaceAll("BLOCK-ID", "a-block")}</template>`,
  );
}

export const tags = (box) =>
  Array.from(box.querySelectorAll("svg.notes g.note")).map((g) => [
    g.textContent,
    g.getAttribute("class"),
  ]);

// Where a strip's CSS position `css` stands on a strip `width` pixels wide.
export function across(css, width) {
  const expression = css
    .replace(/calc/g, "")
    .replace(/(-?[\d.]+)%/g, "($1 * W / 100)")
    .replace(/px/g, "");
  return new Function("W", "return " + expression)(width);
}

// A block's real layout view alone, as a spec view holds it under its
// Layout tab (ledare/view/layout, `square_fragment`), and Alpine, which the
// views' shared frame provides after the fragments.
export const SQUARE = fs.readFileSync(
  path.join(import.meta.dirname, "..", "layout", "square_fragment.html"),
  "utf8",
);

// A spec page holding the real layout view, with Alpine after it as the
// frame provides it, or without, as a foreign host without Alpine; its
// canvases drawn by @napi-rs/canvas, which jsdom lacks.
export function layoutPage(alpine) {
  const body =
    specView("a", "area/area", true).replace(
      '<script type="application/json">{"fixtures"',
      `<div class="layout-embed" hidden>${SQUARE}</div><script type="application/json">{"fixtures"`,
    ) + (alpine ? `<script>${ALPINE}</script>` : "");
  return new JSDOM(`<!DOCTYPE html><html><body>${body}</body></html>`, {
    runScripts: "dangerously",
    pretendToBeVisual: true,
    url: "https://example.test/view.html",
    beforeParse(window) {
      window.HTMLCanvasElement.prototype.getContext = function (kind, opts) {
        if (!this._backing) this._backing = createCanvas(300, 150);
        this._backing.width = this.width || 300;
        this._backing.height = this.height || 150;
        const ctx = this._backing.getContext(kind, opts);
        if (!ctx._wrapped) {
          const pattern = ctx.createPattern.bind(ctx);
          ctx.createPattern = (img, repetition) =>
            pattern(img && img._backing ? img._backing : img, repetition);
          ctx._wrapped = true;
        }
        return ctx;
      };
    },
  });
}

export const settle = (window) =>
  new Promise((resolve) => window.setTimeout(resolve, 20));

// The view with results and the tests' facts.
export const FACTS = {
  ...JSON.parse(JSON.stringify(RESULTS)),
  tests: BENCH.tests,
};

// A host page's rules that would restyle a view's elements, were they the
// page's, and the page's own elements of the names that the view's rules
// style.
export const HOSTILE =
  "<style>table td { color: rgb(255, 0, 0); } code { font-size: 40px; }" +
  " .results { display: none; }</style>" +
  '<table class="lines"><tbody><tr class="group"><td id="their-td">t</td></tr></tbody></table>' +
  '<code id="their-code">c</code>';

// A view with its stylesheet in its shadow root, as html.rs writes it.
export const styled = (fragment) =>
  fragment.replace(
    '<template shadowrootmode="open">',
    `<template shadowrootmode="open"><style>${STYLE}</style>`,
  );

// A line's detail row, its wrapper and whether the detail is in it.
export const drow = (root, key) =>
  pane(root).querySelector(`tr.drow[data-line="${key}"]`);

export const wrapOf = (root, key) => drow(root, key).querySelector(".dwrap");

export const holds = (root, key) =>
  !!drow(root, key).querySelector(".dbox > .rdetail:not(.frozen)");

// A view of `data` for the tests of a module (js/) imported in Node rather
// than bundled: a host of the view's shape in a jsdom page, bound as the
// script's host (`__ledareHost`, as html.rs binds it) and the page's
// `document` the process's, so that context.mjs reads the view from it as
// the inline script does. Once a process, before the modules' first
// import, as the modules read the view once; nothing mounts.
export function unitView(data = BENCH) {
  const dom = new JSDOM(
    `<!DOCTYPE html><html><body>${view("u", "", false, data)}</body></html>`,
    { url: "https://example.test/unit.html" },
  );
  globalThis.document = dom.window.document;
  globalThis.__ledareHost = dom.window.document.getElementById("u");
  return dom;
}

// A line's limits on the figure of its measure, as results_html.rs writes
// them (`fl`): of each cell, each place of the field, `[panel, "x" or "y",
// low, high]` in that axis's unit; none of a cell of no bound.
export function placedLimits(m, f, lo, hi, panel, side) {
  return {
    m,
    f,
    at: lo.map((low, i) =>
      low === null && hi[i] === null ? [] : [[panel, side, low, hi[i]]],
    ),
  };
}

// A spec page whose fixture's block under test opens the block's own
// drawing, and the block's drawing an instance's, as html.rs writes them of
// a block of a hierarchy: the levels held once in the page's
// `.schematic-views` (schematic_view::html::shared_levels), the fixture's
// view opening the first, and the block's view the first level itself
// (`level_fragment`). The block, `amp`: M1, M2 and X1, an instance of
// `cell`, whose MA's drain is its port `a`, on the block's `out`.
export function levelsView() {
  const data = JSON.parse(JSON.stringify(RESULTS));
  data.fixtures.follower = { ...data.fixtures.follower, d: "DUT", g: "gnd" };
  data.bv = "a-block";
  data.bp = {
    M1: ["nmos", "2/1", { d: "out", g: "inp", s: "tail" }],
    M2: ["nmos", "2/1", { d: "out", g: "inp", s: "tail" }],
    X1: ["instance", "", { a: "out" }],
  };
  data.results.x.op = opPoints(1);
  data.results.s.op = opPoints(1.1);
  // The device inside X1, by its path (op.rs), at each solved snapshot.
  for (const op of [data.results.x.op, data.results.s.op]) {
    op.p.push("X1/MA");
    for (const snap of op.s)
      if (snap.d) snap.d.push([1, 1, 5e-6, 0.7, 0.2, 0.1, 0.5, 1e-4, 1e-6, 0]);
  }
  // A second condition with an operating point, at which the page places
  // its views anew.
  data.results.x.op.c["response/2/gain"] = [0, -1, ""];
  data.results.s.op.c["response/2/gain"] = [0, -1, ""];
  const crumbs = `<nav class="crumbs" aria-label="Hierarchy" hidden></nav>`;
  const fixture = `<div id="FIXTURE-ID" class="ledare-view schematic-view" tabindex="-1" data-probe-group="${GROUP}">
<div class="body alone"><div class="frame" style="aspect-ratio:600 / 400"><div class="scroller"><div class="content">${PICTURE.replace(
    "</g></svg>",
    '<g class="part" data-part="DUT"><path class="outline" d="M0 0"/></g></g></svg>',
  )}
<svg class="marks" viewBox="0 0 600 400"></svg><svg class="notes" viewBox="0 0 600 400"></svg>
</div></div>${crumbs}<div class="float"><div class="seg zoom"><button class="zoom-out">-</button><button class="fit">Fit</button><button class="zoom-in">+</button></div></div></div></div>
<script type="application/json">${JSON.stringify({
    parts: ["VIN", "CL", "DUT"],
    nets: ["out", "inp"],
    intents: [],
    anchors: {
      "net:out": [150, 100],
      "net:inp": [30, 10],
      "part:VIN": [40, 60],
      "part:CL": [300, 200],
      "part:DUT": [400, 200],
    },
    outside: { "net:out": ["net:out"] },
    title: "follower",
    instances: { DUT: { module: 1, title: "amp", pins: { out: "out" } } },
  })}</script></div>`;
  const block = `<div id="BLOCK-ID" class="ledare-view schematic-view" tabindex="-1" data-probe-group="${GROUP}">
<div class="body alone"><div class="frame" style="aspect-ratio:400 / 300"><div class="scroller"><div class="content" data-level="1"></div></div>${crumbs}<div class="float"><div class="seg zoom"><button class="zoom-out">-</button><button class="fit">Fit</button><button class="zoom-in">+</button></div></div></div></div>
<script type="application/json">${JSON.stringify({ title: "amp", level: 1 })}</script></div>`;
  const level = (index, svg, box) =>
    `<template class="level-tpl" data-module="${index}"><div class="content" data-module="${index}">${svg}<svg class="marks" viewBox="${box}"></svg><svg class="notes" viewBox="${box}"></svg></div></template>`;
  const amp = `<svg class="schematic" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">
<g class="wires"><polyline class="wire" data-net="out" points="0,0 10,0"/><polyline class="wire" data-net="tail" points="0,50 10,50"/>
<polyline class="wire" data-net="inp" points="0,90 10,90"/></g>
<g class="parts"><g class="part" data-part="M1"><path class="outline" d="M0 0"/></g><g class="part" data-part="M2"><path class="outline" d="M0 0"/></g><g class="part" data-part="X1"><path class="outline" d="M0 0"/></g></g></svg>`;
  const cell = `<svg class="schematic" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 100">
<g class="wires"><polyline class="wire" data-net="a" points="0,0 10,0"/></g>
<g class="parts"><g class="part" data-part="MA"><path class="outline" d="M0 0"/></g></g></svg>`;
  const levels = `${level(1, amp, "0 0 400 300")}${level(2, cell, "0 0 200 100")}<script class="levels" type="application/json">${JSON.stringify(
    {
      modules: [
        {
          title: "amp",
          probeGroup: GROUP,
          parts: ["M1", "M2", "X1"],
          nets: ["out", "tail", "inp"],
          intents: [],
          instances: { X1: { module: 2, title: "cell", pins: { a: "out" } } },
          anchors: {
            "net:out": [5, 0],
            "net:tail": [5, 50],
            "net:inp": [5, 90],
            "part:M1": [100, 100],
            "part:M2": [200, 100],
            "part:X1": [300, 100],
          },
        },
        {
          title: "cell",
          probeGroup: "//amp:cell@test",
          parts: ["MA"],
          nets: ["a"],
          intents: [],
          anchors: { "net:a": [5, 0], "part:MA": [50, 50] },
        },
      ],
    },
  )}</script>`;
  return specView("a", "", false, data).replace(
    `${FIXTURE_VIEW.replaceAll("FIXTURE-ID", "a-fixture-0")}</template>`,
    `${fixture.replaceAll("FIXTURE-ID", "a-fixture-0")}${block.replaceAll("BLOCK-ID", "a-block")}</template>${levels}`,
  );
}
