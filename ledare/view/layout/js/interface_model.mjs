// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Shared `SelectionIdentity` model, cross-view resolution across Interface,
// Logical, Proportional, and Mask modes, color-independent status badges,
// sidebar list builders, and structured Inspector view models for Physical
// Interfaces and Placed Child Boundaries.

import { normalizeLoops } from "./interface_geom.mjs";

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

// Normalizes `raw.childBoundaries`, precomputing flat `_pLoops` for every site
// and stable `selectionKey` on detail indicators.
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
        sites: (port.sites || []).map((site) => ({
          ...site,
          _pLoops: normalizeLoops(site.pLoops),
          pHitRects: site.pHitRects || [],
          incidentalEdgeSides: site.incidentalEdgeSides || [],
          origins: site.origins || [],
          attachments: site.attachments || [],
        })),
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

// Resolves any focus (selection, port, port-group, net, device) into a uniform
// cross-view highlight description consumed by Interface, Logical, Proportional,
// and Mask renderers.
export function resolveSelectionFocus(focus, data) {
  const empty = {
    active: false,
    entry: null,
    selIds: new Set(),
    secondaryIds: new Set(),
    netIndices: [],
    deviceIndices: [],
    rootSiteLoops: [],
    childSiteLoops: [],
    highlightBoxes: [],
    highlightLinesP: [],
    highlightLinesL: [],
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
    highlightBoxes: [],
    highlightLinesP: [],
    highlightLinesL: [],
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
  const addRootSite = (port, site) => {
    const id = selectionKeyId(site.selectionKey);
    if (id) out.selIds.add(id);
    for (const ring of site._loops || []) out.rootSiteLoops.push(ring);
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
    for (const ring of site._pLoops || []) out.childSiteLoops.push(ring);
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
  out.selIds.add(entry.id);

  const iface = data.interface;

  switch (entry.itemType) {
    case "contract_summary": {
      const ci = entry.iface;
      const tags = [];
      if (ci.passed === false) tags.push("status: violated");
      else if (ci.unchecked) tags.push("status: unchecked");
      else if (ci.passed === true) tags.push("status: passed");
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
          ci.checked ? "Interface check complete." : "Interface not checked.",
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
      out.activePortIndex = entry.portIndex;
      addNet(entry.netIndex);
      for (const site of entry.port.sites || []) addRootSite(entry.port, site);
      break;
    }
    case "site": {
      out.activePortIndex = entry.portIndex;
      addNet(entry.netIndex);
      addRootSite(entry.port, entry.site);
      break;
    }
    case "mating_end": {
      out.activePortIndex = entry.portIndex;
      addNet(entry.netIndex);
      addRootSite(entry.port, entry.site);
      break;
    }
    case "policy": {
      out.activePortIndex = entry.portIndex;
      addNet(entry.netIndex);
      const keys = new Set(entry.row.siteKeys || []);
      for (const site of entry.port.sites || []) {
        if (keys.size === 0 || keys.has(site.key)) {
          addRootSite(entry.port, site);
        }
      }
      for (const att of entry.row.attachments || []) {
        if (Array.isArray(att.rect) && att.rect[2] > att.rect[0]) {
          out.highlightBoxes.push(att.rect);
        }
      }
      break;
    }
    case "landmark":
    case "line_at": {
      const lm = entry.landmark;
      out.selIds.add(selectionKeyId(lm.selectionKey));
      if (lm.publishedPosition?.selectionKey) {
        out.selIds.add(selectionKeyId(lm.publishedPosition.selectionKey));
      }
      if (lm.line) out.highlightLinesP.push(lm.line);
      // Highlight shared-source sites strictly from `DrawingBindings`.
      for (const ss of lm.sharedSources || []) {
        out.secondaryIds.add(selectionKeyId(ss.selectionKey));
        const se = index.byId.get(selectionKeyId(ss.selectionKey));
        if (se && se.site) {
          for (const ring of se.site._loops || []) out.rootSiteLoops.push(ring);
        }
      }
      break;
    }
    case "abut": {
      if (entry.abut.line) out.highlightLinesP.push(entry.abut.line);
      break;
    }
    case "guarantee": {
      // Try to link guarantee back to matching abutment edge or landmark/mating.
      const g = entry.guarantee;
      if (g.kind === "abutment" && iface) {
        for (const a of iface.abuttingEdges || []) {
          out.selIds.add(selectionKeyId(a.selectionKey));
          if (a.line) out.highlightLinesP.push(a.line);
        }
      }
      break;
    }
    case "internal_check": {
      addNet(entry.netIndex);
      for (const att of entry.check.attachments || []) {
        if (Array.isArray(att.rect) && att.rect[2] > att.rect[0]) {
          out.highlightBoxes.push(att.rect);
        }
      }
      // Also highlight placed child ports connected to this internal net.
      for (const cb of data.childBoundaries || []) {
        for (const cp of cb.ports || []) {
          if (cp.parentNet && cp.parentNet === entry.check.net) {
            out.selIds.add(selectionKeyId(cp.selectionKey));
            for (const s of cp.sites || []) addChildSite(s);
          }
        }
      }
      break;
    }
    case "diagnostic": {
      const diag = entry.diag;
      if (diag.port) {
        const occ = diag.occurrencePath || iface?.occurrencePath || "";
        const targetSel = diag.siteKey
          ? {
              occurrencePath: occ,
              resourceKind: "site",
              publicKey: `${diag.port}:${diag.siteKey}`,
            }
          : {
              occurrencePath: occ,
              resourceKind: "port",
              publicKey: diag.port,
            };
        const targetEntry = index.byId.get(selectionKeyId(targetSel));
        if (targetEntry) {
          out.selIds.add(targetEntry.id);
          if (targetEntry.site && targetEntry.port) {
            if (targetEntry.scope === "root") {
              addRootSite(targetEntry.port, targetEntry.site);
            } else {
              addChildSite(targetEntry.site);
            }
            addNet(targetEntry.netIndex);
          } else if (targetEntry.port) {
            addNet(targetEntry.netIndex);
            for (const s of targetEntry.port.sites || []) {
              if (targetEntry.scope === "root")
                addRootSite(targetEntry.port, s);
              else addChildSite(s);
            }
          }
        }
      }
      break;
    }
    case "child_instance": {
      addDev(entry.deviceIndex);
      if (entry.cb.pOutline) out.highlightBoxes.push(entry.cb.pOutline);
      for (const cp of entry.cb.ports || []) {
        out.selIds.add(selectionKeyId(cp.selectionKey));
        for (const s of cp.sites || []) addChildSite(s);
      }
      break;
    }
    case "child_port_group": {
      addDev(entry.deviceIndex);
      for (const pi of entry.group.portIndices || []) {
        const cp = entry.cb.ports?.[pi];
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
      addNet(entry.netIndex);
      for (const s of entry.port.sites || []) addChildSite(s);
      break;
    }
    case "child_site":
    case "child_mating_end": {
      addNet(entry.netIndex);
      addChildSite(entry.site);
      for (const att of entry.site.attachments || []) {
        if (Array.isArray(att.pRect) && att.pRect[2] > att.pRect[0]) {
          out.highlightBoxes.push(att.pRect);
        }
      }
      break;
    }
    case "child_policy": {
      addNet(entry.netIndex);
      const keys = new Set(entry.row.siteKeys || []);
      for (const s of entry.port.sites || []) {
        if (keys.size === 0 || keys.has(s.key)) addChildSite(s);
      }
      break;
    }
    case "child_landmark":
    case "child_line_at": {
      const lm = entry.landmark;
      out.selIds.add(selectionKeyId(lm.selectionKey));
      if (lm.publishedPosition?.selectionKey) {
        out.selIds.add(selectionKeyId(lm.publishedPosition.selectionKey));
      }
      if (lm.pLine) out.highlightLinesP.push(lm.pLine);
      if (lm.lLine) out.highlightLinesL.push(lm.lLine);
      break;
    }
    case "child_abut": {
      if (entry.abut.pLine) out.highlightLinesP.push(entry.abut.pLine);
      if (entry.abut.lLine) out.highlightLinesL.push(entry.abut.lLine);
      break;
    }
    case "continued_route": {
      addNet(entry.netIndex);
      const route = entry.route;
      for (const p of route.pieces || []) {
        if (Array.isArray(p.pRect) && p.pRect[2] > p.pRect[0]) {
          out.highlightBoxes.push(p.pRect);
        }
      }
      // Also highlight the originating child site.
      const siteSel = {
        occurrencePath: entry.cb.instance,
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
      if (Array.isArray(entry.detail.pBox)) {
        out.highlightBoxes.push(entry.detail.pBox);
      }
      for (const sk of entry.detail.selectionKeys || []) {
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

  return out;
}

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
    missing: false,
    badge: "",
    statusBadge: "",
    statusClass: "",
    mainText: "",
    subText: "",
    dotColor: "",
    accent: "",
    stmtBtn: false,
    title: "",
    ...fields,
  };
}

// Builds the upgraded Ports sidebar list when `data.interface` is present:
// ordered `portGroups` (collapsible, warning/missing-feed visible when
// collapsed), ports in schematic order, sites (with optional/extra-access
// markers), and repeated `connect` feed policy rows grouped under their port.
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
    const subParts = [];
    if (port.canLeaveOpen) subParts.push("can_leave_open");
    if (iface.isPrivateSubcell) subParts.push("private cut");
    const siteCount = (port.sites || []).length;
    if (siteCount > 1) subParts.push(`${siteCount} sites`);
    if ((port.unfedInternalBranches || []).length > 0) {
      subParts.push(`${port.unfedInternalBranches.length} unfed`);
    }
    const subText = subParts.join(" · ");
    pushInteractive({
      key: `sel:${pId}`,
      kind: "selection",
      index: pId,
      sel: pSel,
      id: pId,
      nested: depth > 0,
      depth,
      missing: port.status === "violated",
      badge: port.canLeaveOpen ? "OPEN-OK" : "",
      statusBadge: st.badge,
      statusClass: st.cls,
      mainText: port.name,
      subText,
      dotColor: net?.color || "",
      accent: port.status === "violated" ? "acc-warn" : "",
      title: `${port.name} (${st.label})${subText ? ` — ${subText}` : ""}`,
    });

    // Sites under this port (show all sites when multi-site, optional, or with
    // offers/origins/attachments; always show at least one site row so users
    // can select the exact site independently of the port).
    for (const site of port.sites || []) {
      const sSel = site.selectionKey;
      const sId = selectionKeyId(sSel);
      const sst = statusMeta(site.status);
      const sSubParts = [];
      if (site.optionalSite) sSubParts.push("optional · extra");
      const ends = site.designated?.matingEnds || [];
      if (ends.some((e) => e.continuable)) sSubParts.push("cont");
      else if (ends.length > 0) sSubParts.push("reaches");
      if ((site.incidentalEdgeSides || []).length > 0 && ends.length === 0) {
        sSubParts.push("incidental");
      }
      if ((site.attachments || []).length > 0) {
        const cuts = site.attachments.reduce(
          (sum, a) => sum + (a.cutCount || 0),
          0,
        );
        sSubParts.push(cuts > 0 ? `${cuts} cuts` : "attached");
      }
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
    for (const row of port.policyRows || []) {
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
        statusBadge: rst.badge,
        statusClass: rst.cls,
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
  return items;
}

// Builds the **Interface** sidebar tab listing contract summary, landmarks,
// abutting edges, guarantees, internal checks, diagnostics, and placed child
// boundaries.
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
    // 0. Contract summary / private-cut / declaration-only entry.
    const summarySel = {
      occurrencePath: iface.occurrencePath || "",
      resourceKind: "contract",
      publicKey: iface.topCell || iface.targetLabel || "summary",
    };
    const summaryId = selectionKeyId(summarySel);
    const verdictKey =
      iface.passed === false
        ? "violated"
        : iface.unchecked
          ? "unchecked"
          : iface.passed === true
            ? "passed"
            : "unchecked";
    const vst = statusMeta(verdictKey);
    const summaryMain = iface.isPrivateSubcell
      ? `Private cut${iface.occurrencePath ? ` · ${iface.occurrencePath}` : ""}`
      : iface.declarationOnly || !iface.hasGeometry
        ? "Declaration-only (no geometry)"
        : iface.externalGdsCell
          ? `External GDS · ${iface.externalGdsCell}`
          : iface.topCell || iface.targetLabel || "Interface contract";
    const summarySub = iface.enclosingWiringCheck
      ? iface.enclosingWiringCheck
      : `${(iface.ports || []).length}p · ${(iface.guarantees || []).length}g · ${(iface.diagnostics || []).length}d`;
    pushInteractive({
      key: `sel:${summaryId}`,
      kind: "selection",
      index: summaryId,
      sel: summarySel,
      id: summaryId,
      missing: iface.passed === false,
      badge: iface.isPrivateSubcell
        ? "CUT"
        : iface.declarationOnly
          ? "DECL"
          : "IFACE",
      statusBadge: vst.badge,
      statusClass: vst.cls,
      mainText: summaryMain,
      subText: summarySub,
      accent: iface.passed === false ? "acc-warn" : "acc-bnd",
      title: `${summaryMain} [${vst.label}]${iface.reportSummary ? ` — ${iface.reportSummary}` : ""}`,
    });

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
          statusBadge: hasLineAt ? st.badge : "",
          statusClass: st.cls,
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
          statusBadge: st.badge,
          statusClass: st.cls,
          mainText: `${abut.edge} edge`,
          subText: st.label,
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
          statusBadge: st.badge,
          statusClass: st.cls,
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

    // 4. Internal-net checks (parent internal wiring such as `busy`).
    if ((iface.internalChecks || []).length > 0) {
      pushHeading("internal", "Internal net checks");
      (iface.internalChecks || []).forEach((check, idx) => {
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

      for (const cp of cb.ports || []) {
        const cpSel = cp.selectionKey;
        const cpId = selectionKeyId(cpSel);
        const cpst = statusMeta(cp.obligationStatus);
        const label =
          cp.parentNet && cp.parentNet !== cp.childPort
            ? `${cp.childPort} → ${cp.parentNet}`
            : cp.childPort;
        pushInteractive({
          key: `sel:${cpId}`,
          kind: "selection",
          index: cpId,
          sel: cpSel,
          id: cpId,
          nested: true,
          depth: 1,
          missing: cp.obligationStatus === "violated",
          badge: "PORT",
          statusBadge: cpst.badge,
          statusClass: cpst.cls,
          mainText: label,
          subText: `${(cp.sites || []).length}s`,
          accent: cp.obligationStatus === "violated" ? "acc-warn" : "",
          title: `${cb.instance}.${cp.childPort} (${cpst.label})`,
        });

        for (const cs of cp.sites || []) {
          const csSel = cs.selectionKey;
          const csId = selectionKeyId(csSel);
          const csst = statusMeta(cs.status);
          const attCount = (cs.attachments || []).length;
          const sub = cs.optionalSite
            ? "opt"
            : attCount > 0
              ? `${attCount} att`
              : cs.unoccupiedMetalPresent
                ? "unoccupied"
                : "";
          pushInteractive({
            key: `sel:${csId}`,
            kind: "selection",
            index: csId,
            sel: csSel,
            id: csId,
            nested: true,
            depth: 2,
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

  return items;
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
      const tags = [];
      if (ci.passed === false) tags.push("status: violated");
      else if (ci.unchecked) tags.push("status: unchecked");
      else if (ci.passed === true) tags.push("status: passed");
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
          ci.checked ? "Interface check complete." : "Interface not checked.",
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

      const rightItems = [];
      for (const att of site.attachments || []) {
        rightItems.push(`Attachment: ${formatAttachmentLine(att)}`);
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
      const tags = [
        "child port group",
        `owner: ${cb.instance}`,
        g.hasWarning ? "status: violated" : "status: ok",
      ];
      return {
        ...empty,
        title: `Child group ${cb.instance}.${g.name}`,
        tags,
        desc: `Members (declaration order): ${(g.portNames || []).join(", ")}.`,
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
      return {
        ...empty,
        title: `Child obligation ${cb.instance}.${cp.childPort}: ${row.label}`,
        tags,
        netChips: netChipFor(entry.netIndex),
        desc: row.inspector?.detail || "",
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
