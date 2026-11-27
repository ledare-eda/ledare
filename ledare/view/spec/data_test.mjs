// The page's compact data decoded: series as the Rust encodes them (their
// texts are the Rust's tests', curves_tests.rs and figures_tests.rs), and
// an operating point's nets, sources, devices and noise shares.
// Of js/data.mjs, in Node, on a view of a fixture of its own.
import assert from "node:assert/strict";
import test from "node:test";
import { BENCH, unitView } from "./testing.mjs";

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
  assert.equal(joined.cap, "Transfer.");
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
