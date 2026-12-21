// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Shared `SelectionIdentity` model, cross-view resolution across Interface,
// Logical, Proportional, and Mask modes, color-independent status badges,
// sidebar list builders, and structured Inspector view models for Physical
// Interfaces and Placed Child Boundaries.

import {
  classifyRectOrSeam,
  layerIndicesForName,
  loopsWorldBounds,
  normalizeLoops,
  rectsTouchOrOverlap,
} from "./interface_geom.mjs";

// Canonical string key for a `SelectionIdentity` (`occurrencePath`,
// `resourceKind`, `publicKey`). Landmarks, ports, sites, requirements, and
// guarantees stay strictly distinct even when sharing names.
export function selectionKeyId(sel) {
  if (!sel || typeof sel !== "object") return "";
  return `${sel.occurrencePath || ""}\0${sel.resourceKind || ""}\0${sel.publicKey || ""}`;
}

export function sameSelectionKey(a, b) {
  return Boolean(a && b && selectionKeyId(a) === selectionKeyId(b));
}

export function makeSelectionFocus(sel) {
  if (!sel || typeof sel !== "object") return null;
  const norm = {
    occurrencePath: String(sel.occurrencePath || ""),
    resourceKind: String(sel.resourceKind || ""),
    publicKey: String(sel.publicKey || ""),
  };
  return {
    kind: "selection",
    sel: norm,
    id: selectionKeyId(norm),
  };
}

export function sameFocus(a, b) {
  if (!a || !b) return false;
  if (a === b) return true;
  if (a.kind !== b.kind) return false;
  if (a.kind === "selection") return a.id === b.id;
  return a.index === b.index;
}

// Color-independent textual status metadata matching every backend status value.
const STATUS_TABLE = {
  passed: {
    badge: "PASS",
    label: "passed",
    cls: "st-pass",
    color: "#34d399",
  },
  satisfied_locally: {
    badge: "LOCAL",
    label: "satisfied locally",
    cls: "st-pass",
    color: "#34d399",
  },
  covered_by_public_requirement: {
    badge: "FWD",
    label: "covered by public requirement",
    cls: "st-info",
    color: "#60a5fa",
  },
  open_obligation: {
    badge: "OPEN",
    label: "open obligation",
    cls: "st-open",
    color: "#38bdf8",
  },
  deliberately_unused: {
    badge: "UNUSED",
    label: "deliberately unused",
    cls: "st-muted",
    color: "#94a3b8",
  },
  violated: {
    badge: "FAIL",
    label: "violated",
    cls: "st-fail",
    color: "#f87171",
  },
  unchecked: {
    badge: "UNCK",
    label: "unchecked",
    cls: "st-warn",
    color: "#fbbf24",
  },
  active: {
    badge: "CONT",
    label: "continued route",
    cls: "st-info",
    color: "#2dd4bf",
  },
};

export function statusMeta(status) {
  return (
    STATUS_TABLE[status] || {
      badge: status ? String(status).toUpperCase().slice(0, 6) : "INFO",
      label: status || "info",
      cls: "st-muted",
      color: "#94a3b8",
    }
  );
}

// Resolves the top-level contract verdict for an `InterfaceScene`, cleanly
// separating missing verification evidence (`unchecked`, e.g. ExternalGds or
// legacy projection where `checked === false` and `passed === false`) from an
// actual checked failure (`violated`) or checked pass (`passed`).
export function resolveInterfaceVerdict(iface) {
  if (!iface || typeof iface !== "object") return null;
  if (iface.unchecked === true || iface.checked === false) {
    return "unchecked";
  }
  if (iface.checked === true) {
    if (iface.passed === false) return "violated";
    if (iface.passed === true) return "passed";
    return null;
  }
  if (iface.passed === true) return "passed";
  if (iface.passed === false) return "violated";
  return null;
}

// Color-independent contract-level verdict badge text (`UNCHECKED` / `FAIL` /
// `PASS`), shared across sidebar contract summary rows and canvas badges.
export function interfaceVerdictBadge(verdict) {
  if (!verdict) return "";
  if (verdict === "unchecked") return "UNCHECKED";
  return statusMeta(verdict).badge;
}

const POLICY_FORM_TABLE = {
  all_of: { badge: "all_of", label: "all_of" },
  any_of: { badge: "any_of", label: "any_of" },
  all_sites: { badge: "all_sites", label: "all_sites" },
  whole_forward: { badge: "whole_fwd", label: "whole_forward" },
  implicit_sole: { badge: "sole", label: "sole site" },
};

export function policyFormMeta(form) {
  return (
    POLICY_FORM_TABLE[form] || {
      badge: form || "policy",
      label: form || "connect",
    }
  );
}

// Normalizes `raw.interface` in place / shallow copy, precomputing flat rings
// `_loops` for every site while leaving raw fields untouched.
export function normalizeInterfaceScene(raw) {
  if (!raw || typeof raw !== "object") return null;
  const ports = (raw.ports || []).map((port) => ({
    ...port,
    sites: (port.sites || []).map((site) => ({
      ...site,
      _loops: normalizeLoops(site.loops),
      hitRects: site.hitRects || [],
      incidentalEdgeSides: site.incidentalEdgeSides || [],
      origins: site.origins || [],
      attachments: site.attachments || [],
    })),
    sideCoverage: port.sideCoverage || [],
    policyRows: port.policyRows || [],
    unfedInternalBranches: port.unfedInternalBranches || [],
  }));
  const landmarks = (raw.landmarks || []).map((lm) => ({
    ...lm,
    sharedSources: lm.sharedSources || [],
  }));
  const abuttingEdges = raw.abuttingEdges || [];
  const portGroups = raw.portGroups || [];
  const guarantees = raw.guarantees || [];
  const diagnostics = raw.diagnostics || [];
  const internalChecks = raw.internalChecks || [];
  return {
    ...raw,
    ports,
    landmarks,
    abuttingEdges,
    portGroups,
    guarantees,
    diagnostics,
    internalChecks,
  };
}

// Normalizes `raw.childBoundaries`, precomputing flat `_pLoops` and their
// bounds `_pBounds` for every site and stable `selectionKey` on detail
// indicators.
export function normalizeChildBoundaries(rawList) {
  if (!Array.isArray(rawList) || rawList.length === 0) return [];
  return rawList.map((cb) => {
    const inst = cb.instance || "";
    return {
      ...cb,
      abuttingEdges: cb.abuttingEdges || [],
      landmarks: cb.landmarks || [],
      portGroups: cb.portGroups || [],
      ports: (cb.ports || []).map((port) => ({
        ...port,
        sites: (port.sites || []).map((site) => {
          const pLoops = normalizeLoops(site.pLoops);
          return {
            ...site,
            _pLoops: pLoops,
            _pBounds: site.pBounds || loopsWorldBounds(pLoops),
            pHitRects: site.pHitRects || [],
            incidentalEdgeSides: site.incidentalEdgeSides || [],
            origins: site.origins || [],
            attachments: site.attachments || [],
          };
        }),
        policyRows: port.policyRows || [],
      })),
      continuedRoutes: cb.continuedRoutes || [],
      detailIndicators: (cb.detailIndicators || []).map((ind, idx) => ({
        ...ind,
        selectionKey: ind.selectionKey || {
          occurrencePath: inst,
          resourceKind: "detail",
          publicKey: `${ind.kind || "detail"}:${idx}`,
        },
        selectionKeys: ind.selectionKeys || [],
      })),
    };
  });
}

// Builds a unified lookup index across root `interface` and placed
// `childBoundaries`, keyed by canonical `SelectionIdentity`.
export function buildInterfaceIndex(data) {
  const byId = new Map();
  const netIdxByName = new Map();
  (data.nets || []).forEach((n, idx) => {
    if (n && n.name) netIdxByName.set(n.name, idx);
  });
  const devIdxByName = new Map();
  (data.devices || []).forEach((d, idx) => {
    if (d && d.name) devIdxByName.set(d.name, idx);
  });
  const rootPortByName = new Map();
  const childByInstance = new Map();

  const register = (entry) => {
    if (!entry || !entry.sel) return;
    const id = selectionKeyId(entry.sel);
    entry.id = id;
    if (!byId.has(id)) {
      byId.set(id, entry);
    }
  };

  const iface = data.interface;
  if (iface) {
    const occ = iface.occurrencePath || "";
    register({
      sel: {
        occurrencePath: occ,
        resourceKind: "contract",
        publicKey: iface.topCell || iface.targetLabel || "summary",
      },
      scope: "root",
      itemType: "contract_summary",
      iface,
    });
    (iface.portGroups || []).forEach((group, groupIndex) => {
      const sel = group.selectionKey || {
        occurrencePath: occ,
        resourceKind: "port_group",
        publicKey: group.name,
      };
      register({
        sel,
        scope: "root",
        itemType: "port_group",
        groupIndex,
        group,
      });
    });

    (iface.ports || []).forEach((port, portIndex) => {
      rootPortByName.set(port.name, portIndex);
      const netIndex = netIdxByName.has(port.name)
        ? netIdxByName.get(port.name)
        : null;
      const portSel = port.selectionKey || {
        occurrencePath: occ,
        resourceKind: "port",
        publicKey: port.name,
      };
      register({
        sel: portSel,
        scope: "root",
        itemType: "port",
        portIndex,
        port,
        netIndex,
      });

      (port.sites || []).forEach((site, siteIndex) => {
        const siteSel = site.selectionKey || {
          occurrencePath: occ,
          resourceKind: "site",
          publicKey: site.key ? `${port.name}:${site.key}` : port.name,
        };
        register({
          sel: siteSel,
          scope: "root",
          itemType: "site",
          portIndex,
          siteIndex,
          port,
          site,
          netIndex,
        });
        const ends = site.designated?.matingEnds || [];
        ends.forEach((end, endIndex) => {
          if (!end.selectionKey) return;
          register({
            sel: end.selectionKey,
            scope: "root",
            itemType: "mating_end",
            portIndex,
            siteIndex,
            endIndex,
            port,
            site,
            end,
            netIndex,
          });
        });
      });

      (port.policyRows || []).forEach((row, rowIndex) => {
        const rowSel = row.selectionKey || {
          occurrencePath: occ,
          resourceKind: "requirement",
          publicKey: `${port.name}:${row.form}:${rowIndex}`,
        };
        register({
          sel: rowSel,
          scope: "root",
          itemType: "policy",
          portIndex,
          rowIndex,
          port,
          row,
          netIndex,
        });
      });
    });

    (iface.landmarks || []).forEach((landmark, landmarkIndex) => {
      const lmSel = landmark.selectionKey || {
        occurrencePath: occ,
        resourceKind: "landmark",
        publicKey: landmark.name,
      };
      register({
        sel: lmSel,
        scope: "root",
        itemType: "landmark",
        landmarkIndex,
        landmark,
      });
      if (
        landmark.publishedPosition &&
        landmark.publishedPosition.selectionKey
      ) {
        register({
          sel: landmark.publishedPosition.selectionKey,
          scope: "root",
          itemType: "line_at",
          landmarkIndex,
          landmark,
          tick: landmark.publishedPosition,
        });
      }
    });

    (iface.abuttingEdges || []).forEach((abut, abutIndex) => {
      const abutSel = abut.selectionKey || {
        occurrencePath: occ,
        resourceKind: "guarantee",
        publicKey: `abut:${abut.edge}`,
      };
      register({
        sel: abutSel,
        scope: "root",
        itemType: "abut",
        abutIndex,
        abut,
      });
    });

    (iface.guarantees || []).forEach((guarantee, guaranteeIndex) => {
      const gSel = guarantee.selectionKey || {
        occurrencePath: occ,
        resourceKind: "guarantee",
        publicKey: guarantee.key || `g:${guaranteeIndex}`,
      };
      // Register if not already registered by line_at / mating_end / abut;
      // also store under guarantee index fallback for sidebar items.
      const existing = byId.get(selectionKeyId(gSel));
      if (existing) {
        existing.guarantee = guarantee;
        existing.guaranteeIndex = guaranteeIndex;
      } else {
        register({
          sel: gSel,
          scope: "root",
          itemType: "guarantee",
          guaranteeIndex,
          guarantee,
        });
      }
    });

    (iface.internalChecks || []).forEach((check, checkIndex) => {
      const netIndex = netIdxByName.has(check.net)
        ? netIdxByName.get(check.net)
        : null;
      const sel = {
        occurrencePath: occ,
        resourceKind: "internal_check",
        publicKey: check.key || check.net || `internal:${checkIndex}`,
      };
      register({
        sel,
        scope: "root",
        itemType: "internal_check",
        checkIndex,
        check,
        netIndex,
      });
    });

    (iface.diagnostics || []).forEach((diag, diagIndex) => {
      const sel = {
        occurrencePath: diag.occurrencePath || occ,
        resourceKind: "diagnostic",
        publicKey: `${diag.key || diag.rule || "diag"}:${diagIndex}`,
      };
      register({
        sel,
        scope: "root",
        itemType: "diagnostic",
        diagIndex,
        diag,
      });
    });
  }

  (data.childBoundaries || []).forEach((cb, childIndex) => {
    const inst = cb.instance || "";
    childByInstance.set(inst, childIndex);
    const deviceIndex = devIdxByName.has(inst) ? devIdxByName.get(inst) : null;
    const instSel = cb.selectionKey || {
      occurrencePath: inst,
      resourceKind: "instance",
      publicKey: inst,
    };
    register({
      sel: instSel,
      scope: "child",
      itemType: "child_instance",
      childIndex,
      cb,
      deviceIndex,
    });

    (cb.portGroups || []).forEach((group, groupIndex) => {
      const sel = group.selectionKey || {
        occurrencePath: inst,
        resourceKind: "port_group",
        publicKey: group.name,
      };
      register({
        sel,
        scope: "child",
        itemType: "child_port_group",
        childIndex,
        groupIndex,
        cb,
        group,
        deviceIndex,
      });
    });

    (cb.ports || []).forEach((port, portIndex) => {
      const netIndex =
        port.parentNetIndex !== null && port.parentNetIndex !== undefined
          ? port.parentNetIndex
          : port.parentNet && netIdxByName.has(port.parentNet)
            ? netIdxByName.get(port.parentNet)
            : null;
      const portSel = port.selectionKey || {
        occurrencePath: inst,
        resourceKind: "port",
        publicKey: port.childPort,
      };
      register({
        sel: portSel,
        scope: "child",
        itemType: "child_port",
        childIndex,
        portIndex,
        cb,
        port,
        netIndex,
        deviceIndex,
      });

      (port.sites || []).forEach((site, siteIndex) => {
        const siteSel = site.selectionKey || {
          occurrencePath: inst,
          resourceKind: "site",
          publicKey: site.key
            ? `${port.childPort}:${site.key}`
            : port.childPort,
        };
        register({
          sel: siteSel,
          scope: "child",
          itemType: "child_site",
          childIndex,
          portIndex,
          siteIndex,
          cb,
          port,
          site,
          netIndex,
          deviceIndex,
        });
        const ends = site.designated?.matingEnds || [];
        ends.forEach((end, endIndex) => {
          if (!end.selectionKey) return;
          register({
            sel: end.selectionKey,
            scope: "child",
            itemType: "child_mating_end",
            childIndex,
            portIndex,
            siteIndex,
            endIndex,
            cb,
            port,
            site,
            end,
            netIndex,
            deviceIndex,
          });
        });
      });

      (port.policyRows || []).forEach((row, rowIndex) => {
        const rowSel = row.selectionKey || {
          occurrencePath: inst,
          resourceKind: "requirement",
          publicKey: `${port.childPort}:${row.form}:${rowIndex}`,
        };
        register({
          sel: rowSel,
          scope: "child",
          itemType: "child_policy",
          childIndex,
          portIndex,
          rowIndex,
          cb,
          port,
          row,
          netIndex,
          deviceIndex,
        });
      });
    });

    (cb.landmarks || []).forEach((landmark, landmarkIndex) => {
      const lmSel = landmark.selectionKey || {
        occurrencePath: inst,
        resourceKind: "landmark",
        publicKey: landmark.name,
      };
      register({
        sel: lmSel,
        scope: "child",
        itemType: "child_landmark",
        childIndex,
        landmarkIndex,
        cb,
        landmark,
        deviceIndex,
      });
      if (
        landmark.publishedPosition &&
        landmark.publishedPosition.selectionKey
      ) {
        register({
          sel: landmark.publishedPosition.selectionKey,
          scope: "child",
          itemType: "child_line_at",
          childIndex,
          landmarkIndex,
          cb,
          landmark,
          tick: landmark.publishedPosition,
          deviceIndex,
        });
      }
    });

    (cb.abuttingEdges || []).forEach((abut, abutIndex) => {
      const abutSel = abut.selectionKey || {
        occurrencePath: inst,
        resourceKind: "guarantee",
        publicKey: `abut:${abut.edge}`,
      };
      register({
        sel: abutSel,
        scope: "child",
        itemType: "child_abut",
        childIndex,
        abutIndex,
        cb,
        abut,
        deviceIndex,
      });
    });

    (cb.continuedRoutes || []).forEach((route, routeIndex) => {
      const netIndex =
        route.parentNet && netIdxByName.has(route.parentNet)
          ? netIdxByName.get(route.parentNet)
          : null;
      const rSel = route.selectionKey || {
        occurrencePath: inst,
        resourceKind: "continued_route",
        publicKey: `continued:${inst}:${route.childPort}:${route.siteKey}:${route.side}`,
      };
      register({
        sel: rSel,
        scope: "child",
        itemType: "continued_route",
        childIndex,
        routeIndex,
        cb,
        route,
        netIndex,
        deviceIndex,
      });
    });

    (cb.detailIndicators || []).forEach((detail, detailIndex) => {
      register({
        sel: detail.selectionKey,
        scope: "child",
        itemType: "detail",
        childIndex,
        detailIndex,
        cb,
        detail,
        deviceIndex,
      });
    });
  });

  return {
    byId,
    netIdxByName,
    devIdxByName,
    rootPortByName,
    childByInstance,
  };
}

// Extracts the `SelectionIdentity` for a focus object when one applies.
export function focusToSelectionIdentity(focus, data) {
  if (!focus || !data) return null;
  if (focus.kind === "selection" && focus.sel) return focus.sel;
  const iface = data.interface;
  const occ = iface?.occurrencePath || "";
  if (focus.kind === "port") {
    const port = (data.ports || [])[focus.index];
    if (port && iface && data.ifaceIndex?.rootPortByName.has(port.name)) {
      return {
        occurrencePath: occ,
        resourceKind: "port",
        publicKey: port.name,
      };
    }
  }
  if (focus.kind === "port-group") {
    const group = (data.portGroups || [])[focus.index];
    if (
      group &&
      iface &&
      (iface.portGroups || []).some((pg) => pg.name === group.name)
    ) {
      return {
        occurrencePath: occ,
        resourceKind: "port_group",
        publicKey: group.name,
      };
    }
  }
  if (focus.kind === "device") {
    const dev = (data.devices || [])[focus.index];
    if (dev && data.ifaceIndex?.childByInstance.has(dev.name)) {
      return {
        occurrencePath: dev.name,
        resourceKind: "instance",
        publicKey: dev.name,
      };
    }
  }
  if (focus.kind === "net") {
    const net = (data.nets || [])[focus.index];
    if (net && iface && data.ifaceIndex?.rootPortByName.has(net.name)) {
      return {
        occurrencePath: occ,
        resourceKind: "port",
        publicKey: net.name,
      };
    }
  }
  return null;
}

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

function expandBoundsPoint(acc, pt) {
  if (
    !Array.isArray(pt) ||
    pt.length < 2 ||
    !Number.isFinite(pt[0]) ||
    !Number.isFinite(pt[1])
  ) {
    return acc;
  }
  return expandBoundsBox(acc, [pt[0], pt[1], pt[0], pt[1]]);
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

function resolveSelectionFocusUncached(focus, data) {
  const empty = {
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
  if (!focus || !data) return empty;
  const index = data.ifaceIndex;
  if (!index) return empty;

  const sel = focusToSelectionIdentity(focus, data);
  const entry = sel ? index.byId.get(selectionKeyId(sel)) || null : null;

  const out = {
    ...empty,
    active: Boolean(entry),
    entry,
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

  const addNet = (ni) => {
    if (ni !== null && ni !== undefined && !out.netIndices.includes(ni)) {
      out.netIndices.push(ni);
    }
  };
  const addDev = (di) => {
    if (di !== null && di !== undefined && !out.deviceIndices.includes(di)) {
      out.deviceIndices.push(di);
    }
  };
  const addBoxP = (rect, layer = "") => {
    if (!classifyRectOrSeam(rect)) return;
    out.highlightBoxes.push(rect);
    out.highlightBoxItems.push({ rect, layer: layer || "" });
    out.targetBoundsP = expandBoundsBox(out.targetBoundsP, rect);
  };
  const addBoxL = (rect, layer = "") => {
    if (!classifyRectOrSeam(rect)) return;
    out.highlightBoxItemsL.push({ rect, layer: layer || "" });
    out.targetBoundsL = expandBoundsBox(out.targetBoundsL, rect);
  };
  const addLineP = (ln) => {
    if (!Array.isArray(ln) || ln.length < 4) return;
    out.highlightLinesP.push(ln);
    out.targetBoundsP = expandBoundsBox(out.targetBoundsP, ln);
  };
  const addLineL = (ln) => {
    if (!Array.isArray(ln) || ln.length < 4) return;
    out.highlightLinesL.push(ln);
    out.targetBoundsL = expandBoundsBox(out.targetBoundsL, ln);
  };
  const setAnchorP = (pt) => {
    if (
      !out.targetAnchorP &&
      Array.isArray(pt) &&
      pt.length >= 2 &&
      Number.isFinite(pt[0]) &&
      Number.isFinite(pt[1])
    ) {
      out.targetAnchorP = [pt[0], pt[1]];
      out.targetBoundsP = expandBoundsPoint(out.targetBoundsP, pt);
    }
  };
  const setAnchorL = (pt) => {
    if (
      !out.targetAnchorL &&
      Array.isArray(pt) &&
      pt.length >= 2 &&
      Number.isFinite(pt[0]) &&
      Number.isFinite(pt[1])
    ) {
      out.targetAnchorL = [pt[0], pt[1]];
      out.targetBoundsL = expandBoundsPoint(out.targetBoundsL, pt);
    }
  };
  const resolveLogicalBackingBoxes = (port, site) => {
    const netIdx = index.netIdxByName.get(port.name);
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
  };
  const addRootSite = (port, site) => {
    const id = selectionKeyId(site.selectionKey);
    if (id) out.selIds.add(id);
    const loops = site._loops || [];
    for (const ring of loops) out.rootSiteLoops.push(ring);
    if (loops.length > 0) {
      out.rootSiteOverlays.push({ loops, layer: site.layer || "" });
    }
    const bounds = site.bounds || loopsWorldBounds(loops);
    if (bounds) out.targetBoundsP = expandBoundsBox(out.targetBoundsP, bounds);
    if (site.anchor) setAnchorP(site.anchor);

    // Resolve forwarded/unioned child-site origins so Logical mode highlights
    // and frames the specific originating child site(s) instead of collapsing
    // distinct sites on the same port together.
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
          const cLoops = cs._pLoops || [];
          for (const ring of cLoops) out.childSiteLoops.push(ring);
          if (cLoops.length > 0) {
            out.childSiteOverlays.push({
              loops: cLoops,
              layer: cs.layer || "",
            });
          }
        }
        if (Array.isArray(cs.lBox)) {
          out.targetBoundsL = expandBoundsBox(out.targetBoundsL, cs.lBox);
        }
        if (cs.lAnchor) setAnchorL(cs.lAnchor);
        for (const att of cs.attachments || []) {
          if (Array.isArray(att.lPoint)) {
            out.targetBoundsL = expandBoundsPoint(
              out.targetBoundsL,
              att.lPoint,
            );
          }
        }
      }
    }

    // For own-metal root sites without a resolved child origin (e.g. a parent
    // bus wire), highlight the site's backing Logical routing geometry directly.
    if (!resolvedAnyOrigin) {
      for (const lRect of resolveLogicalBackingBoxes(port, site)) {
        addBoxL(lRect, site.layer || "");
      }
    }

    for (const att of site.attachments || []) {
      addBoxP(att.rect, att.layer || site.layer || "");
    }

    if (data.interface) {
      // Softly emphasize any landmark that explicitly shares a source handle
      // with this site via `DrawingBindings`.
      for (const lm of data.interface.landmarks || []) {
        if (
          (lm.sharedSources || []).some(
            (ss) => ss.port === port.name && ss.siteKey === site.key,
          )
        ) {
          out.secondaryIds.add(selectionKeyId(lm.selectionKey));
        }
      }
    }
  };
  const addChildSite = (site) => {
    const id = selectionKeyId(site.selectionKey);
    if (id) out.selIds.add(id);
    const loops = site._pLoops || [];
    for (const ring of loops) out.childSiteLoops.push(ring);
    if (loops.length > 0) {
      out.childSiteOverlays.push({ loops, layer: site.layer || "" });
    }
    const pBounds = site.pBounds || loopsWorldBounds(loops);
    if (pBounds) {
      out.targetBoundsP = expandBoundsBox(out.targetBoundsP, pBounds);
    }
    if (site.pAnchor) setAnchorP(site.pAnchor);
    if (Array.isArray(site.lBox)) {
      out.targetBoundsL = expandBoundsBox(out.targetBoundsL, site.lBox);
    }
    if (site.lAnchor) setAnchorL(site.lAnchor);
  };

  // Even when a net focus doesn't match a root port, highlight child ports
  // connected to that parent net so net selection lights up child attachments.
  if (!entry && focus.kind === "net") {
    const net = (data.nets || [])[focus.index];
    if (net) {
      let matched = false;
      for (const cb of data.childBoundaries || []) {
        for (const cp of cb.ports || []) {
          if (cp.parentNet === net.name) {
            matched = true;
            out.selIds.add(selectionKeyId(cp.selectionKey));
            for (const s of cp.sites || []) addChildSite(s);
          }
        }
      }
      if (matched) {
        out.active = true;
        addNet(focus.index);
      }
    }
    return out;
  }

  if (!entry) return empty;
  const iface = data.interface;
  const visited = new Set();

  const resolveEntryInto = (cur) => {
    if (!cur || !cur.id || visited.has(cur.id)) return;
    visited.add(cur.id);
    out.selIds.add(cur.id);

    switch (cur.itemType) {
      case "contract_summary": {
        break;
      }

      case "port_group": {
        const g = cur.group;
        for (const pi of g.portIndices || []) {
          const port = iface?.ports?.[pi];
          if (!port) continue;
          out.selIds.add(selectionKeyId(port.selectionKey));
          const ni = index.netIdxByName.get(port.name);
          if (ni !== undefined) addNet(ni);
          for (const site of port.sites || []) addRootSite(port, site);
        }
        break;
      }
      case "port": {
        if (out.activePortIndex === null) out.activePortIndex = cur.portIndex;
        addNet(cur.netIndex);
        for (const site of cur.port.sites || []) addRootSite(cur.port, site);
        break;
      }
      case "site": {
        if (out.activePortIndex === null) out.activePortIndex = cur.portIndex;
        addNet(cur.netIndex);
        addRootSite(cur.port, cur.site);
        break;
      }
      case "mating_end": {
        if (out.activePortIndex === null) out.activePortIndex = cur.portIndex;
        addNet(cur.netIndex);
        addRootSite(cur.port, cur.site);
        if (Array.isArray(cur.end?.endSegment)) {
          const seg = cur.end.endSegment;
          out.targetBoundsP = expandBoundsBox(out.targetBoundsP, seg);
          setAnchorP([(seg[0] + seg[2]) * 0.5, (seg[1] + seg[3]) * 0.5]);
        }
        break;
      }
      case "policy": {
        if (out.activePortIndex === null) out.activePortIndex = cur.portIndex;
        addNet(cur.netIndex);
        const keys = new Set(cur.row.siteKeys || []);
        for (const site of cur.port.sites || []) {
          if (keys.size === 0 || keys.has(site.key)) {
            addRootSite(cur.port, site);
          }
        }
        for (const att of cur.row.attachments || []) {
          addBoxP(att.rect, att.layer || "");
        }
        break;
      }
      case "landmark":
      case "line_at": {
        const lm = cur.landmark;
        out.selIds.add(selectionKeyId(lm.selectionKey));
        if (lm.publishedPosition?.selectionKey) {
          out.selIds.add(selectionKeyId(lm.publishedPosition.selectionKey));
        }
        if (lm.line) addLineP(lm.line);
        if (lm.publishedPosition?.tickPoint) {
          setAnchorP(lm.publishedPosition.tickPoint);
        } else if (Array.isArray(lm.line) && lm.line.length >= 4) {
          setAnchorP([
            (lm.line[0] + lm.line[2]) * 0.5,
            (lm.line[1] + lm.line[3]) * 0.5,
          ]);
        }
        // Highlight shared-source sites strictly from `DrawingBindings`.
        for (const ss of lm.sharedSources || []) {
          out.secondaryIds.add(selectionKeyId(ss.selectionKey));
          const se = index.byId.get(selectionKeyId(ss.selectionKey));
          if (se && se.site) {
            const loops = se.site._loops || [];
            for (const ring of loops) out.rootSiteLoops.push(ring);
            if (loops.length > 0) {
              out.rootSiteOverlays.push({
                loops,
                layer: se.site.layer || "",
              });
            }
          }
        }
        break;
      }
      case "abut": {
        if (cur.abut.line) {
          addLineP(cur.abut.line);
          setAnchorP([
            (cur.abut.line[0] + cur.abut.line[2]) * 0.5,
            (cur.abut.line[1] + cur.abut.line[3]) * 0.5,
          ]);
        }
        break;
      }
      case "guarantee": {
        const g = cur.guarantee;
        if (g.kind === "abutment" && iface) {
          const allAbut = iface.abuttingEdges || [];
          const named = allAbut.filter((a) =>
            String(g.label || "").includes(a.edge),
          );
          const matched = named.length > 0 ? named : allAbut;
          for (const a of matched) {
            out.selIds.add(selectionKeyId(a.selectionKey));
            if (a.line) {
              addLineP(a.line);
              setAnchorP([
                (a.line[0] + a.line[2]) * 0.5,
                (a.line[1] + a.line[3]) * 0.5,
              ]);
            }
          }
        } else if (g.key) {
          for (const target of resolveDiagnosticTargets(
            {
              key: g.key,
              occurrencePath: cur.sel?.occurrencePath || "",
              port: "",
              siteKey: "",
            },
            data,
          )) {
            resolveEntryInto(target);
          }
        }
        break;
      }
      case "internal_check": {
        addNet(cur.netIndex);
        for (const att of cur.check.attachments || []) {
          addBoxP(att.rect, att.layer || "");
        }
        // Also highlight placed child ports connected to this internal net.
        for (const cb of data.childBoundaries || []) {
          for (const cp of cb.ports || []) {
            if (cp.parentNet && cp.parentNet === cur.check.net) {
              out.selIds.add(selectionKeyId(cp.selectionKey));
              for (const s of cp.sites || []) addChildSite(s);
            }
          }
        }
        break;
      }
      case "diagnostic": {
        for (const target of resolveDiagnosticTargets(cur.diag, data)) {
          resolveEntryInto(target);
        }
        break;
      }
      case "child_instance": {
        addDev(cur.deviceIndex);
        if (cur.cb.pOutline) addBoxP(cur.cb.pOutline, "");
        if (Array.isArray(cur.cb.lOutline)) {
          out.targetBoundsL = expandBoundsBox(
            out.targetBoundsL,
            cur.cb.lOutline,
          );
        }
        for (const cp of cur.cb.ports || []) {
          out.selIds.add(selectionKeyId(cp.selectionKey));
          for (const s of cp.sites || []) addChildSite(s);
        }
        break;
      }
      case "child_port_group": {
        addDev(cur.deviceIndex);
        for (const pi of cur.group.portIndices || []) {
          const cp = cur.cb.ports?.[pi];
          if (!cp) continue;
          out.selIds.add(selectionKeyId(cp.selectionKey));
          if (cp.parentNetIndex !== null && cp.parentNetIndex !== undefined) {
            addNet(cp.parentNetIndex);
          } else if (cp.parentNet && index.netIdxByName.has(cp.parentNet)) {
            addNet(index.netIdxByName.get(cp.parentNet));
          }
          for (const s of cp.sites || []) addChildSite(s);
        }
        break;
      }
      case "child_port": {
        addNet(cur.netIndex);
        for (const s of cur.port.sites || []) addChildSite(s);
        break;
      }
      case "child_site":
      case "child_mating_end": {
        addNet(cur.netIndex);
        addChildSite(cur.site);
        for (const att of cur.site.attachments || []) {
          addBoxP(att.pRect, att.layer || cur.site.layer || "");
          if (Array.isArray(att.lPoint)) {
            out.targetBoundsL = expandBoundsPoint(
              out.targetBoundsL,
              att.lPoint,
            );
          }
        }
        break;
      }
      case "child_policy": {
        addNet(cur.netIndex);
        const keys = new Set(cur.row.siteKeys || []);
        for (const s of cur.port.sites || []) {
          if (keys.size === 0 || keys.has(s.key)) addChildSite(s);
        }
        for (const att of cur.row.attachments || []) {
          addBoxP(att.pRect || att.rect, att.layer || "");
        }
        break;
      }
      case "child_landmark":
      case "child_line_at": {
        const lm = cur.landmark;
        out.selIds.add(selectionKeyId(lm.selectionKey));
        if (lm.publishedPosition?.selectionKey) {
          out.selIds.add(selectionKeyId(lm.publishedPosition.selectionKey));
        }
        if (lm.pLine) addLineP(lm.pLine);
        if (lm.lLine) addLineL(lm.lLine);
        if (lm.publishedPosition?.pTick) setAnchorP(lm.publishedPosition.pTick);
        if (lm.publishedPosition?.lTick) setAnchorL(lm.publishedPosition.lTick);
        break;
      }
      case "child_abut": {
        if (cur.abut.pLine) addLineP(cur.abut.pLine);
        if (cur.abut.lLine) addLineL(cur.abut.lLine);
        break;
      }
      case "continued_route": {
        addNet(cur.netIndex);
        const route = cur.route;
        for (const p of route.pieces || []) {
          addBoxP(p.pRect, route.layer || "");
          if (Array.isArray(p.lRect)) {
            out.targetBoundsL = expandBoundsBox(out.targetBoundsL, p.lRect);
          }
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
        if (se && se.site) addChildSite(se.site);
        break;
      }
      case "detail": {
        if (Array.isArray(cur.detail.pBox)) {
          addBoxP(cur.detail.pBox, "");
        }
        if (Array.isArray(cur.detail.lAnchor)) {
          setAnchorL(cur.detail.lAnchor);
        }
        for (const sk of cur.detail.selectionKeys || []) {
          const skId = selectionKeyId(sk);
          out.selIds.add(skId);
          const target = index.byId.get(skId);
          if (target && target.site) addChildSite(target.site);
        }
        break;
      }
      default:
        break;
    }
  };

  resolveEntryInto(entry);

  if (!out.targetAnchorP && out.targetBoundsP) {
    out.targetAnchorP = [
      (out.targetBoundsP[0] + out.targetBoundsP[2]) * 0.5,
      (out.targetBoundsP[1] + out.targetBoundsP[3]) * 0.5,
    ];
  }
  if (!out.targetAnchorL && out.targetBoundsL) {
    out.targetAnchorL = [
      (out.targetBoundsL[0] + out.targetBoundsL[2]) * 0.5,
      (out.targetBoundsL[1] + out.targetBoundsL[3]) * 0.5,
    ];
  }

  return out;
}

// Whether the Interface scene draws its sites' attachments. A block's own
// interface is what it offers its parent, and the attachments recorded on its
// sites are its own wiring onto the children whose sites it forwards: they
// are drawn on those children, where the wiring is drawn too (Logical,
// Proportional), and listed in the site's inspector. A private subcell's cut
// is a placed boundary, and its attachments are its parent's onto it.
export function interfaceDrawsAttachments(iface) {
  return Boolean(iface && iface.isPrivateSubcell);
}

// Whether a port is one that its parent must bridge: a checked block's port
// with `can_leave_open` false, whose branches inside the block are joined by
// what the parent connects alone. Nearly every port may be left open, so the
// lists mark the exception.
export function portMustBridge(iface, port) {
  return Boolean(
    iface &&
    port &&
    iface.checked &&
    !iface.isPrivateSubcell &&
    port.canLeaveOpen === false,
  );
}

const MUST_BRIDGE_TITLE =
  "can_leave_open is false: this port's branches are not joined inside the block. The parent must bridge them, and cannot leave the port open.";

// Helper to create a uniform sidebar row item.
function makeRow(fields) {
  return {
    key: "",
    kind: "selection",
    index: -1,
    sel: null,
    id: "",
    listPos: 0,
    sectionHeading: false,
    isGroup: false,
    groupKey: "",
    collapsed: false,
    nested: false,
    depth: 0,
    tree: false,
    missing: false,
    badge: "",
    badgeClass: "",
    badgeTitle: "",
    statusBadge: "",
    statusClass: "",
    mainText: "",
    subText: "",
    dotColor: "",
    accent: "",
    stmtBtn: false,
    title: "",
    // The ids of other selections that this row stands for too: a pin of one
    // of them marks the row as a pin of its own does.
    altIds: [],
    ...fields,
  };
}

// Marks a built list as a tree where any of its rows has rows under it: every
// row then keeps a column for the chevron that its parents carry, so that
// names at one depth stand in one column.
export function markTreeRows(items) {
  const tree = items.some((it) => it.isGroup);
  for (const it of items) {
    it.tree = tree && !it.sectionHeading;
  }
  return items;
}

// Whether a row with rows under it is folded: `collapsedGroups` holds the
// keys of the folded ones.
function isFolded(collapsedGroups, key) {
  return Boolean(
    collapsedGroups &&
    Object.hasOwn(collapsedGroups, key) &&
    collapsedGroups[key],
  );
}

// Whether the lists leave a port's feed policy row out: the `implicit_sole`
// row of a port with one site, which says no more than the site's own row
// does. It is listed where it fails, where it names unfed branches, and where
// its status is not its port's, whose badge is `parentBadge`.
function policyRowIsRedundant(row, parentBadge) {
  return (
    row.form === "implicit_sole" &&
    row.status !== "violated" &&
    (row.counterexample?.unfedBranches || []).length === 0 &&
    statusMeta(row.status).badge === parentBadge
  );
}

// A status's badge and its class on a row under a parent whose badge is
// `parentBadge`: none where the two are the same, as the parent's row says it
// already. A failure keeps its badge under a parent that fails, which says
// which of the parent's rows it is that fails.
function badgeUnder(st, parentBadge) {
  return st.badge === parentBadge && st.badge !== "FAIL"
    ? { statusBadge: "", statusClass: "" }
    : { statusBadge: st.badge, statusClass: st.cls };
}

// A status's badge and its class on a row that stands alone: none for a pass.
// The lists mark what fails and what is not checked, and a clean layout's
// rows carry no column of `PASS`.
function badgeUnlessPass(st) {
  return st.badge === "PASS"
    ? { statusBadge: "", statusClass: "" }
    : { statusBadge: st.badge, statusClass: st.cls };
}

// Whether an internal-net check has something to say: it fails, it is left to
// the parent, or it holds a counterexample.
function internalCheckHasIssue(check) {
  return (
    check.status === "violated" ||
    check.status === "open_obligation" ||
    Boolean(check.counterexample)
  );
}

// What a root site's row says beside its name: optional access, what its
// mating ends offer, incidental edge metal, and its attachments.
function rootSiteSubParts(site) {
  const parts = [];
  if (site.optionalSite) parts.push("optional · extra");
  const ends = site.designated?.matingEnds || [];
  if (ends.some((e) => e.continuable)) parts.push("cont");
  else if (ends.length > 0) parts.push("reaches");
  if ((site.incidentalEdgeSides || []).length > 0 && ends.length === 0) {
    parts.push("incidental");
  }
  if ((site.attachments || []).length > 0) {
    const cuts = site.attachments.reduce(
      (sum, a) => sum + (a.cutCount || 0),
      0,
    );
    parts.push(cuts > 0 ? `${cuts} cuts` : "attached");
  }
  return parts;
}

// What a placed child's site's row says beside its name.
function childSiteSubText(site) {
  const attCount = (site.attachments || []).length;
  return site.optionalSite
    ? "opt"
    : attCount > 0
      ? `${attCount} att`
      : site.unoccupiedMetalPresent
        ? "unoccupied"
        : "";
}

// The one site of a port whose row and its site's are one row, or `null`
// where the port is a parent of rows: a port with one required site that has
// no name of its own (`portName` or none), with no policy row listed
// (`shownPolicyRows`) and nothing else to say under it (`plain`). A site that
// fails under a port that does not keeps its own row, which says so.
function soleSiteOfFlatPort(
  sites,
  portName,
  portStatus,
  shownPolicyRows,
  plain,
) {
  if (!plain || (sites || []).length !== 1 || shownPolicyRows.length > 0) {
    return null;
  }
  const site = sites[0];
  if (site.optionalSite) return null;
  if (site.key && site.key !== portName) return null;
  if (site.status === "violated" && portStatus !== "violated") return null;
  return site;
}

// Builds the upgraded Ports sidebar list when `data.interface` is present:
// ordered `portGroups` (collapsible, warning/missing-feed visible when
// collapsed), ports in schematic order, sites (with optional/extra-access
// markers), and repeated `connect` feed policy rows grouped under their port.
// A policy row carries its status badge where that is not its port's, and a
// one-site port's `implicit_sole` row is left out (`policyRowIsRedundant`).
// A port says how many sites it has where it is folded, and its site rows say
// it where it is not. A port with one plain site and nothing else under it is
// one row with no chevron (`soleSiteOfFlatPort`), which carries the site's
// layer and what the site's row would say.
export function buildInterfacePortListItems(view, collapsedGroups) {
  const iface = view.data.interface;
  if (!iface) return [];
  const ports = iface.ports || [];
  const groups = iface.portGroups || [];
  const netIdxByName = view.data.ifaceIndex?.netIdxByName || new Map();
  const groupByName = new Map();
  groups.forEach((g, gi) => groupByName.set(g.name, { g, gi }));

  const items = [];
  const emittedGroups = new Set();
  let listPos = 0;

  const pushInteractive = (fields) => {
    items.push(makeRow({ ...fields, listPos }));
    listPos += 1;
  };

  const emitPortTree = (port, depth) => {
    const pSel = port.selectionKey;
    const pId = selectionKeyId(pSel);
    const st = statusMeta(port.status);
    const ni = netIdxByName.get(port.name);
    const net = ni !== undefined ? view.data.nets[ni] : null;
    const mustBridge = portMustBridge(iface, port);
    const siteCount = (port.sites || []).length;
    const unfedCount = (port.unfedInternalBranches || []).length;
    // A port is the parent of its sites and feed policies.
    const portKey = `port:${port.name}`;
    const policyRows = (port.policyRows || []).filter(
      (row) => !policyRowIsRedundant(row, st.badge),
    );
    const soleSite = soleSiteOfFlatPort(
      port.sites,
      port.name,
      port.status,
      policyRows,
      unfedCount === 0 && !mustBridge,
    );
    if (soleSite) {
      const sId = selectionKeyId(soleSite.selectionKey);
      const flatParts = rootSiteSubParts(soleSite);
      if (iface.isPrivateSubcell) flatParts.unshift("private cut");
      const flatSub = flatParts.join(" · ");
      pushInteractive({
        key: `sel:${pId}`,
        kind: "selection",
        index: pId,
        sel: pSel,
        id: pId,
        altIds: [sId],
        nested: depth > 0,
        depth,
        missing: port.status === "violated",
        badge: soleSite.layer || "",
        statusBadge: st.badge,
        statusClass: st.cls,
        mainText: port.name,
        subText: flatSub,
        dotColor: net?.color || "",
        accent: port.status === "violated" ? "acc-warn" : "",
        title: `${port.name} (${st.label}, ${soleSite.layer || "no layer"})${flatSub ? ` — ${flatSub}` : ""}`,
      });
      return;
    }
    const hasRows = siteCount + policyRows.length > 0;
    const folded = hasRows && isFolded(collapsedGroups, portKey);
    const subParts = [];
    if (iface.isPrivateSubcell) subParts.push("private cut");
    if (folded && siteCount > 1) subParts.push(`${siteCount} sites`);
    if (unfedCount > 0) subParts.push(`${unfedCount} unfed`);
    const subText = subParts.join(" · ");
    pushInteractive({
      key: `sel:${pId}`,
      kind: "selection",
      index: pId,
      sel: pSel,
      id: pId,
      isGroup: hasRows,
      groupKey: hasRows ? portKey : "",
      collapsed: folded,
      nested: depth > 0,
      depth,
      missing: port.status === "violated",
      badge: mustBridge ? "MUST BRIDGE" : "",
      badgeClass: mustBridge ? "pill-bridge" : "",
      badgeTitle: mustBridge ? MUST_BRIDGE_TITLE : "",
      statusBadge: st.badge,
      statusClass: st.cls,
      mainText: port.name,
      subText,
      dotColor: net?.color || "",
      accent: port.status === "violated" ? "acc-warn" : "",
      title: `${port.name} (${st.label})${subText ? ` — ${subText}` : ""}${mustBridge ? ` — ${MUST_BRIDGE_TITLE}` : ""}`,
    });
    if (folded) return;

    // Sites under this port (show all sites when multi-site, optional, or with
    // offers/origins/attachments; always show at least one site row so users
    // can select the exact site independently of the port).
    for (const site of port.sites || []) {
      const sSel = site.selectionKey;
      const sId = selectionKeyId(sSel);
      const sst = statusMeta(site.status);
      const sSubParts = rootSiteSubParts(site);
      const sLabel = site.key || site.displayName || port.name;
      pushInteractive({
        key: `sel:${sId}`,
        kind: "selection",
        index: sId,
        sel: sSel,
        id: sId,
        nested: true,
        depth: depth + 1,
        missing: site.status === "violated",
        badge: site.layer || "site",
        statusBadge: site.optionalSite
          ? "OPT"
          : site.status === "violated"
            ? sst.badge
            : "",
        statusClass: site.optionalSite ? "st-muted" : sst.cls,
        mainText: `site ${sLabel}`,
        subText: sSubParts.join(" · "),
        accent: site.optionalSite
          ? "acc-site-opt"
          : site.status === "violated"
            ? "acc-warn"
            : "acc-site",
        title: `${site.displayName || sLabel} (${site.layer || "no layer"}, ${site.optionalSite ? "optional extra access" : "required access"}, ${sst.label})`,
      });
    }

    // Repeated `connect` / `whole_forward` feed policy rows grouped under port.
    for (const row of policyRows) {
      const rSel = row.selectionKey;
      const rId = selectionKeyId(rSel);
      const rst = statusMeta(row.status);
      const fm = policyFormMeta(row.form);
      const rSub =
        row.counterexample &&
        (row.counterexample.unfedBranches || []).length > 0
          ? `unfed: ${row.counterexample.unfedBranches.join(", ")}`
          : row.openToParent && row.status === "open_obligation"
            ? "open to parent"
            : "";
      pushInteractive({
        key: `sel:${rId}`,
        kind: "selection",
        index: rId,
        sel: rSel,
        id: rId,
        nested: true,
        depth: depth + 1,
        missing: row.status === "violated",
        badge: fm.badge,
        ...badgeUnder(rst, st.badge),
        mainText: row.label,
        subText: rSub,
        accent: row.status === "violated" ? "acc-warn" : "acc-policy",
        title: `${fm.label}: ${row.label} [${rst.label}]`,
      });
    }
  };

  for (let pi = 0; pi < ports.length; pi++) {
    const port = ports[pi];
    if (port.group && groupByName.has(port.group)) {
      if (emittedGroups.has(port.group)) continue;
      emittedGroups.add(port.group);
      const { g } = groupByName.get(port.group);
      const gKey = `iface:${g.name}`;
      const collapsed = Boolean(
        collapsedGroups &&
        ((Object.hasOwn(collapsedGroups, gKey) && collapsedGroups[gKey]) ||
          (Object.hasOwn(collapsedGroups, g.name) && collapsedGroups[g.name])),
      );
      const gSel = g.selectionKey;
      const gId = selectionKeyId(gSel);
      const missingCount = (g.missingFeeds || []).length;
      const warnText =
        missingCount > 0
          ? `! ${missingCount} missing`
          : g.hasWarning
            ? "! warning"
            : "";
      pushInteractive({
        key: `sel:${gId}`,
        kind: "selection",
        index: gId,
        sel: gSel,
        id: gId,
        isGroup: true,
        groupKey: g.name,
        collapsed,
        missing: Boolean(g.hasWarning),
        badge: String((g.portIndices || []).length),
        statusBadge: g.hasWarning ? "FAIL" : "",
        statusClass: g.hasWarning ? "st-fail" : "",
        mainText: g.name,
        subText: warnText,
        accent: g.hasWarning ? "acc-warn" : "acc-port-group",
        title: `${g.name} (${(g.portIndices || []).length} ports)${warnText ? ` — ${warnText}` : ""}`,
      });
      if (!collapsed) {
        for (const mi of g.portIndices || []) {
          const mp = ports[mi];
          if (mp) emitPortTree(mp, 1);
        }
      }
    } else {
      emitPortTree(port, 0);
    }
  }
  return markTreeRows(items);
}

// Builds the **Iface** sidebar tab listing landmarks, abutting edges,
// guarantees, internal checks, diagnostics, and placed child boundaries. The
// contract itself has no row: the canvas's `CONTRACT` badge and the idle
// inspector state it where it is not a pass, and a row for it would select
// nothing a mode draws. A row that passes carries no `PASS` badge.
export function buildInterfaceTabItems(view, collapsedGroups) {
  const iface = view.data.interface;
  const children = view.data.childBoundaries || [];
  const items = [];
  let listPos = 0;

  const pushHeading = (key, label) => {
    items.push(
      makeRow({
        key: `hdr:${key}`,
        sectionHeading: true,
        mainText: label,
      }),
    );
  };
  const pushInteractive = (fields) => {
    items.push(makeRow({ ...fields, listPos }));
    listPos += 1;
  };

  if (iface) {
    // 1. Landmarks & `line_at` ticks.
    if ((iface.landmarks || []).length > 0) {
      pushHeading("landmarks", "Landmarks");
      for (const lm of iface.landmarks) {
        const sel = lm.selectionKey;
        const id = selectionKeyId(sel);
        const st = statusMeta(lm.inspector?.status || "unchecked");
        const hasLineAt = Boolean(lm.publishedPosition);
        const sub = hasLineAt
          ? `line_at ${lm.publishedPosition.requestedNm} nm`
          : `${lm.coordinateNm} nm`;
        pushInteractive({
          key: `sel:${id}`,
          kind: "selection",
          index: id,
          sel,
          id,
          missing: st.badge === "FAIL",
          badge:
            lm.axis === "vertical"
              ? "X"
              : lm.axis === "horizontal"
                ? "Y"
                : "LM",
          ...(hasLineAt
            ? badgeUnlessPass(st)
            : { statusBadge: "", statusClass: st.cls }),
          mainText: lm.name,
          subText: sub,
          accent: st.badge === "FAIL" ? "acc-warn" : "acc-landmark",
          title: `Landmark ${lm.name} (${lm.axis}, ${sub}, ${st.label})`,
        });
      }
    }

    // 2. Abutting edges.
    if ((iface.abuttingEdges || []).length > 0) {
      pushHeading("abut", "Abutting edges");
      for (const abut of iface.abuttingEdges) {
        const sel = abut.selectionKey;
        const id = selectionKeyId(sel);
        const st = statusMeta(abut.status);
        pushInteractive({
          key: `sel:${id}`,
          kind: "selection",
          index: id,
          sel,
          id,
          missing: abut.status === "violated",
          badge: "ABUT",
          ...badgeUnlessPass(st),
          mainText: `${abut.edge} edge`,
          subText: st.badge === "PASS" ? "" : st.label,
          accent: abut.status === "violated" ? "acc-warn" : "acc-bnd",
          title: `Abutting ${abut.edge} edge (${st.label})`,
        });
      }
    }

    // 3. Guarantees & check statuses.
    if ((iface.guarantees || []).length > 0) {
      pushHeading("guarantees", "Guarantees");
      for (const g of iface.guarantees) {
        const sel = g.selectionKey;
        const id = selectionKeyId(sel);
        const st = statusMeta(g.status);
        pushInteractive({
          key: `sel:${id}`,
          kind: "selection",
          index: id,
          sel,
          id,
          missing: g.status === "violated",
          badge: g.kind || "guar",
          ...badgeUnlessPass(st),
          mainText: g.label,
          subText:
            (g.witnesses || []).length > 0
              ? `${g.witnesses.length} witness`
              : "",
          accent: g.status === "violated" ? "acc-warn" : "acc-bnd",
          title: `${g.label} [${st.label}]`,
        });
      }
    }

    // 4. Internal-net checks (parent internal wiring such as `busy`): those
    //    with something to say. A check that passes has no row, and where all
    //    pass the section has no heading.
    if ((iface.internalChecks || []).some(internalCheckHasIssue)) {
      pushHeading("internal", "Internal net checks");
      (iface.internalChecks || []).forEach((check, idx) => {
        if (!internalCheckHasIssue(check)) return;
        const sel = {
          occurrencePath: iface.occurrencePath || "",
          resourceKind: "internal_check",
          publicKey: check.key || check.net || `internal:${idx}`,
        };
        const id = selectionKeyId(sel);
        const st = statusMeta(check.status);
        const sub = check.counterexample
          ? "counterexample"
          : `${(check.attachments || []).length} att`;
        pushInteractive({
          key: `sel:${id}`,
          kind: "selection",
          index: id,
          sel,
          id,
          missing: check.status === "violated",
          badge: "INT",
          statusBadge: st.badge,
          statusClass: st.cls,
          mainText: check.net || check.key,
          subText: sub,
          accent: check.status === "violated" ? "acc-warn" : "acc-policy",
          title: `Internal net ${check.net}: ${st.label}`,
        });
      });
    }

    // 5. Report diagnostics (always shown, especially vital in declaration-only mode).
    if ((iface.diagnostics || []).length > 0) {
      pushHeading("diagnostics", "Report diagnostics");
      (iface.diagnostics || []).forEach((diag, idx) => {
        const sel = {
          occurrencePath: diag.occurrencePath || iface.occurrencePath || "",
          resourceKind: "diagnostic",
          publicKey: `${diag.key || diag.rule || "diag"}:${idx}`,
        };
        const id = selectionKeyId(sel);
        const st = statusMeta(diag.status);
        pushInteractive({
          key: `sel:${id}`,
          kind: "selection",
          index: id,
          sel,
          id,
          missing: diag.status === "violated",
          badge: diag.rule || "diag",
          statusBadge: st.badge,
          statusClass: st.cls,
          mainText: diag.message || diag.key,
          subText: diag.port
            ? `${diag.port}${diag.siteKey ? `.${diag.siteKey}` : ""}`
            : "",
          accent: diag.status === "violated" ? "acc-warn" : "acc-rule",
          title: `[${st.label}] ${diag.message || diag.key}`,
        });
      });
    }
  }

  // 6. Placed child boundaries (in Logical & Proportional parent views).
  if (children.length > 0) {
    pushHeading("children", "Placed child boundaries");
    for (const cb of children) {
      const cSel = cb.selectionKey;
      const cId = selectionKeyId(cSel);
      const cst = statusMeta(cb.inspector?.status || "unchecked");
      const gKey = `child:${cb.instance}`;
      const collapsed = Boolean(
        collapsedGroups &&
        Object.hasOwn(collapsedGroups, gKey) &&
        collapsedGroups[gKey],
      );
      const orient = [
        cb.rotation ? `${cb.rotation}°` : "",
        cb.mirror ? "mirrored" : "",
      ]
        .filter(Boolean)
        .join(" ");
      pushInteractive({
        key: `sel:${cId}`,
        kind: "selection",
        index: cId,
        sel: cSel,
        id: cId,
        isGroup: true,
        groupKey: gKey,
        collapsed,
        missing: Boolean(cb.hasWarning),
        badge: "CELL",
        statusBadge: cst.badge,
        statusClass: cst.cls,
        mainText: cb.instance,
        subText: orient || cb.topCell || "",
        accent: cb.hasWarning ? "acc-warn" : "acc-cell",
        title: `Placed child ${cb.instance} (${cst.label})`,
      });
      if (collapsed) continue;

      const emitChildPortTree = (cp, portDepth) => {
        const cpSel = cp.selectionKey || {
          occurrencePath: cb.instance,
          resourceKind: "port",
          publicKey: cp.childPort,
        };
        const cpId = selectionKeyId(cpSel);
        const cpst = statusMeta(cp.obligationStatus);
        const label =
          cp.parentNet && cp.parentNet !== cp.childPort
            ? `${cp.childPort} → ${cp.parentNet}`
            : cp.childPort;
        // A child port is the parent of its sites and feed policies.
        const cpKey = `child:${cb.instance}:port:${cp.childPort}`;
        const shownRows = (cp.policyRows || []).filter(
          (row) => !policyRowIsRedundant(row, cpst.badge),
        );
        const soleSite = soleSiteOfFlatPort(
          cp.sites,
          cp.childPort,
          cp.obligationStatus,
          shownRows,
          (cp.unfedInternalBranches || []).length === 0,
        );
        if (soleSite) {
          const csSel = soleSite.selectionKey || {
            occurrencePath: cb.instance,
            resourceKind: "site",
            publicKey: soleSite.key
              ? `${cp.childPort}:${soleSite.key}`
              : cp.childPort,
          };
          const flatSub = childSiteSubText(soleSite);
          pushInteractive({
            key: `sel:${cpId}`,
            kind: "selection",
            index: cpId,
            sel: cpSel,
            id: cpId,
            altIds: [selectionKeyId(csSel)],
            nested: true,
            depth: portDepth,
            missing: cp.obligationStatus === "violated",
            badge: soleSite.layer || "",
            statusBadge: cpst.badge,
            statusClass: cpst.cls,
            mainText: label,
            subText: flatSub,
            accent: cp.obligationStatus === "violated" ? "acc-warn" : "",
            title: `${cb.instance}.${cp.childPort} (${cpst.label}, ${soleSite.layer || "no layer"})${flatSub ? ` — ${flatSub}` : ""}`,
          });
          return;
        }
        const hasRows = (cp.sites || []).length + shownRows.length > 0;
        const folded = hasRows && isFolded(collapsedGroups, cpKey);
        pushInteractive({
          key: `sel:${cpId}`,
          kind: "selection",
          index: cpId,
          sel: cpSel,
          id: cpId,
          isGroup: hasRows,
          groupKey: hasRows ? cpKey : "",
          collapsed: folded,
          nested: true,
          depth: portDepth,
          missing: cp.obligationStatus === "violated",
          badge: "PORT",
          statusBadge: cpst.badge,
          statusClass: cpst.cls,
          mainText: label,
          subText: folded ? `${(cp.sites || []).length}s` : "",
          accent: cp.obligationStatus === "violated" ? "acc-warn" : "",
          title: `${cb.instance}.${cp.childPort} (${cpst.label})`,
        });
        if (folded) return;

        for (const cs of cp.sites || []) {
          const csSel = cs.selectionKey || {
            occurrencePath: cb.instance,
            resourceKind: "site",
            publicKey: cs.key ? `${cp.childPort}:${cs.key}` : cp.childPort,
          };
          const csId = selectionKeyId(csSel);
          const csst = statusMeta(cs.status);
          const sub = childSiteSubText(cs);
          pushInteractive({
            key: `sel:${csId}`,
            kind: "selection",
            index: csId,
            sel: csSel,
            id: csId,
            nested: true,
            depth: portDepth + 1,
            missing: cs.status === "violated",
            badge: cs.layer || "site",
            statusBadge: cs.optionalSite
              ? "OPT"
              : cs.status === "violated"
                ? csst.badge
                : "",
            statusClass: cs.optionalSite ? "st-muted" : csst.cls,
            mainText: cs.displayName || cs.key || cp.childPort,
            subText: sub,
            accent: cs.optionalSite
              ? "acc-site-opt"
              : cs.status === "violated"
                ? "acc-warn"
                : "acc-site",
            title: `${cb.instance}.${cs.displayName || cs.key} (${csst.label})`,
          });
        }

        // Emit repeated child feed policy rows independently under their port.
        // A row's place among all of its port's rows names it where it has no
        // key of its own, so the rows left out keep their places.
        (cp.policyRows || []).forEach((row, rowIndex) => {
          if (!shownRows.includes(row)) return;
          const rSel = row.selectionKey || {
            occurrencePath: cb.instance,
            resourceKind: "requirement",
            publicKey: `${cp.childPort}:${row.form}:${rowIndex}`,
          };
          const rId = selectionKeyId(rSel);
          const rst = statusMeta(row.status);
          const fm = policyFormMeta(row.form);
          const rSub =
            row.counterexample &&
            (row.counterexample.unfedBranches || []).length > 0
              ? `unfed: ${row.counterexample.unfedBranches.join(", ")}`
              : row.openToParent && row.status === "open_obligation"
                ? "open to parent"
                : "";
          pushInteractive({
            key: `sel:${rId}`,
            kind: "selection",
            index: rId,
            sel: rSel,
            id: rId,
            nested: true,
            depth: portDepth + 1,
            missing: row.status === "violated",
            badge: fm.badge,
            ...badgeUnder(rst, cpst.badge),
            mainText: row.label,
            subText: rSub,
            accent: row.status === "violated" ? "acc-warn" : "acc-policy",
            title: `${cb.instance}.${cp.childPort} ${fm.label}: ${row.label} [${rst.label}]`,
          });
        });
      };

      // Emit placed child port groups (preserving schematic declaration order
      // across reflection/rotation) with collapsed warning summaries, plus
      // ungrouped child ports inline.
      const childPorts = cb.ports || [];
      const childGroups = cb.portGroups || [];
      const childGroupByName = new Map();
      const childGroupByPortIndex = new Map();
      for (const g of childGroups) {
        childGroupByName.set(g.name, g);
        for (const pi of g.portIndices || []) {
          childGroupByPortIndex.set(pi, g);
        }
      }
      const emittedChildGroups = new Set();
      const emitChildGroup = (g) => {
        emittedChildGroups.add(g.name);
        const pgKey = `child:${cb.instance}:pg:${g.name}`;
        const pgCollapsed = Boolean(
          collapsedGroups &&
          Object.hasOwn(collapsedGroups, pgKey) &&
          collapsedGroups[pgKey],
        );
        const gSel = g.selectionKey || {
          occurrencePath: cb.instance,
          resourceKind: "port_group",
          publicKey: g.name,
        };
        const gId = selectionKeyId(gSel);
        const missingCount = (g.missingFeeds || []).length;
        const warnText =
          missingCount > 0
            ? `! ${missingCount} missing`
            : g.hasWarning
              ? "! warning"
              : "";
        const memberCount = (g.portIndices || []).length;
        pushInteractive({
          key: `sel:${gId}`,
          kind: "selection",
          index: gId,
          sel: gSel,
          id: gId,
          isGroup: true,
          groupKey: pgKey,
          collapsed: pgCollapsed,
          nested: true,
          depth: 1,
          missing: Boolean(g.hasWarning),
          badge: String(memberCount),
          statusBadge: g.hasWarning ? "FAIL" : "",
          statusClass: g.hasWarning ? "st-fail" : "",
          mainText: g.name,
          subText: warnText,
          accent: g.hasWarning ? "acc-warn" : "acc-port-group",
          title: `${cb.instance}.${g.name} (${memberCount} ports)${warnText ? ` — ${warnText}` : ""}`,
        });
        if (!pgCollapsed) {
          for (const mi of g.portIndices || []) {
            const mp = childPorts[mi];
            if (mp) emitChildPortTree(mp, 2);
          }
        }
      };

      for (let pi = 0; pi < childPorts.length; pi++) {
        const cp = childPorts[pi];
        const g =
          childGroupByPortIndex.get(pi) ||
          (cp.group && childGroupByName.has(cp.group)
            ? childGroupByName.get(cp.group)
            : null);
        if (g) {
          if (!emittedChildGroups.has(g.name)) emitChildGroup(g);
        } else {
          emitChildPortTree(cp, 1);
        }
      }
      for (const g of childGroups) {
        if (!emittedChildGroups.has(g.name)) emitChildGroup(g);
      }

      for (const lm of cb.landmarks || []) {
        const lSel = lm.selectionKey;
        const lId = selectionKeyId(lSel);
        pushInteractive({
          key: `sel:${lId}`,
          kind: "selection",
          index: lId,
          sel: lSel,
          id: lId,
          nested: true,
          depth: 1,
          badge: lm.axis === "vertical" ? "X" : "Y",
          statusBadge: lm.promisedCoincident ? "ALIGN" : "",
          statusClass: "st-info",
          mainText: `${cb.instance}.${lm.name}`,
          subText: `${lm.coordinateNm} nm`,
          accent: "acc-landmark",
          title: `Child landmark ${cb.instance}.${lm.name} at ${lm.coordinateNm} nm`,
        });
      }

      for (const cr of cb.continuedRoutes || []) {
        const rSel = cr.selectionKey;
        const rId = selectionKeyId(rSel);
        pushInteractive({
          key: `sel:${rId}`,
          kind: "selection",
          index: rId,
          sel: rSel,
          id: rId,
          nested: true,
          depth: 1,
          badge: "CONT",
          statusBadge: `${cr.widthNm}nm`,
          statusClass: "st-info",
          mainText: `${cr.childPort}${cr.siteKey ? `.${cr.siteKey}` : ""} (${cr.side})`,
          subText: cr.stoppingTerminal || "",
          accent: "acc-bnd",
          title: `Continued route: ${cr.widthSource} → ${cr.stoppingTerminal}`,
        });
      }

      for (const ind of cb.detailIndicators || []) {
        const dSel = ind.selectionKey;
        const dId = selectionKeyId(dSel);
        pushInteractive({
          key: `sel:${dId}`,
          kind: "selection",
          index: dId,
          sel: dSel,
          id: dId,
          nested: true,
          depth: 1,
          badge: "DETAIL",
          statusBadge: "SCALE",
          statusClass: "st-warn",
          mainText:
            ind.kind === "cavity_geometry" ? "cavity geometry" : ind.kind,
          subText: "physical scale",
          accent: "acc-warn",
          title: ind.label,
        });
      }
    }
  }

  return markTreeRows(items);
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

// Formats attachment event summary text (cuts, layer, parent net).
function formatAttachmentLine(att) {
  const parts = [];
  if (att.layer) parts.push(`\`${att.layer}\``);
  if (att.parentNet) parts.push(`net \`${att.parentNet}\``);
  if (att.cutCount > 0) {
    parts.push(`${att.cutCount} cut${att.cutCount === 1 ? "" : "s"}`);
  } else if (att.kind) {
    parts.push(att.kind);
  }
  if ((att.padRects || []).length > 0) {
    parts.push(
      `${att.padRects.length} pad${att.padRects.length === 1 ? "" : "s"}`,
    );
  }
  return parts.join(" · ") || "attachment";
}

// Formats InspectorFields standard tags (rule, status, owner, units) so every
// status and requirement reads clearly without relying on color alone.
function inspectorFieldTags(fields) {
  if (!fields) return [];
  const tags = [];
  if (fields.status) {
    const st = statusMeta(fields.status);
    tags.push(`status: ${st.label}`);
  }
  if (fields.rule) tags.push(`rule: ${fields.rule}`);
  if (fields.owner) tags.push(`owner: ${fields.owner}`);
  if (fields.units) tags.push(`units: ${fields.units}`);
  return tags;
}

// Builds the rich color-independent Inspector view model for a `"selection"`
// focus across all 4 view modes.
export function buildSelectionInspectorModel(view, focus, empty) {
  const data = view.data;
  const index = data.ifaceIndex;
  if (!index || !focus || !focus.id) return empty;
  const entry = index.byId.get(focus.id);
  if (!entry) return empty;

  const iface = data.interface;
  const netChipFor = (ni) => {
    if (ni !== null && ni !== undefined && data.nets[ni]) {
      return [{ name: data.nets[ni].name, index: ni }];
    }
    return [];
  };

  switch (entry.itemType) {
    case "contract_summary": {
      const ci = entry.iface;
      const verdict = resolveInterfaceVerdict(ci);
      const tags = [];
      if (verdict) tags.push(`status: ${statusMeta(verdict).label}`);
      if (ci.declarationOnly || !ci.hasGeometry) tags.push("declaration-only");
      if (ci.isPrivateSubcell) tags.push("private subcell cut");
      if (ci.externalGdsCell) tags.push(`external GDS: ${ci.externalGdsCell}`);
      if (ci.pdk) tags.push(`pdk: ${ci.pdk}`);
      const leftItems = [
        `Target: \`${ci.targetLabel || ci.topCell || "unnamed"}\``,
        `Ports: ${(ci.ports || []).length}, Landmarks: ${(ci.landmarks || []).length}, Guarantees: ${(ci.guarantees || []).length}`,
      ];
      if (ci.isPrivateSubcell && ci.enclosingWiringCheck) {
        leftItems.push(
          `Enclosing wiring check: \`${ci.enclosingWiringCheck}\``,
        );
      }
      const rightItems = [];
      if (ci.reportSummary) rightItems.push(ci.reportSummary);
      if ((ci.diagnostics || []).length > 0) {
        rightItems.push(
          `${ci.diagnostics.length} diagnostic(s): ${ci.diagnostics[0].message}`,
        );
      }
      if (rightItems.length === 0) {
        rightItems.push(
          verdict === "unchecked"
            ? "Interface not checked."
            : "Interface check complete.",
        );
      }
      return {
        ...empty,
        title: ci.isPrivateSubcell
          ? `Private subcell cut ${ci.occurrencePath || ci.topCell}`
          : `Interface ${ci.topCell || ci.targetLabel}`,
        tags,
        desc:
          ci.declarationOnly || !ci.hasGeometry
            ? "Drawing failed or produced no geometry; declarations and diagnostics are retained without inventing a picture."
            : ci.reportSummary || "",
        cols: {
          leftTitle: "Contract metadata",
          rightTitle: "Report status",
          heldBy: leftItems,
          leftOpen: rightItems,
        },
      };
    }

    case "port_group": {
      const g = entry.group;
      const members = (g.portIndices || [])
        .map((pi) => iface?.ports?.[pi])
        .filter(Boolean);
      const netChips = [];
      const seenNets = new Set();
      for (const mp of members) {
        const ni = index.netIdxByName.get(mp.name);
        if (ni !== undefined && !seenNets.has(ni)) {
          seenNets.add(ni);
          netChips.push({ name: data.nets[ni].name, index: ni });
        }
      }
      const tags = [
        "port group",
        `${members.length} ${members.length === 1 ? "port" : "ports"}`,
        g.hasWarning ? "status: violated" : "status: ok",
      ];
      const leftItems = [
        `Members (declaration order): ${(g.portNames || members.map((m) => m.name)).join(", ")}.`,
      ];
      const rightItems = [];
      for (const mf of g.missingFeeds || []) {
        const target = [mf.instance, mf.port, mf.siteKey]
          .filter(Boolean)
          .join(".");
        rightItems.push(`Missing feed \`${target}\`: ${mf.detail}`);
      }
      if (rightItems.length === 0) {
        rightItems.push("No missing feeds reported in this group.");
      }
      return {
        ...empty,
        title: `Port group ${g.name}`,
        tags,
        netChips,
        cols: {
          leftTitle: "Group members",
          rightTitle: "Feed status",
          heldBy: leftItems,
          leftOpen: rightItems,
        },
      };
    }

    case "port": {
      const port = entry.port;
      const tags = inspectorFieldTags(port.inspector);
      if (port.group) tags.push(`group: ${port.group}`);
      if (port.canLeaveOpen) tags.push("can_leave_open");
      if (portMustBridge(iface, port)) tags.push("must bridge");
      if (iface?.isPrivateSubcell) tags.push("private subcell cut");

      const leftItems = [];
      for (const site of port.sites || []) {
        const role = site.optionalSite ? "optional extra access" : "required";
        leftItems.push(
          `Site \`${site.displayName || site.key || port.name}\` on \`${site.layer || "?"}\` (${role})`,
        );
      }
      for (const sc of port.sideCoverage || []) {
        if (sc.coversAll) {
          leftItems.push(`Side \`${sc.side}\`: covers all required feeds`);
        } else if ((sc.offeredSites || []).length > 0) {
          leftItems.push(
            `Side \`${sc.side}\`: partial (missing ${(sc.missingChoices || []).join(", ")})`,
          );
        }
      }

      const rightItems = [];
      for (const row of port.policyRows || []) {
        const st = statusMeta(row.status);
        rightItems.push(
          `[${st.badge}] ${policyFormMeta(row.form).label}: \`${row.label}\``,
        );
      }
      if ((port.unfedInternalBranches || []).length > 0) {
        rightItems.push(
          `Unfed internal branches: ${port.unfedInternalBranches.join(", ")}`,
        );
      }
      if (iface?.isPrivateSubcell && iface.enclosingWiringCheck) {
        rightItems.push(
          `Enclosing wiring check: \`${iface.enclosingWiringCheck}\``,
        );
      }

      return {
        ...empty,
        title: `Port ${port.name}`,
        tags,
        netChips: netChipFor(entry.netIndex),
        loc: port.inspector?.source || "",
        desc: port.inspector?.detail || "",
        cols:
          leftItems.length > 0 || rightItems.length > 0
            ? {
                leftTitle: "Sites & side coverage",
                rightTitle: "Feed policies & obligations",
                heldBy: leftItems.length > 0 ? leftItems : ["No sites."],
                leftOpen:
                  rightItems.length > 0
                    ? rightItems
                    : ["No explicit policy rows."],
              }
            : null,
      };
    }

    case "site":
    case "mating_end": {
      const port = entry.port;
      const site = entry.site;
      const isEnd = entry.itemType === "mating_end";
      const fields = isEnd ? entry.end.inspector : site.inspector;
      const tags = inspectorFieldTags(fields);
      if (site.layer) tags.push(`layer: ${site.layer}`);
      if (site.optionalSite) tags.push("extra access (optional)");
      if (isEnd) {
        tags.push(entry.end.continuable ? "continuable" : "reaches");
        tags.push(`edge: ${entry.end.side}`);
      }

      const leftItems = [];
      if (site.designated) {
        leftItems.push(
          `Designated strip: ${site.designated.orientation} \`${site.designated.layer}\` (${site.designated.widthNm} nm)`,
        );
        for (const end of site.designated.matingEnds || []) {
          const kind = end.continuable ? "continuable" : "reaches";
          leftItems.push(
            `Offered \`${kind}\` on \`${end.side}\` (${end.widthNm} nm, ${statusMeta(end.status).label})`,
          );
        }
      }
      if ((site.incidentalEdgeSides || []).length > 0) {
        leftItems.push(
          `Incidental edge metal (not offered): ${site.incidentalEdgeSides.join(", ")}`,
        );
      }
      if ((site.origins || []).length > 0) {
        leftItems.push(
          `Origins: ${site.origins.map((o) => `\`${o.instance}.${o.port}${o.siteKey ? `.${o.siteKey}` : ""}\``).join(", ")}`,
        );
      }
      if (iface) {
        for (const lm of iface.landmarks || []) {
          for (const ss of lm.sharedSources || []) {
            if (ss.port === port.name && ss.siteKey === site.key) {
              leftItems.push(
                `Shared source with landmark \`${lm.name}\` via \`${ss.handle}\``,
              );
            }
          }
        }
      }
      const covSides = (port.sideCoverage || []).filter(
        (sc) => sc.coversAll || (sc.offeredSites || []).length > 0,
      );
      if (covSides.length > 0) {
        leftItems.push(
          `Side coverage: ${covSides.map((sc) => `${sc.side} (${sc.coversAll ? "full" : "partial"})`).join(", ")}`,
        );
      }

      // A block's own site lists the placed child sites that its wiring
      // lands on, which the canvas draws on the children alone.
      const rightItems = [];
      for (const att of site.attachments || []) {
        const onChild =
          att.instance && att.instance !== (iface?.occurrencePath || "")
            ? ` on \`${att.instance}.${att.port}${att.siteKey ? `.${att.siteKey}` : ""}\``
            : "";
        rightItems.push(`Attachment${onChild}: ${formatAttachmentLine(att)}`);
      }
      for (const w of entry.guarantee?.witnesses || []) {
        rightItems.push(
          `Witness ${w.label}: actual ${w.actual} ${w.unit} vs requested ${w.requested} ${w.unit}`,
        );
      }
      for (const d of entry.guarantee?.diagnostics || []) {
        rightItems.push(`Diagnostic: ${d.message}`);
      }
      if (rightItems.length === 0) {
        rightItems.push(
          site.optionalSite
            ? "Optional extra access site (omitted from bulk selection)."
            : "No parent attachment recorded on this standalone boundary.",
        );
      }

      return {
        ...empty,
        title: isEnd
          ? `${entry.end.continuable ? "Continuable" : "Mating"} end ${site.displayName || port.name} (${entry.end.side})`
          : `Site ${site.displayName || port.name}`,
        tags,
        netChips: netChipFor(entry.netIndex),
        loc: fields?.source || "",
        desc: fields?.detail || "",
        cols: {
          leftTitle: "Geometry, offers & origins",
          rightTitle: "Attachments & access",
          heldBy:
            leftItems.length > 0 ? leftItems : ["Exact metal access site."],
          leftOpen: rightItems,
        },
      };
    }

    case "policy": {
      const port = entry.port;
      const row = entry.row;
      const tags = inspectorFieldTags(row.inspector);
      tags.push(row.requirementKindNote || "authored physical requirement");
      tags.push(`form: ${policyFormMeta(row.form).label}`);
      if (row.openToParent) tags.push("open to parent");
      if (port.canLeaveOpen) tags.push("can_leave_open");

      const leftItems = [
        `Sites (authored order): ${(row.siteKeys || []).map((k) => `\`${k || port.name}\``).join(", ") || "none"}`,
      ];
      if (row.originKind === "child" && row.originInstance) {
        leftItems.push(
          `Forwarded from child \`${row.originInstance}.${row.originPort}\``,
        );
      }
      if ((row.coveringRequirements || []).length > 0) {
        leftItems.push(
          `Covered by: ${row.coveringRequirements.map((c) => `\`${c}\``).join(", ")}`,
        );
      }
      if ((row.componentPaths || []).length > 0) {
        leftItems.push(
          `Component paths: ${row.componentPaths.map((p) => p.join(" → ")).join("; ")}`,
        );
      }

      const rightItems = [];
      for (const att of row.attachments || []) {
        rightItems.push(`Attachment: ${formatAttachmentLine(att)}`);
      }
      if (row.counterexample) {
        const ce = row.counterexample;
        rightItems.push(`Counterexample: ${ce.description}`);
        if ((ce.connectedSites || []).length > 0) {
          rightItems.push(
            `Permitted hookup sites: ${ce.connectedSites.map((s) => `\`${s}\``).join(", ")}`,
          );
        }
        if ((ce.unfedBranches || []).length > 0) {
          rightItems.push(
            `Unfed branches: ${ce.unfedBranches.map((b) => `\`${b}\``).join(", ")}`,
          );
        }
      }
      if (rightItems.length === 0) {
        rightItems.push(
          "An attachment check verifies structural hookups; it does not state which hookups a bench exercised.",
        );
      }

      return {
        ...empty,
        title: `Policy ${port.name}: ${row.label}`,
        tags,
        netChips: netChipFor(entry.netIndex),
        loc: row.inspector?.source || "",
        desc: row.inspector?.detail || "",
        cols: {
          leftTitle: "Requirement & coverage",
          rightTitle: "Verification & counterexample",
          heldBy: leftItems,
          leftOpen: rightItems,
        },
        why: row.counterexample ? row.counterexample.description : "",
      };
    }

    case "landmark":
    case "line_at": {
      const lm = entry.landmark;
      const tick = lm.publishedPosition || null;
      const fields =
        entry.itemType === "line_at" && tick ? tick.inspector : lm.inspector;
      const tags = inspectorFieldTags(fields);
      tags.push(`axis: ${lm.axis}`);
      if (tick) tags.push(`line_at: ${tick.requestedNm} nm`);

      const leftItems = [
        `Coordinate: ${lm.coordinateNm} nm (${lm.coordinateQuarterNm} quarter-nm)`,
      ];
      if (tick) {
        leftItems.push(
          `line_at requested: ${tick.requestedNm} nm; actual: ${tick.actualNm} nm (origin ${tick.localOriginNm[0]}, ${tick.localOriginNm[1]} nm)`,
        );
      }
      const rightItems = [];
      if ((lm.sharedSources || []).length > 0) {
        for (const ss of lm.sharedSources) {
          rightItems.push(
            `Shared drawing source with \`${ss.port}${ss.siteKey ? `.${ss.siteKey}` : ""}\` via \`${ss.handle}\``,
          );
        }
      } else {
        rightItems.push("No shared drawing source binding with any port site.");
      }
      for (const d of tick?.diagnostics || []) {
        rightItems.push(`Diagnostic: ${d.message}`);
      }
      for (const w of entry.guarantee?.witnesses || []) {
        leftItems.push(
          `Witness ${w.label}: actual ${w.actual} ${w.unit} vs requested ${w.requested} ${w.unit}`,
        );
      }

      return {
        ...empty,
        title: `Landmark ${lm.name}`,
        tags,
        loc: fields?.source || "",
        desc: fields?.detail || "",
        cols: {
          leftTitle: "Landmark & position",
          rightTitle: "Shared drawing sources",
          heldBy: leftItems,
          leftOpen: rightItems,
        },
      };
    }

    case "abut": {
      const abut = entry.abut;
      return {
        ...empty,
        title: `Abutting ${abut.edge} edge`,
        tags: inspectorFieldTags(abut.inspector),
        loc: abut.inspector?.source || "",
        desc: abut.inspector?.detail || "",
      };
    }

    case "guarantee": {
      const g = entry.guarantee;
      const leftItems = (g.witnesses || []).map(
        (w) =>
          `${w.label}: actual ${w.actual} ${w.unit} vs requested ${w.requested} ${w.unit}${w.detail ? ` (${w.detail})` : ""}`,
      );
      const rightItems = (g.diagnostics || []).map((d) => {
        const locs = [d.declaringLocation, d.usingLocation]
          .filter(Boolean)
          .join(" → ");
        return `${d.message}${locs ? ` (${locs})` : ""}`;
      });
      return {
        ...empty,
        title: `Guarantee ${g.label}`,
        tags: inspectorFieldTags(g.inspector),
        loc: g.inspector?.source || "",
        desc: g.inspector?.detail || "",
        cols:
          leftItems.length > 0 || rightItems.length > 0
            ? {
                leftTitle: "Measured witnesses",
                rightTitle: "Diagnostics",
                heldBy:
                  leftItems.length > 0 ? leftItems : ["No witness values."],
                leftOpen:
                  rightItems.length > 0 ? rightItems : ["No diagnostics."],
              }
            : null,
      };
    }

    case "internal_check": {
      const check = entry.check;
      const leftItems = [];
      for (const att of check.attachments || []) {
        leftItems.push(
          `\`${att.instance}.${att.port}${att.siteKey ? `.${att.siteKey}` : ""}\`: ${formatAttachmentLine(att)}`,
        );
      }
      for (const p of check.componentPaths || []) {
        leftItems.push(`Path: ${p.join(" → ")}`);
      }
      const rightItems = [];
      if (check.counterexample) {
        rightItems.push(`Counterexample: ${check.counterexample.description}`);
        if ((check.counterexample.unfedBranches || []).length > 0) {
          rightItems.push(
            `Unfed branches: ${check.counterexample.unfedBranches.join(", ")}`,
          );
        }
      }
      for (const d of check.diagnostics || []) {
        rightItems.push(d.message);
      }
      return {
        ...empty,
        title: `Internal net ${check.net}`,
        tags: inspectorFieldTags(check.inspector),
        netChips: netChipFor(entry.netIndex),
        loc: check.inspector?.source || "",
        desc: check.inspector?.detail || "",
        cols:
          leftItems.length > 0 || rightItems.length > 0
            ? {
                leftTitle: "Attachments & paths",
                rightTitle: "Check details",
                heldBy: leftItems.length > 0 ? leftItems : ["No attachments."],
                leftOpen: rightItems.length > 0 ? rightItems : ["Satisfied."],
              }
            : null,
      };
    }

    case "diagnostic": {
      const d = entry.diag;
      const st = statusMeta(d.status);
      const tags = [
        `status: ${st.label}`,
        d.rule ? `rule: ${d.rule}` : "",
        d.occurrencePath ? `owner: ${d.occurrencePath}` : "",
        d.port ? `port: ${d.port}${d.siteKey ? `.${d.siteKey}` : ""}` : "",
      ].filter(Boolean);
      const locs = [
        d.declaringLocation ? `declared: ${d.declaringLocation}` : "",
        d.usingLocation ? `used: ${d.usingLocation}` : "",
      ].filter(Boolean);
      return {
        ...empty,
        title: `Diagnostic ${d.rule || d.key}`,
        tags,
        loc: d.declaringLocation || d.usingLocation || "",
        desc: d.message || d.key,
        why: locs.join(" · "),
      };
    }

    case "child_instance": {
      const cb = entry.cb;
      const tags = inspectorFieldTags(cb.inspector);
      if (cb.rotation) tags.push(`rot: ${cb.rotation}°`);
      if (cb.mirror) tags.push("mirrored");
      if (cb.row) tags.push(`row: ${cb.row}`);
      const leftItems = (cb.ports || []).map(
        (cp) =>
          `\`${cp.childPort}\`${cp.parentNet ? ` → \`${cp.parentNet}\`` : ""} [${statusMeta(cp.obligationStatus).badge}]`,
      );
      const rightItems = [];
      for (const cr of cb.continuedRoutes || []) {
        rightItems.push(
          `Continued \`${cr.childPort}\` (${cr.widthNm} nm) → ${cr.stoppingTerminal}`,
        );
      }
      for (const ind of cb.detailIndicators || []) {
        rightItems.push(`Detail (${ind.kind}): ${ind.label}`);
      }
      return {
        ...empty,
        title: `Child ${cb.instance}`,
        tags,
        desc: cb.inspector?.detail || "",
        cols: {
          leftTitle: "Child ports",
          rightTitle: "Continuations & details",
          heldBy: leftItems.length > 0 ? leftItems : ["No ports."],
          leftOpen:
            rightItems.length > 0
              ? rightItems
              : ["No continuations or physical-scale detail notes."],
        },
      };
    }

    case "child_port_group": {
      const g = entry.group;
      const cb = entry.cb;
      const members = (g.portIndices || [])
        .map((pi) => cb.ports?.[pi])
        .filter(Boolean);
      const netChips = [];
      const seenNets = new Set();
      for (const mp of members) {
        const ni =
          mp.parentNetIndex !== null && mp.parentNetIndex !== undefined
            ? mp.parentNetIndex
            : mp.parentNet && index.netIdxByName.has(mp.parentNet)
              ? index.netIdxByName.get(mp.parentNet)
              : null;
        if (ni !== null && data.nets[ni] && !seenNets.has(ni)) {
          seenNets.add(ni);
          netChips.push({ name: data.nets[ni].name, index: ni });
        }
      }
      const memberNames =
        (g.portNames || []).length > 0
          ? g.portNames
          : members.map((m) => m.childPort);
      const tags = [
        "child port group",
        `owner: ${cb.instance}`,
        `${memberNames.length} ${memberNames.length === 1 ? "port" : "ports"}`,
        g.hasWarning ? "status: violated" : "status: ok",
      ];
      const leftItems = [
        `Members (declaration order): ${memberNames.join(", ")}.`,
      ];
      const rightItems = [];
      for (const mf of g.missingFeeds || []) {
        const target = [mf.instance || cb.instance, mf.port, mf.siteKey]
          .filter(Boolean)
          .join(".");
        rightItems.push(`Missing feed \`${target}\`: ${mf.detail}`);
      }
      if (rightItems.length === 0) {
        rightItems.push("No missing feeds reported in this group.");
      }
      return {
        ...empty,
        title: `Child group ${cb.instance}.${g.name}`,
        tags,
        netChips,
        cols: {
          leftTitle: "Group members",
          rightTitle: "Feed status",
          heldBy: leftItems,
          leftOpen: rightItems,
        },
      };
    }

    case "child_port": {
      const cp = entry.port;
      const cb = entry.cb;
      const tags = inspectorFieldTags(cp.inspector);
      if (cp.parentNet) tags.push(`parent net: ${cp.parentNet}`);
      const leftItems = (cp.sites || []).map(
        (s) =>
          `\`${s.displayName || s.key}\` on \`${s.layer}\` (${s.optionalSite ? "optional" : "required"}, ${(s.attachments || []).length} att)`,
      );
      const rightItems = (cp.policyRows || []).map(
        (r) => `[${statusMeta(r.status).badge}] ${r.label}`,
      );
      return {
        ...empty,
        title: `Child port ${cb.instance}.${cp.childPort}`,
        tags,
        netChips: netChipFor(entry.netIndex),
        desc: cp.inspector?.detail || "",
        cols: {
          leftTitle: "Child sites",
          rightTitle: "Integration obligations",
          heldBy: leftItems.length > 0 ? leftItems : ["No sites."],
          leftOpen: rightItems.length > 0 ? rightItems : ["No policy rows."],
        },
      };
    }

    case "child_site":
    case "child_mating_end": {
      const cb = entry.cb;
      const cp = entry.port;
      const cs = entry.site;
      const isEnd = entry.itemType === "child_mating_end";
      const fields = isEnd ? entry.end.inspector : cs.inspector;
      const tags = inspectorFieldTags(fields);
      if (cs.layer) tags.push(`layer: ${cs.layer}`);
      if (cp.parentNet) tags.push(`parent net: ${cp.parentNet}`);
      if (cs.optionalSite) tags.push("extra access (optional)");
      if (isEnd) {
        tags.push(entry.end.usedByParent ? "used by parent" : "offered");
      }

      const leftItems = [];
      for (const att of cs.attachments || []) {
        leftItems.push(`Attachment: ${formatAttachmentLine(att)}`);
      }
      if (leftItems.length === 0) {
        leftItems.push("No parent attachment on this site.");
      }
      if (cs.unoccupiedMetalPresent) {
        leftItems.push(
          "Unoccupied site metal visible (does not imply a legal via fits).",
        );
      }

      const rightItems = [];
      for (const end of cs.designated?.matingEnds || []) {
        const kind = end.continuable ? "continuable" : "reaches";
        rightItems.push(
          `${end.usedByParent ? "Used" : "Offered"} \`${kind}\` (${end.side}, ${end.widthNm} nm)`,
        );
      }
      if ((cs.origins || []).length > 0) {
        rightItems.push(
          `Origins: ${cs.origins.map((o) => `\`${o.instance}.${o.port}${o.siteKey ? `.${o.siteKey}` : ""}\``).join(", ")}`,
        );
      }

      return {
        ...empty,
        title: isEnd
          ? `Child ${entry.end.continuable ? "continuable" : "mating"} ${cb.instance}.${cs.displayName || cp.childPort} (${entry.end.side})`
          : `Child site ${cb.instance}.${cs.displayName || cp.childPort}`,
        tags,
        netChips: netChipFor(entry.netIndex),
        desc: fields?.detail || "",
        cols: {
          leftTitle: "Attachments & metal",
          rightTitle: "Offers & origins",
          heldBy: leftItems,
          leftOpen: rightItems.length > 0 ? rightItems : ["No mating offers."],
        },
      };
    }

    case "child_policy": {
      const cb = entry.cb;
      const cp = entry.port;
      const row = entry.row;
      const tags = inspectorFieldTags(row.inspector);
      tags.push(row.requirementKindNote || "authored physical requirement");
      tags.push(`form: ${policyFormMeta(row.form).label}`);
      if (row.openToParent) tags.push("open to parent");
      if (cp.canLeaveOpen) tags.push("can_leave_open");

      const leftItems = [
        `Sites (authored order): ${(row.siteKeys || []).map((k) => `\`${k || cp.childPort}\``).join(", ") || "none"}`,
      ];
      if (row.originKind === "child" && row.originInstance) {
        leftItems.push(
          `Forwarded from child \`${row.originInstance}.${row.originPort}\``,
        );
      }
      if ((row.coveringRequirements || []).length > 0) {
        leftItems.push(
          `Covered by: ${row.coveringRequirements.map((c) => `\`${c}\``).join(", ")}`,
        );
      }
      if ((row.componentPaths || []).length > 0) {
        leftItems.push(
          `Component paths: ${row.componentPaths.map((p) => p.join(" → ")).join("; ")}`,
        );
      }

      const rightItems = [];
      for (const att of row.attachments || []) {
        rightItems.push(`Attachment: ${formatAttachmentLine(att)}`);
      }
      if (row.counterexample) {
        const ce = row.counterexample;
        rightItems.push(`Counterexample: ${ce.description}`);
        if ((ce.connectedSites || []).length > 0) {
          rightItems.push(
            `Permitted hookup sites: ${ce.connectedSites.map((s) => `\`${s}\``).join(", ")}`,
          );
        }
        if ((ce.unfedBranches || []).length > 0) {
          rightItems.push(
            `Unfed branches: ${ce.unfedBranches.map((b) => `\`${b}\``).join(", ")}`,
          );
        }
      }
      if (rightItems.length === 0) {
        rightItems.push(
          "An attachment check verifies structural hookups; it does not state which hookups a bench exercised.",
        );
      }

      return {
        ...empty,
        title: `Child obligation ${cb.instance}.${cp.childPort}: ${row.label}`,
        tags,
        netChips: netChipFor(entry.netIndex),
        loc: row.inspector?.source || "",
        desc: row.inspector?.detail || "",
        cols: {
          leftTitle: "Requirement & coverage",
          rightTitle: "Verification & counterexample",
          heldBy: leftItems,
          leftOpen: rightItems,
        },
        why: row.counterexample ? row.counterexample.description : "",
      };
    }

    case "child_landmark":
    case "child_line_at": {
      const cb = entry.cb;
      const lm = entry.landmark;
      const fields =
        entry.itemType === "child_line_at" && lm.publishedPosition
          ? lm.publishedPosition.inspector
          : lm.inspector;
      const tags = inspectorFieldTags(fields);
      tags.push(`axis: ${lm.axis}`);
      if (lm.promisedCoincident) tags.push("promised coincidence");
      return {
        ...empty,
        title: `Child landmark ${cb.instance}.${lm.name}`,
        tags,
        desc: fields?.detail || "",
      };
    }

    case "child_abut": {
      const cb = entry.cb;
      const abut = entry.abut;
      return {
        ...empty,
        title: `Child abutting edge ${cb.instance} (${abut.edge})`,
        tags: inspectorFieldTags(abut.inspector),
        desc: abut.inspector?.detail || "",
      };
    }

    case "continued_route": {
      const cr = entry.route;
      const tags = inspectorFieldTags(cr.inspector);
      tags.push(`layer: ${cr.layer}`);
      tags.push(`width: ${cr.widthNm} nm`);
      return {
        ...empty,
        title: `Continued route ${cr.instance}.${cr.childPort}${cr.siteKey ? `.${cr.siteKey}` : ""}`,
        tags,
        netChips: netChipFor(entry.netIndex),
        desc: cr.inspector?.detail || "",
        cols: {
          leftTitle: "Width declaration",
          rightTitle: "Stopping terminal",
          heldBy: [
            `Source: \`${cr.widthSource}\``,
            `Pieces: ${(cr.pieces || []).length}`,
          ],
          leftOpen: [
            `Stops at: ${cr.stoppingTerminal || "route end"}`,
            `Parent net: \`${cr.parentNet}\``,
          ],
        },
      };
    }

    case "detail": {
      const cb = entry.cb;
      const ind = entry.detail;
      const u = data.unit || 1e-3;
      const b = ind.pBox || [0, 0, 0, 0];
      return {
        ...empty,
        title: `Physical-scale detail · ${cb.instance}`,
        tags: [`kind: ${ind.kind}`, `owner: ${cb.instance}`, "units: µm"],
        desc: `${ind.label} Physical region (${(b[0] * u).toFixed(3)}, ${(b[1] * u).toFixed(3)}) – (${(b[2] * u).toFixed(3)}, ${(b[3] * u).toFixed(3)}) µm.`,
        why: "Switch to Proportional mode to inspect exact transformed geometry at physical scale.",
      };
    }

    default:
      return empty;
  }
}
