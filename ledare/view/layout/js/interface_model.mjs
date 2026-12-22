// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Shared `SelectionIdentity` model across Interface, Logical, Proportional, and
// Mask modes: normalized scenes of Physical Interfaces and Placed Child
// Boundaries, the index of what can be selected in them, and color-independent
// status badges. What a selection lights is interface_resolve.mjs's, the
// sidebar's lists are interface_lists.mjs's, and the Inspector's text is
// interface_inspector.mjs's.

import { loopsWorldBounds, normalizeLoops } from "./interface_geom.mjs";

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

// Each named item's place in `list`.
function placesByName(list) {
  const places = new Map();
  (list || []).forEach((item, idx) => {
    if (item && item.name) places.set(item.name, idx);
  });
  return places;
}

// The place in `data.nets` of the net called `name`, or null for no such net.
function netIndexOf(index, name) {
  return index.netIdxByName.has(name) ? index.netIdxByName.get(name) : null;
}

// The place in `data.nets` of the parent's net that a placed child's port is
// bound to, or null where the parent binds it to none that is listed.
export function childPortNetIndex(index, port) {
  return port.parentNetIndex !== null && port.parentNetIndex !== undefined
    ? port.parentNetIndex
    : netIndexOf(index, port.parentNet);
}

// Enters one item under its `SelectionIdentity`. The first item to take an
// identity keeps it.
function register(index, entry) {
  if (!entry || !entry.sel) return;
  const id = selectionKeyId(entry.sel);
  entry.id = id;
  if (!index.byId.has(id)) {
    index.byId.set(id, entry);
  }
}

// Registers a port of the root interface, then its sites, each before its
// mating ends, then its feed policy rows.
function registerRootPort(index, occ, port, portIndex) {
  index.rootPortByName.set(port.name, portIndex);
  const netIndex = netIndexOf(index, port.name);
  const portSel = port.selectionKey || {
    occurrencePath: occ,
    resourceKind: "port",
    publicKey: port.name,
  };
  register(index, {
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
    register(index, {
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
      register(index, {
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
    register(index, {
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
}

// Registers the root interface's landmarks, each before its `line_at` tick,
// and its abutting edges.
function registerRootLandmarksAndEdges(index, occ, iface) {
  (iface.landmarks || []).forEach((landmark, landmarkIndex) => {
    const lmSel = landmark.selectionKey || {
      occurrencePath: occ,
      resourceKind: "landmark",
      publicKey: landmark.name,
    };
    register(index, {
      sel: lmSel,
      scope: "root",
      itemType: "landmark",
      landmarkIndex,
      landmark,
    });
    if (landmark.publishedPosition && landmark.publishedPosition.selectionKey) {
      register(index, {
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
    register(index, {
      sel: abutSel,
      scope: "root",
      itemType: "abut",
      abutIndex,
      abut,
    });
  });
}

// Registers what the checker reports of the root interface: its guarantees,
// internal-net checks and diagnostics.
function registerRootChecks(index, occ, iface) {
  (iface.guarantees || []).forEach((guarantee, guaranteeIndex) => {
    const gSel = guarantee.selectionKey || {
      occurrencePath: occ,
      resourceKind: "guarantee",
      publicKey: guarantee.key || `g:${guaranteeIndex}`,
    };
    // Register if not already registered by line_at / mating_end / abut;
    // also store under guarantee index fallback for sidebar items.
    const existing = index.byId.get(selectionKeyId(gSel));
    if (existing) {
      existing.guarantee = guarantee;
      existing.guaranteeIndex = guaranteeIndex;
    } else {
      register(index, {
        sel: gSel,
        scope: "root",
        itemType: "guarantee",
        guaranteeIndex,
        guarantee,
      });
    }
  });

  (iface.internalChecks || []).forEach((check, checkIndex) => {
    register(index, {
      sel: internalCheckSelection(iface, check, checkIndex),
      scope: "root",
      itemType: "internal_check",
      checkIndex,
      check,
      netIndex: netIndexOf(index, check.net),
    });
  });

  (iface.diagnostics || []).forEach((diag, diagIndex) => {
    register(index, {
      sel: diagnosticSelection(iface, diag, diagIndex),
      scope: "root",
      itemType: "diagnostic",
      diagIndex,
      diag,
    });
  });
}

// The `SelectionIdentity` of the root interface's internal-net check at
// `checkIndex`.
export function internalCheckSelection(iface, check, checkIndex) {
  return {
    occurrencePath: iface.occurrencePath || "",
    resourceKind: "internal_check",
    publicKey: check.key || check.net || `internal:${checkIndex}`,
  };
}

// The `SelectionIdentity` of the root interface's diagnostic at `diagIndex`.
export function diagnosticSelection(iface, diag, diagIndex) {
  return {
    occurrencePath: diag.occurrencePath || iface.occurrencePath || "",
    resourceKind: "diagnostic",
    publicKey: `${diag.key || diag.rule || "diag"}:${diagIndex}`,
  };
}

// Registers everything of the root interface.
function registerRootInterface(index, iface) {
  const occ = iface.occurrencePath || "";
  register(index, {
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
    register(index, {
      sel,
      scope: "root",
      itemType: "port_group",
      groupIndex,
      group,
    });
  });
  (iface.ports || []).forEach((port, portIndex) =>
    registerRootPort(index, occ, port, portIndex),
  );
  registerRootLandmarksAndEdges(index, occ, iface);
  registerRootChecks(index, occ, iface);
}

// Registers a port of the placed child at `childIndex`, then its sites, each
// before its mating ends, then its feed policy rows.
function registerChildPort(index, child, port, portIndex) {
  const { cb, childIndex, deviceIndex } = child;
  const inst = cb.instance || "";
  const netIndex = childPortNetIndex(index, port);
  const portSel = port.selectionKey || {
    occurrencePath: inst,
    resourceKind: "port",
    publicKey: port.childPort,
  };
  register(index, {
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
      publicKey: site.key ? `${port.childPort}:${site.key}` : port.childPort,
    };
    register(index, {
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
      register(index, {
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
    register(index, {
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
}

// Registers a placed child's landmarks, each before its `line_at` tick, and
// its abutting edges.
function registerChildLandmarksAndEdges(index, child) {
  const { cb, childIndex, deviceIndex } = child;
  const inst = cb.instance || "";
  (cb.landmarks || []).forEach((landmark, landmarkIndex) => {
    const lmSel = landmark.selectionKey || {
      occurrencePath: inst,
      resourceKind: "landmark",
      publicKey: landmark.name,
    };
    register(index, {
      sel: lmSel,
      scope: "child",
      itemType: "child_landmark",
      childIndex,
      landmarkIndex,
      cb,
      landmark,
      deviceIndex,
    });
    if (landmark.publishedPosition && landmark.publishedPosition.selectionKey) {
      register(index, {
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
    register(index, {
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
}

// Registers everything of the placed child at `childIndex`.
function registerChildBoundary(index, cb, childIndex) {
  const inst = cb.instance || "";
  index.childByInstance.set(inst, childIndex);
  const deviceIndex = index.devIdxByName.has(inst)
    ? index.devIdxByName.get(inst)
    : null;
  const child = { cb, childIndex, deviceIndex };
  const instSel = cb.selectionKey || {
    occurrencePath: inst,
    resourceKind: "instance",
    publicKey: inst,
  };
  register(index, {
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
    register(index, {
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

  (cb.ports || []).forEach((port, portIndex) =>
    registerChildPort(index, child, port, portIndex),
  );
  registerChildLandmarksAndEdges(index, child);

  (cb.continuedRoutes || []).forEach((route, routeIndex) => {
    const rSel = route.selectionKey || {
      occurrencePath: inst,
      resourceKind: "continued_route",
      publicKey: `continued:${inst}:${route.childPort}:${route.siteKey}:${route.side}`,
    };
    register(index, {
      sel: rSel,
      scope: "child",
      itemType: "continued_route",
      childIndex,
      routeIndex,
      cb,
      route,
      netIndex: netIndexOf(index, route.parentNet),
      deviceIndex,
    });
  });

  (cb.detailIndicators || []).forEach((detail, detailIndex) => {
    register(index, {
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
}

// Builds a unified lookup index across root `interface` and placed
// `childBoundaries`, keyed by canonical `SelectionIdentity`.
export function buildInterfaceIndex(data) {
  const index = {
    byId: new Map(),
    netIdxByName: placesByName(data.nets),
    devIdxByName: placesByName(data.devices),
    rootPortByName: new Map(),
    childByInstance: new Map(),
  };
  if (data.interface) registerRootInterface(index, data.interface);
  (data.childBoundaries || []).forEach((cb, childIndex) =>
    registerChildBoundary(index, cb, childIndex),
  );
  return index;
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
