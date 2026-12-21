// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Fast pure-JS unit tests for Physical Interface nonrectangular polygon hit
// testing (U-shapes, L-notches, hollow frames), shared SelectionIdentity
// cross-view resolution, the order of hit targets under the pointer, and the
// sidebar's tree rows (no jsdom needed).

import assert from "node:assert/strict";
import test from "node:test";

import {
  anyAttachmentCutVisible,
  classifyRectOrSeam,
  distanceToSegment,
  edgeTouchIntervals,
  inLayerStackOrder,
  isAttachmentCutVisible,
  isMaskLayerVisible,
  isMatingSeamRect,
  isValidRectOrSeam,
  layerStackRank,
  loopsWorldBounds,
  normalizeLoops,
  pointInLoops,
  pointInSiteGeometry,
} from "./interface_geom.mjs";
import {
  buildInterfaceIndex,
  buildInterfacePortListItems,
  buildInterfaceTabItems,
  interfaceDrawsAttachments,
  interfaceVerdictBadge,
  makeSelectionFocus,
  policyFormMeta,
  portMustBridge,
  resolveInterfaceVerdict,
  resolveSelectionFocus,
  sameSelectionKey,
  selectionKeyId,
  selectionShowsIn,
  statusMeta,
} from "./interface_model.mjs";
import { MODE_ORDER, modeFrame } from "./camera.mjs";
import { modeShowingFocus, modeShowsFocus, modeTransition } from "./chrome.mjs";
import { decode } from "./decode.mjs";
import { hitTest, morphOverlayAlpha } from "./draw_scene.mjs";
import { interfaceLegendKeys, routingLegendKeys } from "./legend.mjs";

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

test("resolveSelectionFocus preserves forwarded-site and own-metal identity in Logical mode", () => {
  const data = decode({
    title: "buf_stick",
    pdk: "sky130A",
    hasInterface: true,
    hasLogical: true,
    hasProp: true,
    nets: [
      {
        name: "vdd",
        role: "PWR",
        dir: "",
        edge: "top",
        color: "#f59e0b",
        mate: "",
        rules: [],
        devices: ["X1", "X2"],
      },
    ],
    layers: [
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [0], 0],
      [71, 20, "m4", "#f59e0b", "#fcd34d", 1, null, 1, "", 0, 0, null, [1], 1],
    ],
    layerIndices: { m1: [0], m4: [1] },
    // Lowered-to-logical `morph` entry for the parent M4 `vdd:bus` wire.
    morph: [
      [1, -60, 80, 60, 90, -2000, 5000, 2000, 5400, 0, null, null, 10000],
    ],
    interface: {
      targetLabel: "//blocks/buf:buf",
      pdk: "sky130A",
      topCell: "buf",
      checked: true,
      passed: true,
      unchecked: false,
      declarationOnly: false,
      hasGeometry: true,
      isPrivateSubcell: false,
      occurrencePath: "",
      outline: [-2000, 0, 2000, 6600],
      abuttingEdges: [],
      landmarks: [],
      portGroups: [],
      ports: [
        {
          name: "vdd",
          group: "",
          canLeaveOpen: false,
          canLeaveOpenDetail: "",
          singleUnnamedSite: false,
          selectionKey: {
            occurrencePath: "",
            resourceKind: "port",
            publicKey: "vdd",
          },
          sites: [
            {
              key: "left",
              displayName: "vdd.left",
              layer: "m1",
              optionalSite: false,
              accessRole: "required_access",
              straightOrientation: "horizontal",
              selectionKey: {
                occurrencePath: "",
                resourceKind: "site",
                publicKey: "vdd:left",
              },
              loops: [
                [
                  [-2000, 6120],
                  [0, 6120],
                  [0, 6440],
                  [-2000, 6440],
                ],
              ],
              hitRects: [[-2000, 6120, 0, 6440]],
              bounds: [-2000, 6120, 0, 6440],
              anchor: [-1000, 6280],
              designated: null,
              incidentalEdgeSides: [],
              origins: [
                {
                  instance: "X1",
                  port: "vdd",
                  siteKey: "",
                  selectionKey: {
                    occurrencePath: "X1",
                    resourceKind: "site",
                    publicKey: "vdd",
                  },
                },
              ],
              attachments: [],
              status: "passed",
              inspector: {
                rule: "site",
                source: "",
                owner: "buf",
                units: "nm",
                status: "passed",
                detail: "",
              },
            },
            {
              key: "right",
              displayName: "vdd.right",
              layer: "m1",
              optionalSite: false,
              accessRole: "required_access",
              straightOrientation: "horizontal",
              selectionKey: {
                occurrencePath: "",
                resourceKind: "site",
                publicKey: "vdd:right",
              },
              loops: [
                [
                  [0, 6120],
                  [2000, 6120],
                  [2000, 6440],
                  [0, 6440],
                ],
              ],
              hitRects: [[0, 6120, 2000, 6440]],
              bounds: [0, 6120, 2000, 6440],
              anchor: [1000, 6280],
              designated: null,
              incidentalEdgeSides: [],
              origins: [
                {
                  instance: "X2",
                  port: "vdd",
                  siteKey: "",
                  selectionKey: {
                    occurrencePath: "X2",
                    resourceKind: "site",
                    publicKey: "vdd",
                  },
                },
              ],
              attachments: [],
              status: "passed",
              inspector: {
                rule: "site",
                source: "",
                owner: "buf",
                units: "nm",
                status: "passed",
                detail: "",
              },
            },
            {
              key: "bus",
              displayName: "vdd.bus",
              layer: "m4",
              optionalSite: true,
              accessRole: "extra_access",
              straightOrientation: "horizontal",
              selectionKey: {
                occurrencePath: "",
                resourceKind: "site",
                publicKey: "vdd:bus",
              },
              loops: [
                [
                  [-2000, 5000],
                  [2000, 5000],
                  [2000, 5400],
                  [-2000, 5400],
                ],
              ],
              hitRects: [[-2000, 5000, 2000, 5400]],
              bounds: [-2000, 5000, 2000, 5400],
              anchor: [0, 5200],
              designated: null,
              incidentalEdgeSides: [],
              origins: [],
              attachments: [],
              status: "passed",
              inspector: {
                rule: "optional_site",
                source: "",
                owner: "buf",
                units: "nm",
                status: "passed",
                detail: "",
              },
            },
          ],
          sideCoverage: [],
          policyRows: [],
          unfedInternalBranches: [],
          status: "passed",
          inspector: {
            rule: "port",
            source: "",
            owner: "buf",
            units: "",
            status: "passed",
            detail: "",
          },
        },
      ],
      guarantees: [],
      reportSummary: "",
      diagnostics: [],
      internalChecks: [],
    },
    childBoundaries: [
      {
        instance: "X1",
        row: "stages",
        targetLabel: "//blocks/inv:inv",
        topCell: "inv",
        x: -2000,
        y: 0,
        rotation: 0,
        mirror: false,
        lOutline: [-60, 0, 0, 60],
        pOutline: [-2000, 0, 0, 6600],
        selectionKey: {
          occurrencePath: "X1",
          resourceKind: "instance",
          publicKey: "X1",
        },
        abuttingEdges: [],
        landmarks: [],
        portGroups: [],
        ports: [
          {
            childPort: "vdd",
            parentNet: "vdd",
            parentNetIndex: 0,
            group: "",
            canLeaveOpen: false,
            singleUnnamedSite: true,
            selectionKey: {
              occurrencePath: "X1",
              resourceKind: "port",
              publicKey: "vdd",
            },
            obligationStatus: "covered_by_public_requirement",
            sites: [
              {
                key: "",
                displayName: "vdd",
                layer: "m1",
                optionalSite: false,
                accessRole: "required_access",
                straightOrientation: "horizontal",
                selectionKey: {
                  occurrencePath: "X1",
                  resourceKind: "site",
                  publicKey: "vdd",
                },
                pLoops: [
                  [
                    [-2000, 6120],
                    [0, 6120],
                    [0, 6440],
                    [-2000, 6440],
                  ],
                ],
                pHitRects: [[-2000, 6120, 0, 6440]],
                pBounds: [-2000, 6120, 0, 6440],
                pAnchor: [-1000, 6280],
                lBox: [-55, 48, -5, 56],
                lAnchor: [-30, 52],
                designated: null,
                incidentalEdgeSides: [],
                origins: [],
                attachments: [],
                unoccupiedMetalPresent: false,
                labelText: "vdd",
                labelPlacement: "inline",
                labelL: [-30, 52],
                leaderL: null,
                status: "passed",
                inspector: {
                  rule: "site",
                  source: "",
                  owner: "X1",
                  units: "nm",
                  status: "passed",
                  detail: "",
                },
              },
            ],
            policyRows: [],
            inspector: {
              rule: "port",
              source: "",
              owner: "X1",
              units: "",
              status: "passed",
              detail: "",
            },
          },
        ],
        continuedRoutes: [],
        detailIndicators: [],
        hasWarning: false,
        inspector: {
          rule: "child_boundary",
          source: "",
          owner: "X1",
          units: "",
          status: "passed",
          detail: "",
        },
      },
      {
        instance: "X2",
        row: "stages",
        targetLabel: "//blocks/inv:inv",
        topCell: "inv",
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
        lOutline: [0, 0, 60, 60],
        pOutline: [0, 0, 2000, 6600],
        selectionKey: {
          occurrencePath: "X2",
          resourceKind: "instance",
          publicKey: "X2",
        },
        abuttingEdges: [],
        landmarks: [],
        portGroups: [],
        ports: [
          {
            childPort: "vdd",
            parentNet: "vdd",
            parentNetIndex: 0,
            group: "",
            canLeaveOpen: false,
            singleUnnamedSite: true,
            selectionKey: {
              occurrencePath: "X2",
              resourceKind: "port",
              publicKey: "vdd",
            },
            obligationStatus: "covered_by_public_requirement",
            sites: [
              {
                key: "",
                displayName: "vdd",
                layer: "m1",
                optionalSite: false,
                accessRole: "required_access",
                straightOrientation: "horizontal",
                selectionKey: {
                  occurrencePath: "X2",
                  resourceKind: "site",
                  publicKey: "vdd",
                },
                pLoops: [
                  [
                    [0, 6120],
                    [2000, 6120],
                    [2000, 6440],
                    [0, 6440],
                  ],
                ],
                pHitRects: [[0, 6120, 2000, 6440]],
                pBounds: [0, 6120, 2000, 6440],
                pAnchor: [1000, 6280],
                lBox: [5, 48, 55, 56],
                lAnchor: [30, 52],
                designated: null,
                incidentalEdgeSides: [],
                origins: [],
                attachments: [],
                unoccupiedMetalPresent: false,
                labelText: "vdd",
                labelPlacement: "inline",
                labelL: [30, 52],
                leaderL: null,
                status: "passed",
                inspector: {
                  rule: "site",
                  source: "",
                  owner: "X2",
                  units: "nm",
                  status: "passed",
                  detail: "",
                },
              },
            ],
            policyRows: [],
            inspector: {
              rule: "port",
              source: "",
              owner: "X2",
              units: "",
              status: "passed",
              detail: "",
            },
          },
        ],
        continuedRoutes: [],
        detailIndicators: [],
        hasWarning: false,
        inspector: {
          rule: "child_boundary",
          source: "",
          owner: "X2",
          units: "",
          status: "passed",
          detail: "",
        },
      },
    ],
  });

  const x1Id = selectionKeyId({
    occurrencePath: "X1",
    resourceKind: "site",
    publicKey: "vdd",
  });
  const x2Id = selectionKeyId({
    occurrencePath: "X2",
    resourceKind: "site",
    publicKey: "vdd",
  });

  const resLeft = resolveSelectionFocus(
    makeSelectionFocus({
      occurrencePath: "",
      resourceKind: "site",
      publicKey: "vdd:left",
    }),
    data,
  );
  const resRight = resolveSelectionFocus(
    makeSelectionFocus({
      occurrencePath: "",
      resourceKind: "site",
      publicKey: "vdd:right",
    }),
    data,
  );
  const resBus = resolveSelectionFocus(
    makeSelectionFocus({
      occurrencePath: "",
      resourceKind: "site",
      publicKey: "vdd:bus",
    }),
    data,
  );

  // `vdd:left` targets X1.vdd alone in Logical mode.
  assert.equal(resLeft.selIds.has(x1Id), true);
  assert.equal(resLeft.selIds.has(x2Id), false);
  assert.deepEqual(resLeft.targetBoundsL, [-55, 48, -5, 56]);
  assert.deepEqual(resLeft.targetAnchorL, [-30, 52]);
  assert.equal(resLeft.childSiteLoops.length, 0, "no duplicate child loops");

  // `vdd:right` targets X2.vdd alone in Logical mode.
  assert.equal(resRight.selIds.has(x2Id), true);
  assert.equal(resRight.selIds.has(x1Id), false);
  assert.deepEqual(resRight.targetBoundsL, [5, 48, 55, 56]);
  assert.deepEqual(resRight.targetAnchorL, [30, 52]);

  // `vdd:bus` (own M4 metal, no child origin) highlights its M4 logical wire.
  assert.equal(resBus.selIds.has(x1Id), false);
  assert.equal(resBus.selIds.has(x2Id), false);
  assert.deepEqual(resBus.highlightBoxItemsL, [
    { rect: [-60, 80, 60, 90], layer: "m4" },
  ]);
  assert.deepEqual(resBus.targetBoundsL, [-60, 80, 60, 90]);
});

test("classifyRectOrSeam and resolveSelectionFocus accept vertical and horizontal 1D mating seams", () => {
  const vSeam = [0, 6120, 0, 6440];
  const hSeam = [100, 2000, 900, 2000];
  assert.equal(classifyRectOrSeam(vSeam), "vertical_seam");
  assert.equal(classifyRectOrSeam(hSeam), "horizontal_seam");
  assert.equal(classifyRectOrSeam([0, 0, 100, 200]), "box");
  assert.equal(classifyRectOrSeam([0, 0, 0, 0]), null);
  assert.equal(classifyRectOrSeam([50, 50, 50, 50]), null);
  assert.equal(classifyRectOrSeam([200, 0, 100, 100]), null);
  assert.equal(classifyRectOrSeam([0, 200, 100, 100]), null);
  assert.equal(isValidRectOrSeam(vSeam), true);
  assert.equal(isValidRectOrSeam(hSeam), true);
  assert.equal(isValidRectOrSeam([0, 0, 0, 0]), false);
  assert.equal(isMatingSeamRect(vSeam), true);
  assert.equal(isMatingSeamRect(hSeam), true);
  assert.equal(isMatingSeamRect([0, 0, 100, 200]), false);

  const data = decode({
    title: "seams",
    pdk: "sky130A",
    hasInterface: true,
    hasLogical: true,
    hasProp: true,
    nets: [
      {
        name: "vdd",
        role: "PWR",
        dir: "",
        edge: "",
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
    childBoundaries: [
      {
        instance: "X1",
        row: "stages",
        targetLabel: "//pkg:inv",
        topCell: "inv",
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
        lOutline: [-40, 0, 0, 40],
        pOutline: [-1000, 0, 0, 7000],
        selectionKey: {
          occurrencePath: "X1",
          resourceKind: "instance",
          publicKey: "X1",
        },
        abuttingEdges: [],
        landmarks: [],
        portGroups: [],
        ports: [
          {
            childPort: "vdd",
            parentNet: "vdd",
            parentNetIndex: 0,
            group: "",
            canLeaveOpen: false,
            singleUnnamedSite: false,
            selectionKey: {
              occurrencePath: "X1",
              resourceKind: "port",
              publicKey: "vdd",
            },
            obligationStatus: "satisfied_locally",
            sites: [
              {
                key: "east",
                displayName: "vdd.east",
                layer: "m1",
                optionalSite: false,
                accessRole: "required_access",
                straightOrientation: "horizontal",
                selectionKey: {
                  occurrencePath: "X1",
                  resourceKind: "site",
                  publicKey: "vdd:east",
                },
                pLoops: [
                  [
                    [-1000, 6120],
                    [0, 6120],
                    [0, 6440],
                    [-1000, 6440],
                  ],
                ],
                pHitRects: [[-1000, 6120, 0, 6440]],
                pBounds: [-1000, 6120, 0, 6440],
                pAnchor: [-500, 6280],
                lBox: [-30, 30, -5, 38],
                lAnchor: [-17.5, 34],
                designated: null,
                incidentalEdgeSides: [],
                origins: [],
                attachments: [
                  {
                    kind: "wire_touch",
                    layer: "m1",
                    parentNet: "vdd",
                    pRect: vSeam,
                    lPoint: [-5, 34],
                    cutCount: 0,
                    padRects: [],
                    cutRects: [],
                  },
                ],
                unoccupiedMetalPresent: false,
                labelText: "vdd.east",
                labelPlacement: "inline",
                labelL: [-17.5, 34],
                leaderL: null,
                status: "passed",
                inspector: {
                  rule: "site",
                  source: "",
                  owner: "X1",
                  units: "nm",
                  status: "passed",
                  detail: "",
                },
              },
              {
                key: "south",
                displayName: "vdd.south",
                layer: "m1",
                optionalSite: false,
                accessRole: "required_access",
                straightOrientation: "vertical",
                selectionKey: {
                  occurrencePath: "X1",
                  resourceKind: "site",
                  publicKey: "vdd:south",
                },
                pLoops: [
                  [
                    [100, 2000],
                    [900, 2000],
                    [900, 2400],
                    [100, 2400],
                  ],
                ],
                pHitRects: [[100, 2000, 900, 2400]],
                pBounds: [100, 2000, 900, 2400],
                pAnchor: [500, 2200],
                lBox: [10, 10, 30, 18],
                lAnchor: [20, 14],
                designated: null,
                incidentalEdgeSides: [],
                origins: [],
                attachments: [
                  {
                    kind: "wire_touch",
                    layer: "m1",
                    parentNet: "vdd",
                    pRect: hSeam,
                    lPoint: [20, 10],
                    cutCount: 0,
                    padRects: [],
                    cutRects: [],
                  },
                ],
                unoccupiedMetalPresent: false,
                labelText: "vdd.south",
                labelPlacement: "inline",
                labelL: [20, 14],
                leaderL: null,
                status: "passed",
                inspector: {
                  rule: "site",
                  source: "",
                  owner: "X1",
                  units: "nm",
                  status: "passed",
                  detail: "",
                },
              },
            ],
            policyRows: [],
            inspector: {
              rule: "port",
              source: "",
              owner: "X1",
              units: "",
              status: "passed",
              detail: "",
            },
          },
        ],
        continuedRoutes: [],
        detailIndicators: [],
        hasWarning: false,
        inspector: {
          rule: "child_boundary",
          source: "",
          owner: "X1",
          units: "",
          status: "passed",
          detail: "",
        },
      },
    ],
  });

  const vRes = resolveSelectionFocus(
    makeSelectionFocus({
      occurrencePath: "X1",
      resourceKind: "site",
      publicKey: "vdd:east",
    }),
    data,
  );
  assert.deepEqual(vRes.highlightBoxes, [vSeam]);
  assert.deepEqual(vRes.highlightBoxItems, [{ rect: vSeam, layer: "m1" }]);
  assert.deepEqual(vRes.targetBoundsP, [-1000, 6120, 0, 6440]);

  const hRes = resolveSelectionFocus(
    makeSelectionFocus({
      occurrencePath: "X1",
      resourceKind: "site",
      publicKey: "vdd:south",
    }),
    data,
  );
  assert.deepEqual(hRes.highlightBoxes, [hSeam]);
  assert.deepEqual(hRes.highlightBoxItems, [{ rect: hSeam, layer: "m1" }]);
  assert.deepEqual(hRes.targetBoundsP, [100, 2000, 900, 2400]);
});

test("shared layer-visibility helpers respect cut layers and Mask layer toggles", () => {
  const data = decode({
    title: "vis",
    pdk: "sky130A",
    hasInterface: true,
    hasLogical: true,
    hasProp: true,
    layers: [
      [70, 20, "m3", "#14b8a6", "#5eead4", 1, null, 1, "", 0, 0, null, [0], 0],
      [
        70,
        44,
        "via3",
        "#06b6d4",
        "#67e8f9",
        1,
        null,
        1,
        "",
        0,
        0,
        null,
        [1],
        1,
      ],
      [
        69,
        44,
        "via2",
        "#10b981",
        "#6ee7b7",
        1,
        null,
        1,
        "",
        0,
        0,
        null,
        [2],
        2,
      ],
    ],
    layerIndices: { m3: [0], via3: [1], via2: [2] },
    morph: [
      [1, 0, 0, 4, 4, 100, 200, 270, 370, 0, null, null, 100],
      [2, 0, 0, 4, 4, 500, 200, 670, 370, 0, null, null, 101],
    ],
    maskKeyLayers: { "70/20": [0], "70/44": [1] },
    mask: {
      style: "klayout",
      unit: 1e-3,
      extent: [0, 0, 1000, 1000],
      layers: [
        [
          70,
          20,
          "met3.drawing",
          "#14b8a6",
          "#5eead4",
          1,
          null,
          1,
          "",
          0,
          0,
          null,
          [0],
          0,
        ],
        [
          70,
          44,
          "via3.drawing",
          "#06b6d4",
          "#67e8f9",
          1,
          null,
          1,
          "",
          0,
          0,
          null,
          [1],
          1,
        ],
      ],
      stipples: [],
      groups: [],
      tops: [0],
      structures: [
        [
          "top",
          [0, 0, 1000, 1000, 0],
          [0, 1],
          0,
          [
            [0, [0, 0, 1000, 1000], [], []],
            [1, [100, 200, 170, 170], [], []],
          ],
          [],
          [],
        ],
      ],
    },
  });

  const att = {
    layer: "m3",
    cutCount: 2,
    cutRects: [
      [100, 200, 270, 370],
      [500, 200, 670, 370],
    ],
  };

  assert.equal(isAttachmentCutVisible(data, att, att.cutRects[0], 0), true);
  assert.equal(isAttachmentCutVisible(data, att, att.cutRects[1], 1), true);
  assert.equal(anyAttachmentCutVisible(data, att), true);

  // Hiding `via3` hides only the via3 cut (index 0) while keeping via2 (index 1).
  data.layers[1].visible = false;
  assert.equal(isAttachmentCutVisible(data, att, att.cutRects[0], 0), false);
  assert.equal(isAttachmentCutVisible(data, att, att.cutRects[1], 1), true);

  // Hiding `via2` as well hides all cuts on `att`.
  data.layers[2].visible = false;
  assert.equal(isAttachmentCutVisible(data, att, att.cutRects[1], 1), false);
  assert.equal(anyAttachmentCutVisible(data, att), false);

  // Mask layer visibility respects per-layer and all-hidden states.
  assert.equal(isMaskLayerVisible(data, "m3"), true);
  assert.equal(isMaskLayerVisible(data, "via3"), true);
  data.mask.layers[0].visible = false;
  assert.equal(isMaskLayerVisible(data, "m3"), false);
  assert.equal(isMaskLayerVisible(data, "via3"), true);
  data.mask.layers[1].visible = false;
  assert.equal(isMaskLayerVisible(data, "m3"), false);
  assert.equal(isMaskLayerVisible(data, "via3"), false);
  assert.equal(isMaskLayerVisible(data, ""), false);
});

test("hitTest orders the targets under the pointer the same whichever the scene drew last, and holds the hovered one a little beyond its edge", () => {
  const sel = (publicKey) => ({
    occurrencePath: "",
    resourceKind: "site",
    publicKey,
  });
  const loopsOf = ([x0, y0, x1, y1]) =>
    normalizeLoops([
      [
        [x0, y0],
        [x1, y0],
        [x1, y1],
        [x0, y1],
      ],
    ]);
  const site = (key, rect, rank) => ({
    kind: "selection",
    sel: sel(key),
    id: selectionKeyId(sel(key)),
    hitType: "site-loops",
    loops: loopsOf(rect),
    hitRects: [rect],
    priority: 7,
    area: (rect[2] - rect[0]) * (rect[3] - rect[1]),
    rank,
  });
  // A seam's marker, one target for each of the two sites that mate at it.
  const seam = (key, ownerRect) => ({
    kind: "selection",
    sel: sel(key),
    id: selectionKeyId(sel(key)),
    hitType: "segment",
    x0: 100,
    y0: 40,
    x1: 100,
    y1: 60,
    tol: 6,
    priority: 8,
    ownerLoops: loopsOf(ownerRect),
    ownerRects: [ownerRect],
  });
  // World y runs up from device y = 100 at one pixel a unit: `left` and
  // `right` meet at x = 100; `strip`, on a later layer, crosses `left` with
  // the same area; `dot` lies inside `left`.
  const leftRect = [0, 40, 100, 60];
  const rightRect = [100, 40, 200, 60];
  const targets = [
    site("left", leftRect, 1),
    seam("left", leftRect),
    site("right", rightRect, 1),
    seam("right", rightRect),
    site("strip", [30, 0, 50, 100], 2),
    site("dot", [60, 45, 70, 55], 1),
  ];
  const focusOf = (key) => ({
    kind: "selection",
    sel: sel(key),
    id: selectionKeyId(sel(key)),
  });
  for (const hitTargets of [targets, [...targets].reverse()]) {
    const view = { scale: 1, x: 0, y: 100, ratio: 1, hitTargets };
    const at = (px, py, held = null) => {
      const hit = hitTest(view, px, py, held);
      return hit ? hit.sel.publicKey : null;
    };
    // On the seam's marker: the site whose own metal is under the pointer.
    assert.equal(at(97, 50), "left");
    assert.equal(at(103, 50), "right");
    assert.equal(at(92, 50), "left", "past the marker, the site itself");
    // Where sites overlap: the smaller, then the one on the later layer.
    assert.equal(at(65, 50), "dot");
    assert.equal(at(40, 50), "strip");
    assert.equal(at(40, 20), "strip");
    assert.equal(at(150, 80), null);

    // The hovered target is hit three pixels beyond its edge, no further.
    assert.equal(at(93, 50), "left");
    assert.equal(at(93, 50, focusOf("right")), "right", "the marker is held");
    assert.equal(at(90, 50, focusOf("right")), "left");
    assert.equal(at(72, 50, focusOf("dot")), "dot", "the site is held");
    assert.equal(at(74, 50, focusOf("dot")), "left");
    // Holding one target never hides a better one under the pointer.
    assert.equal(at(65, 50, focusOf("left")), "dot");
    assert.equal(at(103, 50, focusOf("left")), "right");
  }

  // A routing item's box outranks a site under it, and of two boxes at one
  // priority the nearer centre is hit, as before.
  const boxes = [
    { kind: "entity", index: 3, x0: 10, y0: 40, x1: 30, y1: 60, priority: 10 },
    { kind: "entity", index: 4, x0: 20, y0: 40, x1: 40, y1: 60, priority: 10 },
  ];
  for (const hitTargets of [
    [...boxes, ...targets],
    [...targets, ...boxes.reverse()],
  ]) {
    const view = { scale: 1, x: 0, y: 100, ratio: 1, hitTargets };
    assert.deepEqual(hitTest(view, 22, 50), { kind: "entity", index: 3 });
    assert.deepEqual(hitTest(view, 28, 50), { kind: "entity", index: 4 });
  }
});

test("hitTest leaves a click-only target to a click: the pointer hovers nothing on it, and a click pins what the pointer hovers before it", () => {
  const sel = (resourceKind, publicKey) => ({
    occurrencePath: "XL",
    resourceKind,
    publicKey,
  });
  const selection = (resourceKind, publicKey, fields) => ({
    kind: "selection",
    sel: sel(resourceKind, publicKey),
    id: selectionKeyId(sel(resourceKind, publicKey)),
    ...fields,
  });
  // A placed child as the routing scene hits it, one pixel a unit: a site's
  // metal and a landmark's line through it, which a click alone reaches; the
  // child's name on the site's corner and a via on the site, which the
  // pointer hovers though the name's priority is the lowest of all.
  const targets = [
    selection("site", "vdd:bus", {
      x0: 0,
      y0: 40,
      x1: 200,
      y1: 60,
      priority: 7,
      clickOnly: true,
    }),
    selection("landmark", "rails_mid", {
      hitType: "segment",
      x0: 0,
      y0: 80,
      x1: 200,
      y1: 80,
      tol: 5,
      priority: 6,
      clickOnly: true,
    }),
    selection("landmark", "y_col", {
      hitType: "segment",
      x0: 150,
      y0: 0,
      x1: 150,
      y1: 100,
      tol: 5,
      priority: 6,
      clickOnly: true,
    }),
    selection("instance", "XL", { x0: 0, y0: 30, x1: 40, y1: 46, priority: 5 }),
    { kind: "entity", index: 3, x0: 90, y0: 43, x1: 104, y1: 57, priority: 10 },
  ];
  const name = (hit) =>
    hit === null ? null : hit.kind === "entity" ? "via" : hit.sel.publicKey;
  for (const hitTargets of [targets, [...targets].reverse()]) {
    const view = { scale: 1, x: 0, y: 100, ratio: 1, hitTargets };
    const hovers = (px, py, held = null) =>
      name(hitTest(view, px, py, held, { hover: true }));
    const pins = (px, py, held = null) => name(hitTest(view, px, py, held));

    // On the site's metal, and on a line: no hover, and a click pins it.
    assert.equal(hovers(60, 50), null);
    assert.equal(pins(60, 50), "vdd:bus");
    assert.equal(hovers(60, 82), null);
    assert.equal(pins(60, 82), "rails_mid");
    // Where a line crosses the site, the click pins the site.
    assert.equal(hovers(150, 50), null);
    assert.equal(pins(150, 50), "vdd:bus");
    assert.equal(pins(150, 20), "y_col");
    // Where the pointer hovers something, the click pins that: the via over
    // the site, and the child's name too, whose priority is under the site's.
    assert.equal(hovers(97, 50), "via");
    assert.equal(pins(97, 50), "via");
    assert.equal(hovers(20, 43), "XL");
    assert.equal(pins(20, 43), "XL");
    assert.equal(hovers(20, 35), "XL");
    // Off every target: nothing.
    assert.equal(hovers(60, 20), null);
    assert.equal(pins(60, 20), null);

    // The hovered via holds three pixels beyond its edge, where the site's
    // metal lies: the click pins the via that the pointer still shows.
    const via = { kind: "entity", index: 3 };
    assert.equal(hovers(106, 50, via), "via");
    assert.equal(pins(106, 50, via), "via");
    assert.equal(hovers(108, 50, via), null);
    assert.equal(pins(108, 50, via), "vdd:bus");
    // A pinned site is no hover's target: the pointer holds nothing on it.
    const site = makeSelectionFocus(sel("site", "vdd:bus"));
    assert.equal(hovers(60, 50, site), null);
    assert.equal(pins(60, 62, site), "vdd:bus", "held beyond its edge");
  }
});

test("a transition's picture dissolves out of a morph's first frames, into its last, and across the whole of a switch within one frame", () => {
  const out = (progress) => morphOverlayAlpha("out", progress);
  const into = (progress) => morphOverlayAlpha("in", progress);
  const cross = (progress) => morphOverlayAlpha("cross", progress);
  assert.equal(out(0), 1);
  assert.equal(into(1), 1);
  assert.equal(out(1), 0);
  assert.equal(into(0), 0);
  // Gone by a third of the way, and not begun before the last third: the
  // morph eases in and out, so the scene under it has hardly moved.
  assert.equal(out(0.3), 0);
  assert.equal(into(0.7), 0);
  for (let i = 1; i <= 30; i++) {
    assert.ok(out(i / 100) <= out((i - 1) / 100));
    assert.ok(into(0.7 + i / 100) >= into(0.7 + (i - 1) / 100));
  }
  // A switch within one frame has no morph to hide under: the picture
  // leaves over all of it, half gone halfway.
  assert.equal(cross(0), 1);
  assert.equal(cross(0.5), 0.5);
  assert.equal(cross(1), 0);
  for (let i = 1; i <= 100; i++) {
    assert.ok(cross(i / 100) < cross((i - 1) / 100));
  }
  assert.equal(morphOverlayAlpha("none", 0.5), 0);
});

// A view of a block with a device that has shapes in the mask (`M1`), one
// that has none (`M2`), a net, a statement with a target and one without,
// and a routing item, in the modes that `has` names.
function fallbackView(mode, has = MODE_ORDER) {
  const data = decode({
    title: "block",
    pdk: "demo",
    hasInterface: has.includes("interface"),
    hasLogical: has.includes("logical"),
    hasProp: has.includes("prop"),
    hasMaskGeometry: true,
    layers: [
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [0], 0],
    ],
    layerIndices: { m1: [0] },
    nets: [{ name: "x", role: "INT", devices: ["M1", "M2"], rules: [] }],
    devices: [
      { name: "M1", kind: "NMOS", nets: ["x"] },
      { name: "M2", kind: "NMOS", nets: ["x"] },
    ],
    statements: [
      { id: "s0", kind: "symmetry", title: "mirror", nets: [0] },
      { id: "s1", kind: "symmetry", title: "empty" },
    ],
    entities: [{ name: "c0", kind: "column" }],
    interface: {
      topCell: "block",
      checked: true,
      passed: true,
      hasGeometry: true,
      outline: [0, 0, 1000, 400],
      ports: [],
      landmarks: [],
    },
  });
  if (has.includes("mask")) {
    data.mask = { layers: [], stipples: [], groups: [] };
    data.maskPolys = [{ device: 0, net: 0, layer: 0, loops: [] }];
  }
  return { mode, data, modeT: mode === "logical" ? 0 : 1, window: {} };
}

test("a focus is shown in the nearest mode along the bar that shows it", () => {
  assert.deepEqual(MODE_ORDER, ["logical", "prop", "mask", "interface"]);
  const device = { kind: "device", index: 0 };
  const maskless = { kind: "device", index: 1 };
  const net = { kind: "net", index: 0 };
  const statement = { kind: "statement", index: 0 };
  const untargeted = { kind: "statement", index: 1 };
  const entity = { kind: "entity", index: 0 };

  // What each mode shows.
  const shows = (focus) =>
    MODE_ORDER.filter((mode) =>
      modeShowsFocus(fallbackView("logical"), mode, focus),
    );
  assert.deepEqual(shows(device), ["logical", "prop", "mask"]);
  assert.deepEqual(shows(maskless), ["logical", "prop"]);
  assert.deepEqual(shows(net), ["logical", "prop", "mask"]);
  assert.deepEqual(shows(statement), ["logical", "prop"]);
  assert.deepEqual(shows(entity), ["logical", "prop"]);
  assert.deepEqual(shows(untargeted), []);
  assert.deepEqual(shows(null), []);

  const nearest = (mode, focus, has) =>
    modeShowingFocus(fallbackView(mode, has), focus);
  // From Interface: one step to Mask where Mask shows it, on to Proportional
  // where it does not. Never past them to Logical.
  assert.equal(nearest("interface", device), "mask");
  assert.equal(nearest("interface", net), "mask");
  assert.equal(nearest("interface", maskless), "prop");
  assert.equal(nearest("interface", statement), "prop");
  assert.equal(nearest("interface", entity), "prop");
  // From Mask: Proportional, its neighbour in its own frame.
  assert.equal(nearest("mask", statement), "prop");
  assert.equal(nearest("mask", entity), "prop");
  assert.equal(nearest("mask", maskless), "prop");
  // Where no mode shows it, none.
  assert.equal(nearest("interface", untargeted), null);
  assert.equal(nearest("mask", untargeted), null);
  assert.equal(nearest("interface", null), null);
  // A mode the view lacks is passed over.
  assert.equal(
    nearest("interface", device, ["logical", "prop", "interface"]),
    "prop",
  );
  assert.equal(
    nearest("interface", device, ["logical", "interface"]),
    "logical",
  );
  assert.equal(
    nearest("interface", statement, ["logical", "mask", "interface"]),
    "logical",
  );
  assert.equal(nearest("interface", statement, ["mask", "interface"]), null);
  // Of two modes equally near, the one in the frame the view stands in: from
  // Proportional a device goes to Mask, not to Logical. It is only asked
  // where Proportional does not show the focus, so the view is given a
  // Proportional that shows nothing.
  const tie = fallbackView("prop");
  tie.data.hasProp = false;
  assert.equal(modeShowingFocus(tie, device), "mask");
  assert.equal(modeShowingFocus(tie, statement), "logical");
});

test("a switch of mode is a dissolve within the physical frame, a morph to and from Logical, and a cut where nothing may move", () => {
  const raf = { requestAnimationFrame() {} };
  const at = (mode, has, { window = raf, modeT } = {}) => ({
    ...fallbackView(mode, has),
    window,
    ...(modeT === undefined ? {} : { modeT }),
  });
  const kind = (from, to, has, options, instant = false) =>
    modeTransition(at(from, has, options), to, instant).kind;

  assert.equal(modeFrame(at("logical"), "logical"), "logical");
  for (const mode of ["prop", "mask", "interface"]) {
    assert.equal(modeFrame(at("logical"), mode), "physical");
  }
  assert.equal(modeFrame(at("interface", ["interface"]), "interface"), "own");

  // Every pair of the three physical modes alike.
  for (const from of ["prop", "mask", "interface"]) {
    for (const to of ["prop", "mask", "interface"]) {
      if (from !== to)
        assert.equal(kind(from, to), "dissolve", `${from} ${to}`);
    }
  }
  // Every pair with Logical alike.
  for (const other of ["prop", "mask", "interface"]) {
    assert.equal(kind("logical", other), "morph", `logical ${other}`);
    assert.equal(kind(other, "logical"), "morph", `${other} logical`);
  }
  // Partway through a morph the scene stands in no frame: a switch among the
  // physical modes goes on with the morph.
  assert.equal(kind("mask", "interface", MODE_ORDER, { modeT: 0.4 }), "morph");

  // Nothing moves: asked for at once, no frames to run, reduced motion.
  const reduced = {
    requestAnimationFrame() {},
    matchMedia: (query) => ({
      matches: query === "(prefers-reduced-motion: reduce)",
    }),
  };
  const moving = {
    requestAnimationFrame() {},
    matchMedia: () => ({ matches: false }),
  };
  for (const [from, to] of [
    ["prop", "mask"],
    ["mask", "interface"],
    ["logical", "mask"],
    ["interface", "logical"],
  ]) {
    const moves = from === "logical" || to === "logical" ? "morph" : "dissolve";
    assert.equal(kind(from, to, MODE_ORDER, {}, true), "cut");
    assert.equal(kind(from, to, MODE_ORDER, { window: {} }), "cut");
    assert.equal(kind(from, to, MODE_ORDER, { window: reduced }), "cut");
    assert.equal(kind(from, to, MODE_ORDER, { window: moving }), moves);
  }
  // No routing scene in both frames to morph through.
  assert.equal(
    kind("logical", "mask", ["logical", "mask", "interface"]),
    "cut",
  );
  assert.equal(
    kind("interface", "logical", ["logical", "mask", "interface"]),
    "cut",
  );
  assert.equal(
    kind("mask", "interface", ["logical", "mask", "interface"]),
    "dissolve",
  );
  // An Interface in a frame of its own.
  assert.equal(kind("logical", "interface", ["logical", "interface"]), "cut");
  assert.equal(kind("interface", "logical", ["logical", "interface"]), "cut");
});

test("sidebar lists are trees of ports and placed children, without a row for the contract", () => {
  const sel = (occurrencePath, resourceKind, publicKey) => ({
    occurrencePath,
    resourceKind,
    publicKey,
  });
  const rect = [0, 0, 100, 400];
  const data = decode({
    title: "block",
    pdk: "demo",
    hasInterface: true,
    hasLogical: true,
    hasProp: true,
    layers: [
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [0], 0],
    ],
    layerIndices: { m1: [0] },
    nets: [{ name: "x", role: "INT", devices: [], rules: [] }],
    interface: {
      topCell: "block",
      checked: true,
      passed: true,
      hasGeometry: true,
      outline: [0, 0, 1000, 400],
      landmarks: [
        {
          name: "mid",
          axis: "horizontal",
          coordinateNm: 200,
          line: [0, 200, 1000, 200],
          selectionKey: sel("", "landmark", "mid"),
        },
      ],
      ports: [
        {
          name: "vdd",
          selectionKey: sel("", "port", "vdd"),
          status: "passed",
          sites: ["left", "right"].map((key) => ({
            key,
            displayName: `vdd.${key}`,
            layer: "m1",
            selectionKey: sel("", "site", `vdd:${key}`),
            loops: [
              [
                [0, 0],
                [100, 0],
                [100, 400],
                [0, 400],
              ],
            ],
            hitRects: [rect],
            bounds: rect,
            anchor: [50, 200],
            status: "passed",
          })),
          policyRows: [
            {
              selectionKey: sel("", "requirement", "vdd:all_sites:0"),
              form: "all_sites",
              label: "all sites",
              siteKeys: ["left", "right"],
              status: "passed",
            },
          ],
        },
        {
          name: "bare",
          selectionKey: sel("", "port", "bare"),
          status: "passed",
          sites: [],
          policyRows: [],
        },
      ],
    },
    childBoundaries: [
      {
        instance: "X1",
        topCell: "inv",
        lOutline: [0, 0, 10, 10],
        pOutline: [0, 0, 500, 400],
        selectionKey: sel("X1", "instance", "X1"),
        ports: [
          {
            childPort: "a",
            parentNet: "x",
            parentNetIndex: 0,
            selectionKey: sel("X1", "port", "a"),
            obligationStatus: "satisfied_locally",
            sites: [
              {
                key: "",
                displayName: "a",
                layer: "m1",
                selectionKey: sel("X1", "site", "a"),
                pLoops: [
                  [
                    [0, 0],
                    [100, 0],
                    [100, 400],
                    [0, 400],
                  ],
                ],
                lBox: [1, 1, 2, 9],
                status: "satisfied_locally",
              },
            ],
          },
        ],
      },
    ],
  });
  const view = { data };
  const shape = (items) =>
    items
      .filter((it) => !it.sectionHeading)
      .map((it) => `${it.depth} ${it.isGroup ? "+" : "-"} ${it.mainText}`);

  // Ports: a port with sites or policies is their parent; one without is a
  // leaf at its depth.
  const ports = buildInterfacePortListItems(view, {});
  assert.deepEqual(shape(ports), [
    "0 + vdd",
    "1 - site left",
    "1 - site right",
    "1 - all sites",
    "0 - bare",
  ]);
  assert.ok(
    ports.every((it) => it.tree),
    "every row keeps the chevron column",
  );
  assert.equal(ports[0].groupKey, "port:vdd");
  assert.deepEqual(
    ports.map((it) => it.listPos),
    [0, 1, 2, 3, 4],
  );
  const folded = buildInterfacePortListItems(view, { "port:vdd": true });
  assert.deepEqual(shape(folded), ["0 + vdd", "0 - bare"]);
  assert.equal(folded[0].collapsed, true);

  // Iface: landmarks at the top level, then Cell -> Port -> Site.
  const iface = buildInterfaceTabItems(view, {});
  assert.deepEqual(shape(iface), ["0 - mid", "0 + X1", "1 + a → x", "2 - a"]);
  assert.equal(
    iface.some((it) => it.sel && it.sel.resourceKind === "contract"),
    false,
    "no row for the contract",
  );
  assert.equal(
    iface.some((it) => it.badge === "IFACE"),
    false,
  );
  assert.deepEqual(
    shape(buildInterfaceTabItems(view, { "child:X1:port:a": true })),
    ["0 - mid", "0 + X1", "1 + a → x"],
  );
  assert.deepEqual(shape(buildInterfaceTabItems(view, { "child:X1": true })), [
    "0 - mid",
    "0 + X1",
  ]);
  // The contract is still an identity a host may select: it lights nothing
  // in any mode, so no mode dims its scene for it.
  const contract = resolveSelectionFocus(
    makeSelectionFocus(sel("", "contract", "block")),
    data,
  );
  assert.equal(contract.active, true);
  for (const frame of ["logical", "morph", "physical", "mask"]) {
    assert.equal(selectionShowsIn(data, contract, frame), false, frame);
  }
  // A placed child's site is drawn by the routing scene at both of its ends
  // and between them; a root landmark by the physical end alone.
  const childSite = resolveSelectionFocus(
    makeSelectionFocus(sel("X1", "site", "a")),
    data,
  );
  for (const frame of ["logical", "morph", "physical"]) {
    assert.equal(selectionShowsIn(data, childSite, frame), true, frame);
  }
  const landmark = resolveSelectionFocus(
    makeSelectionFocus(sel("", "landmark", "mid")),
    data,
  );
  assert.equal(selectionShowsIn(data, landmark, "physical"), true);
  assert.equal(selectionShowsIn(data, landmark, "logical"), false);
  assert.equal(selectionShowsIn(data, landmark, "morph"), false);
});

test("a port row is marked where its parent must bridge the port, and says nothing where the port may be left open", () => {
  const sel = (occurrencePath, resourceKind, publicKey) => ({
    occurrencePath,
    resourceKind,
    publicKey,
  });
  const port = (name, canLeaveOpen) => ({
    name,
    canLeaveOpen,
    selectionKey: sel("", "port", name),
    status: "passed",
    sites: [],
    policyRows: [],
  });
  const scene = (iface) =>
    decode({
      title: "block",
      pdk: "demo",
      hasInterface: true,
      layers: [],
      layerIndices: {},
      nets: [],
      interface: {
        topCell: "block",
        checked: true,
        passed: true,
        hasGeometry: true,
        outline: [0, 0, 1000, 400],
        ports: [port("joined", true), port("split", false)],
        ...iface,
      },
    });
  const rows = (data) =>
    buildInterfacePortListItems({ data }, {}).map((it) => ({
      name: it.mainText,
      badge: it.badge,
      badgeClass: it.badgeClass,
      badgeTitle: it.badgeTitle,
      subText: it.subText,
      title: it.title,
    }));

  // A checked block: the ordinary port's row has no badge and no note; the
  // split port's row says that it must be bridged, and why.
  const checked = scene({});
  const [joined, split] = rows(checked);
  assert.deepEqual(
    { ...joined, title: undefined },
    {
      name: "joined",
      badge: "",
      badgeClass: "",
      badgeTitle: "",
      subText: "",
      title: undefined,
    },
  );
  assert.doesNotMatch(joined.title, /OPEN-OK|can_leave_open|bridge/);
  assert.equal(split.badge, "MUST BRIDGE");
  assert.equal(split.badgeClass, "pill-bridge");
  assert.match(split.badgeTitle, /can_leave_open is false/);
  assert.match(split.badgeTitle, /parent must bridge/);
  assert.match(split.badgeTitle, /cannot leave the port open/);
  assert.equal(split.subText, "");
  assert.match(split.title, /parent must bridge/);
  assert.equal(
    portMustBridge(checked.interface, { canLeaveOpen: true }),
    false,
  );
  assert.equal(
    portMustBridge(checked.interface, { canLeaveOpen: false }),
    true,
  );
  // A port whose scene does not say is not marked.
  assert.equal(portMustBridge(checked.interface, {}), false);

  // An unchecked interface states nothing of its ports' branches, and a
  // private subcell's cut has no parent to bridge them: neither is marked.
  for (const iface of [
    { checked: false, unchecked: true },
    { isPrivateSubcell: true, occurrencePath: "sub" },
  ]) {
    const data = scene(iface);
    assert.deepEqual(
      rows(data).map((row) => row.badge),
      ["", ""],
    );
    assert.equal(
      portMustBridge(data.interface, { canLeaveOpen: false }),
      false,
    );
  }
});

test("the legend has an attachment entry where the mode's scene draws attachments: placed children's, and a private cut's, not a block's own", () => {
  const sel = (occurrencePath, resourceKind, publicKey) => ({
    occurrencePath,
    resourceKind,
    publicKey,
  });
  const ring = [
    [0, 0],
    [100, 0],
    [100, 400],
    [0, 400],
  ];
  const scene = ({ isPrivateSubcell = false, childAttachments = true } = {}) =>
    decode({
      title: "block",
      pdk: "demo",
      hasInterface: true,
      hasLogical: true,
      hasProp: true,
      layers: [
        [
          68,
          20,
          "m1",
          "#3b82f6",
          "#7cb2ff",
          1,
          null,
          1,
          "",
          0,
          0,
          null,
          [0],
          0,
        ],
        [
          69,
          20,
          "m2",
          "#22c55e",
          "#86efac",
          1,
          null,
          1,
          "",
          0,
          0,
          null,
          [1],
          0,
        ],
      ],
      layerIndices: { m1: [0], m2: [1] },
      nets: [{ name: "x", role: "INT", devices: [], rules: [] }],
      interface: {
        topCell: "block",
        checked: true,
        passed: true,
        hasGeometry: true,
        isPrivateSubcell,
        occurrencePath: isPrivateSubcell ? "sub" : "",
        outline: [0, 0, 1000, 400],
        ports: [
          {
            name: "vss",
            canLeaveOpen: true,
            selectionKey: sel("", "port", "vss"),
            status: "passed",
            sites: [
              {
                key: "",
                displayName: "vss",
                layer: "m1",
                selectionKey: sel("", "site", "vss"),
                loops: [ring],
                hitRects: [[0, 0, 100, 400]],
                bounds: [0, 0, 100, 400],
                anchor: [50, 200],
                status: "passed",
                origins: [{ instance: "X1", port: "vss", siteKey: "" }],
                attachments: [
                  {
                    instance: "X1",
                    port: "vss",
                    siteKey: "",
                    layer: "m1",
                    rect: [0, 0, 100, 80],
                    cutCount: 0,
                    parentNet: "vss",
                    padRects: [],
                    cutRects: [],
                  },
                ],
              },
            ],
            policyRows: [],
          },
        ],
      },
      childBoundaries: [
        {
          instance: "X1",
          topCell: "inv",
          lOutline: [0, 0, 10, 10],
          pOutline: [0, 0, 500, 400],
          selectionKey: sel("X1", "instance", "X1"),
          ports: [
            {
              childPort: "vss",
              parentNet: "vss",
              parentNetIndex: 0,
              selectionKey: sel("X1", "port", "vss"),
              obligationStatus: "satisfied_locally",
              sites: [
                {
                  key: "",
                  displayName: "vss",
                  layer: "m1",
                  selectionKey: sel("X1", "site", "vss"),
                  pLoops: [ring],
                  lBox: [1, 1, 2, 9],
                  status: "satisfied_locally",
                  attachments: childAttachments
                    ? [
                        {
                          kind: "wire_touch",
                          layer: "m2",
                          parentNet: "vss",
                          pRect: [0, 0, 100, 80],
                          lPoint: [1.5, 2],
                          cutCount: 0,
                          padRects: [],
                          cutRects: [],
                        },
                      ]
                    : [],
                },
              ],
            },
          ],
        },
      ],
    });

  // A block: its own interface draws none of its wiring onto its children,
  // which the routing scene draws on them.
  const block = scene();
  assert.equal(interfaceDrawsAttachments(block.interface), false);
  assert.equal(interfaceLegendKeys(block).has("attach"), false);
  assert.equal(routingLegendKeys(block).has("attach"), true);

  // No attachment on a placed child: no entry.
  assert.equal(
    routingLegendKeys(scene({ childAttachments: false })).has("attach"),
    false,
  );

  // The entry goes with what is drawn: not with the attachment's layer
  // hidden, nor with its site's.
  const layer = (name) => block.layers.find((l) => l.name === name);
  layer("m2").visible = false;
  assert.equal(routingLegendKeys(block).has("attach"), false);
  layer("m2").visible = true;
  layer("m1").visible = false;
  assert.equal(routingLegendKeys(block).has("attach"), false);
  layer("m1").visible = true;
  assert.equal(routingLegendKeys(block).has("attach"), true);

  // A private subcell's cut is a placed boundary: Interface draws its
  // parent's attachments onto it, and its legend says so.
  const cut = scene({ isPrivateSubcell: true });
  assert.equal(interfaceDrawsAttachments(cut.interface), true);
  assert.equal(interfaceLegendKeys(cut).has("attach"), true);
  cut.layers.find((l) => l.name === "m1").visible = false;
  assert.equal(interfaceLegendKeys(cut).has("attach"), false);
});

test("metal is ordered from the stack's bottom to its top, whatever the order in which its ports are declared", () => {
  const layerRow = (gds, name) => [
    gds,
    20,
    name,
    "#3b82f6",
    "#7cb2ff",
    1,
    null,
    1,
    "",
    0,
    0,
    null,
    [gds],
    0,
  ];
  // A palette in the stack's order: m1, m3 and its via, m4.
  const data = {
    layers: [
      layerRow(68, "met1"),
      layerRow(70, "met3"),
      layerRow(71, "via3"),
      layerRow(72, "met4"),
    ].map(([layer, datatype, name]) => ({ layer, datatype, name })),
    layerIndices: { m1: [0], m3: [1], via3: [2], m4: [3] },
  };
  assert.deepEqual(
    ["m1", "m3", "via3", "m4"].map((name) => layerStackRank(data, name)),
    [0, 1, 2, 3],
  );
  // A palette layer is found by its own name too.
  assert.equal(layerStackRank(data, "met3"), 1);

  // An inverter's ports as its schematic lists them: `a` and `y` on m3,
  // `vdd` on m1, `vss` on m3. The m1 rail is drawn first, and the m3 sites
  // over it in their own order.
  const sites = [
    { port: "a", layer: "m3" },
    { port: "y", layer: "m3" },
    { port: "vdd", layer: "m1" },
    { port: "vss", layer: "m3" },
    { port: "mid", layer: "m4" },
  ];
  const drawn = inLayerStackOrder(data, sites, (site) => site.layer);
  assert.deepEqual(
    drawn.map((site) => site.port),
    ["vdd", "a", "y", "vss", "mid"],
  );
  assert.equal(sites[0].port, "a", "the given order is left as it is");

  // Layers that the palette does not hold stand above it, in the order of
  // the usual names, an unknown name last.
  assert.deepEqual(
    ["diff", "tap", "poly", "li", "m2", "m5", "m6", "capm", "strange"].map(
      (name) => layerStackRank(data, name),
    ),
    [4, 5, 6, 7, 9, 12, 13, 14, 15],
  );
  const bare = { layers: [], layerIndices: {} };
  assert.deepEqual(
    inLayerStackOrder(
      bare,
      ["m3", "strange", "m1", "poly", "m3", "diff"].map((layer, at) => ({
        layer,
        at,
      })),
      (site) => site.layer,
    ).map((site) => `${site.layer}${site.at}`),
    ["diff5", "poly3", "m12", "m30", "m34", "strange1"],
  );
  assert.equal(layerStackRank(null, "m1"), 4);
  assert.equal(layerStackRank(bare, ""), 11);
});
