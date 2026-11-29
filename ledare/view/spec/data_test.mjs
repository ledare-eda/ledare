// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The page's compact data decoded: series as the Rust encodes them (their
// texts are the Rust's tests', curves_tests.rs and figures_tests.rs), real
// Rust-encoded figure curves from tab_curve_data_extras.html, and an operating
// point's nets, sources, devices and noise shares.
// Of js/data.mjs, in Node, on a view of a fixture of its own.
import assert from "node:assert/strict";
import { Buffer } from "node:buffer";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { BENCH, unitView } from "./testing.mjs";

function rustFixtureData(filename) {
  const html = fs.readFileSync(
    path.join(import.meta.dirname, filename),
    "utf8",
  );
  const matches = Array.from(
    html.matchAll(/<script type="application\/json">([\s\S]*?)<\/script>/g),
  );
  assert.ok(matches.length > 0, `no embedded JSON in ${filename}`);
  return JSON.parse(matches[matches.length - 1][1]);
}

function packedExtras(records, extraTailBytes = 0) {
  const bytes = new Uint8Array(records.length * 18 + extraTailBytes);
  const view = new DataView(bytes.buffer);
  records.forEach(([slot, x, y], i) => {
    const off = i * 18;
    view.setUint16(off, slot, true);
    view.setFloat64(off + 2, x, true);
    view.setFloat64(off + 10, y, true);
  });
  return Buffer.from(bytes).toString("base64");
}

unitView({
  ...BENCH,
  fixtures: {
    amp: {
      p: { out: ["OUT"], vss: ["VSS", "SUB"], inp: ["IN"] },
      g: "vss",
      d: "XAMP",
    },
  },
});
const {
  callFigure,
  deliveredBy,
  deviceAt,
  droppedPlaceAxis,
  figureCurve,
  netKey,
  sharesOf,
  solved,
  valuesOf,
  voltsAt,
} = await import("./js/data.mjs");

test("a series decodes as the Rust encodes it: float32, uint16 between its ends, one number", () => {
  const f = valuesOf(["v", "V", "", "f", "AACAPwAAIMDNzMw9"], 3);
  assert.deepEqual(f, [1, -2.5, Math.fround(0.1)]);
  const q = valuesOf(["v", "V", "", "q", 0, 1, "AAD/f/7/"], 3);
  assert.deepEqual(q, [0, 32767 / 65534, 1]);
  // Between other ends, the same steps; a gap, 65535, stays a gap.
  const scaled = valuesOf(["v", "V", "", "q", -2, 2, "AAD/f/7/"], 3);
  assert.deepEqual(scaled, [-2, -2 + (4 * 32767) / 65534, 2]);
  const gap = valuesOf(["v", "V", "", "q", 0, 1, "AAD///7/"], 3);
  assert.equal(gap[0], 0);
  assert.ok(Number.isNaN(gap[1]));
  assert.equal(gap[2], 1);
  assert.deepEqual(valuesOf(["v", "V", "", "c", 3], 2), [3, 3]);
  assert.ok(valuesOf(["v", "V", "", "c", null], 2).every(Number.isNaN));
  // A series is decoded once: the same array again.
  const series = ["v", "V", "", "f", "AACAPw=="];
  assert.equal(valuesOf(series, 1), valuesOf(series, 1));
});

test("figureCurve decodes line curves and discrete points tagged p", () => {
  data.results.s = {
    fg: {
      ax: ["AAAAAAAAgD8AAABA"], // [0, 1, 2]
      calls: {},
    },
  };
  const line = figureCurve("s", ["fit", 0, "q", 0, 1, "AAD/f/7/"]);
  assert.deepEqual(line, {
    name: "fit",
    kind: "curve",
    x: [0, 1, 2],
    y: [0, 32767 / 65534, 1],
  });
  const discrete = figureCurve("s", ["codes", 0, "p", "q", 0, 1, "AAD/f/7/"]);
  assert.deepEqual(discrete, {
    name: "codes",
    kind: "points",
    x: [0, 1, 2],
    y: [0, 32767 / 65534, 1],
  });
  const constant = figureCurve("s", ["flat", 0, "p", "c", 0.5]);
  assert.deepEqual(constant, {
    name: "flat",
    kind: "points",
    x: [0, 1, 2],
    y: [0.5, 0.5, 0.5],
  });
  // Optional trailing collection and member key on quantized and discrete
  // curves, matching figures_tests.rs.
  const keyedLine = figureCurve("s", [
    "outa",
    0,
    "q",
    0,
    1,
    "AAD/f/7/",
    "outputs",
    "outa",
  ]);
  assert.deepEqual(keyedLine, {
    name: "outa",
    kind: "curve",
    x: [0, 1, 2],
    y: [0, 32767 / 65534, 1],
    collection: "outputs",
    key: "outa",
  });
  const keyedConst = figureCurve("s", [
    "empty",
    0,
    "p",
    "c",
    0.5,
    "outputs",
    "",
  ]);
  assert.deepEqual(keyedConst, {
    name: "empty",
    kind: "points",
    x: [0, 1, 2],
    y: [0.5, 0.5, 0.5],
    collection: "outputs",
    key: "",
  });
  assert.equal("collection" in line, false);
  assert.equal("key" in line, false);
  // Multi-collection curve decodes its collections array and primary collection.
  const multi = figureCurve("s", [
    "tail",
    0,
    "q",
    0,
    1,
    "AAD/f/7/",
    ["least", "greatest"],
    "tail",
  ]);
  assert.deepEqual(multi, {
    name: "tail",
    kind: "curve",
    x: [0, 1, 2],
    y: [0, 32767 / 65534, 1],
    collection: "least",
    collections: ["least", "greatest"],
    key: "tail",
  });
  const multiExtras = figureCurve("s", [
    "tail",
    0,
    "q",
    0,
    1,
    "AAD/f/7/",
    ["least", "greatest"],
    "tail",
    [packedExtras([[1, 0.5, 0.25]])],
  ]);
  assert.deepEqual(multiExtras.collections, ["least", "greatest"]);
  assert.equal(multiExtras.key, "tail");
  assert.deepEqual(multiExtras.x, [0, 0.5, 1, 2]);
});

test("figureCurve decodes Rust-encoded curves and merges positional float64 marker extras across all supported shapes", () => {
  const fixture = rustFixtureData("tab_curve_data_extras.html");
  data.results.d = fixture.results.s;
  const fig = callFigure("d", "range", 0, "gain");
  assert.ok(fig && fig.p.length === 13);

  const interpAt = (curve, mx, logX, logY) => {
    const tx = (v) => (logX ? Math.log10(v) : v);
    const ty = (v) => (logY ? Math.log10(v) : v);
    for (let i = 0; i + 1 < curve.x.length; i++) {
      const [xa, xb] = [curve.x[i], curve.x[i + 1]];
      const [ya, yb] = [curve.y[i], curve.y[i + 1]];
      if (
        !Number.isFinite(xa) ||
        !Number.isFinite(xb) ||
        !Number.isFinite(ya) ||
        !Number.isFinite(yb)
      )
        continue;
      if (logX && (xa <= 0 || xb <= 0)) continue;
      if (logY && (ya <= 0 || yb <= 0)) continue;
      if (mx >= Math.min(xa, xb) && mx <= Math.max(xa, xb)) {
        const t = xa === xb ? 0 : (tx(mx) - tx(xa)) / (tx(xb) - tx(xa));
        return logY
          ? Math.pow(10, ty(ya) + t * (ty(yb) - ty(ya)))
          : ya + t * (yb - ya);
      }
    }
    return null;
  };
  const strictlyOrdered = (xs, desc) =>
    xs.every((v, i) => i === 0 || (desc ? xs[i - 1] > v : xs[i - 1] < v));

  // Panel 0: ascending linear unkeyed, keyed (outa, outb), and constant.
  const p0 = fig.p[0];
  const plain = figureCurve("d", p0.c[0]);
  const outa = figureCurve("d", p0.c[1]);
  const outb = figureCurve("d", p0.c[2]);
  const flat = figureCurve("d", p0.c[3]);
  assert.equal("collection" in plain, false);
  assert.equal("key" in plain, false);
  assert.equal(outa.collection, "outputs");
  assert.equal(outa.key, "outa");
  assert.equal(outb.collection, "outputs");
  assert.equal(outb.key, "outb");
  for (const c of [plain, outa, outb, flat]) {
    assert.equal(c.kind, "curve");
    assert.equal(c.x.length, c.y.length);
    assert.ok(strictlyOrdered(c.x, false), c.name);
  }
  // Keyed curves carry only their own member's marker + the unkeyed marker
  // (fewer points than `plain`, which carries all three markers).
  assert.ok(outa.x.length < plain.x.length);
  assert.ok(outb.x.length < plain.x.length);
  const [mkA, mkB, mkMid] = p0.m;
  assert.ok(Math.abs(interpAt(outa, mkA[0], false, false) - mkA[1]) <= 1e-12);
  assert.ok(
    Math.abs(interpAt(outa, mkMid[0], false, false) - mkMid[1]) <= 1e-12,
  );
  assert.ok(Math.abs(interpAt(outb, mkB[0], false, false) - mkB[1]) <= 1e-12);
  assert.ok(flat.y.every((v) => v === 0.75));
  // Merging never mutates the shared abscissa array (panel 8's `nomarker`
  // shares the same 120-point linear grid and decodes with 120 points).
  const nomarker = figureCurve("d", fig.p[8].c[0]);
  assert.equal(nomarker.x.length, 120);

  // Panel 1: descending linear shared-stride curve with float64 extras.
  const desc = figureCurve("d", fig.p[1].c[0]);
  const mkDesc = fig.p[1].m[0];
  assert.ok(desc.x.length > 120);
  assert.ok(strictlyOrdered(desc.x, true));
  assert.ok(
    Math.abs(interpAt(desc, mkDesc[0], false, false) - mkDesc[1]) <= 1e-12,
  );

  // Panel 2: logarithmic x Bode curve with float64 extras.
  const bode = figureCurve("d", fig.p[2].c[0]);
  const mkLog = fig.p[2].m[0];
  assert.ok(bode.x.length > 120);
  assert.ok(strictlyOrdered(bode.x, false));
  assert.ok(
    Math.abs(interpAt(bode, mkLog[0], true, false) - mkLog[1]) <= 1e-12,
  );

  // Panel 3: 12-decade log_y curve (both kept 198 and dropped 199 in extras).
  const decades = figureCurve("d", fig.p[3].c[0]);
  const mkDec = fig.p[3].m[0];
  assert.equal(decades.x.length, 121);
  assert.ok(strictlyOrdered(decades.x, false));
  const yDec = interpAt(decades, mkDec[0], false, true);
  assert.ok(Math.abs(Math.log10(yDec) - Math.log10(mkDec[1])) / 12 <= 1e-12);

  // Panel 4: Case 2A high-offset sweep.
  const case2a = figureCurve("d", fig.p[4].c[0]);
  const mk2a = fig.p[4].m[0];
  assert.ok(strictlyOrdered(case2a.x, false));
  const y2a = interpAt(case2a, mk2a[0], false, false);
  assert.ok(Math.abs(y2a - mk2a[1]) / 4e-4 <= 1e-12);

  // Panel 5: Case 2B high-offset constant sweep (quantized relative to
  // [1e6, 1e6 + 8] keeps all 121 points strictly distinct).
  const case2b = figureCurve("d", fig.p[5].c[0]);
  assert.equal(case2b.x.length, 121);
  assert.ok(strictlyOrdered(case2b.x, false));
  assert.ok(case2b.x.includes(1e6 + 0.02 * 22));

  // Panel 6: log_y non-positive gap (along fallback with exact float64 extra
  // keeping the pinned marker at 201 exact, while NaN gaps isolate sample 201
  // so no segment bridges 198->201 or 201->203).
  const logGap = figureCurve("d", fig.p[6].c[0]);
  const idx201 = logGap.x.indexOf(201);
  assert.ok(idx201 > 0 && idx201 + 1 < logGap.x.length);
  assert.equal(logGap.y[idx201], 1e-6);
  assert.ok(Number.isNaN(logGap.y[idx201 - 1]));
  assert.ok(Number.isNaN(logGap.y[idx201 + 1]));
  assert.ok(logGap.y.every((v) => Number.isNaN(v) || v > 0));

  // Panel 7: marker at curve end replaces rounded float32 end with exact double.
  const endCurve = figureCurve("d", fig.p[7].c[0]);
  const mkEnd = fig.p[7].m[0];
  assert.equal(endCurve.x.length, 120);
  assert.equal(endCurve.x[endCurve.x.length - 1], mkEnd[0]);
  assert.equal(endCurve.y[endCurve.y.length - 1], mkEnd[1]);
  assert.ok(strictlyOrdered(endCurve.x, false));

  // Panel 8: discrete points (unkeyed and keyed with empty key).
  const codes = figureCurve("d", fig.p[8].c[1]);
  assert.deepEqual(codes, {
    name: "codes",
    kind: "points",
    x: [0, 1, 2],
    y: [0, 32767 / 65534, 1],
  });
  const emptyKey = figureCurve("d", fig.p[8].c[2]);
  assert.deepEqual(emptyKey, {
    name: "empty",
    kind: "points",
    x: [0, 1, 2],
    y: [0.5, 0.5, 0.5],
    collection: "outputs",
    key: "",
  });

  // Panel 9: sub-f32 sweep x[i] = 1e6 + 0.02*i with markers at dropped samples
  // 1 and 399 keeps both unmarked endpoints (0 and 400) and inserts both
  // exact extras without losing or reordering any sample.
  const fineEnds = figureCurve("d", fig.p[9].c[0]);
  assert.equal(fineEnds.x.length, 122);
  assert.equal(fineEnds.x[0], 1e6);
  assert.equal(fineEnds.y[0], 0);
  assert.equal(fineEnds.x[1], 1e6 + 0.02);
  assert.equal(fineEnds.y[1], 1);
  assert.equal(fineEnds.x[120], 1e6 + 0.02 * 399);
  assert.equal(fineEnds.y[120], 399);
  assert.equal(fineEnds.x[121], 1e6 + 8);
  assert.equal(fineEnds.y[121], 400);

  // Panel 10: descending sub-f32 sweep x[i] = 1e6 + 0.00001*(400 - i) where
  // all 120 grid points round to 1e6 keeps all 120 grid points and inserts
  // dropped samples 21 and 22 in descending sweep order.
  const fineDesc = figureCurve("d", fig.p[10].c[0]);
  assert.equal(fineDesc.x.length, 122);
  assert.equal(fineDesc.y[0], 0);
  assert.equal(fineDesc.x[7], 1e6 + 0.00001 * (400 - 21));
  assert.equal(fineDesc.y[7], 21);
  assert.equal(fineDesc.x[8], 1e6 + 0.00001 * (400 - 22));
  assert.equal(fineDesc.y[8], 22);
  assert.ok(fineDesc.x[7] > fineDesc.x[8]);
  assert.equal(fineDesc.y[121], 400);

  // Panel 11: log-x sweep whose early positive samples underflow in float32
  // stays positive under log-scale uint16 quantization, with pinned samples
  // exact float64 in strictly ascending sweep order.
  const logUnderflow = figureCurve("d", fig.p[11].c[0]);
  assert.equal(logUnderflow.x.length, 121);
  assert.ok(
    logUnderflow.x.slice(0, 9).every((v) => v > 0 && Number.isFinite(v)),
  );
  assert.equal(logUnderflow.x[9], Math.pow(10, -46 + 0.05 * 15));
  assert.equal(logUnderflow.y[9], 15);
  assert.equal(logUnderflow.x[10], Math.pow(10, -46 + 0.05 * 16));
  assert.equal(logUnderflow.y[10], 16);
  assert.equal(logUnderflow.x[11], Math.pow(10, -46 + 0.05 * 17));
  assert.equal(logUnderflow.y[11], 17);
  assert.ok(strictlyOrdered(logUnderflow.x, false));

  // Panel 12: 10-decade noise-spectrum curve (1e-13..1e-3) with a zero gap
  // and the 3-sample [1e-13, 2e-13, 1e-3] curve round-tripped from Rust in
  // log10 (`ql`/`qdl`): positive values stay strictly positive with full
  // resolution across all ten decades, while zero stays a NaN gap.
  const noiseSpec = figureCurve("d", fig.p[12].c[0]);
  assert.equal(noiseSpec.y.length, 100);
  assert.ok(Number.isNaN(noiseSpec.y[50]));
  for (let i = 0; i < 100; i++) {
    if (i === 50) continue;
    const expected = Math.pow(10, -3 - (10 * i) / 99);
    assert.ok(Number.isFinite(noiseSpec.y[i]) && noiseSpec.y[i] > 0);
    assert.ok(
      Math.abs(Math.log10(noiseSpec.y[i]) - Math.log10(expected)) / 10 < 1e-4,
    );
  }
  const noiseThree = figureCurve("d", fig.p[12].c[1]);
  assert.equal(noiseThree.y.length, 3);
  for (const [dec, raw] of [
    [noiseThree.y[0], 1e-13],
    [noiseThree.y[1], 2e-13],
    [noiseThree.y[2], 1e-3],
  ]) {
    assert.ok(Number.isFinite(dec) && dec > 0);
    assert.ok(Math.abs(dec - raw) / raw < 5e-4);
  }
});

test("figureCurve defensively skips malformed, out-of-range, duplicate-replace, and truncated hand-written extras", () => {
  data.results.def = {
    fg: {
      ax: ["AAAAAAAAgD8AAABA"], // [0, 1, 2], n = 3 (valid even slots 0,2,4; odd slots 1,3)
      calls: {},
    },
  };
  const enc = packedExtras(
    [
      [3, 1.5, 0.25], // insert after k=1 (valid, listed out of order)
      [1, 0.4, 0.7], // insert after k=0 (first in gap 0..1)
      [1, 0.6, 0.8], // insert after k=0 (second in gap 0..1, preserves order)
      [2, 1.0, 0.6], // replace k=1
      [2, 1.0, 0.99], // duplicate replace k=1 (skipped)
      [6, 9.0, 9.0], // out-of-range even slot (k=3 >= 3, skipped)
      [5, 2.5, 9.0], // out-of-range odd slot (after last grid point, skipped)
      [99, 5.0, 5.0], // far out-of-range slot (skipped)
      [0, NaN, 1.0], // non-finite x on replace k=0 (skipped; grid 0 stays)
      [1, 0.7, Infinity], // non-finite y on insert (skipped)
    ],
    7, // trailing partial record bytes ignored
  );
  const merged = figureCurve("def", ["fit", 0, "q", 0, 1, "AAD/f/7/", [enc]]);
  assert.deepEqual(merged.x, [0, 0.4, 0.6, 1.0, 1.5, 2]);
  assert.deepEqual(merged.y, [0, 0.7, 0.8, 0.6, 0.25, 1]);
  // Base grid remains untouched for curves without extras.
  const plain = figureCurve("def", ["plain", 0, "q", 0, 1, "AAD/f/7/"]);
  assert.deepEqual(plain.x, [0, 1, 2]);
  // All-malformed or truncated extras return the base arrays intact.
  const bad = figureCurve("def", [
    "bad",
    0,
    "q",
    0,
    1,
    "AAD/f/7/",
    [
      packedExtras(
        [
          [6, 1, 2],
          [0, NaN, 0],
        ],
        5,
      ),
    ],
  ]);
  assert.deepEqual(bad.x, [0, 1, 2]);
});

test("callFigure joins shared frames and droppedPlaceAxis decodes shared dropped places", () => {
  data.results.s = {
    fg: {
      ax: ["AAAAAAAAgD8AAABA"],
      h: [
        {
          sx: 1,
          cap: "Transfer.",
          f: [["linearity", 0, "y"]],
          a: [
            [
              ["code", "1", 0],
              ["linearity", "LSB", 0],
            ],
          ],
        },
      ],
      calls: {
        "transfer/0/curve": {
          e: "",
          h: 0,
          p: [{ c: [["DNL", 0, "p", "c", 0]], m: [], r: [] }],
        },
      },
      dp: {
        p: [
          [
            [0, "y", ["linearity", "LSB", 0]],
            [1, "y", ["reference input voltage", "mV", 0]],
          ],
        ],
        c: { "transfer/curve": [[0, [1, 2]]] },
      },
    },
  };
  const joined = callFigure("s", "transfer", 0, "curve");
  assert.equal(joined.sx, 1);
  assert.equal("ox" in joined, false);
  assert.equal(joined.cap, "Transfer.");
  // Shared-x opening range on the call is preserved when present.
  data.results.s.fg.calls["transfer/3/curve"] = {
    e: "",
    h: 0,
    ox: [0, 5],
    p: [{ c: [["DNL", 0, "p", "c", 0]], m: [], r: [], oy: [-1, 1] }],
  };
  const opened = callFigure("s", "transfer", 3, "curve");
  assert.deepEqual(opened.ox, [0, 5]);
  assert.deepEqual(opened.p[0].oy, [-1, 1]);
  assert.deepEqual(joined.f, [["linearity", 0, "y"]]);
  assert.deepEqual(joined.p[0].x, ["code", "1", 0]);
  assert.deepEqual(joined.p[0].y, ["linearity", "LSB", 0]);
  assert.equal(callFigure("s", "transfer", 1, "curve"), null);
  assert.deepEqual(droppedPlaceAxis("s", "transfer", 1, "curve", 0, "y"), [
    "linearity",
    "LSB",
    0,
  ]);
  assert.deepEqual(droppedPlaceAxis("s", "transfer", 2, "curve", 1, "y"), [
    "reference input voltage",
    "mV",
    0,
  ]);
  assert.equal(droppedPlaceAxis("s", "transfer", 2, "curve", 1, "x"), null);
  assert.equal(droppedPlaceAxis("s", "transfer", 9, "curve", 0, "y"), null);
  data.results.x = { fg: { ax: [], h: [], calls: {} } };
  assert.equal(
    droppedPlaceAxis("x", "transfer", 1, "curve", 0, "y"),
    undefined,
  );
});

test("a net's name in the operating point: a port's outer net, the ground's 0, else inside the DUT", () => {
  assert.equal(netKey("amp", "out"), "out");
  assert.equal(netKey("amp", "OUT"), "out");
  assert.equal(netKey("amp", "sub"), "0");
  assert.equal(netKey("amp", "tail"), "xxamp.tail");
  // A fixture that the view doesn't know: the DUT's default name.
  assert.equal(netKey("none", "Tail"), "xdut.tail");
});

const POINT = {
  op: { k: ["out", "xxamp.tail"], q: ["vvdd", "vin"], p: ["M1", "R1", "M2"] },
  snap: {
    n: [0.9, 0.31],
    i: [-2.5e-5, 4e-13],
    d: [
      [1, 2, 1e-5, 0.6, 0.25, 0.18, 0.45, 2e-4, 1e-6, 0.02],
      [0, 1, 3e-6],
      null,
    ],
  },
  noise: {
    z: [
      4e-12,
      1e-6,
      [
        [0, 2e-12, 1.5e-12, 5e-13],
        [1, 1e-12, 1e-12, 0],
      ],
      1e-12,
    ],
  },
};

test("a point's voltages, a source's delivered current, the ground's 0", () => {
  assert.ok(solved(POINT));
  assert.equal(voltsAt(POINT, "out"), 0.9);
  assert.equal(voltsAt(POINT, "0"), 0);
  assert.equal(voltsAt(POINT, "nowhere"), null);
  // Out of its positive terminal, the negated i(v); a picoampere's
  // rounding is none.
  assert.equal(deliveredBy(POINT, "VDD"), 2.5e-5);
  assert.equal(deliveredBy(POINT, "in"), 0);
  assert.equal(deliveredBy(POINT, "nothing"), null);
  // A failed solve's snapshot has no nets: nothing, but the ground.
  const failed = { op: POINT.op, snap: {} };
  assert.ok(!solved(failed));
  assert.equal(voltsAt(failed, "out"), null);
  assert.equal(voltsAt(failed, "0"), 0);
  assert.equal(deliveredBy(failed, "vdd"), null);
  assert.equal(deviceAt(failed, "M1"), null);
});

test("a device's point: a MOSFET's quantities and margin, another's current, none of one unlisted", () => {
  const m1 = deviceAt(POINT, "M1");
  assert.equal(m1.mos, true);
  assert.equal(m1.pieces, 2);
  assert.ok(Math.abs(m1.margin - 0.07) < 1e-12);
  assert.deepEqual([m1.vgs, m1.vds, m1.vdsat, m1.vth], [0.6, 0.25, 0.18, 0.45]);
  const r1 = deviceAt(POINT, "R1");
  assert.deepEqual(
    [r1.mos, r1.id, r1.vgs, r1.margin],
    [false, 3e-6, null, null],
  );
  assert.equal(deviceAt(POINT, "M2"), null);
  assert.equal(deviceAt(POINT, "M9"), null);
});

test("noise shares by device, with the rest, sum to the total", () => {
  const s = sharesOf(POINT);
  assert.deepEqual(
    s.devices.map((d) => [d.part, d.power]),
    [
      ["M1", 2e-12],
      ["R1", 1e-12],
    ],
  );
  const sum = s.devices.reduce((a, d) => a + d.power, 0) + s.rest;
  assert.ok(Math.abs(sum / s.total - 1) < 1e-12);
  assert.equal(sharesOf({ op: POINT.op }), null);
  assert.equal(sharesOf(null), null);
});

// A line of two measures, each its own call: `offset` at the test's
// condition and `nominal_offset` at its own (a pinned measurement's).
const { data } = await import("./js/context.mjs");
const { measureOf, pointOf, pointsOf } = await import("./js/data.mjs");
const TWO = {
  test: "t",
  spec: { m: ["offset", "nominal_offset"] },
  measures: { offset: ["offset"], nominal_offset: ["nominal_offset"] },
};
function withPoints(snapshots, calls) {
  data.measurements.offset = { fixture: "amp", type: "offset", roles: [] };
  data.measurements.nominal_offset = {
    fixture: "amp",
    type: "offset",
    roles: [],
    at: "tt, 27 °C, 1.0x supply",
  };
  data.results.s = {
    op: { k: ["out"], q: [], p: [], u: [], s: snapshots, c: calls },
  };
}

test("each measure's drawing gets its own call's operating point, and its own condition", () => {
  withPoints([{ n: [0.1] }, { n: [0.2] }], {
    "t/2/offset": [0, -1, ""],
    "t/2/nominal_offset": [1, -1, ""],
  });
  assert.equal(measureOf(TWO, "nominal_offset"), "nominal_offset");
  assert.equal(measureOf(TWO, "other"), null);
  const pinned = pointOf(TWO, 2, "s", "nominal_offset");
  assert.equal(voltsAt(pinned, "out"), 0.2);
  assert.equal(pinned.measure, "nominal_offset");
  assert.equal(pinned.at, "tt, 27 °C, 1.0x supply");
  const own = pointOf(TWO, 2, "s", "offset");
  assert.equal(voltsAt(own, "out"), 0.1);
  assert.equal(own.at, "");
  // A measure that has no call there has no point, never another's.
  assert.equal(pointOf(TWO, 3, "s", "offset"), null);
  assert.deepEqual(
    pointsOf(TWO, 2, "s").map((p) => [p.measure, p.index]),
    [
      ["offset", 0],
      ["nominal_offset", 1],
    ],
  );
});

test("of no measure named, a solved snapshot before a failed one, else the first call", () => {
  withPoints([{ e: "no operating point" }, { n: [0.2] }], {
    "t/2/offset": [0, -1, ""],
    "t/2/nominal_offset": [1, -1, ""],
    "t/4/offset": [0, -1, ""],
  });
  const p = pointOf(TWO, 2, "s");
  assert.equal(p.measure, "nominal_offset");
  assert.ok(solved(p));
  // Where none is solved, the first call, with its failure.
  const failed = pointOf(TWO, 4, "s");
  assert.equal(failed.measure, "offset");
  assert.equal(failed.snap.e, "no operating point");
});

test("figureCurve decodes quantized linear, log, split open_x, constant, and refuses unknown axis tags", () => {
  const u16B64 = (qs) => {
    const bytes = new Uint8Array(qs.length * 2);
    const view = new DataView(bytes.buffer);
    qs.forEach((q, i) => view.setUint16(i * 2, q, true));
    return Buffer.from(bytes).toString("base64");
  };
  data.results.axtest = {
    fg: {
      ax: [
        ["q", -2, 2, u16B64([0, 32767, 65535, 65534])],
        ["ql", 0, 2, u16B64([0, 32767, 65535, 65534])],
        [
          "qs",
          0,
          1,
          0.5,
          0.5 + 1 / 1024,
          1,
          3,
          u16B64([0, 0, 32767, 65534, 65534]),
        ],
        ["qsl", 0, 6, 2, 2.04, 1, 2, u16B64([0, 0, 65534, 65534])],
        ["c", 42, 3],
        ["c", null, 2],
        ["unknown", 0, 1, ""],
      ],
      calls: {},
    },
  };
  const lin = figureCurve("axtest", ["lin", 0, "c", 1]);
  assert.equal(lin.x[0], -2);
  assert.ok(Math.abs(lin.x[1] - 0) <= 1e-12);
  assert.ok(Number.isNaN(lin.x[2]));
  assert.equal(lin.x[3], 2);

  const log = figureCurve("axtest", ["log", 1, "c", 1]);
  assert.equal(log.x[0], 1);
  assert.ok(Math.abs(log.x[1] - 10) <= 1e-12);
  assert.ok(Number.isNaN(log.x[2]));
  assert.equal(log.x[3], 100);

  const split = figureCurve("axtest", ["split", 2, "c", 1]);
  assert.equal(split.x[0], 0);
  assert.equal(split.x[1], 0.5);
  assert.ok(Math.abs(split.x[2] - (0.5 + 0.5 / 1024)) <= 1e-12);
  assert.equal(split.x[3], 0.5 + 1 / 1024);
  assert.equal(split.x[4], 1);

  const logSplit = figureCurve("axtest", ["logSplit", 3, "c", 1]);
  assert.equal(logSplit.x[0], 1);
  assert.equal(logSplit.x[1], 100);
  assert.ok(Math.abs(logSplit.x[2] - Math.pow(10, 2.04)) <= 1e-12);
  assert.equal(logSplit.x[3], 1e6);

  assert.deepEqual(figureCurve("axtest", ["const", 4, "c", 1]).x, [42, 42, 42]);
  assert.ok(figureCurve("axtest", ["gaps", 5, "c", 1]).x.every(Number.isNaN));
  assert.throws(
    () => figureCurve("axtest", ["bad", 6, "c", 1]),
    /Unsupported figure axis encoding: unknown/,
  );

  // Drawn pixel equivalence between old float32 and new uint16 / split open_x
  // encodings at 1x, 64x (on 1000 px width), and 1024x opening zoom (on 4000 px width).
  const rawX = [];
  const olo = 0.5;
  const ohi = 0.5 + 1 / 1024;
  for (let i = 0; i < 60; i++) rawX.push((0.49 * i) / 59);
  for (let i = 0; i <= 60; i++) rawX.push(olo + ((ohi - olo) * i) / 60);
  for (let i = 1; i <= 60; i++) rawX.push(ohi + ((1 - ohi) * i) / 60);
  const f32Bytes = new Uint8Array(rawX.length * 4);
  const f32View = new DataView(f32Bytes.buffer);
  rawX.forEach((v, i) => f32View.setFloat32(i * 4, v, true));
  const f32B64 = Buffer.from(f32Bytes).toString("base64");
  const qsVals = rawX.map((v, i) =>
    i >= 60 && i <= 120
      ? Math.round(((v - olo) / (ohi - olo)) * 65534)
      : Math.round(v * 65534),
  );
  data.results.pxtest = {
    fg: {
      ax: [f32B64, ["qs", 0, 1, olo, ohi, 60, 61, u16B64(qsVals)]],
      calls: {},
    },
  };
  const oldC = figureCurve("pxtest", ["old", 0, "c", 0]);
  const newC = figureCurve("pxtest", ["new", 1, "c", 0]);
  let maxWholePx64 = 0;
  let maxOpenPx1024 = 0;
  for (let i = 0; i < rawX.length; i++) {
    const dxWhole = Math.abs(newC.x[i] - oldC.x[i]);
    maxWholePx64 = Math.max(maxWholePx64, dxWhole * 64 * 1000);
    if (rawX[i] >= olo && rawX[i] <= ohi) {
      const dxOpen = Math.abs(newC.x[i] - oldC.x[i]) / (ohi - olo);
      maxOpenPx1024 = Math.max(maxOpenPx1024, dxOpen * 4000);
    }
  }
  assert.ok(maxWholePx64 < 1, `64x 1000px diff=${maxWholePx64}`);
  assert.ok(maxOpenPx1024 < 1, `1024x 4000px diff=${maxOpenPx1024}`);
});

test("valuesOf decodes qd zigzag-delta LEB128 with gaps and callFigure expands cm, ms, rf tables", () => {
  const pushUleb = (v, out) => {
    while (v >= 0x80) {
      out.push((v & 0x7f) | 0x80);
      v >>>= 7;
    }
    out.push(v);
  };
  const qs = [0, 10, 5, 65534, 65535, 32767, 0];
  const bytes = [];
  let prev = null;
  for (const q of qs) {
    if (q === 65535) {
      pushUleb(131069, bytes);
      prev = null;
    } else if (prev === null) {
      pushUleb(q, bytes);
      prev = q;
    } else {
      const d = q - prev;
      pushUleb(d >= 0 ? d << 1 : (-d << 1) - 1, bytes);
      prev = q;
    }
  }
  const qdB64 = Buffer.from(bytes).toString("base64");
  const dec = valuesOf(["v", "V", "", "qd", -2, 2, qdB64], qs.length);
  assert.equal(dec.length, qs.length);
  assert.equal(dec[0], -2);
  assert.equal(dec[1], -2 + (4 * 10) / 65534);
  assert.equal(dec[2], -2 + (4 * 5) / 65534);
  assert.equal(dec[3], 2);
  assert.ok(Number.isNaN(dec[4]));
  assert.equal(dec[5], -2 + (4 * 32767) / 65534);
  assert.equal(dec[6], -2);
  // Direct `"ql"` and `"qdl"` log10 y decoding across 10 decades (-13..-3).
  const ql = valuesOf(["v", "V", "", "ql", -13, -3, "AAD/f/7/"], 3);
  assert.equal(ql[0], 1e-13);
  assert.ok(Math.abs(Math.log10(ql[1]) - -8) < 1e-4);
  assert.equal(ql[2], 1e-3);
  const qdl = valuesOf(["v", "V", "", "qdl", -13, -3, qdB64], qs.length);
  assert.equal(qdl[0], 1e-13);
  assert.equal(qdl[3], 1e-3);
  assert.ok(Number.isNaN(qdl[4]));
  assert.ok(Math.abs(Math.log10(qdl[5]) - -8) < 1e-4);
  assert.throws(
    () => valuesOf(["v", "V", "", "bogus", ""], 1),
    /Unsupported series encoding: bogus/,
  );

  data.results.tabtest = {
    fg: {
      ax: [["q", 0, 1, "AAD+/w=="]],
      h: [
        {
          sx: 0,
          cap: "Shared tables.",
          f: [["gain", 0, "y"]],
          a: [
            [
              ["x", "V", 0],
              ["y", "V", 0],
            ],
          ],
        },
      ],
      cm: [
        ["plain"],
        ["outa", "outputs", "outa"],
        ["multi", ["least", "greatest"], "k"],
      ],
      ms: [
        ["plain", "gain"],
        ["with_val", "settling", "s"],
        ["keyed", "outputs.low", "", "outa"],
        ["keyed_val", "outputs.rate", "V/µs", "outa"],
      ],
      rf: [[["y", 0.5, "mid"]]],
      calls: {
        "t/0/m": {
          e: "",
          h: 0,
          p: [
            {
              c: [
                [0, 0, "c", 1],
                [1, 0, "c", 2, [packedExtras([[0, 0, 2]])]],
                [2, 0, "c", 3],
              ],
              m: [
                [0.1, 1, 0],
                [0.2, 2, 1, "inf"],
                [0.3, 3, 2],
                [0.4, 4, 3, 12],
              ],
              r: 0,
            },
          ],
        },
      },
    },
  };
  const fig = callFigure("tabtest", "t", 0, "m");
  assert.deepEqual(fig.p[0].r, [["y", 0.5, "mid"]]);
  assert.deepEqual(fig.p[0].m, [
    [0.1, 1, "plain", "gain"],
    [0.2, 2, "with_val", "settling", "inf", "s"],
    [0.3, 3, "keyed", "outputs.low", null, "", "outa"],
    [0.4, 4, "keyed_val", "outputs.rate", 12, "V/µs", "outa"],
  ]);
  const c0 = figureCurve("tabtest", fig.p[0].c[0]);
  assert.equal(c0.name, "plain");
  assert.equal("collection" in c0, false);
  const c1 = figureCurve("tabtest", fig.p[0].c[1]);
  assert.equal(c1.name, "outa");
  assert.equal(c1.collection, "outputs");
  assert.equal(c1.key, "outa");
  assert.deepEqual(c1.x, [0, 1]);
  const c2 = figureCurve("tabtest", fig.p[0].c[2]);
  assert.deepEqual(c2.collections, ["least", "greatest"]);
  assert.equal(c2.key, "k");
});
