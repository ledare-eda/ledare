// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Fast pure-JS unit tests for Physical Interface nonrectangular polygon hit
// testing (U-shapes, L-notches, hollow frames), shared SelectionIdentity
// cross-view resolution, the order of hit targets under the pointer, the
// sidebar's tree rows, Interface mode's labels (where they stand under a
// focus and what the pointer hovers), the zoom limit that the physical
// frame's modes share, a focus resolved once a frame, a child site's target
// through the morph, an attachment cut's named layer, and the child port that
// a diagnostic on a parent net selects (no jsdom needed).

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
import {
  MODE_ORDER,
  fitMetrics,
  maxPhysicalScale,
  maxScaleFor,
  modeFrame,
  worldToDevice,
} from "./camera.mjs";
import {
  buildInspectorModel,
  modeShowingFocus,
  modeShowsFocus,
  modeTransition,
} from "./chrome.mjs";
import { decode } from "./decode.mjs";
import { childSiteMetal } from "./draw_children.mjs";
import { drawInterface } from "./draw_interface.mjs";
import { hitTest, morphOverlayAlpha } from "./draw_scene.mjs";
import { shapeRelation } from "./labels.mjs";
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
          {
            childPort: "b",
            parentNet: "x",
            parentNetIndex: 0,
            selectionKey: sel("X1", "port", "b"),
            obligationStatus: "satisfied_locally",
            sites: ["l", "r"].map((key) => ({
              key,
              displayName: `b.${key}`,
              layer: "m1",
              selectionKey: sel("X1", "site", `b:${key}`),
              lBox: [1, 1, 2, 9],
              status: "satisfied_locally",
            })),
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

  // Iface: landmarks at the top level, then Cell -> Port -> Site. A port
  // with one plain site is one row with it.
  const iface = buildInterfaceTabItems(view, {});
  assert.deepEqual(shape(iface), [
    "0 - mid",
    "0 + X1",
    "1 - a → x",
    "1 + b → x",
    "2 - b.l",
    "2 - b.r",
  ]);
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
    shape(buildInterfaceTabItems(view, { "child:X1:port:b": true })),
    ["0 - mid", "0 + X1", "1 - a → x", "1 + b → x"],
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

// A context that draws nothing and records the texts it is asked to fill, each
// with the opacity it is filled at. A text is five pixels a character wide.
function recordingContext() {
  const state = { globalAlpha: 1 };
  const stack = [];
  const texts = [];
  const methods = {
    save: () => stack.push({ ...state }),
    restore: () => Object.assign(state, stack.pop()),
    measureText: (text) => ({ width: text.length * 5 }),
    fillText: (text, x, y) =>
      texts.push({ text, x, y, alpha: state.globalAlpha }),
  };
  const context = new Proxy(methods, {
    get: (target, key) =>
      key in target ? target[key] : key in state ? state[key] : () => {},
    set: (_target, key, value) => {
      state[key] = value;
      return true;
    },
  });
  return { context, texts };
}

const ifaceSel = (resourceKind, publicKey) => ({
  occurrencePath: "",
  resourceKind,
  publicKey,
});

// A site that is a rectangle of metal, named at its middle.
function rectSite(publicKey, displayName, rect, fields = {}) {
  const [x0, y0, x1, y1] = rect;
  return {
    selectionKey: ifaceSel("site", publicKey),
    displayName,
    layer: "m1",
    loops: [
      [
        [x0, y0],
        [x1, y0],
        [x1, y1],
        [x0, y1],
      ],
    ],
    hitRects: [rect],
    bounds: rect,
    anchor: [(x0 + x1) / 2, (y0 + y1) / 2],
    status: "passed",
    ...fields,
  };
}

// An Interface scene of `ports` in a cell of 8 by 5 µm, a tenth of a pixel a
// nanometre on a canvas of 1000 by 600: the world's (wx, wy) is drawn at
// (50 + wx / 10, 550 - wy / 10).
function interfaceView(ports, fields = {}) {
  const { context, texts } = recordingContext();
  const data = decode({
    title: "block",
    pdk: "demo",
    hasInterface: true,
    layers: [
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [0], 0],
    ],
    layerIndices: { m1: [0] },
    interface: {
      topCell: "block",
      checked: true,
      passed: true,
      hasGeometry: true,
      outline: [0, 0, 8000, 5000],
      ports,
      landmarks: [],
      ...fields,
    },
  });
  const view = {
    mode: "interface",
    canvas: { width: 1000, height: 600 },
    context,
    data,
    ratio: 1,
    scale: 0.1,
    x: 50,
    y: 550,
    hover: null,
    pinned: null,
    focusedLayer: null,
    hitTargets: [],
  };
  const at = (wx, wy) => [50 + wx / 10, 550 - wy / 10];
  // Draws the scene anew, as a change of focus does.
  const draw = () => {
    texts.length = 0;
    drawInterface(view);
  };
  // The box of each label that is a hover target, by what it selects.
  const pills = () =>
    new Map(
      view.hitTargets
        .filter((ht) => !ht.hitType && !ht.clickOnly)
        .filter((ht) => texts.some((t) => inBox(ht, t.x, t.y)))
        .map((ht) => [
          `${ht.sel.resourceKind} ${ht.sel.publicKey}`,
          [ht.x0, ht.y0, ht.x1, ht.y1],
        ]),
    );
  const hovers = (px, py) => hitTest(view, px, py, view.hover, { hover: true });
  const pins = (px, py) => hitTest(view, px, py, view.hover);
  return { view, texts, at, draw, pills, hovers, pins };
}

function inBox(box, px, py) {
  return px >= box.x0 && px <= box.x1 && py >= box.y0 && py <= box.y1;
}

const centre = ([x0, y0, x1, y1]) => [(x0 + x1) / 2, (y0 + y1) / 2];

// Two columns side by side, as `miller_ota`'s `vss.left` and `vdd.left` are:
// their names do not fit next to each other, so one of them is set off its
// anchor. With them a site that reaches the right edge, an abutting edge, and
// a landmark with a `line_at` tick.
function twoColumnInterface() {
  return interfaceView(
    [
      {
        name: "vss",
        sites: [rectSite("vss:left", "vss.left", [200, 0, 500, 5000])],
      },
      {
        name: "vdd",
        sites: [rectSite("vdd:left", "vdd.left", [600, 0, 900, 5000])],
      },
      {
        name: "out",
        sites: [
          rectSite("out", "out", [5000, 1000, 8000, 1400], {
            designated: {
              rect: [5000, 1000, 8000, 1400],
              matingEnds: [
                {
                  selectionKey: ifaceSel("mating_end", "out:right"),
                  endSegment: [8000, 1000, 8000, 1400],
                  outwardDirection: [1, 0],
                  continuable: true,
                  status: "passed",
                },
              ],
            },
          }),
        ],
      },
    ],
    {
      abuttingEdges: [
        {
          selectionKey: ifaceSel("abutting_edge", "top"),
          edge: "top",
          line: [0, 5000, 8000, 5000],
          status: "passed",
        },
      ],
      landmarks: [
        {
          name: "mid",
          selectionKey: ifaceSel("landmark", "mid"),
          line: [2000, 3000, 7000, 3000],
          publishedPosition: {
            selectionKey: ifaceSel("line_at", "mid"),
            tickPoint: [4000, 3000],
            requestedNm: 3000,
            actualNm: 3000,
            status: "passed",
          },
        },
      ],
    },
  );
}

test("Interface's labels stand where they stand at rest whichever site, landmark or edge is hovered or pinned", () => {
  const { view, texts, draw, pills } = twoColumnInterface();
  draw();
  const rest = pills();
  const restTexts = texts.map(({ text, x, y }) => ({ text, x, y }));
  assert.deepEqual(
    [...rest.keys()].sort(),
    [
      "abutting_edge top",
      "landmark mid",
      "line_at mid",
      "site out",
      "site vdd:left",
      "site vss:left",
    ],
    "every label of the scene is a hover target",
  );
  // The two columns' names collide at their anchors, 40 px apart: the first
  // keeps its anchor and the second is set a row above it.
  const [vssX, vssY] = centre(rest.get("site vss:left"));
  const [vddX, vddY] = centre(rest.get("site vdd:left"));
  assert.deepEqual([vssX, vssY], [85, 300]);
  assert.equal(vddX, 125);
  assert.ok(vddY < vssY - 13.5, `vdd.left is a row above: ${vddY}`);

  const focuses = [
    ifaceSel("site", "vss:left"),
    ifaceSel("site", "vdd:left"),
    ifaceSel("site", "out"),
    ifaceSel("mating_end", "out:right"),
    ifaceSel("landmark", "mid"),
    ifaceSel("line_at", "mid"),
    ifaceSel("abutting_edge", "top"),
  ].map(makeSelectionFocus);
  const states = [];
  for (const focus of focuses) {
    states.push({ hover: focus, pinned: null });
    states.push({ hover: null, pinned: focus });
    // Another item hovered while this one is pinned.
    states.push({ hover: focuses[1], pinned: focus });
  }
  for (const { hover, pinned } of states) {
    view.hover = hover;
    view.pinned = pinned;
    draw();
    const name = `hover ${hover?.id ?? "-"}, pinned ${pinned?.id ?? "-"}`;
    // Compared as exact numbers: a label does not move by a part of a pixel.
    assert.deepStrictEqual(pills(), rest, `the labels' boxes under ${name}`);
    const now = texts.map(({ text, x, y }) => ({ text, x, y }));
    for (const label of restTexts) {
      assert.ok(
        now.some(
          (t) => t.text === label.text && t.x === label.x && t.y === label.y,
        ),
        `${label.text} is drawn where it was under ${name}`,
      );
    }
  }
});

test("Interface's pointer hovers labels alone: metal, lines and mating ends are hit by a click, and a label by both", () => {
  const { view, texts, at, draw, pills, hovers, pins } = twoColumnInterface();
  draw();
  const key = (hit) =>
    hit ? `${hit.sel.resourceKind} ${hit.sel.publicKey}` : null;
  const labels = pills();

  // What is drawn across the scene: no hover, and a click pins it.
  for (const [what, point, expected] of [
    ["vss.left's metal", at(350, 4500), "site vss:left"],
    ["vdd.left's metal", at(750, 500), "site vdd:left"],
    ["out's metal", at(6000, 1200), "site out"],
    ["out's mating end", at(8000, 1200), "mating_end out:right"],
    ["the landmark's line", at(6000, 3000), "landmark mid"],
    ["the abutting edge", [450, 50 - 4.5], "abutting_edge top"],
  ]) {
    assert.equal(key(hovers(...point)), null, `${what} is not hovered`);
    assert.equal(key(pins(...point)), expected, `a click on ${what}`);
  }
  for (const ht of view.hitTargets) {
    assert.equal(
      Boolean(ht.clickOnly),
      ht.hitType === "site-loops" || ht.hitType === "segment",
      `a ${ht.hitType || "box"} of ${ht.id} is click-only where it is metal or a line`,
    );
  }

  // Every label, at its middle and just inside each corner of its box, and
  // the `line_at` tick: hovered, and pinned by a click.
  for (const [name, [x0, y0, x1, y1]] of labels) {
    for (const [px, py] of [
      centre([x0, y0, x1, y1]),
      [x0 + 0.5, y0 + 0.5],
      [x1 - 0.5, y1 - 0.5],
    ]) {
      assert.equal(key(hovers(px, py)), name, `${name}'s label is hovered`);
      assert.equal(key(pins(px, py)), name, `${name}'s label is clicked`);
    }
  }
  assert.equal(key(hovers(...at(4000, 3000))), "line_at mid");
  assert.equal(key(pins(...at(4000, 3000))), "line_at mid");
  // The labels' boxes are the pills that are drawn: each holds its text.
  for (const [text, name] of [
    ["vss.left", "site vss:left"],
    ["vdd.left", "site vdd:left"],
    ["out", "site out"],
    ["abut", "abutting_edge top"],
    ["◇ mid", "landmark mid"],
    ["line_at 3000 nm", "line_at mid"],
  ]) {
    const drawn = texts.filter((t) => t.text === text);
    assert.equal(drawn.length, 1, `${text} is drawn once`);
    const [x0, y0, x1, y1] = labels.get(name);
    assert.equal(x1 - x0, text.length * 5 + 8, `${text}'s box is its pill's`);
    assert.equal(y1 - y0, 13.5);
    assert.deepEqual(
      [drawn[0].x, drawn[0].y],
      [(x0 + x1) / 2, (y0 + y1) / 2 + 0.3],
    );
  }

  // Under a hovered label the scene is the same to the pointer: the metal
  // beside it still hovers nothing, and the label holds.
  view.hover = hovers(...centre(labels.get("site vss:left")));
  draw();
  assert.equal(
    key(hovers(...centre(labels.get("site vss:left")))),
    "site vss:left",
  );
  assert.equal(key(hovers(...at(350, 4500))), null);
  // An abutting edge's label stays, dimmed, under another's focus.
  const abut = texts.find((t) => t.text === "abut");
  assert.equal(abut.alpha, 0.4);
  assert.equal(key(hovers(abut.x, abut.y)), "abutting_edge top");
});

test("Interface keeps every site's label under a focus, dimmed and hovered, in a block of more than twelve sites", () => {
  const names = Array.from(
    { length: 14 },
    (_, i) => `p${String(i).padStart(2, "0")}`,
  );
  const { view, texts, draw, pills, hovers } = interfaceView(
    names.map((name, i) => ({
      name,
      sites: [rectSite(name, name, [200 + i * 550, 0, 500 + i * 550, 5000])],
    })),
  );
  // The sites' labels in the order drawn, each with its opacity.
  const drawnLabels = () =>
    texts.filter((t) => names.includes(t.text)).map((t) => [t.text, t.alpha]);
  draw();
  const rest = pills();
  assert.equal(rest.size, 14);
  assert.deepEqual(
    drawnLabels(),
    names.map((name) => [name, 1]),
  );

  for (const pinned of [false, true]) {
    const focus = makeSelectionFocus(ifaceSel("site", "p05"));
    view.hover = pinned ? null : focus;
    view.pinned = pinned ? focus : null;
    draw();
    assert.deepStrictEqual(pills(), rest);
    // The unfocused labels dimmed, and the focused one drawn last, over them.
    assert.deepEqual(drawnLabels(), [
      ...names.filter((name) => name !== "p05").map((name) => [name, 0.45]),
      ["p05", 1],
    ]);
    for (const name of names) {
      const hit = hovers(...centre(rest.get(`site ${name}`)));
      assert.equal(hit?.sel.publicKey, name, `${name}'s label is hovered`);
    }
  }
});

// A view of an interface for the sidebar's lists: `ports` of the block's own,
// and `childPorts` of one placed child, `X1`. The block is checked, and its
// ports may be left open unless they say otherwise.
function sidebarView(ports, childPorts = [], fields = {}) {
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
      ports: ports.map((port) => ({
        canLeaveOpen: true,
        selectionKey: ifaceSel("port", port.name),
        status: "passed",
        policyRows: [],
        ...port,
      })),
      landmarks: [],
      ...fields,
    },
    childBoundaries:
      childPorts.length === 0
        ? []
        : [
            {
              instance: "X1",
              topCell: "inv",
              lOutline: [0, 0, 10, 10],
              pOutline: [0, 0, 500, 400],
              selectionKey: {
                occurrencePath: "X1",
                resourceKind: "instance",
                publicKey: "X1",
              },
              ports: childPorts.map((port) => ({
                parentNet: "x",
                parentNetIndex: 0,
                obligationStatus: "satisfied_locally",
                policyRows: [],
                ...port,
              })),
            },
          ],
  });
  return {
    mode: "interface",
    data,
    hover: null,
    pinned: null,
    focusedLayer: null,
  };
}

// A site of a port for the lists: on m3, with `key` as its name.
const listSite = (port, key, fields = {}) => ({
  key,
  displayName: key ? `${port}.${key}` : port,
  layer: "m3",
  selectionKey: ifaceSel("site", key ? `${port}:${key}` : port),
  status: "passed",
  ...fields,
});

// A feed policy row of a port for the lists.
const policyRow = (port, form, label, status, fields = {}) => ({
  selectionKey: ifaceSel("requirement", `${port}:${form}:0`),
  form,
  label,
  status,
  ...fields,
});

// A list's rows as text: depth, `+` for a parent, the kind's badge, the
// name, what stands beside it, and the status badge.
const listRows = (items) =>
  items
    .filter((it) => !it.sectionHeading)
    .map((it) =>
      [
        `${it.depth} ${it.isGroup ? "+" : "-"}`,
        it.badge && `[${it.badge}]`,
        it.mainText,
        it.subText && `(${it.subText})`,
        it.statusBadge && `<${it.statusBadge}>`,
      ]
        .filter(Boolean)
        .join(" "),
    );

test("a port's rows leave out what its own row says: a passing `implicit_sole` row, a policy row's badge that is its port's, and the count of the sites listed under it", () => {
  const forwarded = "covered_by_public_requirement";
  const view = sidebarView(
    [
      // One site named apart from its port, so the port stays a parent: its
      // `implicit_sole` row is left out.
      {
        name: "ibias",
        status: forwarded,
        sites: [listSite("ibias", "core")],
        policyRows: [
          policyRow("ibias", "implicit_sole", "sole site", forwarded),
        ],
      },
      // The same, failing: the row is listed, with its badge.
      {
        name: "bad",
        status: "violated",
        sites: [listSite("bad", "core", { status: "violated" })],
        policyRows: [
          policyRow("bad", "implicit_sole", "sole site", "violated"),
        ],
      },
      // The same, with unfed branches, and with a status that is not its
      // port's: listed.
      {
        name: "unfed",
        status: forwarded,
        sites: [listSite("unfed", "core")],
        policyRows: [
          policyRow("unfed", "implicit_sole", "sole site", forwarded, {
            counterexample: { unfedBranches: ["wing"] },
          }),
        ],
      },
      {
        name: "mixed",
        status: forwarded,
        sites: [listSite("mixed", "core")],
        policyRows: [
          policyRow("mixed", "implicit_sole", "sole site", "satisfied_locally"),
        ],
      },
      // Three sites and two policies: the row whose status is the port's has
      // no badge, and the one that differs keeps its own.
      {
        name: "vdd",
        status: forwarded,
        sites: ["left", "right", "second"].map((key) => listSite("vdd", key)),
        policyRows: [
          policyRow("vdd", "any_of", "one of left, right, second", forwarded),
          {
            ...policyRow(
              "vdd",
              "all_of",
              "left and right",
              "satisfied_locally",
            ),
            selectionKey: ifaceSel("requirement", "vdd:all_of:1"),
          },
        ],
      },
      // A failing port: the row that fails says so, and so does the one that
      // does not.
      {
        name: "vss",
        status: "violated",
        sites: ["left", "right"].map((key) => listSite("vss", key)),
        policyRows: [
          policyRow("vss", "any_of", "one of left, right", "violated"),
          {
            ...policyRow("vss", "all_sites", "all sites", "satisfied_locally"),
            selectionKey: ifaceSel("requirement", "vss:all_sites:1"),
          },
        ],
      },
    ],
    [
      {
        childPort: "in",
        selectionKey: {
          occurrencePath: "X1",
          resourceKind: "port",
          publicKey: "in",
        },
        sites: ["l", "r"].map((key) => ({
          key,
          displayName: `in.${key}`,
          layer: "m1",
          status: "satisfied_locally",
        })),
        policyRows: [
          { form: "any_of", label: "one of l, r", status: "satisfied_locally" },
          { form: "all_sites", label: "all sites", status: "violated" },
        ],
      },
      {
        childPort: "one",
        sites: [
          {
            key: "core",
            displayName: "one.core",
            layer: "m1",
            status: "passed",
          },
        ],
        policyRows: [
          {
            form: "implicit_sole",
            label: "sole site",
            status: "satisfied_locally",
          },
        ],
      },
    ],
  );
  assert.deepEqual(listRows(buildInterfacePortListItems(view, {})), [
    "0 + ibias <FWD>",
    "1 - [m3] site core",
    "0 + bad <FAIL>",
    "1 - [m3] site core <FAIL>",
    "1 - [sole] sole site <FAIL>",
    "0 + unfed <FWD>",
    "1 - [m3] site core",
    "1 - [sole] sole site (unfed: wing)",
    "0 + mixed <FWD>",
    "1 - [m3] site core",
    "1 - [sole] sole site <LOCAL>",
    "0 + vdd <FWD>",
    "1 - [m3] site left",
    "1 - [m3] site right",
    "1 - [m3] site second",
    "1 - [any_of] one of left, right, second",
    "1 - [all_of] left and right <LOCAL>",
    "0 + vss <FAIL>",
    "1 - [m3] site left",
    "1 - [m3] site right",
    "1 - [any_of] one of left, right <FAIL>",
    "1 - [all_sites] all sites <LOCAL>",
  ]);
  // Folded, a port says how many sites it has; unfolded, its rows say it.
  assert.deepEqual(
    listRows(
      buildInterfacePortListItems(view, {
        "port:vdd": true,
        "port:ibias": true,
      }),
    ).filter((row) => /ibias|vdd/.test(row)),
    ["0 + ibias <FWD>", "0 + vdd (3 sites) <FWD>"],
  );
  // The rows that the list leaves out are still selections of the scene.
  const hidden = ifaceSel("requirement", "ibias:implicit_sole:0");
  assert.ok(view.data.ifaceIndex.byId.has(selectionKeyId(hidden)));

  // A placed child's ports alike. A row that the list leaves out keeps its
  // place among its port's rows, which names the others.
  const child = (collapsed) =>
    listRows(buildInterfaceTabItems(view, collapsed)).slice(1);
  assert.deepEqual(child({}), [
    "1 + [PORT] in → x <LOCAL>",
    "2 - [m1] in.l",
    "2 - [m1] in.r",
    "2 - [any_of] one of l, r",
    "2 - [all_sites] all sites <FAIL>",
    "1 + [PORT] one → x <LOCAL>",
    "2 - [m1] one.core",
  ]);
  assert.deepEqual(child({ "child:X1:port:in": true }).slice(0, 2), [
    "1 + [PORT] in → x (2s) <LOCAL>",
    "1 + [PORT] one → x <LOCAL>",
  ]);
  assert.deepEqual(
    buildInterfaceTabItems(view, {})
      .filter((it) => it.sel?.resourceKind === "requirement")
      .map((it) => it.sel.publicKey),
    ["in:any_of:0", "in:all_sites:1"],
  );
});

test("a port with one plain site is one row with it, without a chevron; a port with more to say stays a parent", () => {
  const view = sidebarView(
    [
      // Contracted: one required site with no name of its own.
      {
        name: "out",
        status: "covered_by_public_requirement",
        sites: [
          listSite("out", "", {
            designated: { matingEnds: [{ continuable: false }] },
          }),
        ],
        policyRows: [
          policyRow(
            "out",
            "implicit_sole",
            "sole site",
            "covered_by_public_requirement",
          ),
        ],
      },
      {
        name: "clk",
        sites: [
          listSite("clk", "clk", {
            layer: "m1",
            designated: { matingEnds: [{ continuable: true }] },
            attachments: [{ cutCount: 2 }, { cutCount: 1 }],
          }),
        ],
      },
      // Parents: two sites, an optional site, a site with a name of its own,
      // a policy row that is listed, a port that must be bridged, unfed
      // branches, and a site that fails under a port that does not.
      {
        name: "two",
        sites: [listSite("two", "a"), listSite("two", "b")],
      },
      {
        name: "opt",
        sites: [listSite("opt", "", { optionalSite: true })],
      },
      { name: "named", sites: [listSite("named", "core")] },
      {
        name: "ruled",
        sites: [listSite("ruled", "")],
        policyRows: [
          policyRow("ruled", "all_sites", "all sites", "satisfied_locally"),
        ],
      },
      { name: "bridge", canLeaveOpen: false, sites: [listSite("bridge", "")] },
      {
        name: "branch",
        unfedInternalBranches: ["wing"],
        sites: [listSite("branch", "")],
      },
      {
        name: "siteFails",
        sites: [listSite("siteFails", "", { status: "violated" })],
      },
      // A port that fails with its site is one row, which says so.
      {
        name: "fails",
        status: "violated",
        sites: [listSite("fails", "", { status: "violated" })],
      },
    ],
    [
      {
        childPort: "a",
        sites: [
          {
            key: "",
            displayName: "a",
            layer: "m1",
            status: "satisfied_locally",
            attachments: [{ cutCount: 1 }],
          },
        ],
        policyRows: [
          {
            form: "implicit_sole",
            label: "sole site",
            status: "satisfied_locally",
          },
        ],
      },
      {
        childPort: "idle",
        sites: [
          {
            key: "idle",
            displayName: "idle",
            layer: "m3",
            status: "satisfied_locally",
            unoccupiedMetalPresent: true,
          },
        ],
      },
      {
        childPort: "pair",
        sites: ["l", "r"].map((key) => ({
          key,
          displayName: `pair.${key}`,
          layer: "m1",
          status: "satisfied_locally",
        })),
      },
      {
        childPort: "spare",
        sites: [
          {
            key: "",
            displayName: "spare",
            layer: "m1",
            status: "satisfied_locally",
            optionalSite: true,
          },
        ],
      },
    ],
  );
  const ports = buildInterfacePortListItems(view, {});
  assert.deepEqual(listRows(ports), [
    "0 - [m3] out (reaches) <FWD>",
    "0 - [m1] clk (cont · 3 cuts) <PASS>",
    "0 + two <PASS>",
    "1 - [m3] site a",
    "1 - [m3] site b",
    "0 + opt <PASS>",
    "1 - [m3] site opt (optional · extra) <OPT>",
    "0 + named <PASS>",
    "1 - [m3] site core",
    "0 + ruled <PASS>",
    "1 - [m3] site ruled",
    "1 - [all_sites] all sites <LOCAL>",
    "0 + [MUST BRIDGE] bridge <PASS>",
    "1 - [m3] site bridge",
    "0 + branch (1 unfed) <PASS>",
    "1 - [m3] site branch",
    "0 + siteFails <PASS>",
    "1 - [m3] site siteFails <FAIL>",
    "0 - [m3] fails <FAIL>",
  ]);
  // The one row is the port's, and stands for its site too.
  const out = ports[0];
  assert.deepEqual(out.sel, ifaceSel("port", "out"));
  assert.equal(out.groupKey, "");
  assert.deepEqual(out.altIds, [selectionKeyId(ifaceSel("site", "out"))]);
  assert.deepEqual(ports[2].altIds, [], "a parent stands for itself alone");
  assert.ok(
    ports.every((it) => it.tree),
    "every row keeps the chevron's column",
  );
  // A private cut's one row says so beside what its site says.
  const cut = sidebarView(
    [
      {
        name: "out",
        sites: [listSite("out", "", { incidentalEdgeSides: ["left"] })],
      },
    ],
    [],
    { isPrivateSubcell: true },
  );
  assert.deepEqual(listRows(buildInterfacePortListItems(cut, {})), [
    "0 - [m3] out (private cut · incidental) <PASS>",
  ]);

  // A placed child's ports alike: the site's layer stands where `PORT` did.
  const iface = buildInterfaceTabItems(view, {});
  assert.deepEqual(listRows(iface).slice(1), [
    "1 - [m1] a → x (1 att) <LOCAL>",
    "1 - [m3] idle → x (unoccupied) <LOCAL>",
    "1 + [PORT] pair → x <LOCAL>",
    "2 - [m1] pair.l",
    "2 - [m1] pair.r",
    "1 + [PORT] spare → x <LOCAL>",
    "2 - [m1] spare (opt) <OPT>",
  ]);
  const a = iface.find((it) => it.mainText === "a → x");
  assert.equal(a.sel.resourceKind, "port");
  assert.deepEqual(a.altIds, [
    selectionKeyId({
      occurrencePath: "X1",
      resourceKind: "site",
      publicKey: "a",
    }),
  ]);
  // The site that the row stands for is the one that the scene indexes.
  assert.ok(view.data.ifaceIndex.byId.has(a.altIds[0]));
});

test("a clean interface carries no mark of a pass: no badge on a passing row, no row for a passing internal check, and no verdict on the canvas or in the idle inspector", () => {
  const landmark = (name, status, tick) => ({
    name,
    axis: "horizontal",
    coordinateNm: 200,
    line: [0, 200, 1000, 200],
    selectionKey: ifaceSel("landmark", name),
    inspector: { status },
    publishedPosition: tick
      ? {
          selectionKey: ifaceSel("line_at", name),
          requestedNm: 200,
          actualNm: 200,
          status,
        }
      : null,
  });
  const scene = (failing) => {
    const status = failing ? "violated" : "passed";
    return {
      passed: !failing,
      hasGeometry: true,
      outline: [0, 0, 8000, 5000],
      landmarks: [landmark("mid", status, true), landmark("plain", status)],
      abuttingEdges: [
        {
          selectionKey: ifaceSel("abutting_edge", "top"),
          edge: "top",
          line: [0, 5000, 8000, 5000],
          status,
        },
      ],
      guarantees: [
        {
          selectionKey: ifaceSel("guarantee", "g0"),
          kind: "reaches",
          label: "out reaches right",
          status,
        },
        {
          selectionKey: ifaceSel("guarantee", "g1"),
          kind: "reaches",
          label: "in reaches left",
          status: "unchecked",
        },
      ],
      internalChecks: [
        { key: "int:a", net: "a", status: "satisfied_locally" },
        { key: "int:b", net: "b", status: failing ? "violated" : "passed" },
        { key: "int:c", net: "c", status: "open_obligation" },
        {
          key: "int:d",
          net: "d",
          status: "satisfied_locally",
          counterexample: failing ? { description: "d is open" } : null,
        },
      ],
    };
  };
  const rowsOf = (view) => {
    const out = [];
    for (const it of buildInterfaceTabItems(view, {})) {
      out.push(
        it.sectionHeading
          ? `# ${it.mainText}`
          : [
              it.mainText,
              it.subText && `(${it.subText})`,
              it.statusBadge && `<${it.statusBadge}>`,
            ]
              .filter(Boolean)
              .join(" "),
      );
    }
    return out;
  };

  const clean = sidebarView([], [], scene(false));
  assert.deepEqual(rowsOf(clean), [
    "# Landmarks",
    "mid (line_at 200 nm)",
    "plain (200 nm)",
    "# Abutting edges",
    "top edge",
    "# Guarantees",
    "out reaches right",
    "in reaches left <UNCK>",
    "# Internal net checks",
    "c (0 att) <OPEN>",
  ]);
  const failing = sidebarView([], [], scene(true));
  assert.deepEqual(rowsOf(failing), [
    "# Landmarks",
    "mid (line_at 200 nm) <FAIL>",
    "plain (200 nm)",
    "# Abutting edges",
    "top edge (violated) <FAIL>",
    "# Guarantees",
    "out reaches right <FAIL>",
    "in reaches left <UNCK>",
    "# Internal net checks",
    "b (0 att) <FAIL>",
    "c (0 att) <OPEN>",
    "d (counterexample) <LOCAL>",
  ]);
  // Where every internal check passes the section is not listed, and the
  // checks are still selections of the scene.
  const quiet = sidebarView([], [], {
    internalChecks: [
      { key: "int:a", net: "a", status: "satisfied_locally" },
      { key: "int:b", net: "b", status: "passed" },
    ],
  });
  assert.deepEqual(rowsOf(quiet), []);
  assert.ok(
    quiet.data.ifaceIndex.byId.has(
      selectionKeyId(ifaceSel("internal_check", "int:a")),
    ),
  );

  // The verdict: on the canvas and in the idle inspector where it is a
  // failure or a missing check, and nowhere where it is a pass.
  for (const [fields, badge, tag] of [
    [{ checked: true, passed: true }, null, null],
    [{ checked: true, passed: false }, "CONTRACT: FAIL", "status: violated"],
    [
      { checked: false, passed: false },
      "CONTRACT: UNCHECKED",
      "status: unchecked",
    ],
  ]) {
    const { view, texts, draw } = interfaceView([], fields);
    draw();
    assert.deepEqual(
      texts.map((t) => t.text).filter((text) => text.startsWith("CONTRACT")),
      badge ? [badge] : [],
      `the canvas's badge for ${JSON.stringify(fields)}`,
    );
    assert.deepEqual(
      buildInspectorModel(view).tags.filter((t) => t.startsWith("status")),
      tag ? [tag] : [],
      `the idle inspector's tag for ${JSON.stringify(fields)}`,
    );
  }
});

test("Mask, Proportional and Interface share one zoom limit, so a zoom of 128 times the fit carries among them", () => {
  const view = {
    canvas: { width: 1000, height: 600 },
    ratio: 1,
    animating: false,
    mode: "mask",
    modeT: 1,
    fitScale: 0,
    data: {
      hasLogical: true,
      hasProp: true,
      hasInterface: true,
      unit: 1e-3,
      lExtent: [-120, -20, 120, 120],
      pExtent: [-4000, -1000, 4000, 4000],
      mask: { unit: 1e-3, extent: [-3000, 0, 3000, 3000] },
      colHeaders: [],
      trackHeaders: [],
      rowHeaders: [],
      frames: [],
    },
  };
  // The fit of `mode` at rest, and the most that it zooms to.
  const limits = (mode, modeT = mode === "logical" ? 0 : 1) => {
    view.mode = mode;
    view.modeT = modeT;
    view.fitScale = fitMetrics(view).scale;
    return { fit: view.fitScale, max: maxScaleFor(view) };
  };
  const mask = limits("mask");
  assert.equal(mask.max, maxPhysicalScale(view));
  assert.ok(mask.max >= 128 * mask.fit, `${mask.max} of fit ${mask.fit}`);
  for (const mode of ["prop", "interface"]) {
    assert.deepEqual(limits(mode), mask, mode);
    // What a switch into the mode keeps of a zoom of 128 times the fit.
    const zoomed = 128 * mask.fit;
    assert.equal(
      Math.max(view.fitScale, Math.min(maxScaleFor(view), zoomed)),
      zoomed,
      mode,
    );
  }

  // Logical keeps its own multiple of its fit, and a morph passes from the
  // one limit to the other without a step.
  const logical = limits("logical");
  assert.equal(logical.max, 64 * logical.fit);
  const near = (a, b) => Math.abs(a / b - 1) < 0.05;
  const leaving = limits("prop", 1e-3);
  assert.ok(near(leaving.max / leaving.fit, 64), "a morph starts at Logical's");
  const arriving = limits("prop", 1 - 1e-3);
  assert.ok(near(arriving.max, mask.max), "and ends at the physical limit");
  const midway = limits("prop", 0.5);
  assert.ok(midway.max > 64 * midway.fit && midway.max < mask.max);

  // An Interface that frames itself alone has no frame to share a limit with.
  view.data = { ...view.data, hasProp: false, mask: null };
  const own = limits("interface");
  assert.equal(own.max, 64 * own.fit);
});

test("a frame resolves a focus once, however many shapes ask what it lights", () => {
  const rawScene = () => ({
    title: "block",
    pdk: "demo",
    hasInterface: true,
    hasLogical: true,
    hasProp: true,
    nets: [
      { name: "vdd", role: "PWR", dir: "", edge: "top", color: "#f59e0b" },
      { name: "out", role: "SIG", dir: "OUT", edge: "right", color: "#38bdf8" },
    ],
    layers: [
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [0], 0],
    ],
    layerIndices: { m1: [0] },
    // Six hundred shapes of the block's own, half of them on `vdd`.
    morph: Array.from({ length: 600 }, (_, i) => [
      0,
      i,
      0,
      i + 1,
      1,
      i * 10,
      0,
      i * 10 + 10,
      100,
      i % 2,
      null,
      null,
      i,
    ]),
    interface: {
      topCell: "block",
      checked: true,
      passed: true,
      hasGeometry: true,
      outline: [0, 0, 8000, 5000],
      landmarks: [],
      ports: [
        {
          name: "vdd",
          selectionKey: ifaceSel("port", "vdd"),
          status: "passed",
          sites: [rectSite("vdd", "vdd", [0, 0, 6000, 100])],
        },
        {
          name: "out",
          selectionKey: ifaceSel("port", "out"),
          status: "passed",
          sites: [rectSite("out", "out", [0, 0, 6000, 100])],
        },
      ],
    },
  });
  // The scene, counting each pass over its shapes.
  const countingScene = () => {
    const data = decode(rawScene());
    const shapes = data.morph;
    const counter = { scans: 0 };
    data.morph = {
      [Symbol.iterator]: () => {
        counter.scans += 1;
        return shapes[Symbol.iterator]();
      },
    };
    return { data, shapes, counter };
  };
  const { data, shapes, counter } = countingScene();
  const relations = (focus, scene = data) =>
    shapes.map((item) => shapeRelation(item, focus, scene));

  // A pinned port: resolving it scans the scene's shapes for its site's
  // backing metal.
  const vdd = makeSelectionFocus(ifaceSel("port", "vdd"));
  const lit = relations(vdd);
  assert.equal(counter.scans, 1, "one pass for six hundred shapes");
  assert.equal(lit.filter((rel) => rel === "hi").length, 300);
  assert.equal(
    resolveSelectionFocus(vdd, data),
    resolveSelectionFocus(vdd, data),
  );
  relations(vdd);
  assert.equal(counter.scans, 1, "nor another on the next frame");

  // Another focus, the same focus in another scene, and a focus changed to
  // name something else are each resolved anew.
  const out = makeSelectionFocus(ifaceSel("port", "out"));
  assert.deepEqual(resolveSelectionFocus(out, data).netIndices, [1]);
  assert.equal(counter.scans, 2);
  const other = countingScene();
  relations(vdd, other.data);
  assert.equal(other.counter.scans, 1);
  relations(vdd);
  assert.equal(counter.scans, 3, "back in the first scene");
  vdd.sel = out.sel;
  assert.deepEqual(resolveSelectionFocus(vdd, data).netIndices, [1]);
  assert.equal(counter.scans, 4);
});

test("a child site's cavity is no part of its target at any step of the morph to Proportional", () => {
  // An inverted U of 1000 by 1000: two arms of 200 and a bar of 200 across
  // their tops, about a cavity that is open below.
  const arms = [
    [0, 0, 200, 1000],
    [800, 0, 1000, 1000],
    [0, 800, 1000, 1000],
  ];
  const siteSel = {
    occurrencePath: "XP",
    resourceKind: "site",
    publicKey: "top:u",
  };
  const data = decode({
    title: "block",
    pdk: "demo",
    hasLogical: true,
    hasProp: true,
    lExtent: [0, 0, 100, 100],
    pExtent: [0, 0, 1000, 1000],
    layers: [
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [0], 0],
    ],
    layerIndices: { m1: [0] },
    childBoundaries: [
      {
        instance: "XP",
        topCell: "pair",
        lOutline: [0, 0, 100, 100],
        pOutline: [0, 0, 1000, 1000],
        selectionKey: {
          occurrencePath: "XP",
          resourceKind: "instance",
          publicKey: "XP",
        },
        ports: [
          {
            childPort: "top",
            parentNet: "x",
            parentNetIndex: 0,
            selectionKey: {
              occurrencePath: "XP",
              resourceKind: "port",
              publicKey: "top",
            },
            sites: [
              {
                key: "u",
                displayName: "top.u",
                layer: "m1",
                selectionKey: siteSel,
                pLoops: [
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
                ],
                pHitRects: arms,
                pBounds: [0, 0, 1000, 1000],
                lBox: [20, 30, 70, 50],
                status: "satisfied_locally",
              },
            ],
          },
        ],
      },
    ],
  });
  const view = {
    mode: "prop",
    modeT: 1,
    animating: false,
    canvas: { width: 1000, height: 600 },
    context: recordingContext().context,
    data,
    ratio: 1,
    scale: 4,
    x: 10,
    y: 5000,
    hover: null,
    pinned: null,
    focusedLayer: null,
    hitTargets: [],
  };
  const site = data.childBoundaries[0].ports[0].sites[0];
  // What a click hits at the place that the site's own point (sx, sy), given
  // in Proportional, is carried to at `modeT`.
  const clickAt = (modeT, sx, sy) => {
    view.modeT = modeT;
    view.hitTargets = [];
    childSiteMetal(view, null).layer(0);
    const lerp = (a, b) => a + (b - a) * modeT;
    const box = site.lBox.map((l, i) => lerp(l, site._pBounds[i]));
    const wx = box[0] + (sx / 1000) * (box[2] - box[0]);
    const wy = box[1] + (sy / 1000) * (box[3] - box[1]);
    return hitTest(view, ...worldToDevice(view, wx, wy));
  };
  for (const modeT of [0.05, 0.5, 1]) {
    assert.equal(clickAt(modeT, 500, 400), null, `cavity at ${modeT}`);
    assert.equal(clickAt(modeT, 500, 0), null, `cavity mouth at ${modeT}`);
    for (const [sx, sy] of [
      [100, 400],
      [900, 400],
      [500, 900],
    ]) {
      assert.deepEqual(
        clickAt(modeT, sx, sy)?.sel,
        siteSel,
        `metal (${sx}, ${sy}) at ${modeT}`,
      );
    }
    assert.equal(clickAt(modeT, 1100, 400), null, `beside it at ${modeT}`);
  }
  // In Logical the site is drawn as its solved box, all of which is metal.
  assert.deepEqual(clickAt(0, 500, 400)?.sel, siteSel);
});

test("an attachment cut's named layer alone decides whether it shows", () => {
  const CUT = [100, 200, 270, 370];
  const layer = (gds, name, index) => [
    gds,
    20,
    name,
    "#14b8a6",
    "#5eead4",
    1,
    null,
    1,
    "",
    0,
    0,
    null,
    [index],
    index,
  ];
  // A stacked via's `via1` and `via2` cuts at one place.
  const data = decode({
    title: "t",
    pdk: "demo",
    layers: [layer(70, "m3", 0), layer(68, "via1", 1), layer(69, "via2", 2)],
    layerIndices: { m3: [0], via1: [1], via2: [2] },
    morph: [
      [1, 0, 0, 4, 4, ...CUT, 0, null, null, 100],
      [2, 0, 0, 4, 4, ...CUT, 0, null, null, 101],
    ],
  });
  const named = {
    layer: "m3",
    cutCount: 1,
    cutRects: [CUT],
    cutLayers: ["via2"],
  };
  const unnamed = { layer: "m3", cutCount: 1, cutRects: [CUT] };
  assert.equal(isAttachmentCutVisible(data, named, CUT, 0), true);

  // `via2` hidden: the cut is hidden, though `via1` shows a cut at its place.
  data.layers[2].visible = false;
  assert.equal(data.layers[1].visible, true);
  assert.equal(isAttachmentCutVisible(data, named, CUT, 0), false);
  assert.equal(anyAttachmentCutVisible(data, named), false);
  // A cut with no named layer still goes by the cut shapes at its place.
  assert.equal(isAttachmentCutVisible(data, unnamed, CUT, 0), true);

  // `via1` hidden instead: the `via2` cut shows.
  data.layers[2].visible = true;
  data.layers[1].visible = false;
  assert.equal(isAttachmentCutVisible(data, named, CUT, 0), true);

  // A named layer that the palette does not hold is not `via1` either.
  const lower = decode({
    title: "t",
    pdk: "demo",
    layers: [layer(70, "m3", 0), layer(68, "via1", 1)],
    layerIndices: { m3: [0], via1: [1] },
    morph: [[1, 0, 0, 4, 4, ...CUT, 0, null, null, 100]],
  });
  lower.layers[1].visible = false;
  assert.equal(isAttachmentCutVisible(lower, named, CUT, 0), true);
  assert.equal(isAttachmentCutVisible(lower, unnamed, CUT, 0), false);
});

test("a cut layer that only an attachment's cut is on is in use", () => {
  const CUT = [100, 200, 270, 370];
  const layer = (gds, name, index) => [
    gds,
    20,
    name,
    "#14b8a6",
    "#5eead4",
    1,
    null,
    1,
    "",
    0,
    0,
    null,
    [index],
    index,
  ];
  const layers = [layer(70, "m3", 0), layer(69, "via2", 1)];
  const layerIndices = { m3: [0], via2: [1] };
  const landing = (cutLayers) => ({
    kind: "via",
    layer: "m3",
    parentNet: "vdd",
    cutCount: 1,
    cutRects: [CUT],
    ...(cutLayers ? { cutLayers } : {}),
  });
  // `via2` has no shape of its own in the scene: an attachment's cut alone
  // is on it. Each of the places that holds attachments names it in turn.
  const childBoundary = (attachment) => [
    {
      instance: "X1",
      ports: [
        {
          childPort: "vdd",
          sites: [{ key: "", layer: "m3", attachments: [attachment] }],
        },
      ],
    },
  ];
  const holders = {
    "a placed child's site": (attachment) => ({
      childBoundaries: childBoundary(attachment),
    }),
    "the block's own site": (attachment) => ({
      interface: {
        hasGeometry: true,
        ports: [
          {
            name: "vdd",
            sites: [{ key: "", layer: "m3", attachments: [attachment] }],
          },
        ],
      },
    }),
    "a policy row": (attachment) => ({
      interface: {
        hasGeometry: true,
        ports: [
          {
            name: "vdd",
            sites: [{ key: "", layer: "m3" }],
            policyRows: [{ attachments: [attachment] }],
          },
        ],
      },
    }),
    "an internal check": (attachment) => ({
      interface: {
        hasGeometry: true,
        ports: [],
        internalChecks: [{ net: "vdd", attachments: [attachment] }],
      },
    }),
  };
  for (const [where, hold] of Object.entries(holders)) {
    const scene = (attachment) =>
      decode({
        title: "t",
        pdk: "demo",
        layers,
        layerIndices,
        ...hold(attachment),
      });
    const named = scene(landing(["via2"]));
    assert.equal(named.layers[1].name, "via2");
    assert.equal(named.layers[1].empty, false, `${where}: via2 is in use`);
    assert.equal(named.layers[1].visible, true, `${where}: via2 stays shown`);
    assert.equal(named.layers[0].empty, false, `${where}: m3 is in use`);
    // The cut shows by its named layer, which the palette now offers.
    assert.equal(
      isAttachmentCutVisible(named, landing(["via2"]), CUT, 0),
      true,
      where,
    );

    // An attachment that names no layer for its cut leaves `via2` empty.
    const unnamed = scene(landing(null));
    assert.equal(unnamed.layers[1].empty, true, `${where}: no cut names via2`);
    assert.equal(unnamed.layers[1].visible, false, where);
    assert.equal(unnamed.layers[0].empty, false, where);
  }

  // One layer named for all of an attachment's cuts (`cutLayer`) is in use too.
  const single = decode({
    title: "t",
    pdk: "demo",
    layers,
    layerIndices,
    childBoundaries: childBoundary({ ...landing(null), cutLayer: "via2" }),
  });
  assert.equal(single.layers[1].empty, false);
  assert.equal(single.layers[1].visible, true);
});

// A parent of comparator XC, whose outputs it swaps: the parent's net `outp`
// is XC's port `outn`, and its `outn` is XC's `outp`. Both nets are the
// parent's ports, each with two policy rows, and `diagnostics` are the
// report's.
function swappedPairScene(diagnostics, childPorts = {}) {
  const sel = (occurrencePath, resourceKind, publicKey) => ({
    occurrencePath,
    resourceKind,
    publicKey,
  });
  const rootPort = (name, x0) => ({
    name,
    selectionKey: sel("", "port", name),
    status: "passed",
    sites: [rectSite(name, name, [x0, 900, x0 + 200, 1000])],
    policyRows: ["any_of", "all_of"].map((form, i) => ({
      selectionKey: sel("", "requirement", `${name}:${form}:${i}`),
      form,
      label: form,
      siteKeys: [""],
      status: "passed",
    })),
  });
  const childPort = (childPort, parentNet, parentNetIndex, x0) => ({
    childPort,
    parentNet,
    parentNetIndex,
    selectionKey: sel("XC", "port", childPort),
    obligationStatus: "satisfied_locally",
    sites: [
      {
        key: "",
        displayName: childPort,
        layer: "m1",
        selectionKey: sel("XC", "site", childPort),
        pLoops: [
          [
            [x0, 800],
            [x0 + 200, 800],
            [x0 + 200, 900],
            [x0, 900],
          ],
        ],
        lBox: [x0 / 100, 8, x0 / 100 + 2, 9],
        status: "satisfied_locally",
      },
    ],
    policyRows: [],
    ...(childPorts[childPort] || {}),
  });
  return decode({
    title: "pair",
    pdk: "demo",
    hasInterface: true,
    hasLogical: true,
    hasProp: true,
    layers: [
      [68, 20, "m1", "#3b82f6", "#7cb2ff", 1, null, 1, "", 0, 0, null, [0], 0],
    ],
    layerIndices: { m1: [0] },
    nets: [
      { name: "outp", role: "SIG", dir: "OUT", edge: "top", color: "#38bdf8" },
      { name: "outn", role: "SIG", dir: "OUT", edge: "top", color: "#f59e0b" },
    ],
    interface: {
      topCell: "pair",
      checked: true,
      passed: false,
      hasGeometry: true,
      outline: [0, 0, 1000, 1000],
      landmarks: [],
      ports: [rootPort("outp", 100), rootPort("outn", 700)],
      diagnostics,
    },
    childBoundaries: [
      {
        instance: "XC",
        topCell: "cmp",
        lOutline: [0, 0, 10, 9],
        pOutline: [0, 0, 1000, 900],
        selectionKey: sel("XC", "instance", "XC"),
        ports: [
          childPort("outp", "outn", 1, 100),
          childPort("outn", "outp", 0, 700),
        ],
      },
    ],
  });
}

test("a diagnostic of a choice on a parent net selects the child port bound to the net, not the one that carries its name", () => {
  const id = (occurrencePath, resourceKind, publicKey) =>
    selectionKeyId({ occurrencePath, resourceKind, publicKey });
  const diagnostic = (key, rule, fields = {}) => ({
    key,
    rule,
    status: "violated",
    message: "XC.outn requires connection: unfed",
    declaringLocation: "cmp.stk:4",
    usingLocation: "pair.stk:9",
    occurrencePath: "XC",
    port: "outp",
    siteKey: "",
    ...fields,
  });
  // The checker names the parent's net in `port` and counts the net's
  // internal choices in the key: here the second choice on `outp`.
  const cases = [
    diagnostic("external_wiring:coverage:outp:1", "connect_coverage"),
    diagnostic(
      "external_wiring:internal_choice:outp:1",
      "internal_net_connectivity",
    ),
    // Without `port`, the key alone names the net.
    diagnostic("external_wiring:coverage:outp:1", "connect_coverage", {
      port: "",
    }),
  ];
  for (const diag of cases) {
    const where = `${diag.key}, port ${JSON.stringify(diag.port)}`;
    const data = swappedPairScene([diag]);
    const res = resolveSelectionFocus(
      makeSelectionFocus({
        occurrencePath: "XC",
        resourceKind: "diagnostic",
        publicKey: `${diag.key}:0`,
      }),
      data,
    );
    assert.equal(res.active, true, where);
    // XC.outn and its site, on the parent's `outp`.
    assert.ok(res.selIds.has(id("XC", "port", "outn")), where);
    assert.ok(res.selIds.has(id("XC", "site", "outn")), where);
    assert.deepEqual(res.netIndices, [0], where);
    assert.equal(res.childSiteLoops.length, 1, where);
    // The ring is decoded flat: its first corner is XC.outn's site's.
    assert.deepEqual(res.childSiteLoops[0].slice(0, 2), [700, 800], where);
    // Never XC.outp, which is on the parent's `outn`.
    assert.equal(res.selIds.has(id("XC", "port", "outp")), false, where);
    assert.equal(res.selIds.has(id("XC", "site", "outp")), false, where);
    // The choice's count is no index of the parent port's policy rows.
    for (const net of ["outp", "outn"]) {
      for (const [i, form] of ["any_of", "all_of"].entries()) {
        assert.equal(
          res.selIds.has(id("", "requirement", `${net}:${form}:${i}`)),
          false,
          `${where}: ${net}'s ${form} row`,
        );
      }
    }
    assert.equal(res.activePortIndex, null, where);
  }
});

test("a diagnostic of a choice names its child port by its site and its unfed branch where two are bound to one net", () => {
  const id = (occurrencePath, resourceKind, publicKey) =>
    selectionKeyId({ occurrencePath, resourceKind, publicKey });
  const sel = (resourceKind, publicKey) => ({
    occurrencePath: "XC",
    resourceKind,
    publicKey,
  });
  const site = (port, key) => ({
    key,
    displayName: `${port}.${key}`,
    layer: "m1",
    selectionKey: sel("site", `${port}:${key}`),
    lBox: [1, 1, 2, 9],
    status: "satisfied_locally",
  });
  const diag = (fields) => ({
    key: "external_wiring:coverage:outp:0",
    rule: "connect_coverage",
    status: "violated",
    message: "unfed",
    occurrencePath: "XC",
    port: "outp",
    siteKey: "",
    ...fields,
  });
  const resolve = (data) =>
    resolveSelectionFocus(
      makeSelectionFocus({
        occurrencePath: "XC",
        resourceKind: "diagnostic",
        publicKey: "external_wiring:coverage:outp:0:0",
      }),
      data,
    );

  // Both of XC's outputs are on the parent's `outp`. The diagnostic's site
  // is `outn`'s alone.
  const bySite = resolve(
    swappedPairScene([diag({ siteKey: "tap" })], {
      outp: { parentNet: "outp", parentNetIndex: 0 },
      outn: { sites: [site("outn", "tap")] },
    }),
  );
  assert.ok(bySite.selIds.has(id("XC", "site", "outn:tap")));
  assert.equal(bySite.selIds.has(id("XC", "port", "outp")), false);
  assert.equal(bySite.selIds.has(id("XC", "site", "outp")), false);
  assert.deepEqual(bySite.netIndices, [0]);

  // Without a site, the failure is the port's that the parent leaves a
  // branch of unfed.
  const byBranch = resolve(
    swappedPairScene([diag({})], {
      outp: { parentNet: "outp", parentNetIndex: 0 },
      outn: {
        obligationStatus: "violated",
        policyRows: [
          {
            selectionKey: sel("requirement", "outn:implicit_sole:"),
            form: "implicit_sole",
            label: "sole site",
            siteKeys: [""],
            status: "violated",
            counterexample: {
              description: "unfed",
              connectedSites: [],
              unfedBranches: ["XC.outn"],
            },
          },
        ],
      },
    }),
  );
  assert.ok(byBranch.selIds.has(id("XC", "port", "outn")));
  assert.equal(byBranch.selIds.has(id("XC", "port", "outp")), false);
  assert.deepEqual(byBranch.netIndices, [0]);
});
