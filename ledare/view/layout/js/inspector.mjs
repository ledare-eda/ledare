// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// What the Inspector says of the focus: the plain view model that the
// declarative `.inspector` markup renders, by kind of focus. A selection of a
// Physical Interface's or of a placed child boundary's is
// interface_inspector.mjs's.

import { physicalExtent } from "./camera.mjs";
import { activeLayers, deviceHasMaskGeometry } from "./decode.mjs";
import { OVERLAY_ICON_SPEC } from "./draw_overlays.mjs";
import { buildSelectionInspectorModel } from "./interface_inspector.mjs";
import {
  resolveInterfaceVerdict,
  sameFocus,
  statusMeta,
} from "./interface_model.mjs";
import { activeFocus } from "./labels.mjs";

function deviceNetChips(view, deviceIndex) {
  const dev = view.data.devices[deviceIndex];
  if (!dev) return [];
  const netChips = [];
  for (const nname of dev.nets || []) {
    const ni = view.data.nets.findIndex((n) => n.name === nname);
    if (ni >= 0) netChips.push({ name: nname, index: ni });
  }
  return netChips;
}

// `count` and what it counts, in the plural where it is not one.
function counted(count, one, many = `${one}s`) {
  return `${count} ${count === 1 ? one : many}`;
}

// Interface mode with nothing under focus: the contract's own summary.
function inspectWholeInterface(iface, title) {
  const tags = [];
  if (iface.declarationOnly || !iface.hasGeometry) {
    tags.push("declaration-only");
  }
  if (iface.isPrivateSubcell) {
    tags.push("private subcell cut");
  }
  if (iface.externalGdsCell) {
    tags.push(`external GDS: ${iface.externalGdsCell}`);
  }
  // The verdict where it is not a pass, as the canvas's badge.
  const verdict = resolveInterfaceVerdict(iface);
  if (verdict && verdict !== "passed") {
    tags.push(`status: ${statusMeta(verdict).label}`);
  }
  tags.push(counted((iface.ports || []).length, "port"));
  if ((iface.landmarks || []).length > 0) {
    tags.push(counted(iface.landmarks.length, "landmark"));
  }
  if ((iface.guarantees || []).length > 0) {
    tags.push(counted(iface.guarantees.length, "guarantee"));
  }
  if ((iface.diagnostics || []).length > 0) {
    tags.push(counted(iface.diagnostics.length, "diagnostic"));
  }
  const descParts = [];
  if (iface.reportSummary) descParts.push(iface.reportSummary);
  if (iface.isPrivateSubcell && iface.enclosingWiringCheck) {
    descParts.push(
      `Enclosing wiring check: \`${iface.enclosingWiringCheck}\`.`,
    );
  }
  if (descParts.length === 0) {
    descParts.push(
      "Hover any label or click any site, landmark, abutting edge, or sidebar port, feed policy row, or check to inspect its contract and verification status.",
    );
  }
  return {
    title: title || iface.targetLabel || iface.topCell || "Interface",
    tags,
    desc: descParts.join(" "),
  };
}

// Nothing under focus: what the view as a whole holds.
function inspectWholeView(view) {
  const d = view.data;
  const title = `${d.title}${d.pdk ? ` (${d.pdk})` : ""}`;
  if (view.mode === "interface" && d.interface) {
    return inspectWholeInterface(d.interface, title);
  }
  if (!d.hasLogical && !d.hasProp) {
    const [x0, y0, x1, y1] = physicalExtent(view);
    const u = d.unit;
    const tags = [
      `${((x1 - x0) * u).toFixed(2)} × ${((y1 - y0) * u).toFixed(2)} µm`,
    ];
    if (d.devices.length > 0) tags.push(`${d.devices.length} devices`);
    if (d.nets.length > 0) tags.push(`${d.nets.length} nets`);
    // No hint: the tabs beside the mask say what can be pointed at.
    return { title, tags };
  }
  // Mask draws no frames, columns or tracks, and says nothing of them:
  // its counts are of what its tabs list. The hint is of Logical's and
  // Proportional's column headers, tracks and row badges.
  if (view.mode === "mask") {
    return {
      title,
      tags: [`${d.devices.length} devices`, `${d.nets.length} nets`],
    };
  }
  return {
    title,
    tags: [
      counted(d.frames.length, "frame"),
      `${d.colHeaders.length} cols`,
      `${d.trackHeaders.length} tracks`,
      `${d.devices.length} devices`,
      `${d.nets.length} nets`,
    ],
    desc: "Hover or click any column header, track or row margin badge, via, or sidebar device, net, or statement to inspect what holds it vs. what stays open for lowering.",
  };
}

function inspectLayer(view, focus) {
  const layer = activeLayers(view)[focus.index];
  if (!layer) return null;
  // While keyboard focus sits on a layer checkbox with something pinned,
  // keep the pin's inspector controls (`net-jump` chips and `Unpin (Esc)`)
  // mounted so forward Tab from the checkbox reaches them in order instead
  // of skipping past unmounted buttons. Pointer hover (`view.hover`) stays
  // untouched.
  const keepPinControls = !view.hover && view.pinned !== null;
  const tags = [
    `GDS ${layer.layer}/${layer.datatype}`,
    layer.empty ? "empty" : layer.visible ? "visible" : "hidden",
  ];
  let netChips = [];
  if (keepPinControls && view.pinned.kind === "device") {
    netChips = deviceNetChips(view, view.pinned.index);
    const dev = view.data.devices[view.pinned.index];
    if (netChips.length > 0 && dev && dev.name) {
      tags.push(`pinned: ${dev.name}`);
    }
  }
  return {
    title: layer.name,
    tags,
    netChips,
    pinned: keepPinControls,
    desc: layer.empty
      ? view.mode === "mask"
        ? "No polygon geometry on this layer in the GDS (cannot be shown)."
        : view.data.mask
          ? "No geometry on this layer in Logical / Proportional view (switch to Mask to inspect full GDS mask layers)."
          : "No geometry on this layer in this view."
      : "Click to toggle layer visibility. Hovering gently highlights shapes on this layer.",
  };
}

function inspectDevice(view, focus) {
  const dev = view.data.devices[focus.index];
  if (!dev) return null;
  const noMaskGeom =
    view.mode === "mask" && !deviceHasMaskGeometry(view, focus.index);
  return {
    title: dev.name,
    tags: [
      dev.kind,
      dev.row ? `row: ${dev.row}` : "",
      dev.matched ? "matched" : "",
      dev.mate ? `mate: ${dev.mate}` : "",
      noMaskGeom ? "geometry unavailable" : "",
    ].filter(Boolean),
    netChips: deviceNetChips(view, focus.index),
    desc: noMaskGeom
      ? `${dev.detail} Device geometry is unavailable or ambiguous from cell metadata alone; use the net chips above to highlight its nets.`
      : dev.detail,
  };
}

function inspectNet(view, focus) {
  const net = view.data.nets[focus.index];
  if (!net) return null;
  const parts = [];
  if (net.devices.length > 0) {
    parts.push(`Devices: ${net.devices.join(", ")}.`);
  }
  if (net.rules.length > 0) {
    parts.push(`Rules: ${net.rules.join("; ")}.`);
  }
  return {
    title: `Net ${net.name}`,
    tags: [net.role, net.dir, net.mate ? `mate: ${net.mate}` : ""].filter(
      Boolean,
    ),
    desc: parts.length > 0 ? parts.join(" ") : "Connected routing net.",
  };
}

// The net chips of circuit ports, each net once.
function portNetChips(view, ports) {
  const places = ports
    .map((p) => p.net)
    .filter((ni) => ni !== null && ni !== undefined && view.data.nets[ni]);
  return [...new Set(places)].map((ni) => ({
    name: view.data.nets[ni].name,
    index: ni,
  }));
}

function inspectPort(view, focus) {
  const port = (view.data.ports || [])[focus.index];
  if (!port) return null;
  const pins = Array.isArray(port.pins) ? port.pins : [];
  const hasFinished = Boolean(view.data.hasMaskGeometry);
  const missingPin = hasFinished && pins.length === 0;
  const tags = [
    port.role,
    port.dir,
    port.group ? `group: ${port.group}` : "",
    pins.length > 0
      ? counted(pins.length, "pin")
      : missingPin
        ? "pin geometry missing"
        : "",
  ].filter(Boolean);
  let desc = "Declared circuit port.";
  if (pins.length > 0) {
    const layers = [...new Set(pins.map((p) => p.layer).filter(Boolean))];
    const layerNote = layers.length > 0 ? ` on ${layers.join(", ")}` : "";
    desc =
      pins.length === 1
        ? `Pin shape${layerNote}.`
        : `${pins.length} split pin shapes${layerNote}.`;
  } else if (missingPin) {
    desc = "Pin geometry is missing from the finished cell.";
  }
  return {
    title: `Port ${port.name}`,
    tags,
    netChips: portNetChips(view, [port]),
    desc,
  };
}

function inspectPortGroup(view, focus) {
  const group = (view.data.portGroups || [])[focus.index];
  if (!group) return null;
  const members = (group.ports || [])
    .map((pi) => (view.data.ports || [])[pi])
    .filter(Boolean);
  const hasFinished = Boolean(view.data.hasMaskGeometry);
  const missingMembers = hasFinished
    ? members.filter((p) => !Array.isArray(p.pins) || p.pins.length === 0)
    : [];
  const totalPins = members.reduce(
    (sum, p) => sum + (Array.isArray(p.pins) ? p.pins.length : 0),
    0,
  );
  const tags = [
    "port group",
    counted(members.length, "port"),
    totalPins > 0 ? counted(totalPins, "pin") : "",
    missingMembers.length > 0 ? `${missingMembers.length} missing pin` : "",
  ].filter(Boolean);
  const parts = [`Members: ${members.map((p) => p.name).join(", ")}.`];
  if (missingMembers.length > 0) {
    parts.push(
      `Pin geometry missing for ${missingMembers.map((p) => p.name).join(", ")}.`,
    );
  }
  return {
    title: `Port group ${group.name}`,
    tags,
    netChips: portNetChips(view, members),
    desc: parts.join(" "),
  };
}

function inspectStatement(view, focus) {
  const st = view.data.statements[focus.index];
  if (!st) return null;
  const seenIcons = new Map();
  for (const ov of st.overlays || []) {
    if (!ov.label) continue;
    const spec = OVERLAY_ICON_SPEC[ov.label];
    if (!spec || seenIcons.has(spec.key)) continue;
    const tone = ov.k === "arrow" ? "nbr" : ov.tone === "warn" ? "stmt" : "sym";
    seenIcons.set(spec.key, { ...spec, tone });
  }
  const iconKey = [...seenIcons.values()].sort((a, b) => a.order - b.order);
  return {
    title: st.title,
    tags: [st.badge, st.kind].filter(Boolean),
    loc: st.source || "",
    iconKey,
    desc: st.detail || "",
    why: st.why ? `why: ${st.why}` : "",
  };
}

function inspectEntity(view, focus) {
  const ent = view.data.entities[focus.index];
  if (!ent) return null;
  const tags = [ent.kind];
  if (ent.freedom) tags.push(ent.freedom);
  else if (ent.anchored === true) tags.push("anchored");
  else if (ent.anchored === false) tags.push("free");
  if (ent.net !== null && view.data.nets[ent.net]) {
    tags.push(`net: ${view.data.nets[ent.net].name}`);
  }
  const common = {
    title: ent.title,
    tags: tags.filter(Boolean),
    loc: ent.source || "",
  };
  const hasCols =
    (ent.heldBy && ent.heldBy.length > 0) ||
    (ent.leftOpen && ent.leftOpen.length > 0);
  if (!hasCols) return { ...common, desc: ent.detail || "" };
  const openItems = [...(ent.leftOpen || [])];
  if (view.modeT > 0.5 && ent.propNote) {
    openItems.push(ent.propNote);
  }
  return {
    ...common,
    cols: {
      heldBy: ent.heldBy.length > 0 ? ent.heldBy : ["No direct anchor."],
      leftOpen: openItems.length > 0 ? openItems : ["Fully anchored."],
    },
  };
}

// The first few of `items`, and how many more there are.
function briefList(items) {
  return items.length <= 4
    ? items.join(", ")
    : `${items.slice(0, 3).join(", ")} +${items.length - 3}`;
}

// What a host's set of things holds, `null` or empty for what it does not:
// the names that it gives, or those of the devices and nets that it numbers.
function setContents(view, focus) {
  return {
    deviceNames: (focus.deviceNames || []).length
      ? focus.deviceNames
      : (focus.devices || [])
          .map((di) => view.data.devices[di]?.name)
          .filter(Boolean),
    netNames: (focus.netNames || []).length
      ? focus.netNames
      : (focus.nets || [])
          .map((ni) => view.data.nets[ni]?.name)
          .filter(Boolean),
    layerName: focus.layerName || null,
    cellNames: focus.cellNames || [],
    boxes: focus.boxes || [],
    points: focus.points || [],
  };
}

// What a set is called that names no device, net or layer: its cells, or its
// regions and points.
function placesTitle({ cellNames, boxes, points }, unit) {
  if (cellNames.length > 0) {
    return `${cellNames.length === 1 ? "cell" : "cells"} ${briefList(cellNames)}`;
  }
  if (boxes.length > 0 && points.length > 0) {
    return `${counted(boxes.length, "box", "boxes")}, ${counted(points.length, "point")}`;
  }
  if (boxes.length > 0) {
    return boxes.length === 1 ? "Region" : `${boxes.length} regions`;
  }
  if (points.length === 1) {
    return `Point (${(points[0][0] * unit).toFixed(2)}, ${(points[0][1] * unit).toFixed(2)}) µm`;
  }
  return points.length > 0 ? `${points.length} points` : "Focus";
}

function setTitleParts(focus, contents, unit) {
  const { deviceNames, netNames, layerName } = contents;
  const parts = [];
  if (deviceNames.length > 0) {
    parts.push(briefList(deviceNames));
  }
  if (netNames.length > 0) {
    const netPart = `${netNames.length === 1 ? "net" : "nets"} ${briefList(netNames)}`;
    parts.push(layerName ? `${netPart} on ${layerName}` : netPart);
  } else if (
    layerName &&
    Array.isArray(focus.layers) &&
    focus.layers.length > 0
  ) {
    parts.push(`layer ${layerName}`);
  }
  if (parts.length === 0) parts.push(placesTitle(contents, unit));
  return parts;
}

function setTags({
  deviceNames,
  netNames,
  layerName,
  cellNames,
  boxes,
  points,
}) {
  const tags = [];
  if (deviceNames.length > 0) tags.push(counted(deviceNames.length, "device"));
  if (netNames.length > 0) tags.push(counted(netNames.length, "net"));
  if (layerName) tags.push(`layer: ${layerName}`);
  if (cellNames.length > 0) tags.push(`cell: ${briefList(cellNames)}`);
  if (boxes.length > 0) tags.push(counted(boxes.length, "box", "boxes"));
  if (points.length > 0) tags.push(counted(points.length, "point"));
  return tags;
}

// A set of things that a host page or a cross-probe puts under focus.
function inspectSet(view, focus) {
  const u = view.data.unit || 1e-3;
  const contents = setContents(view, focus);
  const { deviceNames, netNames, boxes, points } = contents;
  const titleParts = setTitleParts(focus, contents, u);

  const descParts = [];
  if (deviceNames.length > 4) {
    descParts.push(`Devices: ${deviceNames.join(", ")}.`);
  }
  if (netNames.length > 4) {
    descParts.push(`Nets: ${netNames.join(", ")}.`);
  }
  if (boxes.length === 1) {
    const b = boxes[0];
    descParts.push(
      `Box (${(b[0] * u).toFixed(2)}, ${(b[1] * u).toFixed(2)}) – (${(b[2] * u).toFixed(2)}, ${(b[3] * u).toFixed(2)}) µm.`,
    );
  }
  if (
    points.length === 1 &&
    titleParts[0] &&
    !titleParts[0].startsWith("Point (")
  ) {
    const p = points[0];
    descParts.push(
      `Point at (${(p[0] * u).toFixed(3)}, ${(p[1] * u).toFixed(3)}) µm.`,
    );
  }

  return {
    title: titleParts.join(" · "),
    tags: setTags(contents),
    desc: descParts.join(" "),
  };
}

// What the Inspector says of each kind of focus: its fields over those of an
// empty Inspector, or `null` where the scene has no such thing.
const FOCUS_INSPECTORS = {
  layer: inspectLayer,
  device: inspectDevice,
  net: inspectNet,
  port: inspectPort,
  "port-group": inspectPortGroup,
  statement: inspectStatement,
  entity: inspectEntity,
  set: inspectSet,
};

// Builds the plain view-model rendered by the declarative `.inspector` markup.
export function buildInspectorModel(view) {
  const focus = activeFocus(view);
  const pinned = sameFocus(view.pinned, focus);
  const empty = {
    title: "",
    tags: [],
    netChips: [],
    loc: "",
    pinned,
    iconKey: [],
    cols: null,
    desc: "",
    why: "",
  };
  if (!focus) return { ...empty, ...inspectWholeView(view) };
  if (focus.kind === "selection") {
    return buildSelectionInspectorModel(view, focus, empty);
  }
  return { ...empty, ...FOCUS_INSPECTORS[focus.kind]?.(view, focus) };
}
