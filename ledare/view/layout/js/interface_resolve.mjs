// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// What a focus lights in every mode: the resolution of a selection, port,
// port group, net, device or diagnostic into the sites, boxes, lines, nets and
// devices that the renderers highlight, and the bounds that a reveal frames.

import {
  classifyRectOrSeam,
  layerIndicesForName,
  loopsWorldBounds,
  rectsTouchOrOverlap,
} from "./interface_geom.mjs";
import {
  childPortNetIndex,
  focusToSelectionIdentity,
  selectionKeyId,
} from "./interface_model.mjs";

// Expands an optional `[x0, y0, x1, y1]` world bounding box to include `box`.
function expandBoundsBox(acc, box) {
  if (!Array.isArray(box) || box.length < 4) return acc;
  const x0 = Math.min(box[0], box[2]);
  const y0 = Math.min(box[1], box[3]);
  const x1 = Math.max(box[0], box[2]);
  const y1 = Math.max(box[1], box[3]);
  if (
    !Number.isFinite(x0) ||
    !Number.isFinite(y0) ||
    !Number.isFinite(x1) ||
    !Number.isFinite(y1)
  ) {
    return acc;
  }
  if (!acc) return [x0, y0, x1, y1];
  return [
    Math.min(acc[0], x0),
    Math.min(acc[1], y0),
    Math.max(acc[2], x1),
    Math.max(acc[3], y1),
  ];
}

// Whether `pt` is a world point `[x, y]` that can be drawn.
function isFinitePoint(pt) {
  return (
    Array.isArray(pt) &&
    pt.length >= 2 &&
    Number.isFinite(pt[0]) &&
    Number.isFinite(pt[1])
  );
}

function expandBoundsPoint(acc, pt) {
  if (!isFinitePoint(pt)) return acc;
  return expandBoundsBox(acc, [pt[0], pt[1], pt[0], pt[1]]);
}

// The middle of a segment or a box `[x0, y0, x1, y1]`.
function middleOf(box) {
  return [(box[0] + box[2]) * 0.5, (box[1] + box[3]) * 0.5];
}

// The parent's net that a diagnostic of one internal choice names, or null
// for any other diagnostic. The wiring check's entries of a choice
// (`external_wiring:coverage:<net>:<i>` on an exported net,
// `external_wiring:internal_choice:<net>:<i>` on an internal one) name the
// net in `port` and the choice's child in `occurrencePath`. `<i>` counts the
// net's internal choices: it is no index of a port's policy rows.
function choiceDiagnosticNet(diag) {
  const key = String(diag.key || "");
  for (const prefix of [
    "external_wiring:coverage:",
    "external_wiring:internal_choice:",
  ]) {
    if (!key.startsWith(prefix)) continue;
    if (diag.port) return diag.port;
    const rest = key.slice(prefix.length);
    const sep = rest.lastIndexOf(":");
    return sep > 0 && /^\d+$/.test(rest.slice(sep + 1))
      ? rest.slice(0, sep)
      : rest;
  }
  return null;
}

// What a diagnostic of one internal choice on the parent's net `net` selects
// at placed child `cb`: the child's ports that the parent binds to the net,
// whatever they are called (`parent outp -> XC.outn`), and never a port that
// only carries the net's name. Of several such ports, those with a site of
// the diagnostic's key, and of several still, under a failure, those that
// the parent leaves a branch of unfed. A port's site of the diagnostic's key
// stands for the port.
function choiceDiagnosticChildTargets(diag, net, cb, index) {
  const inst = cb.instance || "";
  let ports = (cb.ports || []).filter((cp) => cp.parentNet === net);
  const narrow = (keep) => {
    const kept = ports.filter(keep);
    if (kept.length > 0) ports = kept;
  };
  const siteOf = (cp) =>
    diag.siteKey
      ? (cp.sites || []).find((site) => site.key === diag.siteKey) || null
      : null;
  if (diag.siteKey) narrow((cp) => siteOf(cp) !== null);
  if (ports.length > 1 && diag.status === "violated") {
    const leavesUnfed = (cp) => {
      const own = `${inst}.${cp.childPort}`;
      return (cp.policyRows || []).some((row) =>
        (row.counterexample?.unfedBranches || []).some(
          (branch) => branch === own || branch.startsWith(`${own}:`),
        ),
      );
    };
    narrow(leavesUnfed);
    narrow((cp) => cp.obligationStatus === "violated");
  }
  const targets = [];
  for (const cp of ports) {
    const site = siteOf(cp);
    const sel = site
      ? site.selectionKey || {
          occurrencePath: inst,
          resourceKind: "site",
          publicKey: `${cp.childPort}:${site.key}`,
        }
      : cp.selectionKey || {
          occurrencePath: inst,
          resourceKind: "port",
          publicKey: cp.childPort,
        };
    const entry = index.byId.get(selectionKeyId(sel));
    if (entry) targets.push(entry);
  }
  return targets;
}

// Resolves a report diagnostic through its check key (`guarantee:line_at:...`,
// `guarantee:mating_offer:...`, `guarantee:abutment:...`, `external_wiring:...`,
// policy requirement keys, child site keys) and/or explicit port/site fields
// into matching entries in `data.ifaceIndex`.
function resolveDiagnosticTargets(diag, data) {
  const index = data?.ifaceIndex;
  if (!diag || !index) return [];
  const iface = data.interface;
  const occ = diag.occurrencePath || iface?.occurrencePath || "";
  const occCandidates = occ ? [occ, ""] : [""];
  const key = String(diag.key || "");
  const targets = [];
  const addTarget = (e) => {
    if (e && !targets.includes(e)) targets.push(e);
  };
  const lookup = (o, resourceKind, publicKey) => {
    if (!publicKey) return null;
    return (
      index.byId.get(
        selectionKeyId({ occurrencePath: o, resourceKind, publicKey }),
      ) || null
    );
  };

  // 1. Direct check-key resolution across known resource kinds.
  if (key) {
    const directKinds = [
      "guarantee",
      "internal_check",
      "requirement",
      "landmark",
      "site",
      "port",
      "port_group",
      "continued_route",
    ];
    for (const o of occCandidates) {
      for (const rk of directKinds) {
        addTarget(lookup(o, rk, key));
      }
    }

    // Structured check-key prefixes emitted by the physical interface checker.
    if (key.startsWith("guarantee:line_at:")) {
      const lmName = key.slice("guarantee:line_at:".length);
      for (const o of occCandidates) {
        addTarget(lookup(o, "landmark", lmName));
      }
    } else if (key.startsWith("guarantee:mating_offer:")) {
      const rest = key.slice("guarantee:mating_offer:".length);
      const parts = rest.split(":");
      if (parts.length >= 2) {
        const pname = parts[0];
        const siteKey = parts.length >= 3 ? parts[1] : "";
        const sitePub = siteKey ? `${pname}:${siteKey}` : pname;
        for (const o of occCandidates) {
          addTarget(lookup(o, "site", sitePub));
        }
      }
    } else if (key.startsWith("external_wiring:open_pin:")) {
      const rest = key.slice("external_wiring:open_pin:".length);
      const sep = rest.indexOf(":");
      if (sep > 0) {
        const inst = rest.slice(0, sep);
        const childPort = rest.slice(sep + 1);
        addTarget(lookup(inst, "port", childPort));
      }
    } else if (key.startsWith("external_wiring:can_leave_open:")) {
      const pname = key.slice("external_wiring:can_leave_open:".length);
      for (const o of occCandidates) {
        addTarget(lookup(o, "port", pname));
      }
    }

    // Match any root guarantee whose key or attached diagnostic matches `key`.
    if (iface) {
      for (const g of iface.guarantees || []) {
        if (
          g.key === key ||
          (g.diagnostics || []).some((gd) => gd && gd.key === key)
        ) {
          if (g.selectionKey) {
            addTarget(index.byId.get(selectionKeyId(g.selectionKey)));
          }
        }
      }
    }
  }

  // 2. Explicit port / site target fields (preferring the diagnostic's exact
  //    occurrencePath before falling back to root). A diagnostic of one
  //    internal choice names a net of the parent: at a placed child it is the
  //    child's ports bound to that net, and elsewhere the port of that name.
  const choiceNet = choiceDiagnosticNet(diag);
  const choiceChild =
    choiceNet !== null && diag.occurrencePath
      ? data.childBoundaries?.[index.childByInstance.get(diag.occurrencePath)]
      : null;
  const portName = choiceNet !== null ? choiceNet : diag.port;
  if (choiceChild) {
    for (const target of choiceDiagnosticChildTargets(
      diag,
      choiceNet,
      choiceChild,
      index,
    )) {
      addTarget(target);
    }
  } else if (portName) {
    for (const o of occCandidates) {
      const sitePub = diag.siteKey ? `${portName}:${diag.siteKey}` : "";
      const siteEntry = sitePub ? lookup(o, "site", sitePub) : null;
      if (siteEntry) {
        addTarget(siteEntry);
        break;
      }
      const portEntry = lookup(o, "port", portName);
      if (portEntry) {
        addTarget(portEntry);
        break;
      }
    }
  }

  // 3. Fallback to placed child instance when only occurrencePath is present.
  if (targets.length === 0 && diag.occurrencePath) {
    addTarget(lookup(diag.occurrencePath, "instance", diag.occurrencePath));
  }

  return targets;
}

// What `resolveSelectionFocus` last gave for each focus. A frame asks for
// the same focus once per shape and label, and resolving one scans the whole
// scene. A decoded scene stays as `decode` left it, so the answer holds for
// as long as the focus names the same thing in the same scene.
const resolvedFocusCache = new WeakMap();

// Resolves any focus (selection, port, port-group, net, device) into a uniform
// cross-view highlight description consumed by Interface, Logical, Proportional,
// and Mask renderers. Its callers read what it gives and leave it as it is.
export function resolveSelectionFocus(focus, data) {
  if (!focus || typeof focus !== "object" || !data) {
    return resolveSelectionFocusUncached(focus, data);
  }
  const hit = resolvedFocusCache.get(focus);
  if (
    hit &&
    hit.data === data &&
    hit.index === data.ifaceIndex &&
    hit.kind === focus.kind &&
    hit.focusIndex === focus.index &&
    hit.sel === focus.sel
  ) {
    return hit.resolved;
  }
  const resolved = resolveSelectionFocusUncached(focus, data);
  resolvedFocusCache.set(focus, {
    data,
    index: data.ifaceIndex,
    kind: focus.kind,
    focusIndex: focus.index,
    sel: focus.sel,
    resolved,
  });
  return resolved;
}

// A focus that lights nothing. The fields that end in `P` are in the physical
// frame, and those that end in `L` in Logical's.
function emptyResolution() {
  return {
    active: false,
    entry: null,
    selIds: new Set(),
    secondaryIds: new Set(),
    netIndices: [],
    deviceIndices: [],
    rootSiteLoops: [],
    childSiteLoops: [],
    rootSiteOverlays: [],
    childSiteOverlays: [],
    highlightBoxes: [],
    highlightBoxItems: [],
    highlightBoxItemsL: [],
    highlightLinesP: [],
    highlightLinesL: [],
    targetBoundsP: null,
    targetBoundsL: null,
    targetAnchorP: null,
    targetAnchorL: null,
    activePortIndex: null,
  };
}

// What follows adds one thing each to a resolution, `out`.

function addNet(out, ni) {
  if (ni !== null && ni !== undefined && !out.netIndices.includes(ni)) {
    out.netIndices.push(ni);
  }
}

function addDevice(out, di) {
  if (di !== null && di !== undefined && !out.deviceIndices.includes(di)) {
    out.deviceIndices.push(di);
  }
}

function growBoundsP(out, box) {
  out.targetBoundsP = expandBoundsBox(out.targetBoundsP, box);
}

function growBoundsL(out, box) {
  out.targetBoundsL = expandBoundsBox(out.targetBoundsL, box);
}

function addBoxP(out, rect, layer) {
  if (!classifyRectOrSeam(rect)) return;
  out.highlightBoxes.push(rect);
  out.highlightBoxItems.push({ rect, layer: layer || "" });
  growBoundsP(out, rect);
}

function addBoxL(out, rect, layer) {
  if (!classifyRectOrSeam(rect)) return;
  out.highlightBoxItemsL.push({ rect, layer: layer || "" });
  growBoundsL(out, rect);
}

function addLineP(out, ln) {
  if (!Array.isArray(ln) || ln.length < 4) return;
  out.highlightLinesP.push(ln);
  growBoundsP(out, ln);
}

function addLineL(out, ln) {
  if (!Array.isArray(ln) || ln.length < 4) return;
  out.highlightLinesL.push(ln);
  growBoundsL(out, ln);
}

// The first anchor that is set stays, here and in `setAnchorL`.
function setAnchorP(out, pt) {
  if (out.targetAnchorP || !isFinitePoint(pt)) return;
  out.targetAnchorP = [pt[0], pt[1]];
  out.targetBoundsP = expandBoundsPoint(out.targetBoundsP, pt);
}

function setAnchorL(out, pt) {
  if (out.targetAnchorL || !isFinitePoint(pt)) return;
  out.targetAnchorL = [pt[0], pt[1]];
  out.targetBoundsL = expandBoundsPoint(out.targetBoundsL, pt);
}

// Lights a site's metal, a root site's or a placed child's.

function addRootSiteLoops(out, loops, layer) {
  for (const ring of loops) out.rootSiteLoops.push(ring);
  if (loops.length > 0) {
    out.rootSiteOverlays.push({ loops, layer: layer || "" });
  }
}

function addChildSiteLoops(out, loops, layer) {
  for (const ring of loops) out.childSiteLoops.push(ring);
  if (loops.length > 0) {
    out.childSiteOverlays.push({ loops, layer: layer || "" });
  }
}

// The Logical boxes of the routing that a root site's metal is, on the site's
// net and layer and touching the site: the morph's pairs, or where none fits,
// the entities.
function logicalBackingBoxes(data, port, site) {
  const netIdx = data.ifaceIndex.netIdxByName.get(port.name);
  if (netIdx === undefined) return [];
  const targetLayerIndices = new Set(layerIndicesForName(data, site.layer));
  const siteRects =
    (site.hitRects || []).length > 0
      ? site.hitRects
      : site.bounds
        ? [site.bounds]
        : [];
  const outBoxes = [];
  const seen = new Set();
  const pushBox = (rect) => {
    if (!classifyRectOrSeam(rect)) return;
    const key = `${rect[0]},${rect[1]},${rect[2]},${rect[3]}`;
    if (seen.has(key)) return;
    seen.add(key);
    outBoxes.push(rect);
  };
  const matchesSiteGeom = (pRect) => {
    if (!Array.isArray(pRect) || pRect.length < 4) return false;
    if (siteRects.length === 0) return true;
    return siteRects.some((sr) => rectsTouchOrOverlap(sr, pRect));
  };

  for (const m of data.morph || []) {
    if (m.net !== netIdx) continue;
    if (targetLayerIndices.size > 0 && !targetLayerIndices.has(m.layer)) {
      continue;
    }
    if (!matchesSiteGeom(m.p)) continue;
    pushBox(m.l);
  }

  if (outBoxes.length === 0) {
    for (const ent of data.entities || []) {
      if (ent.net !== netIdx) continue;
      if (
        targetLayerIndices.size > 0 &&
        ent.layer !== null &&
        ent.layer !== undefined &&
        !targetLayerIndices.has(ent.layer)
      ) {
        continue;
      }
      if (Array.isArray(ent.pBox) && !matchesSiteGeom(ent.pBox)) continue;
      pushBox(ent.lBox);
    }
  }
  return outBoxes;
}

// Resolves forwarded/unioned child-site origins so Logical mode highlights
// and frames the specific originating child site(s) instead of collapsing
// distinct sites on the same port together. Says whether any origin is a
// placed child's site.
function addSiteOrigins({ out, index }, site, loops) {
  let resolvedAnyOrigin = false;
  for (const origin of site.origins || []) {
    const originSel = origin.selectionKey || {
      occurrencePath: origin.instance || "",
      resourceKind: "site",
      publicKey: origin.siteKey
        ? `${origin.port}:${origin.siteKey}`
        : origin.port || "",
    };
    const originId = selectionKeyId(originSel);
    if (originId) out.selIds.add(originId);
    const originEntry = originId ? index.byId.get(originId) : null;
    if (originEntry && originEntry.site) {
      resolvedAnyOrigin = true;
      const cs = originEntry.site;
      if (loops.length === 0) {
        addChildSiteLoops(out, cs._pLoops || [], cs.layer);
      }
      if (Array.isArray(cs.lBox)) growBoundsL(out, cs.lBox);
      if (cs.lAnchor) setAnchorL(out, cs.lAnchor);
      for (const att of cs.attachments || []) {
        out.targetBoundsL = expandBoundsPoint(out.targetBoundsL, att.lPoint);
      }
    }
  }
  return resolvedAnyOrigin;
}

function addRootSite(ctx, port, site) {
  const { data, out } = ctx;
  const id = selectionKeyId(site.selectionKey);
  if (id) out.selIds.add(id);
  const loops = site._loops || [];
  addRootSiteLoops(out, loops, site.layer);
  const bounds = site.bounds || loopsWorldBounds(loops);
  if (bounds) growBoundsP(out, bounds);
  if (site.anchor) setAnchorP(out, site.anchor);

  // For own-metal root sites without a resolved child origin (e.g. a parent
  // bus wire), highlight the site's backing Logical routing geometry directly.
  if (!addSiteOrigins(ctx, site, loops)) {
    for (const lRect of logicalBackingBoxes(data, port, site)) {
      addBoxL(out, lRect, site.layer);
    }
  }

  for (const att of site.attachments || []) {
    addBoxP(out, att.rect, att.layer || site.layer);
  }

  // Softly emphasize any landmark that explicitly shares a source handle
  // with this site via `DrawingBindings`.
  for (const lm of data.interface?.landmarks || []) {
    if (
      (lm.sharedSources || []).some(
        (ss) => ss.port === port.name && ss.siteKey === site.key,
      )
    ) {
      out.secondaryIds.add(selectionKeyId(lm.selectionKey));
    }
  }
}

function addChildSite(out, site) {
  const id = selectionKeyId(site.selectionKey);
  if (id) out.selIds.add(id);
  const loops = site._pLoops || [];
  addChildSiteLoops(out, loops, site.layer);
  const pBounds = site.pBounds || loopsWorldBounds(loops);
  if (pBounds) growBoundsP(out, pBounds);
  if (site.pAnchor) setAnchorP(out, site.pAnchor);
  if (Array.isArray(site.lBox)) growBoundsL(out, site.lBox);
  if (site.lAnchor) setAnchorL(out, site.lAnchor);
}

// Lights a placed child's port and its sites.
function addChildPort(out, cp) {
  out.selIds.add(selectionKeyId(cp.selectionKey));
  for (const s of cp.sites || []) addChildSite(out, s);
}

// Lights every placed child's port that the parent binds to its net `net`.
// Says whether there is one.
function addChildPortsOnNet({ data, out }, net) {
  let matched = false;
  for (const cb of data.childBoundaries || []) {
    for (const cp of cb.ports || []) {
      if (cp.parentNet === net) {
        matched = true;
        addChildPort(out, cp);
      }
    }
  }
  return matched;
}

// The root port that the selection is of or on: its number, and its net.
function addRootPortOf(out, cur) {
  if (out.activePortIndex === null) out.activePortIndex = cur.portIndex;
  addNet(out, cur.netIndex);
}

function resolvePortGroup(ctx, cur) {
  const { data, index, out } = ctx;
  for (const pi of cur.group.portIndices || []) {
    const port = data.interface?.ports?.[pi];
    if (!port) continue;
    out.selIds.add(selectionKeyId(port.selectionKey));
    addNet(out, index.netIdxByName.get(port.name));
    for (const site of port.sites || []) addRootSite(ctx, port, site);
  }
}

function resolvePort(ctx, cur) {
  addRootPortOf(ctx.out, cur);
  for (const site of cur.port.sites || []) addRootSite(ctx, cur.port, site);
}

function resolveSite(ctx, cur) {
  addRootPortOf(ctx.out, cur);
  addRootSite(ctx, cur.port, cur.site);
}

function resolveMatingEnd(ctx, cur) {
  resolveSite(ctx, cur);
  if (Array.isArray(cur.end?.endSegment)) {
    const seg = cur.end.endSegment;
    growBoundsP(ctx.out, seg);
    setAnchorP(ctx.out, middleOf(seg));
  }
}

function resolvePolicy(ctx, cur) {
  addRootPortOf(ctx.out, cur);
  const keys = new Set(cur.row.siteKeys || []);
  for (const site of cur.port.sites || []) {
    if (keys.size === 0 || keys.has(site.key)) {
      addRootSite(ctx, cur.port, site);
    }
  }
  for (const att of cur.row.attachments || []) {
    addBoxP(ctx.out, att.rect, att.layer);
  }
}

// A landmark and its `line_at` tick light together.
function addLandmarkIds(out, lm) {
  out.selIds.add(selectionKeyId(lm.selectionKey));
  if (lm.publishedPosition?.selectionKey) {
    out.selIds.add(selectionKeyId(lm.publishedPosition.selectionKey));
  }
}

function resolveLandmark({ index, out }, cur) {
  const lm = cur.landmark;
  addLandmarkIds(out, lm);
  if (lm.line) addLineP(out, lm.line);
  if (lm.publishedPosition?.tickPoint) {
    setAnchorP(out, lm.publishedPosition.tickPoint);
  } else if (Array.isArray(lm.line) && lm.line.length >= 4) {
    setAnchorP(out, middleOf(lm.line));
  }
  // Highlight shared-source sites strictly from `DrawingBindings`.
  for (const ss of lm.sharedSources || []) {
    const ssId = selectionKeyId(ss.selectionKey);
    out.secondaryIds.add(ssId);
    const se = index.byId.get(ssId);
    if (se && se.site) {
      addRootSiteLoops(out, se.site._loops || [], se.site.layer);
    }
  }
}

function addAbuttingLine(out, abut) {
  if (abut.line) {
    addLineP(out, abut.line);
    setAnchorP(out, middleOf(abut.line));
  }
}

function resolveAbut({ out }, cur) {
  addAbuttingLine(out, cur.abut);
}

// An abutment guarantee lights the edges that its label names, or all of them
// where it names none. Any other lights what its check key names.
function resolveGuarantee(ctx, cur) {
  const { data, out } = ctx;
  const iface = data.interface;
  const g = cur.guarantee;
  if (g.kind === "abutment" && iface) {
    const allAbut = iface.abuttingEdges || [];
    const named = allAbut.filter((a) => String(g.label || "").includes(a.edge));
    const matched = named.length > 0 ? named : allAbut;
    for (const a of matched) {
      out.selIds.add(selectionKeyId(a.selectionKey));
      addAbuttingLine(out, a);
    }
  } else if (g.key) {
    resolveDiagnosticInto(ctx, {
      key: g.key,
      occurrencePath: cur.sel?.occurrencePath || "",
      port: "",
      siteKey: "",
    });
  }
}

function resolveInternalCheck(ctx, cur) {
  const { out } = ctx;
  addNet(out, cur.netIndex);
  for (const att of cur.check.attachments || []) {
    addBoxP(out, att.rect, att.layer);
  }
  // Also highlight placed child ports connected to this internal net.
  if (cur.check.net) addChildPortsOnNet(ctx, cur.check.net);
}

function resolveDiagnosticInto(ctx, diag) {
  for (const target of resolveDiagnosticTargets(diag, ctx.data)) {
    resolveEntryInto(ctx, target);
  }
}

function resolveChildInstance({ out }, cur) {
  addDevice(out, cur.deviceIndex);
  if (cur.cb.pOutline) addBoxP(out, cur.cb.pOutline, "");
  if (Array.isArray(cur.cb.lOutline)) growBoundsL(out, cur.cb.lOutline);
  for (const cp of cur.cb.ports || []) addChildPort(out, cp);
}

function resolveChildPortGroup({ index, out }, cur) {
  addDevice(out, cur.deviceIndex);
  for (const pi of cur.group.portIndices || []) {
    const cp = cur.cb.ports?.[pi];
    if (!cp) continue;
    addNet(out, childPortNetIndex(index, cp));
    addChildPort(out, cp);
  }
}

function resolveChildPort({ out }, cur) {
  addNet(out, cur.netIndex);
  for (const s of cur.port.sites || []) addChildSite(out, s);
}

// A placed child's site, or a mating end of one.
function resolveChildSite({ out }, cur) {
  addNet(out, cur.netIndex);
  addChildSite(out, cur.site);
  for (const att of cur.site.attachments || []) {
    addBoxP(out, att.pRect, att.layer || cur.site.layer);
    out.targetBoundsL = expandBoundsPoint(out.targetBoundsL, att.lPoint);
  }
}

function resolveChildPolicy({ out }, cur) {
  addNet(out, cur.netIndex);
  const keys = new Set(cur.row.siteKeys || []);
  for (const s of cur.port.sites || []) {
    if (keys.size === 0 || keys.has(s.key)) addChildSite(out, s);
  }
  for (const att of cur.row.attachments || []) {
    addBoxP(out, att.pRect || att.rect, att.layer);
  }
}

function resolveChildLandmark({ out }, cur) {
  const lm = cur.landmark;
  addLandmarkIds(out, lm);
  if (lm.pLine) addLineP(out, lm.pLine);
  if (lm.lLine) addLineL(out, lm.lLine);
  if (lm.publishedPosition?.pTick) setAnchorP(out, lm.publishedPosition.pTick);
  if (lm.publishedPosition?.lTick) setAnchorL(out, lm.publishedPosition.lTick);
}

function resolveChildAbut({ out }, cur) {
  if (cur.abut.pLine) addLineP(out, cur.abut.pLine);
  if (cur.abut.lLine) addLineL(out, cur.abut.lLine);
}

function resolveContinuedRoute({ index, out }, cur) {
  addNet(out, cur.netIndex);
  const route = cur.route;
  for (const p of route.pieces || []) {
    addBoxP(out, p.pRect, route.layer);
    if (Array.isArray(p.lRect)) growBoundsL(out, p.lRect);
  }
  // Also highlight the originating child site.
  const siteSel = {
    occurrencePath: cur.cb.instance,
    resourceKind: "site",
    publicKey: route.siteKey
      ? `${route.childPort}:${route.siteKey}`
      : route.childPort,
  };
  const se = index.byId.get(selectionKeyId(siteSel));
  if (se && se.site) addChildSite(out, se.site);
}

function resolveDetail({ index, out }, cur) {
  if (Array.isArray(cur.detail.pBox)) addBoxP(out, cur.detail.pBox, "");
  if (Array.isArray(cur.detail.lAnchor)) setAnchorL(out, cur.detail.lAnchor);
  for (const sk of cur.detail.selectionKeys || []) {
    const skId = selectionKeyId(sk);
    out.selIds.add(skId);
    const target = index.byId.get(skId);
    if (target && target.site) addChildSite(out, target.site);
  }
}

// What each type of index entry lights beyond its own id. A type that is not
// here, `contract_summary`, lights nothing.
const ENTRY_RESOLVERS = {
  port_group: resolvePortGroup,
  port: resolvePort,
  site: resolveSite,
  mating_end: resolveMatingEnd,
  policy: resolvePolicy,
  landmark: resolveLandmark,
  line_at: resolveLandmark,
  abut: resolveAbut,
  guarantee: resolveGuarantee,
  internal_check: resolveInternalCheck,
  diagnostic: (ctx, cur) => resolveDiagnosticInto(ctx, cur.diag),
  child_instance: resolveChildInstance,
  child_port_group: resolveChildPortGroup,
  child_port: resolveChildPort,
  child_site: resolveChildSite,
  child_mating_end: resolveChildSite,
  child_policy: resolveChildPolicy,
  child_landmark: resolveChildLandmark,
  child_line_at: resolveChildLandmark,
  child_abut: resolveChildAbut,
  continued_route: resolveContinuedRoute,
  detail: resolveDetail,
};

// Adds to `ctx.out` what one index entry lights, once: guarantees and
// diagnostics lead to other entries, which may lead back.
function resolveEntryInto(ctx, cur) {
  if (!cur || !cur.id || ctx.visited.has(cur.id)) return;
  ctx.visited.add(cur.id);
  ctx.out.selIds.add(cur.id);
  ENTRY_RESOLVERS[cur.itemType]?.(ctx, cur);
}

function resolveSelectionFocusUncached(focus, data) {
  const index = data?.ifaceIndex;
  if (!focus || !index) return emptyResolution();

  const sel = focusToSelectionIdentity(focus, data);
  const entry = sel ? index.byId.get(selectionKeyId(sel)) || null : null;
  const out = { ...emptyResolution(), active: Boolean(entry), entry };
  // What the resolvers share: the scene, its index, the resolution that they
  // add to, and the ids of the entries that they have resolved.
  const ctx = { data, index, out, visited: new Set() };

  if (!entry) {
    // Even when a net focus doesn't match a root port, highlight child ports
    // connected to that parent net so net selection lights up child
    // attachments.
    const net = focus.kind === "net" ? (data.nets || [])[focus.index] : null;
    if (net && addChildPortsOnNet(ctx, net.name)) {
      out.active = true;
      addNet(out, focus.index);
    }
    return out;
  }

  resolveEntryInto(ctx, entry);

  if (!out.targetAnchorP && out.targetBoundsP) {
    out.targetAnchorP = middleOf(out.targetBoundsP);
  }
  if (!out.targetAnchorL && out.targetBoundsL) {
    out.targetAnchorL = middleOf(out.targetBoundsL);
  }

  return out;
}

// Whether a resolved selection lights anything that a mode other than
// Interface draws: `"logical"` and `"physical"` are the routing scene's two
// ends, `"morph"` the frames between them, `"mask"` the mask. A selection
// with nothing to show leaves the scene undimmed.
export function selectionShowsIn(data, res, frame) {
  if (!res || !res.active) return false;
  if (res.netIndices.length > 0 || res.deviceIndices.length > 0) return true;
  if (frame !== "mask") {
    // Placed children's boundaries, sites and marks, drawn by the routing
    // scene at both of its ends and between them.
    const byId = data.ifaceIndex?.byId;
    if (byId) {
      for (const id of res.selIds) {
        if (byId.get(id)?.scope === "child") return true;
      }
    }
  }
  if (frame === "morph") return false;
  if (frame === "logical") {
    return res.highlightBoxItemsL.length > 0 || res.highlightLinesL.length > 0;
  }
  return (
    res.rootSiteOverlays.length > 0 ||
    res.childSiteOverlays.length > 0 ||
    res.highlightBoxItems.length > 0 ||
    res.highlightLinesP.length > 0
  );
}
