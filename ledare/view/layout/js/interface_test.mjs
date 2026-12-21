// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Fast pure-JS unit tests for Physical Interface nonrectangular polygon hit
// testing (U-shapes, L-notches, hollow frames) and shared SelectionIdentity
// cross-view resolution (no jsdom needed).

import assert from "node:assert/strict";
import test from "node:test";

import {
  distanceToSegment,
  edgeTouchIntervals,
  loopsWorldBounds,
  normalizeLoops,
  pointInLoops,
  pointInSiteGeometry,
} from "./interface_geom.mjs";
import {
  buildInterfaceIndex,
  interfaceVerdictBadge,
  makeSelectionFocus,
  policyFormMeta,
  resolveInterfaceVerdict,
  resolveSelectionFocus,
  sameSelectionKey,
  selectionKeyId,
  statusMeta,
} from "./interface_model.mjs";
import { decode } from "./decode.mjs";

test("normalizeLoops handles both serde [x,y] pair rings and flat rings", () => {
  const pairRing = [
    [0, 0],
    [100, 0],
    [100, 50],
    [0, 50],
  ];
  const flatRing = [0, 0, 100, 0, 100, 50, 0, 50];
  assert.deepEqual(normalizeLoops([pairRing]), [flatRing]);
  assert.deepEqual(normalizeLoops([flatRing]), [flatRing]);
  assert.deepEqual(loopsWorldBounds([flatRing]), [0, 0, 100, 50]);
});

test("pointInLoops excludes U-shape cavity, L-shape notch, and hollow-frame hole", () => {
  // Inverted U: left arm [0..200, 0..1000], right arm [800..1000, 0..1000],
  // top crossbar [0..1000, 800..1000]. Empty notch is [200..800, 0..800].
  const uLoops = normalizeLoops([
    [
      [0, 0],
      [200, 0],
      [200, 800],
      [800, 800],
      [800, 0],
      [1000, 0],
      [1000, 1000],
      [0, 1000],
    ],
  ]);
  assert.equal(pointInLoops(uLoops, 100, 400), true, "left arm hits");
  assert.equal(pointInLoops(uLoops, 900, 400), true, "right arm hits");
  assert.equal(pointInLoops(uLoops, 500, 900), true, "crossbar hits");
  assert.equal(
    pointInLoops(uLoops, 200, 400),
    true,
    "inner boundary edge hits",
  );
  assert.equal(pointInLoops(uLoops, 500, 400), false, "empty U cavity misses");
  assert.equal(pointInLoops(uLoops, 500, 0), false, "cavity mouth misses");

  // Hollow frame: outer CCW [0..1000, 0..1000], inner CW hole [200..800, 200..800].
  const frameLoops = normalizeLoops([
    [
      [0, 0],
      [1000, 0],
      [1000, 1000],
      [0, 1000],
    ],
    [
      [200, 200],
      [200, 800],
      [800, 800],
      [800, 200],
    ],
  ]);
  assert.equal(pointInLoops(frameLoops, 100, 500), true, "left frame bar hits");
  assert.equal(
    pointInLoops(frameLoops, 900, 500),
    true,
    "right frame bar hits",
  );
  assert.equal(
    pointInLoops(frameLoops, 500, 100),
    true,
    "bottom frame bar hits",
  );
  assert.equal(pointInLoops(frameLoops, 500, 900), true, "top frame bar hits");
  assert.equal(pointInLoops(frameLoops, 500, 500), false, "center hole misses");
  assert.equal(pointInLoops(frameLoops, 1100, 500), false, "exterior misses");

  // L-shape notch: [0..200, 0..600] U [0..600, 0..200], notch [200..600, 200..600].
  const lLoops = normalizeLoops([
    [
      [0, 0],
      [600, 0],
      [600, 200],
      [200, 200],
      [200, 600],
      [0, 600],
    ],
  ]);
  assert.equal(pointInLoops(lLoops, 100, 450), true, "vertical leg hits");
  assert.equal(pointInLoops(lLoops, 450, 100), true, "horizontal leg hits");
  assert.equal(pointInLoops(lLoops, 400, 400), false, "L notch misses");

  // Fallback to canonical slab rects when loops are absent.
  assert.equal(
    pointInSiteGeometry(
      [],
      [
        [0, 0, 200, 1000],
        [800, 0, 1000, 1000],
      ],
      100,
      500,
    ),
    true,
  );
  assert.equal(
    pointInSiteGeometry(
      [],
      [
        [0, 0, 200, 1000],
        [800, 0, 1000, 1000],
      ],
      500,
      500,
    ),
    false,
  );
  assert.equal(distanceToSegment(5, 3, 0, 0, 10, 0), 3);
});

test("SelectionIdentity keeps same-named landmarks, ports, sites, and repeated policies distinct", () => {
  const lmSel = {
    occurrencePath: "",
    resourceKind: "landmark",
    publicKey: "signal",
  };
  const portSel = {
    occurrencePath: "",
    resourceKind: "port",
    publicKey: "signal",
  };
  const siteSel = {
    occurrencePath: "",
    resourceKind: "site",
    publicKey: "signal",
  };
  assert.equal(sameSelectionKey(lmSel, portSel), false);
  assert.equal(sameSelectionKey(portSel, siteSel), false);
  assert.equal(sameSelectionKey(lmSel, siteSel), false);

  const data = decode({
    title: "block",
    pdk: "demo",
    hasInterface: true,
    hasLogical: true,
    hasProp: true,
    nets: [
      {
        name: "signal",
        role: "SIG",
        dir: "IN",
        edge: "left",
        color: "#fff",
        mate: "",
        rules: [],
        devices: [],
      },
    ],
    layers: [
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [0], 0],
    ],
    layerIndices: { m1: [0] },
    interface: {
      targetLabel: "//pkg:block",
      pdk: "demo",
      topCell: "block",
      checked: true,
      passed: true,
      unchecked: false,
      declarationOnly: false,
      hasGeometry: true,
      isPrivateSubcell: false,
      occurrencePath: "",
      outline: [0, 0, 2000, 1000],
      abuttingEdges: [],
      landmarks: [
        {
          name: "signal",
          axis: "horizontal",
          coordinateQuarterNm: 2000,
          coordinateNm: 500,
          line: [0, 500, 2000, 500],
          selectionKey: lmSel,
          publishedPosition: null,
          sharedSources: [],
          inspector: {
            rule: "landmark",
            source: "",
            owner: "block",
            units: "quarter_nm",
            status: "passed",
            detail: "",
          },
        },
      ],
      portGroups: [],
      ports: [
        {
          name: "signal",
          group: "",
          canLeaveOpen: false,
          canLeaveOpenDetail: "",
          singleUnnamedSite: false,
          selectionKey: portSel,
          sites: [
            {
              key: "a",
              displayName: "signal.a",
              layer: "m1",
              optionalSite: false,
              accessRole: "required_access",
              straightOrientation: "horizontal",
              selectionKey: {
                occurrencePath: "",
                resourceKind: "site",
                publicKey: "signal:a",
              },
              loops: [
                [
                  [0, 100],
                  [400, 100],
                  [400, 200],
                  [0, 200],
                ],
              ],
              hitRects: [[0, 100, 400, 200]],
              bounds: [0, 100, 400, 200],
              anchor: [200, 150],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              status: "passed",
              inspector: {
                rule: "site",
                source: "",
                owner: "block",
                units: "nm",
                status: "passed",
                detail: "",
              },
            },
            {
              key: "b",
              displayName: "signal.b",
              layer: "m1",
              optionalSite: false,
              accessRole: "required_access",
              straightOrientation: "horizontal",
              selectionKey: {
                occurrencePath: "",
                resourceKind: "site",
                publicKey: "signal:b",
              },
              loops: [
                [
                  [1600, 100],
                  [2000, 100],
                  [2000, 200],
                  [1600, 200],
                ],
              ],
              hitRects: [[1600, 100, 2000, 200]],
              bounds: [1600, 100, 2000, 200],
              anchor: [1800, 150],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              status: "violated",
              inspector: {
                rule: "site",
                source: "",
                owner: "block",
                units: "nm",
                status: "violated",
                detail: "",
              },
            },
          ],
          sideCoverage: [],
          policyRows: [
            {
              selectionKey: {
                occurrencePath: "",
                resourceKind: "requirement",
                publicKey: "signal:any_of:a",
              },
              form: "any_of",
              label: "one of a",
              requirementKindNote: "authored physical requirement",
              siteKeys: ["a"],
              originKind: "own",
              originInstance: "",
              originPort: "",
              status: "satisfied_locally",
              openToParent: true,
              coveringRequirements: [],
              componentPaths: [],
              attachments: [],
              counterexample: null,
              inspector: {
                rule: "connect",
                source: "",
                owner: "block",
                units: "",
                status: "satisfied_locally",
                detail: "",
              },
            },
            {
              selectionKey: {
                occurrencePath: "",
                resourceKind: "requirement",
                publicKey: "signal:any_of:b",
              },
              form: "any_of",
              label: "one of b",
              requirementKindNote: "authored physical requirement",
              siteKeys: ["b"],
              originKind: "own",
              originInstance: "",
              originPort: "",
              status: "violated",
              openToParent: true,
              coveringRequirements: [],
              componentPaths: [],
              attachments: [],
              counterexample: null,
              inspector: {
                rule: "connect",
                source: "",
                owner: "block",
                units: "",
                status: "violated",
                detail: "",
              },
            },
          ],
          unfedInternalBranches: [],
          status: "violated",
          inspector: {
            rule: "port",
            source: "",
            owner: "block",
            units: "",
            status: "violated",
            detail: "",
          },
        },
      ],
      guarantees: [],
      reportSummary: "",
      diagnostics: [],
      internalChecks: [],
    },
  });

  // Landmark `signal` without DrawingBindings sharedSources must NOT select
  // port `signal` or net `signal`.
  const lmResolved = resolveSelectionFocus(makeSelectionFocus(lmSel), data);
  assert.equal(lmResolved.active, true);
  assert.deepEqual(lmResolved.netIndices, []);
  assert.equal(lmResolved.rootSiteLoops.length, 0);
  assert.equal(lmResolved.highlightLinesP.length, 1);

  // Policy row 1 selects only site `a`; policy row 2 selects only site `b`.
  const row1 = resolveSelectionFocus(
    makeSelectionFocus({
      occurrencePath: "",
      resourceKind: "requirement",
      publicKey: "signal:any_of:a",
    }),
    data,
  );
  assert.equal(
    row1.selIds.has(
      selectionKeyId({
        occurrencePath: "",
        resourceKind: "site",
        publicKey: "signal:a",
      }),
    ),
    true,
  );
  assert.equal(
    row1.selIds.has(
      selectionKeyId({
        occurrencePath: "",
        resourceKind: "site",
        publicKey: "signal:b",
      }),
    ),
    false,
  );
  assert.equal(row1.rootSiteLoops.length, 1);
  assert.deepEqual(row1.netIndices, [0]);

  // Index rebuild and status/form badges are color-independent text.
  assert.ok(buildInterfaceIndex(data).byId.size >= 6);
  assert.equal(statusMeta("violated").badge, "FAIL");
  assert.equal(statusMeta("open_obligation").badge, "OPEN");
  assert.equal(statusMeta("unchecked").badge, "UNCK");
  assert.equal(policyFormMeta("whole_forward").badge, "whole_fwd");
});

test("resolveInterfaceVerdict separates unchecked evidence from checked failure and pass", () => {
  assert.equal(
    resolveInterfaceVerdict({ checked: false, passed: false, unchecked: true }),
    "unchecked",
  );
  assert.equal(
    resolveInterfaceVerdict({
      checked: false,
      passed: false,
      unchecked: false,
    }),
    "unchecked",
  );
  assert.equal(
    resolveInterfaceVerdict({ checked: true, passed: false, unchecked: true }),
    "unchecked",
  );
  assert.equal(
    resolveInterfaceVerdict({ checked: true, passed: false, unchecked: false }),
    "violated",
  );
  assert.equal(
    resolveInterfaceVerdict({ checked: true, passed: true, unchecked: false }),
    "passed",
  );
  assert.equal(
    resolveInterfaceVerdict({ checked: true, passed: null, unchecked: false }),
    null,
  );
  assert.equal(interfaceVerdictBadge("unchecked"), "UNCHECKED");
  assert.equal(interfaceVerdictBadge("violated"), "FAIL");
  assert.equal(interfaceVerdictBadge("passed"), "PASS");
});

test("edgeTouchIntervals derives exact merged metal spans on outline edges without bridging cavities", () => {
  // Inverted-U touching bottom outline y = 200 on [1000, 1200] and [1800, 2000],
  // with an empty cavity across 1200..1800.
  const outline = [0, 200, 4000, 2000];
  const uLoops = normalizeLoops([
    [
      [1000, 200],
      [1200, 200],
      [1200, 800],
      [1800, 800],
      [1800, 200],
      [2000, 200],
      [2000, 1000],
      [1000, 1000],
    ],
  ]);
  const uHitRects = [
    [1000, 200, 1200, 1000],
    [1200, 800, 1800, 1000],
    [1800, 200, 2000, 1000],
  ];

  assert.deepEqual(edgeTouchIntervals(outline, uLoops, uHitRects, "bottom"), [
    [1000, 1200],
    [1800, 2000],
  ]);
  assert.deepEqual(
    edgeTouchIntervals(outline, uLoops, [], "bottom"),
    [
      [1000, 1200],
      [1800, 2000],
    ],
    "loops-only fallback excludes the empty cavity too",
  );
  assert.deepEqual(edgeTouchIntervals(outline, uLoops, uHitRects, "top"), []);

  // Adjacent canonical slabs touching the same edge merge into one interval.
  const adjacentSlabs = [
    [1000, 200, 1100, 1000],
    [1100, 200, 1200, 1000],
    [1800, 200, 2000, 1000],
  ];
  assert.deepEqual(edgeTouchIntervals(outline, [], adjacentSlabs, "bottom"), [
    [1000, 1200],
    [1800, 2000],
  ]);

  // Vertical outline edge with a side notch produces two Y intervals.
  const rightNotchSlabs = [
    [3800, 300, 4000, 600],
    [3500, 600, 3800, 1100],
    [3800, 1100, 4000, 1500],
  ];
  assert.deepEqual(edgeTouchIntervals(outline, [], rightNotchSlabs, "right"), [
    [300, 600],
    [1100, 1500],
  ]);
});
