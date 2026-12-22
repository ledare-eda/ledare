// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The Inspector's view models of selections: what it says of each part of a
// Physical Interface and of a placed child boundary.

import {
  childPortNetIndex,
  policyFormMeta,
  portMustBridge,
  resolveInterfaceVerdict,
  statusMeta,
} from "./interface_model.mjs";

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

// The net chip of the net at `ni`, in a list of its own, or no chip.
function netChipFor(data, ni) {
  if (ni !== null && ni !== undefined && data.nets[ni]) {
    return [{ name: data.nets[ni].name, index: ni }];
  }
  return [];
}

// The net chips of a port group's members, each net once, where the first
// member that is of it stands.
function netChipsOf(data, netIndices) {
  return [...new Set(netIndices)].flatMap((ni) => netChipFor(data, ni));
}

// Two columns of lines, or none where neither has a line. An empty one of two
// says `leftNone` or `rightNone`.
function columnsUnlessEmpty(cols, leftNone, rightNone) {
  if (cols.heldBy.length === 0 && cols.leftOpen.length === 0) return null;
  return {
    ...cols,
    heldBy: cols.heldBy.length > 0 ? cols.heldBy : [leftNone],
    leftOpen: cols.leftOpen.length > 0 ? cols.leftOpen : [rightNone],
  };
}

function witnessLine(w) {
  return `${w.label}: actual ${w.actual} ${w.unit} vs requested ${w.requested} ${w.unit}`;
}

// `.key` after a port's name, for a site that has a key, or nothing.
function siteSuffix(siteKey) {
  return siteKey ? `.${siteKey}` : "";
}

function originsLine(origins) {
  return `Origins: ${origins.map((o) => `\`${o.instance}.${o.port}${siteSuffix(o.siteKey)}\``).join(", ")}`;
}

// The feeds that a port group misses, one line each. A feed that names no
// instance is one of `instance`.
function missingFeedLines(group, instance) {
  const lines = (group.missingFeeds || []).map((mf) => {
    const target = [mf.instance || instance, mf.port, mf.siteKey]
      .filter(Boolean)
      .join(".");
    return `Missing feed \`${target}\`: ${mf.detail}`;
  });
  return lines.length > 0
    ? lines
    : ["No missing feeds reported in this group."];
}

// What a feed policy row says, of the block's own port or of a placed child's:
// all but its title. `portName` is the port's own name.
function policyFields(data, entry, portName) {
  const { port, row } = entry;
  const tags = inspectorFieldTags(row.inspector);
  tags.push(row.requirementKindNote || "authored physical requirement");
  tags.push(`form: ${policyFormMeta(row.form).label}`);
  if (row.openToParent) tags.push("open to parent");
  if (port.canLeaveOpen) tags.push("can_leave_open");

  const leftItems = [
    `Sites (authored order): ${(row.siteKeys || []).map((k) => `\`${k || portName}\``).join(", ") || "none"}`,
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
    tags,
    netChips: netChipFor(data, entry.netIndex),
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

function inspectContract(data, entry) {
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
    leftItems.push(`Enclosing wiring check: \`${ci.enclosingWiringCheck}\``);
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

function inspectPortGroup(data, entry) {
  const g = entry.group;
  const members = (g.portIndices || [])
    .map((pi) => data.interface?.ports?.[pi])
    .filter(Boolean);
  const { netIdxByName } = data.ifaceIndex;
  return {
    title: `Port group ${g.name}`,
    tags: [
      "port group",
      `${members.length} ${members.length === 1 ? "port" : "ports"}`,
      g.hasWarning ? "status: violated" : "status: ok",
    ],
    netChips: netChipsOf(
      data,
      members.map((mp) => netIdxByName.get(mp.name)),
    ),
    cols: {
      leftTitle: "Group members",
      rightTitle: "Feed status",
      heldBy: [
        `Members (declaration order): ${(g.portNames || members.map((m) => m.name)).join(", ")}.`,
      ],
      leftOpen: missingFeedLines(g, ""),
    },
  };
}

function inspectPort(data, entry) {
  const iface = data.interface;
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
    title: `Port ${port.name}`,
    tags,
    netChips: netChipFor(data, entry.netIndex),
    loc: port.inspector?.source || "",
    desc: port.inspector?.detail || "",
    cols: columnsUnlessEmpty(
      {
        leftTitle: "Sites & side coverage",
        rightTitle: "Feed policies & obligations",
        heldBy: leftItems,
        leftOpen: rightItems,
      },
      "No sites.",
      "No explicit policy rows.",
    ),
  };
}

// What a site of the block's own offers and where it is from: its designated
// strip and that one's mating ends, its incidental edge metal, the child
// sites that it forwards, the landmarks drawn from its source, and its port's
// side coverage.
function siteOfferLines(data, port, site) {
  const lines = [];
  if (site.designated) {
    lines.push(
      `Designated strip: ${site.designated.orientation} \`${site.designated.layer}\` (${site.designated.widthNm} nm)`,
    );
    for (const end of site.designated.matingEnds || []) {
      const kind = end.continuable ? "continuable" : "reaches";
      lines.push(
        `Offered \`${kind}\` on \`${end.side}\` (${end.widthNm} nm, ${statusMeta(end.status).label})`,
      );
    }
  }
  if ((site.incidentalEdgeSides || []).length > 0) {
    lines.push(
      `Incidental edge metal (not offered): ${site.incidentalEdgeSides.join(", ")}`,
    );
  }
  if ((site.origins || []).length > 0) {
    lines.push(originsLine(site.origins));
  }
  for (const lm of data.interface?.landmarks || []) {
    for (const ss of lm.sharedSources || []) {
      if (ss.port === port.name && ss.siteKey === site.key) {
        lines.push(
          `Shared source with landmark \`${lm.name}\` via \`${ss.handle}\``,
        );
      }
    }
  }
  const covSides = (port.sideCoverage || []).filter(
    (sc) => sc.coversAll || (sc.offeredSites || []).length > 0,
  );
  if (covSides.length > 0) {
    lines.push(
      `Side coverage: ${covSides.map((sc) => `${sc.side} (${sc.coversAll ? "full" : "partial"})`).join(", ")}`,
    );
  }
  return lines;
}

// What lands on a site of the block's own, and what a check says of it. The
// site lists the placed child sites that its wiring lands on, which the
// canvas draws on the children alone.
function siteAccessLines(data, entry) {
  const site = entry.site;
  const lines = [];
  for (const att of site.attachments || []) {
    const onChild =
      att.instance && att.instance !== (data.interface?.occurrencePath || "")
        ? ` on \`${att.instance}.${att.port}${siteSuffix(att.siteKey)}\``
        : "";
    lines.push(`Attachment${onChild}: ${formatAttachmentLine(att)}`);
  }
  for (const w of entry.guarantee?.witnesses || []) {
    lines.push(`Witness ${witnessLine(w)}`);
  }
  for (const d of entry.guarantee?.diagnostics || []) {
    lines.push(`Diagnostic: ${d.message}`);
  }
  if (lines.length === 0) {
    lines.push(
      site.optionalSite
        ? "Optional extra access site (omitted from bulk selection)."
        : "No parent attachment recorded on this standalone boundary.",
    );
  }
  return lines;
}

// A site of the block's own, or a mating end of one (`entry.end`).
function inspectSite(data, entry) {
  const { port, site, end } = entry;
  const fields = end ? end.inspector : site.inspector;
  const tags = inspectorFieldTags(fields);
  if (site.layer) tags.push(`layer: ${site.layer}`);
  if (site.optionalSite) tags.push("extra access (optional)");
  if (end) {
    tags.push(end.continuable ? "continuable" : "reaches");
    tags.push(`edge: ${end.side}`);
  }
  const offers = siteOfferLines(data, port, site);
  return {
    title: end
      ? `${end.continuable ? "Continuable" : "Mating"} end ${site.displayName || port.name} (${end.side})`
      : `Site ${site.displayName || port.name}`,
    tags,
    netChips: netChipFor(data, entry.netIndex),
    loc: fields?.source || "",
    desc: fields?.detail || "",
    cols: {
      leftTitle: "Geometry, offers & origins",
      rightTitle: "Attachments & access",
      heldBy: offers.length > 0 ? offers : ["Exact metal access site."],
      leftOpen: siteAccessLines(data, entry),
    },
  };
}

function inspectPolicy(data, entry) {
  const portName = entry.port.name;
  return {
    title: `Policy ${portName}: ${entry.row.label}`,
    ...policyFields(data, entry, portName),
  };
}

// A landmark, or its `line_at` tick.
function inspectLandmark(data, entry) {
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
  for (const w of entry.guarantee?.witnesses || []) {
    leftItems.push(`Witness ${witnessLine(w)}`);
  }
  const rightItems = (lm.sharedSources || []).map(
    (ss) =>
      `Shared drawing source with \`${ss.port}${siteSuffix(ss.siteKey)}\` via \`${ss.handle}\``,
  );
  if (rightItems.length === 0) {
    rightItems.push("No shared drawing source binding with any port site.");
  }
  for (const d of tick?.diagnostics || []) {
    rightItems.push(`Diagnostic: ${d.message}`);
  }

  return {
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

function inspectAbut(data, entry) {
  const abut = entry.abut;
  return {
    title: `Abutting ${abut.edge} edge`,
    tags: inspectorFieldTags(abut.inspector),
    loc: abut.inspector?.source || "",
    desc: abut.inspector?.detail || "",
  };
}

function inspectGuarantee(data, entry) {
  const g = entry.guarantee;
  return {
    title: `Guarantee ${g.label}`,
    tags: inspectorFieldTags(g.inspector),
    loc: g.inspector?.source || "",
    desc: g.inspector?.detail || "",
    cols: columnsUnlessEmpty(
      {
        leftTitle: "Measured witnesses",
        rightTitle: "Diagnostics",
        heldBy: (g.witnesses || []).map(
          (w) => `${witnessLine(w)}${w.detail ? ` (${w.detail})` : ""}`,
        ),
        leftOpen: (g.diagnostics || []).map((d) => {
          const locs = [d.declaringLocation, d.usingLocation]
            .filter(Boolean)
            .join(" → ");
          return `${d.message}${locs ? ` (${locs})` : ""}`;
        }),
      },
      "No witness values.",
      "No diagnostics.",
    ),
  };
}

function inspectInternalCheck(data, entry) {
  const check = entry.check;
  const leftItems = [];
  for (const att of check.attachments || []) {
    leftItems.push(
      `\`${att.instance}.${att.port}${siteSuffix(att.siteKey)}\`: ${formatAttachmentLine(att)}`,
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
    title: `Internal net ${check.net}`,
    tags: inspectorFieldTags(check.inspector),
    netChips: netChipFor(data, entry.netIndex),
    loc: check.inspector?.source || "",
    desc: check.inspector?.detail || "",
    cols: columnsUnlessEmpty(
      {
        leftTitle: "Attachments & paths",
        rightTitle: "Check details",
        heldBy: leftItems,
        leftOpen: rightItems,
      },
      "No attachments.",
      "Satisfied.",
    ),
  };
}

function inspectDiagnostic(data, entry) {
  const d = entry.diag;
  const tags = [
    `status: ${statusMeta(d.status).label}`,
    d.rule ? `rule: ${d.rule}` : "",
    d.occurrencePath ? `owner: ${d.occurrencePath}` : "",
    d.port ? `port: ${d.port}${siteSuffix(d.siteKey)}` : "",
  ].filter(Boolean);
  const locs = [
    d.declaringLocation ? `declared: ${d.declaringLocation}` : "",
    d.usingLocation ? `used: ${d.usingLocation}` : "",
  ].filter(Boolean);
  return {
    title: `Diagnostic ${d.rule || d.key}`,
    tags,
    loc: d.declaringLocation || d.usingLocation || "",
    desc: d.message || d.key,
    why: locs.join(" · "),
  };
}

function inspectChildInstance(data, entry) {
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

function inspectChildPortGroup(data, entry) {
  const { group: g, cb } = entry;
  const members = (g.portIndices || [])
    .map((pi) => cb.ports?.[pi])
    .filter(Boolean);
  const memberNames =
    (g.portNames || []).length > 0
      ? g.portNames
      : members.map((m) => m.childPort);
  return {
    title: `Child group ${cb.instance}.${g.name}`,
    tags: [
      "child port group",
      `owner: ${cb.instance}`,
      `${memberNames.length} ${memberNames.length === 1 ? "port" : "ports"}`,
      g.hasWarning ? "status: violated" : "status: ok",
    ],
    netChips: netChipsOf(
      data,
      members.map((mp) => childPortNetIndex(data.ifaceIndex, mp)),
    ),
    cols: {
      leftTitle: "Group members",
      rightTitle: "Feed status",
      heldBy: [`Members (declaration order): ${memberNames.join(", ")}.`],
      leftOpen: missingFeedLines(g, cb.instance),
    },
  };
}

function inspectChildPort(data, entry) {
  const { port: cp, cb } = entry;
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
    title: `Child port ${cb.instance}.${cp.childPort}`,
    tags,
    netChips: netChipFor(data, entry.netIndex),
    desc: cp.inspector?.detail || "",
    cols: {
      leftTitle: "Child sites",
      rightTitle: "Integration obligations",
      heldBy: leftItems.length > 0 ? leftItems : ["No sites."],
      leftOpen: rightItems.length > 0 ? rightItems : ["No policy rows."],
    },
  };
}

// A placed child's site, or a mating end of one (`entry.end`).
function inspectChildSite(data, entry) {
  const { cb, port: cp, site: cs, end } = entry;
  const fields = end ? end.inspector : cs.inspector;
  const tags = inspectorFieldTags(fields);
  if (cs.layer) tags.push(`layer: ${cs.layer}`);
  if (cp.parentNet) tags.push(`parent net: ${cp.parentNet}`);
  if (cs.optionalSite) tags.push("extra access (optional)");
  if (end) tags.push(end.usedByParent ? "used by parent" : "offered");

  const leftItems = (cs.attachments || []).map(
    (att) => `Attachment: ${formatAttachmentLine(att)}`,
  );
  if (leftItems.length === 0) {
    leftItems.push("No parent attachment on this site.");
  }
  if (cs.unoccupiedMetalPresent) {
    leftItems.push(
      "Unoccupied site metal visible (does not imply a legal via fits).",
    );
  }

  const rightItems = [];
  for (const offer of cs.designated?.matingEnds || []) {
    const kind = offer.continuable ? "continuable" : "reaches";
    rightItems.push(
      `${offer.usedByParent ? "Used" : "Offered"} \`${kind}\` (${offer.side}, ${offer.widthNm} nm)`,
    );
  }
  if ((cs.origins || []).length > 0) {
    rightItems.push(originsLine(cs.origins));
  }

  return {
    title: end
      ? `Child ${end.continuable ? "continuable" : "mating"} ${cb.instance}.${cs.displayName || cp.childPort} (${end.side})`
      : `Child site ${cb.instance}.${cs.displayName || cp.childPort}`,
    tags,
    netChips: netChipFor(data, entry.netIndex),
    desc: fields?.detail || "",
    cols: {
      leftTitle: "Attachments & metal",
      rightTitle: "Offers & origins",
      heldBy: leftItems,
      leftOpen: rightItems.length > 0 ? rightItems : ["No mating offers."],
    },
  };
}

function inspectChildPolicy(data, entry) {
  const portName = entry.port.childPort;
  return {
    title: `Child obligation ${entry.cb.instance}.${portName}: ${entry.row.label}`,
    ...policyFields(data, entry, portName),
  };
}

// A placed child's landmark, or its `line_at` tick.
function inspectChildLandmark(data, entry) {
  const { cb, landmark: lm } = entry;
  const fields =
    entry.itemType === "child_line_at" && lm.publishedPosition
      ? lm.publishedPosition.inspector
      : lm.inspector;
  const tags = inspectorFieldTags(fields);
  tags.push(`axis: ${lm.axis}`);
  if (lm.promisedCoincident) tags.push("promised coincidence");
  return {
    title: `Child landmark ${cb.instance}.${lm.name}`,
    tags,
    desc: fields?.detail || "",
  };
}

function inspectChildAbut(data, entry) {
  const { cb, abut } = entry;
  return {
    title: `Child abutting edge ${cb.instance} (${abut.edge})`,
    tags: inspectorFieldTags(abut.inspector),
    desc: abut.inspector?.detail || "",
  };
}

function inspectContinuedRoute(data, entry) {
  const cr = entry.route;
  const tags = inspectorFieldTags(cr.inspector);
  tags.push(`layer: ${cr.layer}`);
  tags.push(`width: ${cr.widthNm} nm`);
  return {
    title: `Continued route ${cr.instance}.${cr.childPort}${siteSuffix(cr.siteKey)}`,
    tags,
    netChips: netChipFor(data, entry.netIndex),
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

function inspectDetail(data, entry) {
  const { cb, detail: ind } = entry;
  const u = data.unit || 1e-3;
  const b = ind.pBox || [0, 0, 0, 0];
  return {
    title: `Physical-scale detail · ${cb.instance}`,
    tags: [`kind: ${ind.kind}`, `owner: ${cb.instance}`, "units: µm"],
    desc: `${ind.label} Physical region (${(b[0] * u).toFixed(3)}, ${(b[1] * u).toFixed(3)}) – (${(b[2] * u).toFixed(3)}, ${(b[3] * u).toFixed(3)}) µm.`,
    why: "Switch to Proportional mode to inspect exact transformed geometry at physical scale.",
  };
}

// What the Inspector says of each type of index entry: its fields over those
// of an empty Inspector.
const ENTRY_INSPECTORS = {
  contract_summary: inspectContract,
  port_group: inspectPortGroup,
  port: inspectPort,
  site: inspectSite,
  mating_end: inspectSite,
  policy: inspectPolicy,
  landmark: inspectLandmark,
  line_at: inspectLandmark,
  abut: inspectAbut,
  guarantee: inspectGuarantee,
  internal_check: inspectInternalCheck,
  diagnostic: inspectDiagnostic,
  child_instance: inspectChildInstance,
  child_port_group: inspectChildPortGroup,
  child_port: inspectChildPort,
  child_site: inspectChildSite,
  child_mating_end: inspectChildSite,
  child_policy: inspectChildPolicy,
  child_landmark: inspectChildLandmark,
  child_line_at: inspectChildLandmark,
  child_abut: inspectChildAbut,
  continued_route: inspectContinuedRoute,
  detail: inspectDetail,
};

// Builds the rich color-independent Inspector view model for a `"selection"`
// focus across all 4 view modes.
export function buildSelectionInspectorModel(view, focus, empty) {
  const data = view.data;
  const index = data.ifaceIndex;
  if (!index || !focus || !focus.id) return empty;
  const entry = index.byId.get(focus.id);
  const inspect = entry && ENTRY_INSPECTORS[entry.itemType];
  return inspect ? { ...empty, ...inspect(data, entry) } : empty;
}
