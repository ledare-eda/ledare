// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The sidebar's lists of a Physical Interface and of placed child boundaries:
// the Ports tab's tree and the **Iface** tab's sections.

import {
  diagnosticSelection,
  internalCheckSelection,
  policyFormMeta,
  portMustBridge,
  selectionKeyId,
  statusMeta,
} from "./interface_model.mjs";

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
// row of a port with one pin, which says no more than the pin's own row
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

// What a root pin's row says beside its name: optional access, what its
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

// What a placed child's pin's row says beside its name.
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

// The one pin of a port whose row and its pin's are one row, or `null`
// where the port is a parent of rows: a port with one required pin that has
// no name of its own (`portName` or none), with no policy row listed
// (`shownPolicyRows`) and nothing else to say under it (`plain`). A pin that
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

// A list under construction: its section headings and its rows. Every row that
// can be picked stands for a selection, whose key and ids it carries, and
// `listPos` counts those rows alone.
class RowList {
  constructor() {
    this.items = [];
    this.listPos = 0;
  }

  heading(key, label) {
    this.items.push(
      makeRow({ key: `hdr:${key}`, sectionHeading: true, mainText: label }),
    );
  }

  selection(sel, fields) {
    const id = selectionKeyId(sel);
    this.items.push(
      makeRow({
        key: `sel:${id}`,
        kind: "selection",
        index: id,
        sel,
        id,
        ...fields,
        listPos: this.listPos,
      }),
    );
    this.listPos += 1;
  }
}

// What a port group's row says beside its name, where a feed is missing or
// its check warns.
function groupWarnText(group) {
  const missingCount = (group.missingFeeds || []).length;
  return missingCount > 0
    ? `! ${missingCount} missing`
    : group.hasWarning
      ? "! warning"
      : "";
}

// What a port group's row says of its warning, in fields of the row.
function groupWarnFields(group) {
  return {
    missing: Boolean(group.hasWarning),
    statusBadge: group.hasWarning ? "FAIL" : "",
    statusClass: group.hasWarning ? "st-fail" : "",
    subText: groupWarnText(group),
    accent: group.hasWarning ? "acc-warn" : "acc-port-group",
  };
}

// How a pin's row marks optional access and a failure, in fields of the row.
function siteStatusFields(site) {
  const st = statusMeta(site.status);
  const failed = site.status === "violated";
  return {
    missing: failed,
    badge: site.layer || "pin",
    statusBadge: site.optionalSite ? "OPT" : failed ? st.badge : "",
    statusClass: site.optionalSite ? "st-muted" : st.cls,
    accent: site.optionalSite
      ? "acc-site-opt"
      : failed
        ? "acc-warn"
        : "acc-site",
  };
}

// A feed policy row's fields but for its title and its depth, under a port
// whose badge is `portBadge`.
function policyRowFields(row, portBadge) {
  return {
    nested: true,
    missing: row.status === "violated",
    badge: policyFormMeta(row.form).badge,
    ...badgeUnder(statusMeta(row.status), portBadge),
    mainText: row.label,
    subText:
      row.counterexample && (row.counterexample.unfedBranches || []).length > 0
        ? `unfed: ${row.counterexample.unfedBranches.join(", ")}`
        : row.openToParent && row.status === "open_obligation"
          ? "open to parent"
          : "",
    accent: row.status === "violated" ? "acc-warn" : "acc-policy",
  };
}

// What a feed policy row's tooltip says: its form, its label and its status.
function policyRowTitle(row) {
  return `${policyFormMeta(row.form).label}: ${row.label} [${statusMeta(row.status).label}]`;
}

// Lists a root port whose one pin, `soleSite`, has no row of its own.
function pushFlatPort(rows, view, port, soleSite, depth) {
  const st = statusMeta(port.status);
  const flatParts = rootSiteSubParts(soleSite);
  if (view.data.interface.isPrivateSubcell) flatParts.unshift("private cut");
  const flatSub = flatParts.join(" · ");
  rows.selection(port.selectionKey, {
    altIds: [selectionKeyId(soleSite.selectionKey)],
    nested: depth > 0,
    depth,
    missing: port.status === "violated",
    badge: soleSite.layer || "",
    statusBadge: st.badge,
    statusClass: st.cls,
    mainText: port.name,
    subText: flatSub,
    dotColor: rootPortColor(view, port),
    accent: port.status === "violated" ? "acc-warn" : "",
    title: `${port.name} (${st.label}, ${soleSite.layer || "no layer"})${flatSub ? ` — ${flatSub}` : ""}`,
  });
}

// The color of the net that a root port is of, or none.
function rootPortColor(view, port) {
  const ni = view.data.ifaceIndex?.netIdxByName.get(port.name);
  const net = ni !== undefined ? view.data.nets[ni] : null;
  return net?.color || "";
}

// Lists a root port's own row: `hasRows` where its pins and feed policies are
// rows under it, `folded` where those are hidden.
function pushRootPort(rows, view, port, depth, { hasRows, folded }) {
  const iface = view.data.interface;
  const st = statusMeta(port.status);
  const mustBridge = portMustBridge(iface, port);
  const siteCount = (port.sites || []).length;
  const unfedCount = (port.unfedInternalBranches || []).length;
  const subParts = [];
  if (iface.isPrivateSubcell) subParts.push("private cut");
  if (folded && siteCount > 1) subParts.push(`${siteCount} pins`);
  if (unfedCount > 0) subParts.push(`${unfedCount} unfed`);
  const subText = subParts.join(" · ");
  rows.selection(port.selectionKey, {
    isGroup: hasRows,
    groupKey: hasRows ? `port:${port.name}` : "",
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
    dotColor: rootPortColor(view, port),
    accent: port.status === "violated" ? "acc-warn" : "",
    title: `${port.name} (${st.label})${subText ? ` — ${subText}` : ""}${mustBridge ? ` — ${MUST_BRIDGE_TITLE}` : ""}`,
  });
}

// Lists a root port with the pins and the feed policy rows under it.
function pushRootPortTree(rows, view, collapsedGroups, port, depth) {
  const st = statusMeta(port.status);
  const policyRows = (port.policyRows || []).filter(
    (row) => !policyRowIsRedundant(row, st.badge),
  );
  const soleSite = soleSiteOfFlatPort(
    port.sites,
    port.name,
    port.status,
    policyRows,
    (port.unfedInternalBranches || []).length === 0 &&
      !portMustBridge(view.data.interface, port),
  );
  if (soleSite) {
    pushFlatPort(rows, view, port, soleSite, depth);
    return;
  }
  // A port is the parent of its pins and feed policies.
  const hasRows = (port.sites || []).length + policyRows.length > 0;
  const folded = hasRows && isFolded(collapsedGroups, `port:${port.name}`);
  pushRootPort(rows, view, port, depth, { hasRows, folded });
  if (folded) return;

  // Pins under this port (show all pins when multi-pin, optional, or with
  // offers/origins/attachments; always show at least one pin row so users
  // can select the exact pin independently of the port).
  for (const site of port.sites || []) {
    const sLabel = site.key || site.displayName || port.name;
    rows.selection(site.selectionKey, {
      nested: true,
      depth: depth + 1,
      ...siteStatusFields(site),
      mainText: `pin ${sLabel}`,
      subText: rootSiteSubParts(site).join(" · "),
      title: `${site.displayName || sLabel} (${site.layer || "no layer"}, ${site.optionalSite ? "optional extra access" : "required access"}, ${statusMeta(site.status).label})`,
    });
  }

  // Repeated `connect` / `whole_forward` feed policy rows grouped under port.
  for (const row of policyRows) {
    rows.selection(row.selectionKey, {
      depth: depth + 1,
      ...policyRowFields(row, st.badge),
      title: policyRowTitle(row),
    });
  }
}

// Builds the upgraded Ports sidebar list when `data.interface` is present:
// ordered `portGroups` (collapsible, warning/missing-feed visible when
// collapsed), ports in schematic order, pins (with optional/extra-access
// markers), and repeated `connect` feed policy rows grouped under their port.
// A policy row carries its status badge where that is not its port's, and a
// one-pin port's `implicit_sole` row is left out (`policyRowIsRedundant`).
// A port says how many pins it has where it is folded, and its pin rows say
// it where it is not. A port with one plain pin and nothing else under it is
// one row with no chevron (`soleSiteOfFlatPort`), which carries the pin's
// layer and what the pin's row would say.
export function buildInterfacePortListItems(view, collapsedGroups) {
  const iface = view.data.interface;
  if (!iface) return [];
  const ports = iface.ports || [];
  const groupByName = new Map();
  for (const g of iface.portGroups || []) groupByName.set(g.name, g);

  const rows = new RowList();
  const emittedGroups = new Set();
  for (const port of ports) {
    if (!port.group || !groupByName.has(port.group)) {
      pushRootPortTree(rows, view, collapsedGroups, port, 0);
      continue;
    }
    if (emittedGroups.has(port.group)) continue;
    emittedGroups.add(port.group);
    const g = groupByName.get(port.group);
    const collapsed =
      isFolded(collapsedGroups, `iface:${g.name}`) ||
      isFolded(collapsedGroups, g.name);
    const memberCount = (g.portIndices || []).length;
    const warnText = groupWarnText(g);
    rows.selection(g.selectionKey, {
      isGroup: true,
      groupKey: g.name,
      collapsed,
      badge: String(memberCount),
      ...groupWarnFields(g),
      mainText: g.name,
      title: `${g.name} (${memberCount} ports)${warnText ? ` — ${warnText}` : ""}`,
    });
    if (collapsed) continue;
    for (const mi of g.portIndices || []) {
      const mp = ports[mi];
      if (mp) pushRootPortTree(rows, view, collapsedGroups, mp, 1);
    }
  }
  return markTreeRows(rows.items);
}

// The Iface tab's sections of the block's own interface, each under a heading
// where it has a row.

function pushLandmarks(rows, iface) {
  if ((iface.landmarks || []).length === 0) return;
  rows.heading("landmarks", "Landmarks");
  for (const lm of iface.landmarks) {
    const st = statusMeta(lm.inspector?.status || "unchecked");
    const hasLineAt = Boolean(lm.publishedPosition);
    const sub = hasLineAt
      ? `line_at ${lm.publishedPosition.requestedNm} nm`
      : `${lm.coordinateNm} nm`;
    rows.selection(lm.selectionKey, {
      missing: st.badge === "FAIL",
      badge:
        lm.axis === "vertical" ? "X" : lm.axis === "horizontal" ? "Y" : "LM",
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

function pushAbuttingEdges(rows, iface) {
  if ((iface.abuttingEdges || []).length === 0) return;
  rows.heading("abut", "Abutting edges");
  for (const abut of iface.abuttingEdges) {
    const st = statusMeta(abut.status);
    rows.selection(abut.selectionKey, {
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

function pushGuarantees(rows, iface) {
  if ((iface.guarantees || []).length === 0) return;
  rows.heading("guarantees", "Guarantees");
  for (const g of iface.guarantees) {
    const st = statusMeta(g.status);
    rows.selection(g.selectionKey, {
      missing: g.status === "violated",
      badge: g.kind || "guar",
      ...badgeUnlessPass(st),
      mainText: g.label,
      subText:
        (g.witnesses || []).length > 0 ? `${g.witnesses.length} witness` : "",
      accent: g.status === "violated" ? "acc-warn" : "acc-bnd",
      title: `${g.label} [${st.label}]`,
    });
  }
}

// Internal-net checks (parent internal wiring such as `busy`): those with
// something to say. A check that passes has no row, and where all pass the
// section has no heading.
function pushInternalChecks(rows, iface) {
  if (!(iface.internalChecks || []).some(internalCheckHasIssue)) return;
  rows.heading("internal", "Internal net checks");
  (iface.internalChecks || []).forEach((check, idx) => {
    if (!internalCheckHasIssue(check)) return;
    const st = statusMeta(check.status);
    rows.selection(internalCheckSelection(iface, check, idx), {
      missing: check.status === "violated",
      badge: "INT",
      statusBadge: st.badge,
      statusClass: st.cls,
      mainText: check.net || check.key,
      subText: check.counterexample
        ? "counterexample"
        : `${(check.attachments || []).length} att`,
      accent: check.status === "violated" ? "acc-warn" : "acc-policy",
      title: `Internal net ${check.net}: ${st.label}`,
    });
  });
}

// Report diagnostics (always shown, especially vital in declaration-only mode).
function pushDiagnostics(rows, iface) {
  if ((iface.diagnostics || []).length === 0) return;
  rows.heading("diagnostics", "Report diagnostics");
  iface.diagnostics.forEach((diag, idx) => {
    const st = statusMeta(diag.status);
    rows.selection(diagnosticSelection(iface, diag, idx), {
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

// The identity of a placed child's pin, its own or the one that its place
// gives it.
function childSiteSelection(cb, cp, site) {
  return (
    site.selectionKey || {
      occurrencePath: cb.instance,
      resourceKind: "pin",
      publicKey: site.key ? `${cp.childPort}:${site.key}` : cp.childPort,
    }
  );
}

// How many pins a folded child port holds.
function pinCount(port) {
  const count = (port.sites || []).length;
  return `${count} ${count === 1 ? "pin" : "pins"}`;
}

// Lists a placed child's port, as one row with its one plain pin, or with
// the pins and the feed policy rows under it.
function pushChildPortTree(rows, collapsedGroups, cb, cp, portDepth) {
  const cpSel = cp.selectionKey || {
    occurrencePath: cb.instance,
    resourceKind: "port",
    publicKey: cp.childPort,
  };
  const cpst = statusMeta(cp.obligationStatus);
  const shownRows = (cp.policyRows || []).filter(
    (row) => !policyRowIsRedundant(row, cpst.badge),
  );
  const portFields = {
    nested: true,
    depth: portDepth,
    missing: cp.obligationStatus === "violated",
    statusBadge: cpst.badge,
    statusClass: cpst.cls,
    mainText:
      cp.parentNet && cp.parentNet !== cp.childPort
        ? `${cp.childPort} → ${cp.parentNet}`
        : cp.childPort,
    accent: cp.obligationStatus === "violated" ? "acc-warn" : "",
  };
  const soleSite = soleSiteOfFlatPort(
    cp.sites,
    cp.childPort,
    cp.obligationStatus,
    shownRows,
    (cp.unfedInternalBranches || []).length === 0,
  );
  if (soleSite) {
    const flatSub = childSiteSubText(soleSite);
    rows.selection(cpSel, {
      ...portFields,
      altIds: [selectionKeyId(childSiteSelection(cb, cp, soleSite))],
      badge: soleSite.layer || "",
      subText: flatSub,
      title: `${cb.instance}.${cp.childPort} (${cpst.label}, ${soleSite.layer || "no layer"})${flatSub ? ` — ${flatSub}` : ""}`,
    });
    return;
  }
  // A child port is the parent of its pins and feed policies.
  const cpKey = `child:${cb.instance}:port:${cp.childPort}`;
  const hasRows = (cp.sites || []).length + shownRows.length > 0;
  const folded = hasRows && isFolded(collapsedGroups, cpKey);
  rows.selection(cpSel, {
    ...portFields,
    isGroup: hasRows,
    groupKey: hasRows ? cpKey : "",
    collapsed: folded,
    badge: "PORT",
    subText: folded ? pinCount(cp) : "",
    title: `${cb.instance}.${cp.childPort} (${cpst.label})`,
  });
  if (folded) return;

  for (const cs of cp.sites || []) {
    rows.selection(childSiteSelection(cb, cp, cs), {
      nested: true,
      depth: portDepth + 1,
      ...siteStatusFields(cs),
      mainText: cs.displayName || cs.key || cp.childPort,
      subText: childSiteSubText(cs),
      title: `${cb.instance}.${cs.displayName || cs.key} (${statusMeta(cs.status).label})`,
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
    rows.selection(rSel, {
      depth: portDepth + 1,
      ...policyRowFields(row, cpst.badge),
      title: `${cb.instance}.${cp.childPort} ${policyRowTitle(row)}`,
    });
  });
}

// Lists a placed child's port group and, where it is not folded, its ports.
function pushChildPortGroup(rows, collapsedGroups, cb, g) {
  const groupKey = `child:${cb.instance}:pg:${g.name}`;
  const collapsed = isFolded(collapsedGroups, groupKey);
  const gSel = g.selectionKey || {
    occurrencePath: cb.instance,
    resourceKind: "port_group",
    publicKey: g.name,
  };
  const memberCount = (g.portIndices || []).length;
  const warnText = groupWarnText(g);
  rows.selection(gSel, {
    isGroup: true,
    groupKey,
    collapsed,
    nested: true,
    depth: 1,
    badge: String(memberCount),
    ...groupWarnFields(g),
    mainText: g.name,
    title: `${cb.instance}.${g.name} (${memberCount} ports)${warnText ? ` — ${warnText}` : ""}`,
  });
  if (collapsed) return;
  for (const mi of g.portIndices || []) {
    const mp = cb.ports?.[mi];
    if (mp) pushChildPortTree(rows, collapsedGroups, cb, mp, 2);
  }
}

// Emit placed child port groups (preserving schematic declaration order
// across reflection/rotation) with collapsed warning summaries, plus
// ungrouped child ports inline.
function pushChildPorts(rows, collapsedGroups, cb) {
  const childGroups = cb.portGroups || [];
  const groupByName = new Map();
  const groupByPortIndex = new Map();
  for (const g of childGroups) {
    groupByName.set(g.name, g);
    for (const pi of g.portIndices || []) groupByPortIndex.set(pi, g);
  }
  const emittedGroups = new Set();
  const pushGroupOnce = (g) => {
    if (emittedGroups.has(g.name)) return;
    emittedGroups.add(g.name);
    pushChildPortGroup(rows, collapsedGroups, cb, g);
  };
  (cb.ports || []).forEach((cp, pi) => {
    const g =
      groupByPortIndex.get(pi) || (cp.group && groupByName.get(cp.group));
    if (g) pushGroupOnce(g);
    else pushChildPortTree(rows, collapsedGroups, cb, cp, 1);
  });
  for (const g of childGroups) pushGroupOnce(g);
}

// Lists a placed child's landmarks, the routes continued from it, and what of
// it Logical does not draw to scale.
function pushChildMarks(rows, cb) {
  const mark = { nested: true, depth: 1 };
  for (const lm of cb.landmarks || []) {
    rows.selection(lm.selectionKey, {
      ...mark,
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
    rows.selection(cr.selectionKey, {
      ...mark,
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
    rows.selection(ind.selectionKey, {
      ...mark,
      badge: "DETAIL",
      statusBadge: "SCALE",
      statusClass: "st-warn",
      mainText: ind.kind === "cavity_geometry" ? "cavity geometry" : ind.kind,
      subText: "physical scale",
      accent: "acc-warn",
      title: ind.label,
    });
  }
}

// Lists a placed child's row and, where it is not folded, all under it.
function pushChildBoundary(rows, collapsedGroups, cb) {
  const cst = statusMeta(cb.inspector?.status || "unchecked");
  const groupKey = `child:${cb.instance}`;
  const collapsed = isFolded(collapsedGroups, groupKey);
  const orient = [
    cb.rotation ? `${cb.rotation}°` : "",
    cb.mirror ? "mirrored" : "",
  ]
    .filter(Boolean)
    .join(" ");
  rows.selection(cb.selectionKey, {
    isGroup: true,
    groupKey,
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
  if (collapsed) return;
  pushChildPorts(rows, collapsedGroups, cb);
  pushChildMarks(rows, cb);
}

// Builds the **Iface** sidebar tab listing landmarks, abutting edges,
// guarantees, internal checks, diagnostics, and placed child boundaries. The
// contract itself has no row: the canvas's `CONTRACT` badge and the idle
// inspector state it where it is not a pass, and a row for it would select
// nothing a mode draws. A row that passes carries no `PASS` badge.
export function buildInterfaceTabItems(view, collapsedGroups) {
  const iface = view.data.interface;
  const children = view.data.childBoundaries || [];
  const rows = new RowList();

  if (iface) {
    pushLandmarks(rows, iface);
    pushAbuttingEdges(rows, iface);
    pushGuarantees(rows, iface);
    pushInternalChecks(rows, iface);
    pushDiagnostics(rows, iface);
  }

  // Placed child boundaries (in Logical & Proportional parent views).
  if (children.length > 0) {
    rows.heading("children", "Placed child boundaries");
    for (const cb of children) pushChildBoundary(rows, collapsedGroups, cb);
  }

  return markTreeRows(rows.items);
}
