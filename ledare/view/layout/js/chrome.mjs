// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Viewer chrome: Alpine component for the 2-column inspector, the sidebar's
// tabs (Layers / Devices / Nets / Ports / Iface / Stmts) and their lists (a
// tree beside the stage, a strip of top-level items above it where the view
// is narrow, a drawer under the tabs where it is narrower still), compact
// swatch tooltip, and `ledare:select` cross-probing, plus resize and mode
// switching.

import * as G from "../gds/gds_render.mjs";
import { addListener, clearListeners } from "../../common/js/listeners.mjs";
import {
  announceProbe,
  matchesProbe,
  probeGroupOf,
} from "../../common/js/probe.mjs";
import {
  ANIM_MS,
  BG,
  COMPACT_WIDTH,
  DISSOLVE_MS,
  MOBILE_WIDTH,
  easeInOutCubic,
  lerp,
} from "./constants.mjs";
import {
  activeGroups,
  activeLayers,
  activeStipples,
  deviceHasMaskGeometry,
} from "./decode.mjs";
import {
  MODE_ORDER,
  applyCamera,
  applyFit,
  cameraAt,
  captureCamera,
  clamp,
  fitMetrics,
  isSnapshotMode,
  maxScaleFor,
  modeAvailable,
  modeFrame,
  modeRestT,
  modeTFromVisual,
  panBounds,
  panOrReveal,
  physicalExtent,
  refreshReadout,
  reveal,
  showsSnapshotScene,
  syncAnimCam,
  syncControls,
  syncScroller,
  visualFromModeT,
  withCamera,
} from "./camera.mjs";
import { activeFocus, statementHasTarget } from "./labels.mjs";
import { OVERLAY_ICON_SPEC, overlayIconSvg } from "./draw_overlays.mjs";
import {
  draw,
  morphOverlayAlpha,
  morphOverlayVisible,
  overlayCameraKey,
  requestDraw,
} from "./draw_scene.mjs";
import {
  interfaceShowsFocus,
  syncDeclarationBanner,
} from "./draw_interface.mjs";
import {
  buildInterfacePortListItems,
  buildInterfaceTabItems,
  buildSelectionInspectorModel,
  markTreeRows,
  resolveInterfaceVerdict,
  resolveSelectionFocus,
  sameFocus,
  selectionShowsIn,
  statusMeta,
} from "./interface_model.mjs";

export function appendFormatted(doc, parent, text) {
  const parts = String(text).split("`");
  for (let i = 0; i < parts.length; i++) {
    if (!parts[i]) continue;
    if (i % 2 === 1) {
      const code = doc.createElement("code");
      code.textContent = parts[i];
      parent.append(code);
    } else {
      parent.append(doc.createTextNode(parts[i]));
    }
  }
}

export function accentClassForDevice(kind) {
  if (kind === "PMOS") return "acc-pmos";
  if (kind === "NMOS") return "acc-nmos";
  if (kind === "CAP") return "acc-cap";
  if (kind === "RES") return "acc-res";
  if (kind === "CELL") return "acc-cell";
  return "";
}

export function accentClassForStatement(kind) {
  if (
    kind === "symmetry" ||
    kind === "top_to_bottom" ||
    kind === "matched_group"
  ) {
    return "acc-sym";
  }
  if (kind === "unpaired" || kind === "exclude_fill" || kind === "same_metal") {
    return "acc-warn";
  }
  if (
    kind === "single_cuts" ||
    kind === "two_cuts" ||
    kind === "cut_rooms" ||
    kind === "cut_kept"
  ) {
    return "acc-cut";
  }
  if (
    kind === "meet" ||
    kind === "abut" ||
    kind === "pins_at" ||
    kind === "pass_through" ||
    kind === "guard_ring"
  ) {
    return "acc-bnd";
  }
  return "acc-rule";
}

export function isSidebarHover(hover) {
  return Boolean(
    hover &&
    (hover.kind === "layer" ||
      hover.kind === "device" ||
      hover.kind === "net" ||
      hover.kind === "port" ||
      hover.kind === "port-group" ||
      hover.kind === "selection" ||
      hover.kind === "statement"),
  );
}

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

// Uses the Physical Interface port tree in the Ports tab only when
// `data.interface` actually declares at least one port; an empty report-only
// interface preserves the ordinary circuit Ports list.
function useInterfacePortsList(view) {
  return Boolean(
    view.data.interface && (view.data.interface.ports || []).length > 0,
  );
}

// Pans or frames the camera to bring a pinned selection's target geometry into
// the viewport when it currently lies off-screen (e.g. activating an off-screen
// diagnostic, site, or guarantee).
export function revealSelectionIfOffscreen(view, focusObj) {
  if (view.destroyed || !focusObj || focusObj.kind !== "selection") {
    return false;
  }
  if (view.mode === "interface") {
    const iface = view.data.interface;
    if (!iface || iface.declarationOnly || !iface.hasGeometry) return false;
  }
  const res = resolveSelectionFocus(focusObj, view.data);
  if (!res.active) return false;
  const isLogical =
    view.mode === "logical" || (view.mode === "prop" && view.modeT < 0.5);
  const box = isLogical ? res.targetBoundsL : res.targetBoundsP;
  const anchor = isLogical ? res.targetAnchorL : res.targetAnchorP;
  if (!box && !anchor) return false;
  return panOrReveal(view, box, anchor);
}

function listCount(view, tab, collapsedGroups = null) {
  if (tab === "devices") return view.data.devices.length;
  if (tab === "nets") return view.data.nets.length;
  if (tab === "ports" || tab === "interface") {
    return visibleListItems(view, tab, collapsedGroups).filter(
      (it) => !it.sectionHeading,
    ).length;
  }
  if (tab === "statements") return view.data.statements.length;
  return 0;
}

// Whether the sidebar is the horizontal strip of a narrow view.
function isStrip(view) {
  return Boolean(view.root && view.root.classList.contains("compact"));
}

// The rows a tab's list shows. Beside the stage it is the whole tree, each
// parent's rows under it. In the strip of a narrow view it is the top-level
// rows alone, with nothing to unfold: a row's sites, policies and
// attachments are in the inspector once the row is selected.
export function visibleListItems(view, tab, collapsedGroups = null) {
  const items = buildListItems(view, tab, collapsedGroups);
  if (!isStrip(view)) return items;
  const top = [];
  let listPos = 0;
  for (const it of items) {
    if (it.sectionHeading) {
      top.push(it);
    } else if (!it.nested && !(it.depth > 0)) {
      top.push({ ...it, isGroup: false, tree: false, listPos });
      listPos += 1;
    }
  }
  // A heading with no row left under it has nothing to head.
  return top.filter(
    (it, i) =>
      !it.sectionHeading || (i + 1 < top.length && !top[i + 1].sectionHeading),
  );
}

// Whether the Iface tab lists anything: checks, landmarks, abutting edges,
// guarantees, diagnostics or placed children.
export function interfaceTabHasRows(view) {
  return buildInterfaceTabItems(view, {}).some((it) => !it.sectionHeading);
}

// Whether `mode`'s scene is where `focus` is shown. Interface shows what its
// own scene lights. The routing scene of Logical and Proportional shows a
// device, a net, a port, a routing item and a statement with a target. Mask
// shows a net, a port and a device that has shapes in the mask; a statement
// or a routing item is the routing scene's, though Mask lights the nets and
// devices of one that is carried into it. A selection is shown where the
// frame holds geometry for it; a placed child's boundary, ports and sites
// are drawn by the routing scene alone, and Mask would light no more of one
// than its parent's net.
export function modeShowsFocus(view, mode, focus) {
  if (!focus || !modeAvailable(view, mode)) return false;
  if (mode === "interface") return interfaceShowsFocus(view, focus);
  const d = view.data;
  const routing = !isSnapshotMode(mode);
  switch (focus.kind) {
    case "selection": {
      const res = resolveSelectionFocus(focus, d);
      if (!routing && res.entry && res.entry.scope === "child") return false;
      return selectionShowsIn(
        d,
        res,
        mode === "mask" ? "mask" : mode === "prop" ? "physical" : "logical",
      );
    }
    case "device":
      return routing || deviceHasMaskGeometry(view, focus.index);
    case "net":
    case "port":
    case "port-group":
    case "layer":
      return true;
    case "entity":
      return routing;
    case "statement":
      return routing && statementHasTarget(d.statements[focus.index]);
    default:
      return false;
  }
}

// The mode to show `focus` in where the view's own mode does not show it: the
// nearest along the mode bar that does. Of two equally near, the one in the
// frame the view stands in, where the camera stays, then the one to the left.
// None where no other mode shows it (a diagnostic without geometry).
export function modeShowingFocus(view, focus) {
  if (!focus) return null;
  const from = MODE_ORDER.indexOf(view.mode);
  const frame = modeFrame(view, view.mode);
  const steps = (c) => Math.abs(c.index - from);
  const leavesFrame = (c) => (modeFrame(view, c.mode) === frame ? 0 : 1);
  const shown = MODE_ORDER.map((mode, index) => ({ mode, index }))
    .filter((c) => c.index !== from && modeShowsFocus(view, c.mode, focus))
    .sort(
      (a, b) =>
        steps(a) - steps(b) ||
        leavesFrame(a) - leavesFrame(b) ||
        a.index - b.index,
    );
  return shown.length > 0 ? shown[0].mode : null;
}

// Shows a focus that was just pinned: in the nearest mode that shows it where
// the view's own does not, otherwise by bringing it into view.
function showPinnedFocus(view, focusObj) {
  const shownIn = modeShowsFocus(view, view.mode, focusObj)
    ? null
    : modeShowingFocus(view, focusObj);
  if (shownIn) {
    view.pendingSelectionReveal = focusObj;
    setMode(view, shownIn, false);
  } else {
    revealSelectionIfOffscreen(view, focusObj);
  }
}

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

  if (!focus) {
    const d = view.data;
    const title = `${d.title}${d.pdk ? ` (${d.pdk})` : ""}`;
    if (view.mode === "interface" && d.interface) {
      const iface = d.interface;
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
      tags.push(
        `${(iface.ports || []).length} port${(iface.ports || []).length === 1 ? "" : "s"}`,
      );
      if ((iface.landmarks || []).length > 0) {
        tags.push(
          `${iface.landmarks.length} landmark${iface.landmarks.length === 1 ? "" : "s"}`,
        );
      }
      if ((iface.guarantees || []).length > 0) {
        tags.push(
          `${iface.guarantees.length} guarantee${iface.guarantees.length === 1 ? "" : "s"}`,
        );
      }
      if ((iface.diagnostics || []).length > 0) {
        tags.push(
          `${iface.diagnostics.length} diagnostic${iface.diagnostics.length === 1 ? "" : "s"}`,
        );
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
        ...empty,
        title: title || iface.targetLabel || iface.topCell || "Interface",
        tags,
        desc: descParts.join(" "),
      };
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
      return { ...empty, title, tags };
    }
    // Mask draws no frames, columns or tracks, and says nothing of them:
    // its counts are of what its tabs list. The hint is of Logical's and
    // Proportional's column headers, tracks and row badges.
    if (view.mode === "mask") {
      return {
        ...empty,
        title,
        tags: [`${d.devices.length} devices`, `${d.nets.length} nets`],
      };
    }
    return {
      ...empty,
      title,
      tags: [
        `${d.frames.length} frame${d.frames.length === 1 ? "" : "s"}`,
        `${d.colHeaders.length} cols`,
        `${d.trackHeaders.length} tracks`,
        `${d.devices.length} devices`,
        `${d.nets.length} nets`,
      ],
      desc: "Hover or click any column header, track or row margin badge, via, or sidebar device, net, or statement to inspect what holds it vs. what stays open for lowering.",
    };
  }

  if (focus.kind === "layer") {
    const layer = activeLayers(view)[focus.index];
    if (!layer) return empty;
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
      ...empty,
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

  if (focus.kind === "device") {
    const dev = view.data.devices[focus.index];
    if (!dev) return empty;
    const netChips = deviceNetChips(view, focus.index);
    const noMaskGeom =
      view.mode === "mask" && !deviceHasMaskGeometry(view, focus.index);
    return {
      ...empty,
      title: dev.name,
      tags: [
        dev.kind,
        dev.row ? `row: ${dev.row}` : "",
        dev.matched ? "matched" : "",
        dev.mate ? `mate: ${dev.mate}` : "",
        noMaskGeom ? "geometry unavailable" : "",
      ].filter(Boolean),
      netChips,
      desc: noMaskGeom
        ? `${dev.detail} Device geometry is unavailable or ambiguous from cell metadata alone; use the net chips above to highlight its nets.`
        : dev.detail,
    };
  }

  if (focus.kind === "net") {
    const net = view.data.nets[focus.index];
    if (!net) return empty;
    const parts = [];
    if (net.devices.length > 0) {
      parts.push(`Devices: ${net.devices.join(", ")}.`);
    }
    if (net.rules.length > 0) {
      parts.push(`Rules: ${net.rules.join("; ")}.`);
    }
    return {
      ...empty,
      title: `Net ${net.name}`,
      tags: [
        net.role,
        net.dir,
        net.edge ? `edge: ${net.edge}` : "",
        net.mate ? `mate: ${net.mate}` : "",
      ].filter(Boolean),
      desc: parts.length > 0 ? parts.join(" ") : "Connected routing net.",
    };
  }

  if (focus.kind === "port") {
    const port = (view.data.ports || [])[focus.index];
    if (!port) return empty;
    const pins = Array.isArray(port.pins) ? port.pins : [];
    const hasFinished = Boolean(view.data.hasMaskGeometry);
    const missingPin = hasFinished && pins.length === 0;
    const netChips = [];
    if (
      port.net !== null &&
      port.net !== undefined &&
      view.data.nets[port.net]
    ) {
      netChips.push({ name: view.data.nets[port.net].name, index: port.net });
    }
    const tags = [
      port.role,
      port.dir,
      port.edge ? `edge: ${port.edge}` : "",
      port.group ? `group: ${port.group}` : "",
      pins.length > 0
        ? `${pins.length} ${pins.length === 1 ? "pin" : "pins"}`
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
      ...empty,
      title: `Port ${port.name}`,
      tags,
      netChips,
      desc,
    };
  }

  if (focus.kind === "port-group") {
    const group = (view.data.portGroups || [])[focus.index];
    if (!group) return empty;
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
    const netChips = [];
    const seenNets = new Set();
    for (const p of members) {
      if (
        p.net !== null &&
        p.net !== undefined &&
        view.data.nets[p.net] &&
        !seenNets.has(p.net)
      ) {
        seenNets.add(p.net);
        netChips.push({ name: view.data.nets[p.net].name, index: p.net });
      }
    }
    const tags = [
      "port group",
      `${members.length} ${members.length === 1 ? "port" : "ports"}`,
      totalPins > 0 ? `${totalPins} ${totalPins === 1 ? "pin" : "pins"}` : "",
      missingMembers.length > 0 ? `${missingMembers.length} missing pin` : "",
    ].filter(Boolean);
    const parts = [`Members: ${members.map((p) => p.name).join(", ")}.`];
    if (missingMembers.length > 0) {
      parts.push(
        `Pin geometry missing for ${missingMembers.map((p) => p.name).join(", ")}.`,
      );
    }
    return {
      ...empty,
      title: `Port group ${group.name}`,
      tags,
      netChips,
      desc: parts.join(" "),
    };
  }

  if (focus.kind === "statement") {
    const st = view.data.statements[focus.index];
    if (!st) return empty;
    const seenIcons = new Map();
    for (const ov of st.overlays || []) {
      if (!ov.label) continue;
      const spec = OVERLAY_ICON_SPEC[ov.label];
      if (!spec || seenIcons.has(spec.key)) continue;
      const tone =
        ov.k === "arrow" ? "nbr" : ov.tone === "warn" ? "stmt" : "sym";
      seenIcons.set(spec.key, { ...spec, tone });
    }
    const iconKey = [...seenIcons.values()].sort((a, b) => a.order - b.order);
    return {
      ...empty,
      title: st.title,
      tags: [st.badge, st.kind].filter(Boolean),
      loc: st.source || "",
      iconKey,
      desc: st.detail || "",
      why: st.why ? `why: ${st.why}` : "",
    };
  }

  if (focus.kind === "entity") {
    const ent = view.data.entities[focus.index];
    if (!ent) return empty;
    const tags = [ent.kind];
    if (ent.freedom) tags.push(ent.freedom);
    else if (ent.anchored === true) tags.push("anchored");
    else if (ent.anchored === false) tags.push("free");
    if (ent.net !== null && view.data.nets[ent.net]) {
      tags.push(`net: ${view.data.nets[ent.net].name}`);
    }
    const hasCols =
      (ent.heldBy && ent.heldBy.length > 0) ||
      (ent.leftOpen && ent.leftOpen.length > 0);
    if (hasCols) {
      const openItems = [...(ent.leftOpen || [])];
      if (view.modeT > 0.5 && ent.propNote) {
        openItems.push(ent.propNote);
      }
      return {
        ...empty,
        title: ent.title,
        tags: tags.filter(Boolean),
        loc: ent.source || "",
        cols: {
          heldBy: ent.heldBy.length > 0 ? ent.heldBy : ["No direct anchor."],
          leftOpen: openItems.length > 0 ? openItems : ["Fully anchored."],
        },
      };
    }
    return {
      ...empty,
      title: ent.title,
      tags: tags.filter(Boolean),
      loc: ent.source || "",
      desc: ent.detail || "",
    };
  }

  if (focus.kind === "set") {
    const u = view.data.unit || 1e-3;
    const deviceNames = (focus.deviceNames || []).length
      ? focus.deviceNames
      : (focus.devices || [])
          .map((di) => view.data.devices[di]?.name)
          .filter(Boolean);
    const netNames = (focus.netNames || []).length
      ? focus.netNames
      : (focus.nets || [])
          .map((ni) => view.data.nets[ni]?.name)
          .filter(Boolean);
    const layerName = focus.layerName || null;
    const cellNames = focus.cellNames || [];
    const boxes = focus.boxes || [];
    const points = focus.points || [];

    const briefList = (items) =>
      items.length <= 4
        ? items.join(", ")
        : `${items.slice(0, 3).join(", ")} +${items.length - 3}`;

    const titleParts = [];
    if (deviceNames.length > 0) {
      titleParts.push(briefList(deviceNames));
    }
    if (netNames.length > 0) {
      const netPart = `${netNames.length === 1 ? "net" : "nets"} ${briefList(netNames)}`;
      titleParts.push(layerName ? `${netPart} on ${layerName}` : netPart);
    } else if (
      layerName &&
      Array.isArray(focus.layers) &&
      focus.layers.length > 0
    ) {
      titleParts.push(`layer ${layerName}`);
    }
    if (titleParts.length === 0) {
      if (cellNames.length > 0) {
        titleParts.push(
          `${cellNames.length === 1 ? "cell" : "cells"} ${briefList(cellNames)}`,
        );
      } else if (boxes.length > 0 && points.length > 0) {
        titleParts.push(
          `${boxes.length} ${boxes.length === 1 ? "box" : "boxes"}, ${points.length} ${points.length === 1 ? "point" : "points"}`,
        );
      } else if (boxes.length > 0) {
        titleParts.push(
          boxes.length === 1 ? "Region" : `${boxes.length} regions`,
        );
      } else if (points.length === 1) {
        titleParts.push(
          `Point (${(points[0][0] * u).toFixed(2)}, ${(points[0][1] * u).toFixed(2)}) µm`,
        );
      } else if (points.length > 0) {
        titleParts.push(`${points.length} points`);
      } else {
        titleParts.push("Focus");
      }
    }

    const tags = [];
    if (deviceNames.length > 0) {
      tags.push(
        `${deviceNames.length} ${deviceNames.length === 1 ? "device" : "devices"}`,
      );
    }
    if (netNames.length > 0) {
      tags.push(`${netNames.length} ${netNames.length === 1 ? "net" : "nets"}`);
    }
    if (layerName) tags.push(`layer: ${layerName}`);
    if (cellNames.length > 0) tags.push(`cell: ${briefList(cellNames)}`);
    if (boxes.length > 0) {
      tags.push(`${boxes.length} ${boxes.length === 1 ? "box" : "boxes"}`);
    }
    if (points.length > 0) {
      tags.push(`${points.length} ${points.length === 1 ? "point" : "points"}`);
    }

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
      ...empty,
      title: titleParts.join(" · "),
      tags,
      desc: descParts.join(" "),
    };
  }

  if (focus.kind === "selection") {
    return buildSelectionInspectorModel(view, focus, empty);
  }

  return empty;
}

// Builds keyed layer entries (including `.lyp` group headers) for the Layers
// tab. Keys are prefixed by mode bucket (`m` vs `l`) so switching to or from
// Mask remounts swatches cleanly while checkbox toggles reuse existing DOM.
export function buildLayerEntries(view) {
  const modeKey = view.mode === "mask" ? "m" : "l";
  const groups = activeGroups(view);
  const layers = activeLayers(view);
  const entries = [];
  let prevGroup = null;
  layers.forEach((layer, index) => {
    if (
      layer.group !== null &&
      layer.group !== undefined &&
      layer.group !== prevGroup
    ) {
      const groupName = groups[layer.group];
      if (groupName) {
        entries.push({
          key: `${modeKey}:g:${layer.group}:${index}`,
          groupHeading: true,
          label: groupName,
          grouped: false,
          index: -1,
          layer: null,
          tipLabel: "",
          swatchKey: "",
        });
      }
    }
    prevGroup = layer.group;
    entries.push({
      key: `${modeKey}:r:${index}`,
      groupHeading: false,
      label: layer.name,
      grouped: layer.group !== null && layer.group !== undefined,
      index,
      layer,
      tipLabel: layer.empty ? `${layer.name} (empty in this view)` : layer.name,
      swatchKey: `${modeKey}:${index}`,
    });
  });
  return entries;
}

// Builds keyed items for the Ports tab in schematic declaration order (groups
// collapsible, ungrouped ports inline, declaration order invariant under
// layout mirroring).
function buildPortListItems(view, collapsedGroups) {
  const ports = view.data.ports || [];
  const groups = view.data.portGroups || [];
  const hasFinished = Boolean(view.data.hasMaskGeometry);
  const groupIdxByName = new Map();
  groups.forEach((g, idx) => groupIdxByName.set(g.name, idx));
  const items = [];
  const emittedGroups = new Set();

  const portSub = (port) => {
    const pins = Array.isArray(port.pins) ? port.pins : [];
    if (hasFinished && pins.length === 0) {
      return { subText: "missing pin", missing: true };
    }
    if (pins.length > 1) {
      return { subText: `${pins.length} pins`, missing: false };
    }
    return { subText: port.dir || "", missing: false };
  };

  for (let pi = 0; pi < ports.length; pi++) {
    const port = ports[pi];
    if (port.group && groupIdxByName.has(port.group)) {
      if (emittedGroups.has(port.group)) continue;
      emittedGroups.add(port.group);
      const gi = groupIdxByName.get(port.group);
      const group = groups[gi];
      const collapsed = Boolean(
        collapsedGroups &&
        Object.hasOwn(collapsedGroups, group.name) &&
        collapsedGroups[group.name],
      );
      const members = (group.ports || [])
        .map((mi) => ports[mi])
        .filter(Boolean);
      const missingCount = hasFinished
        ? members.filter((m) => !Array.isArray(m.pins) || m.pins.length === 0)
            .length
        : 0;
      const gSub = missingCount > 0 ? `${missingCount} missing` : "";
      items.push({
        key: `port-group:${gi}`,
        kind: "port-group",
        index: gi,
        listPos: items.length,
        isGroup: true,
        groupKey: group.name,
        collapsed,
        nested: false,
        depth: 0,
        missing: missingCount > 0,
        badge: String(members.length),
        mainText: group.name,
        subText: gSub,
        dotColor: "",
        accent: "acc-port-group",
        stmtBtn: false,
        title: `${group.name} (${members.length} ${members.length === 1 ? "port" : "ports"})`,
      });
      if (!collapsed) {
        for (const mi of group.ports || []) {
          const mp = ports[mi];
          if (!mp) continue;
          const net =
            mp.net !== null && mp.net !== undefined
              ? view.data.nets[mp.net]
              : null;
          const { subText, missing } = portSub(mp);
          items.push({
            key: `port:${mi}`,
            kind: "port",
            index: mi,
            listPos: items.length,
            isGroup: false,
            collapsed: false,
            nested: true,
            depth: 1,
            missing,
            badge: mp.role,
            mainText: mp.name,
            subText,
            dotColor: net?.color || "",
            accent: "",
            stmtBtn: false,
            title: subText ? `${mp.name} — ${subText}` : mp.name,
          });
        }
      }
    } else {
      const net =
        port.net !== null && port.net !== undefined
          ? view.data.nets[port.net]
          : null;
      const { subText, missing } = portSub(port);
      items.push({
        key: `port:${pi}`,
        kind: "port",
        index: pi,
        listPos: items.length,
        isGroup: false,
        collapsed: false,
        nested: false,
        depth: 0,
        missing,
        badge: port.role,
        mainText: port.name,
        subText,
        dotColor: net?.color || "",
        accent: "",
        stmtBtn: false,
        title: subText ? `${port.name} — ${subText}` : port.name,
      });
    }
  }
  return markTreeRows(items);
}

// Builds keyed sidebar items for Devices, Nets, Ports, or Statements tabs.
export function buildListItems(view, tab, collapsedGroups = null) {
  if (tab === "devices") {
    return view.data.devices.map((dev, index) => ({
      key: `device:${index}`,
      kind: "device",
      index,
      listPos: index,
      isGroup: false,
      collapsed: false,
      nested: false,
      missing: false,
      badge: dev.kind,
      mainText: dev.name,
      subText: dev.summary || "",
      dotColor: "",
      accent: accentClassForDevice(dev.kind),
      stmtBtn: false,
      title: dev.summary ? `${dev.name} — ${dev.summary}` : dev.name,
    }));
  }
  if (tab === "nets") {
    return view.data.nets.map((net, index) => {
      const subText = net.mate ? `↔ ${net.mate}` : net.dir || "";
      return {
        key: `net:${index}`,
        kind: "net",
        index,
        listPos: index,
        isGroup: false,
        collapsed: false,
        nested: false,
        missing: false,
        badge: net.role,
        mainText: net.name,
        subText,
        dotColor: net.color || "",
        accent: "",
        stmtBtn: false,
        title: subText ? `${net.name} — ${subText}` : net.name,
      };
    });
  }
  if (tab === "ports") {
    return useInterfacePortsList(view)
      ? buildInterfacePortListItems(view, collapsedGroups || {})
      : buildPortListItems(view, collapsedGroups || {});
  }
  if (tab === "interface") {
    return buildInterfaceTabItems(view, collapsedGroups || {});
  }
  if (tab === "statements") {
    return view.data.statements.map((st, index) => ({
      key: `statement:${index}`,
      kind: "statement",
      index,
      listPos: index,
      isGroup: false,
      collapsed: false,
      nested: false,
      missing: false,
      badge: st.badge || "",
      mainText: st.title,
      subText: st.source || "",
      dotColor: "",
      accent: accentClassForStatement(st.kind),
      stmtBtn: Boolean(st.badge),
      title: st.source ? `${st.title} — ${st.source}` : st.title,
    }));
  }
  return [];
}

function computeTipPosition(view, target) {
  if (!view.body || !target) return { left: 0, top: 0 };
  const bodyBox = view.body.getBoundingClientRect();
  const targetBox = target.getBoundingClientRect();
  const sidebarBox = view.sidebar
    ? view.sidebar.getBoundingClientRect()
    : targetBox;
  const tipW = view.swatchTip ? view.swatchTip.offsetWidth || 0 : 0;
  const bodyW = view.body.clientWidth || bodyBox.width || 0;
  const centerX = targetBox.left - bodyBox.left + targetBox.width * 0.5;
  const maxLeft = Math.max(4, bodyW - tipW - 4);
  const left = Math.round(Math.max(4, Math.min(maxLeft, centerX - tipW * 0.5)));
  const top = Math.round(
    Math.max(
      0,
      Math.max(targetBox.bottom, sidebarBox.bottom) - bodyBox.top + 3,
    ),
  );
  return { left, top };
}

const ALLOWED_HOST_OPTION_KEYS = new Set(["hideTitle", "slimInspector"]);

function isHoverPreview(view) {
  const focus = activeFocus(view);
  if (!focus) return false;
  return !sameFocus(view.pinned, focus);
}

function unlockInspector(view) {
  const el = view.inspector;
  if (el) {
    el.style.height = "";
    if (el.getAttribute("style") === "") el.removeAttribute("style");
    el.classList.remove("hover-locked");
  }
  view.inspectorLocked = false;
}

// Keeps a host-configured slim inspector at its resting height while the
// pointer merely previews hovered items (or keyboard-focused layers), so
// hover never resizes the canvas, then unlocks after Alpine restores idle or
// pinned content.
export function syncInspectorLock(view) {
  if (view.destroyed) return;
  const el = view.inspector;
  if (!el || !view.hostOptions || !view.hostOptions.slimInspector) {
    view.inspectorUnlockGen = (view.inspectorUnlockGen || 0) + 1;
    unlockInspector(view);
    return;
  }
  const wantLock = isHoverPreview(view);
  if (wantLock) {
    view.inspectorUnlockGen = (view.inspectorUnlockGen || 0) + 1;
    if (!view.inspectorLocked) {
      const h =
        typeof el.getBoundingClientRect === "function"
          ? el.getBoundingClientRect().height
          : 0;
      if (h > 0) el.style.height = `${h}px`;
      el.classList.add("hover-locked");
      view.inspectorLocked = true;
    }
    return;
  }
  if (!view.inspectorLocked) return;
  const gen = (view.inspectorUnlockGen || 0) + 1;
  view.inspectorUnlockGen = gen;
  const release = () => {
    if (
      view.destroyed ||
      view.inspectorUnlockGen !== gen ||
      isHoverPreview(view)
    ) {
      return;
    }
    unlockInspector(view);
  };
  if (view.chrome && typeof view.chrome.$nextTick === "function") {
    view.chrome.$nextTick(release);
  } else {
    release();
  }
}

// Applies host-page presentation options (`root._layoutView.configure(options)`).
//
// Contract:
// - `options` must be a plain object with optional boolean keys:
//   - `hideTitle`: hide `.title-badge` in the top toolbar (for host pages
//     whose own header already names the block and PDK).
//   - `slimInspector`: size `.inspector` to its content, two lines at least,
//     growing up to its cap when pinned with more, while locking its height
//     during hover previews so that a hover alone doesn't resize the canvas.
// - Strictly validates `options` before mutating state, throwing `TypeError`
//   on non-plain-object input (an array, a Map, a class's instance), unknown
//   keys, or non-boolean values, of a destroyed view too.
// - Omitted keys, and keys given as `undefined`, keep their current value
//   (both default `false`). Returns a fresh `{ hideTitle, slimInspector }`
//   snapshot.
export function applyHostOptions(view, options) {
  const current = view.hostOptions || {
    hideTitle: false,
    slimInspector: false,
  };
  // A plain object of any realm (a host's script may run in another one):
  // its prototype is null, or an `Object.prototype`, whose own is null.
  const proto =
    options !== null && typeof options === "object"
      ? Object.getPrototypeOf(options)
      : undefined;
  if (
    proto === undefined ||
    Object.prototype.toString.call(options) !== "[object Object]" ||
    (proto !== null && Object.getPrototypeOf(proto) !== null)
  ) {
    throw new TypeError("configure: options must be a plain object");
  }
  // Only the object's own enumerable keys are read, each validated: one
  // inherited or not enumerable isn't an option given.
  const given = {};
  for (const key of Object.keys(options)) {
    if (!ALLOWED_HOST_OPTION_KEYS.has(key)) {
      throw new TypeError(`configure: unknown key "${key}"`);
    }
    const val = options[key];
    if (val !== undefined && typeof val !== "boolean") {
      throw new TypeError(`configure: ${key} must be a boolean`);
    }
    if (val !== undefined) given[key] = val;
  }
  if (view.destroyed) return { ...current };
  const next = { ...current, ...given };
  view.hostOptions = next;
  if (view.root) {
    view.root.classList.toggle("hide-title", next.hideTitle);
    view.root.classList.toggle("slim-inspector", next.slimInspector);
  }
  syncBarFit(view);
  syncInspectorLock(view);
  syncChrome(view);
  resize(view);
  draw(view);
  return { ...next };
}

export function syncChrome(view) {
  const c = view.chrome;
  if (!c || view.destroyed) return;
  syncInspectorLock(view);
  c.mode = view.mode;
  c.modeT = view.modeT;
  c.activeTab = view.activeTab;
  c.compact = Boolean(view.root && view.root.classList.contains("compact"));
  c.mobile = Boolean(view.root && view.root.classList.contains("mobile"));
  c.panelOpen = Boolean(view.panelOpen);
  c.version += 1;
}

export function hideSwatchTip(view) {
  view.tipTarget = null;
  view.tipLayer = null;
  if (!view.chrome) return;
  if (view.chrome.tip.visible) {
    view.chrome.tip = {
      visible: false,
      name: "",
      tag: "",
      dimmed: false,
      left: 0,
      top: 0,
    };
  }
}

export function showSwatchTip(view, target, layer) {
  if (
    !view.chrome ||
    !view.body ||
    !view.root ||
    !view.root.classList.contains("compact")
  ) {
    hideSwatchTip(view);
    return;
  }
  view.tipTarget = target;
  view.tipLayer = layer;
  const tag = layer.empty ? "empty" : !layer.visible ? "hidden" : "";
  const pos = computeTipPosition(view, target);
  view.chrome.tip = {
    visible: true,
    name: layer.name,
    tag,
    dimmed: Boolean(layer.empty || !layer.visible),
    left: pos.left,
    top: pos.top,
  };
  if (typeof view.chrome.$nextTick === "function") {
    view.chrome.$nextTick(() => {
      if (view.destroyed || !view.chrome || view.tipTarget !== target) return;
      const refined = computeTipPosition(view, target);
      if (
        refined.left !== view.chrome.tip.left ||
        refined.top !== view.chrome.tip.top
      ) {
        view.chrome.tip = {
          ...view.chrome.tip,
          left: refined.left,
          top: refined.top,
        };
      }
    });
  }
}

function layoutProbeGroup(view) {
  const d = view.data;
  const fallback =
    d.hasLogical || d.devices.length > 0 || d.nets.length > 0
      ? d.title
        ? d.pdk
          ? `${d.title}@${d.pdk}`
          : d.title
        : ""
      : "";
  return probeGroupOf(view.root, fallback);
}

// Announces the pinned device ("part") or net ("net") — or clearance (null) —
// to sibling views in the same probe group via `ledare:select` on window.
export function announceSelection(view) {
  if (view.destroyed) return;
  const { pinned, data, root, window: win } = view;
  let kind = null;
  let name = null;
  if (pinned && pinned.kind === "device" && data.devices[pinned.index]) {
    kind = "part";
    name = data.devices[pinned.index].name;
  } else if (pinned && pinned.kind === "net" && data.nets[pinned.index]) {
    kind = "net";
    name = data.nets[pinned.index].name;
  } else if (pinned && pinned.kind === "port" && data.ports?.[pinned.index]) {
    const port = data.ports[pinned.index];
    if (port.net !== null && port.net !== undefined && data.nets[port.net]) {
      kind = "net";
      name = data.nets[port.net].name;
    }
  } else if (pinned && pinned.kind === "selection") {
    const res = resolveSelectionFocus(pinned, data);
    if (res.netIndices.length === 1 && data.nets[res.netIndices[0]]) {
      kind = "net";
      name = data.nets[res.netIndices[0]].name;
    } else if (
      res.deviceIndices.length === 1 &&
      data.devices[res.deviceIndices[0]]
    ) {
      kind = "part";
      name = data.devices[res.deviceIndices[0]].name;
    }
  }
  announceProbe(win, root, {
    kind,
    name,
    group: layoutProbeGroup(view),
  });
}

// Notifies the host page that a host-set (`kind === "set"`) focus ended via
// user interaction (Escape, Unpin, sidebar selection, etc.) rather than a
// host `focus(...)` call.
export function notifyHostFocusCleared(view) {
  if (
    view.destroyed ||
    !view.root ||
    typeof view.window.CustomEvent !== "function"
  ) {
    return;
  }
  view.root.dispatchEvent(
    new view.window.CustomEvent("ledare:focus", {
      detail: null,
      bubbles: true,
      composed: true,
    }),
  );
}

// Follows another view's `ledare:select` event within the same probe group
// when this layout carries that device or net.
export function followSelection(view, detail) {
  if (
    view.destroyed ||
    !matchesProbe(view.root, detail, layoutProbeGroup(view))
  )
    return;
  if (!detail.kind) {
    if (
      view.pinned &&
      (view.pinned.kind === "device" || view.pinned.kind === "net")
    ) {
      view.pinned = null;
      syncChrome(view);
      requestDraw(view);
    }
    return;
  }
  if (detail.kind === "part") {
    const index = view.data.devices.findIndex((d) => d.name === detail.name);
    if (index >= 0) {
      const wasSet = view.pinned?.kind === "set";
      view.hover = null;
      view.pinned = { kind: "device", index };
      syncChrome(view);
      if (wasSet) notifyHostFocusCleared(view);
      requestDraw(view);
    }
  } else if (detail.kind === "net") {
    const index = view.data.nets.findIndex((n) => n.name === detail.name);
    if (index >= 0) {
      const wasSet = view.pinned?.kind === "set";
      view.hover = null;
      view.pinned = { kind: "net", index };
      syncChrome(view);
      if (wasSet) notifyHostFocusCleared(view);
      requestDraw(view);
    }
  }
}

function tabForKind(kind, activeTab = null) {
  if (kind === "device") return "devices";
  if (kind === "net") return "nets";
  if (kind === "port" || kind === "port-group") return "ports";
  if (kind === "statement") return "statements";
  if (kind === "selection") {
    return activeTab === "ports" || activeTab === "interface"
      ? activeTab
      : "interface";
  }
  return null;
}

function matchesFocusVisible(el) {
  if (!el || typeof el.matches !== "function") return false;
  try {
    return el.matches(":focus-visible");
  } catch {
    return false;
  }
}

function focusWithoutScroll(el) {
  if (!el || typeof el.focus !== "function") return;
  try {
    el.focus({ preventScroll: true });
  } catch {
    el.focus();
  }
}

// Captures whether DOM focus currently sits inside `.inspector` (and whether
// it is keyboard-visible) before an unpin or net jump removes that button.
export function inspectorFocusState(view) {
  const active = view.sr ? view.sr.activeElement : null;
  const inInspector = Boolean(
    active && view.inspector && view.inspector.contains(active),
  );
  return {
    inInspector,
    focusVisible: inInspector && matchesFocusVisible(active),
  };
}

// Restores focus after a pinned inspector button unmounts so keyboard focus
// returns to the sidebar's roving item (or active tab / `.shell`) instead of
// dropping to `document.body`, while pointer clicks move focus to `.shell`
// without flashing a keyboard ring on the sidebar.
export function restoreFocusFromInspector(
  view,
  state,
  targetSelector = null,
  { defer = false } = {},
) {
  if (!state || !state.inInspector || view.destroyed) return;
  const run = () => {
    if (view.destroyed) return;
    if (!state.focusVisible) {
      focusWithoutScroll(view.shell);
      return;
    }
    const next =
      (targetSelector &&
        view.sidebar &&
        view.sidebar.querySelector(targetSelector)) ||
      (view.sidebar &&
        view.sidebar.querySelector(
          'ul.panel input[type="checkbox"][tabindex="0"]:not(:disabled), ul.panel button.row-btn[tabindex="0"]:not(:disabled)',
        )) ||
      (view.sidebar &&
        view.sidebar.querySelector('.tabs button.tab[tabindex="0"]')) ||
      view.shell;
    focusWithoutScroll(next);
  };
  if (defer && view.chrome && typeof view.chrome.$nextTick === "function") {
    view.chrome.$nextTick(run);
  } else {
    run();
  }
}

// Alpine component for `.chrome`. Every property is declared explicitly so a
// host page's enclosing `x-data` component never leaks into or shares state
// with this fragment.
export function chromeComponent(view) {
  const { data, root, window: win } = view;
  const maskOnly =
    !data.hasLogical &&
    !data.hasProp &&
    !data.hasInterface &&
    Boolean(data.mask);
  const interfaceOnly =
    data.hasInterface && !data.hasLogical && !data.hasProp && !data.mask;
  const hasInterfaceTab =
    Boolean(
      data.hasInterface ||
      (data.childBoundaries && data.childBoundaries.length > 0),
    ) && interfaceTabHasRows(view);
  const hasPortsTab = Boolean(
    (data.ports && data.ports.length > 0) ||
    (data.interface && (data.interface.ports || []).length > 0),
  );
  const hideLayersTab =
    interfaceOnly &&
    (Boolean(data.interface?.declarationOnly) ||
      !data.interface?.hasGeometry ||
      data.layers.every((l) => l.empty));
  const tabs = [
    { id: "layers", label: "Layers", hidden: hideLayersTab },
    {
      id: "devices",
      label: "Devices",
      hidden: (maskOnly || interfaceOnly) && data.devices.length === 0,
    },
    {
      id: "nets",
      label: "Nets",
      hidden: (maskOnly || interfaceOnly) && data.nets.length === 0,
    },
    {
      id: "ports",
      label: "Ports",
      hidden: !hasPortsTab,
    },
    {
      // `Iface`, as `Stmts`: six tabs share the strip of a narrow view. The
      // mode's own button says `Interface` in full.
      id: "interface",
      label: "Iface",
      hidden: !hasInterfaceTab,
    },
    {
      id: "statements",
      label: "Stmts",
      hidden: (maskOnly || interfaceOnly) && data.statements.length === 0,
    },
  ];
  // The view opens on a tab it shows.
  if (tabs.some((t) => t.id === view.activeTab && t.hidden)) {
    const shown = tabs.find((t) => !t.hidden);
    if (shown) view.activeTab = shown.id;
  }
  const cleanups = [];
  let cachedListRoving = { tab: null, saved: null, len: -1, index: -1 };
  let cachedLayerRoving = { layers: null, saved: null, index: -1 };

  const itemFocusObj = (item) => {
    if (!item || item.sectionHeading) return null;
    if (item.kind === "selection") {
      return { kind: "selection", sel: item.sel, id: item.id };
    }
    return { kind: item.kind, index: item.index };
  };

  // Whether `focus` is the row's own, or that of what the row stands for
  // too: a port's row that is its one site's row as well holds the site's.
  const itemHoldsFocus = (item, focus) =>
    sameFocus(focus, itemFocusObj(item)) ||
    Boolean(
      item &&
      focus &&
      focus.kind === "selection" &&
      item.kind === "selection" &&
      (item.altIds || []).includes(focus.id),
    );

  return {
    version: 0,
    mode: view.mode,
    modeT: view.modeT,
    activeTab: view.activeTab,
    collapsedPortGroups: {},
    focusedLayerByMode: { mask: null, nonmask: null },
    focusedItemByTab: {
      devices: 0,
      nets: 0,
      ports: 0,
      interface: 0,
      statements: 0,
    },
    compact: Boolean(root && root.classList.contains("compact")),
    // Narrower still: the tabs' contents are a drawer under the tabs, shut
    // until a tab opens it, so that the stage keeps the room.
    mobile: Boolean(root && root.classList.contains("mobile")),
    panelOpen: Boolean(view.panelOpen),
    tip: {
      visible: false,
      name: "",
      tag: "",
      dimmed: false,
      left: 0,
      top: 0,
    },
    tabs,

    init() {
      view.chrome = this;
      addListener(cleanups, win, "ledare:select", (event) =>
        followSelection(view, event.detail),
      );
    },

    destroy() {
      clearListeners(cleanups);
      if (view.chrome === this) view.chrome = null;
    },

    get insp() {
      void this.version;
      void this.mode;
      void this.modeT;
      return buildInspectorModel(view);
    },

    get layerEntries() {
      // Only rebuild the layer list when switching between Mask and
      // Logical/Proportional; visibility toggles update existing rows in place.
      const isMask = this.mode === "mask";
      void isMask;
      return buildLayerEntries(view);
    },

    get listItems() {
      void this.compact;
      return visibleListItems(view, this.activeTab, this.collapsedPortGroups);
    },

    // Whether the tabs' contents are shown: always, but in the drawer of a
    // narrow view while it is shut.
    get panelShown() {
      return !this.mobile || this.panelOpen;
    },

    tabActive(id) {
      return this.activeTab === id && this.panelShown;
    },

    // A tab shows its contents; in the drawer of a narrow view, the tab that
    // is already open shuts it.
    onTabClick(id) {
      if (view.destroyed || !id) return;
      if (!this.mobile) {
        this.setTab(id);
        return;
      }
      const shut = this.panelOpen && this.activeTab === id;
      view.panelOpen = !shut;
      this.panelOpen = !shut;
      if (shut) {
        hideSwatchTip(view);
        if (isSidebarHover(view.hover)) {
          view.hover = null;
          requestDraw(view);
        }
        syncInspectorLock(view);
        this.version += 1;
      } else {
        this.setTab(id);
      }
    },

    togglePortGroup(name) {
      if (view.destroyed || !name) return;
      const was =
        Object.hasOwn(this.collapsedPortGroups, name) &&
        Boolean(this.collapsedPortGroups[name]);
      this.collapsedPortGroups = {
        ...this.collapsedPortGroups,
        [name]: !was,
      };
      this.version += 1;
    },

    isLayerVisible(index) {
      void this.version;
      const layer = activeLayers(view)[index];
      return Boolean(layer && layer.visible);
    },

    isPinned(kind, index) {
      void this.version;
      return Boolean(
        view.pinned && view.pinned.kind === kind && view.pinned.index === index,
      );
    },

    isPinnedItem(item) {
      void this.version;
      return itemHoldsFocus(item, view.pinned);
    },

    rowBtnClass(item) {
      const cls = [];
      if (item.accent) cls.push(item.accent);
      if (item.stmtBtn) cls.push("stmt-btn");
      if (this.isPinnedItem(item)) cls.push("pinned");
      return cls.join(" ");
    },

    mountSwatch(el, swatchKey, layer) {
      if (!el || !layer || el._swatchKey === swatchKey) return;
      el._swatchKey = swatchKey;
      el.textContent = "";
      el.append(G.swatchSvg(el.ownerDocument, layer, activeStipples(view), BG));
    },

    mountIconKey(el, item) {
      if (!el || !item) return;
      const doc = el.ownerDocument;
      el.textContent = "";
      el.append(
        overlayIconSvg(doc, item.key, item.tone),
        doc.createTextNode(item.label),
      );
    },

    mountFormatted(el, text) {
      if (!el) return;
      el.textContent = "";
      if (text) appendFormatted(el.ownerDocument, el, text);
    },

    tabSelected(id) {
      return String(this.tabActive(id));
    },

    tabTabIndex(id) {
      return this.activeTab === id ? 0 : -1;
    },

    activeLayerFocusIndex() {
      const layers = activeLayers(view);
      const bucket = this.mode === "mask" ? "mask" : "nonmask";
      const saved = this.focusedLayerByMode[bucket];
      if (
        cachedLayerRoving.layers === layers &&
        cachedLayerRoving.saved === saved
      ) {
        return cachedLayerRoving.index;
      }
      let index;
      if (
        Number.isInteger(saved) &&
        saved >= 0 &&
        saved < layers.length &&
        layers[saved] &&
        !layers[saved].empty
      ) {
        index = saved;
      } else {
        index = layers.findIndex((layer) => layer && !layer.empty);
      }
      cachedLayerRoving = { layers, saved, index };
      return index;
    },

    layerTabIndex(entry) {
      if (!entry || entry.groupHeading || !entry.layer || entry.layer.empty) {
        return -1;
      }
      return entry.index === this.activeLayerFocusIndex() ? 0 : -1;
    },

    activeListFocusIndex(tab = this.activeTab) {
      const len = listCount(view, tab, this.collapsedPortGroups);
      const saved = this.focusedItemByTab[tab];
      if (
        cachedListRoving.tab === tab &&
        cachedListRoving.saved === saved &&
        cachedListRoving.len === len
      ) {
        return cachedListRoving.index;
      }
      const index =
        len === 0
          ? -1
          : Number.isInteger(saved) && saved >= 0 && saved < len
            ? saved
            : 0;
      cachedListRoving = { tab, saved, len, index };
      return index;
    },

    itemTabIndex(item) {
      if (!item || item.sectionHeading) return -1;
      const pos = item.listPos !== undefined ? item.listPos : item.index;
      return pos === this.activeListFocusIndex(this.activeTab) ? 0 : -1;
    },

    itemPressed(item) {
      return String(
        Boolean(item && !item.sectionHeading && this.isPinnedItem(item)),
      );
    },

    onItemFocus(item) {
      if (view.destroyed || !item || item.sectionHeading) return;
      const tab = tabForKind(item.kind, this.activeTab);
      const pos = item.listPos !== undefined ? item.listPos : item.index;
      if (tab && this.focusedItemByTab[tab] !== pos) {
        this.focusedItemByTab[tab] = pos;
      }
    },

    onTabsKey(event) {
      if (view.destroyed || event.altKey || event.ctrlKey || event.metaKey) {
        return;
      }
      const key = event.key;
      if (
        key !== "ArrowRight" &&
        key !== "ArrowLeft" &&
        key !== "Home" &&
        key !== "End"
      ) {
        return;
      }
      const visible = this.tabs.filter((t) => !t.hidden);
      if (visible.length === 0) return;
      const cur = Math.max(
        0,
        visible.findIndex((t) => t.id === this.activeTab),
      );
      let nextIdx = cur;
      if (key === "ArrowRight") nextIdx = (cur + 1) % visible.length;
      else if (key === "ArrowLeft")
        nextIdx = (cur - 1 + visible.length) % visible.length;
      else if (key === "Home") nextIdx = 0;
      else if (key === "End") nextIdx = visible.length - 1;
      const nextTab = visible[nextIdx];
      if (!nextTab) return;
      event.preventDefault();
      event.stopPropagation();
      this.setTab(nextTab.id);
      const btn =
        view.sidebar &&
        view.sidebar.querySelector(
          `.tabs button.tab[data-tab="${nextTab.id}"]`,
        );
      focusWithoutScroll(btn);
    },

    onPanelKey(event) {
      if (view.destroyed || event.altKey || event.ctrlKey || event.metaKey) {
        return;
      }
      const key = event.key;
      if (
        key !== "ArrowDown" &&
        key !== "ArrowUp" &&
        key !== "ArrowRight" &&
        key !== "ArrowLeft" &&
        key !== "Home" &&
        key !== "End"
      ) {
        return;
      }
      const panel = view.sidebar && view.sidebar.querySelector("ul.panel");
      if (!panel) return;
      const isLayers = this.activeTab === "layers";
      const controls = Array.from(
        panel.querySelectorAll(
          isLayers
            ? 'input[type="checkbox"]:not(:disabled)'
            : "button.row-btn:not(:disabled)",
        ),
      );
      if (controls.length === 0) return;
      const active =
        (view.sr && view.sr.activeElement) ||
        (panel.ownerDocument && panel.ownerDocument.activeElement);
      let cur = controls.indexOf(active);
      if (cur < 0) {
        cur = Math.max(
          0,
          controls.findIndex((c) => c.tabIndex === 0),
        );
      }
      // On collapsible group rows (Ports or Interface child boundaries), Left
      // collapses an expanded group and Right expands a collapsed group while
      // keeping the list as one roving Tab stop.
      if (active && (key === "ArrowLeft" || key === "ArrowRight")) {
        const li =
          typeof active.closest === "function" ? active.closest("li") : null;
        const toggle = li ? li.querySelector("button.pg-toggle") : null;
        const gKey = toggle ? toggle.dataset.toggleGroup : null;
        if (gKey) {
          const isCollapsed = toggle.getAttribute("aria-expanded") === "false";
          if (
            (key === "ArrowLeft" && !isCollapsed) ||
            (key === "ArrowRight" && isCollapsed)
          ) {
            event.preventDefault();
            event.stopPropagation();
            this.togglePortGroup(gKey);
            return;
          }
        }
      }
      let nextIdx = cur;
      if (key === "ArrowDown" || key === "ArrowRight") {
        nextIdx = Math.min(controls.length - 1, cur + 1);
      } else if (key === "ArrowUp" || key === "ArrowLeft") {
        nextIdx = Math.max(0, cur - 1);
      } else if (key === "Home") {
        nextIdx = 0;
      } else if (key === "End") {
        nextIdx = controls.length - 1;
      }
      const target = controls[nextIdx];
      if (!target) return;
      event.preventDefault();
      event.stopPropagation();
      if (isLayers) {
        const idx = Number(target.dataset.layerIndex);
        if (Number.isInteger(idx)) {
          this.focusedLayerByMode[this.mode === "mask" ? "mask" : "nonmask"] =
            idx;
        }
      } else {
        const tab = tabForKind(target.dataset.kind, this.activeTab);
        if (tab) this.focusedItemByTab[tab] = nextIdx;
      }
      focusWithoutScroll(target);
      const scrollEl =
        (isLayers &&
          typeof target.closest === "function" &&
          target.closest(".layer-row")) ||
        target;
      if (scrollEl && typeof scrollEl.scrollIntoView === "function") {
        scrollEl.scrollIntoView({ block: "nearest", inline: "nearest" });
      }
    },

    setTab(next) {
      if (view.destroyed || !next) return;
      view.activeTab = next;
      this.activeTab = next;
      hideSwatchTip(view);
      let focusChanged = false;
      if (isSidebarHover(view.hover)) {
        view.hover = null;
        focusChanged = true;
      }
      if (next !== "layers" && view.focusedLayer !== null) {
        view.focusedLayer = null;
        focusChanged = true;
      }
      syncInspectorLock(view);
      this.version += 1;
      if (focusChanged) requestDraw(view);
    },

    hideTip() {
      hideSwatchTip(view);
    },

    onPanelLeave() {
      if (view.destroyed) return;
      hideSwatchTip(view);
      if (isSidebarHover(view.hover)) {
        view.hover = null;
        syncInspectorLock(view);
        this.version += 1;
        requestDraw(view);
      }
    },

    onLayerChange(event, labelEl, index) {
      if (view.destroyed) return;
      const layer = activeLayers(view)[index];
      if (!layer) return;
      const box = event.target;
      if (layer.empty) {
        box.checked = false;
        return;
      }
      layer.visible = box.checked;
      syncInspectorLock(view);
      this.version += 1;
      if (view.tipTarget === labelEl) showSwatchTip(view, labelEl, layer);
      requestDraw(view);
    },

    onLayerFocus(box, labelEl, index) {
      if (view.destroyed) return;
      const layer = activeLayers(view)[index];
      if (!layer) return;
      const bucket = this.mode === "mask" ? "mask" : "nonmask";
      if (this.focusedLayerByMode[bucket] !== index) {
        this.focusedLayerByMode[bucket] = index;
      }
      if (matchesFocusVisible(box)) {
        view.focusedLayer = index;
        showSwatchTip(view, labelEl, layer);
        syncInspectorLock(view);
        this.version += 1;
        requestDraw(view);
      }
    },

    onLayerBlur(labelEl, index) {
      if (view.destroyed) return;
      if (view.tipTarget === labelEl) hideSwatchTip(view);
      if (view.focusedLayer === index) {
        view.focusedLayer = null;
        syncInspectorLock(view);
        this.version += 1;
        requestDraw(view);
      }
    },

    onLayerClick(event, labelEl) {
      if (view.destroyed) return;
      if (event.detail > 0) {
        const box = labelEl && labelEl.querySelector("input");
        if (box) box.blur();
        const doc = labelEl.ownerDocument;
        const focused = view.sr.activeElement || doc.activeElement;
        if (view.sidebar && focused && view.sidebar.contains(focused)) {
          focused.blur();
        }
      }
    },

    onLayerEnter(labelEl, index) {
      if (view.destroyed) return;
      const layer = activeLayers(view)[index];
      if (!layer) return;
      view.hover = { kind: "layer", index };
      showSwatchTip(view, labelEl, layer);
      syncInspectorLock(view);
      this.version += 1;
      requestDraw(view);
    },

    onLayerLeave(labelEl, index) {
      if (view.destroyed) return;
      if (view.tipTarget === labelEl) hideSwatchTip(view);
      if (
        view.hover &&
        view.hover.kind === "layer" &&
        view.hover.index === index
      ) {
        view.hover = null;
        syncInspectorLock(view);
        this.version += 1;
        requestDraw(view);
      }
    },

    onItemEnter(item) {
      if (view.destroyed) return;
      const focusObj = itemFocusObj(item);
      if (!focusObj) return;
      view.hover = focusObj;
      syncInspectorLock(view);
      this.version += 1;
      requestDraw(view);
    },

    onItemLeave(item) {
      if (view.destroyed) return;
      const focusObj = itemFocusObj(item);
      if (focusObj && sameFocus(view.hover, focusObj)) {
        view.hover = null;
        syncInspectorLock(view);
        this.version += 1;
        requestDraw(view);
      }
    },

    onItemClick(item) {
      if (view.destroyed) return;
      const focusObj = itemFocusObj(item);
      if (!focusObj) return;
      const tab = tabForKind(item.kind, this.activeTab);
      const pos = item.listPos !== undefined ? item.listPos : item.index;
      if (tab) this.focusedItemByTab[tab] = pos;
      const wasSet = view.pinned?.kind === "set";
      if (itemHoldsFocus(item, view.pinned)) {
        view.pinned = null;
      } else {
        view.pinned = focusObj;
        showPinnedFocus(view, focusObj);
      }
      syncInspectorLock(view);
      this.version += 1;
      if (wasSet) notifyHostFocusCleared(view);
      announceSelection(view);
      requestDraw(view);
    },

    jumpNet(netIndex) {
      if (view.destroyed) return;
      const focusState = inspectorFocusState(view);
      const wasSet = view.pinned?.kind === "set";
      view.hover = null;
      view.pinned = { kind: "net", index: netIndex };
      view.activeTab = "nets";
      this.activeTab = "nets";
      this.focusedItemByTab.nets = netIndex;
      hideSwatchTip(view);
      showPinnedFocus(view, view.pinned);
      syncInspectorLock(view);
      this.version += 1;
      restoreFocusFromInspector(
        view,
        focusState,
        `button.row-btn[data-kind="net"][data-index="${netIndex}"]`,
        { defer: true },
      );
      if (wasSet) notifyHostFocusCleared(view);
      announceSelection(view);
      requestDraw(view);
    },

    unpin() {
      if (view.destroyed) return;
      const focusState = inspectorFocusState(view);
      const wasSet = view.pinned?.kind === "set";
      view.pinned = null;
      syncInspectorLock(view);
      this.version += 1;
      restoreFocusFromInspector(view, focusState);
      if (wasSet) {
        notifyHostFocusCleared(view);
      } else {
        announceSelection(view);
      }
      requestDraw(view);
    },
  };
}

// Keeps the toolbar to one row. The title, at the bar's end, names the layout
// and its PDK, which the inspector names too: where it would not fit beside
// the mode and zoom controls and would wrap onto a row of its own, it is
// hidden (`.title-overflow`). Where the pointer's coordinates before it would
// not fit either, they are hidden with it (`.meta-overflow`), and the stage
// has the row.
export function syncBarFit(view) {
  const { bar, root } = view;
  if (!bar || !root) return;
  // Measured with both shown: what they take is asked of them as they are.
  root.classList.remove("title-overflow", "meta-overflow");
  const room = bar.clientWidth;
  if (!(room > 0)) return;
  const meta = bar.querySelector(":scope > .meta");
  if (!meta) return;
  const gapOf = (el, fallback) => {
    const gap = parseFloat(view.window.getComputedStyle(el).columnGap);
    return Number.isFinite(gap) ? gap : fallback;
  };
  const natural = (el) =>
    el ? Math.max(el.offsetWidth || 0, el.scrollWidth || 0) : 0;
  let controls = 0;
  for (const child of bar.children) {
    if (child === meta) continue;
    const w = child.offsetWidth || 0;
    if (w > 0) controls += w + gapOf(bar, 8);
  }
  const coords = natural(view.readout);
  const title = natural(view.titleBadge);
  const withTitle =
    controls +
    coords +
    (title > 0 ? title + (coords > 0 ? gapOf(meta, 10) : 0) : 0);
  if (withTitle <= room + 0.5) return;
  if (title > 0 && coords > 0 && controls + coords <= room + 0.5) {
    root.classList.add("title-overflow");
  } else {
    root.classList.add("meta-overflow");
  }
}

// Fits the canvas to its element. Returns whether the canvas's bitmap was
// laid out anew, which clears it: the caller then draws at once.
export function resize(view) {
  syncBarFit(view);
  if (view.root) {
    const rootW = view.root.clientWidth;
    const isCompact = rootW > 0 && rootW < COMPACT_WIDTH;
    view.root.classList.toggle("compact", isCompact);
    // A view without tabs has no tab to open a drawer with: its strip stays.
    view.root.classList.toggle(
      "mobile",
      rootW > 0 &&
        rootW < MOBILE_WIDTH &&
        !view.root.classList.contains("no-tabs"),
    );
    syncChrome(view);
    if (!isCompact) {
      hideSwatchTip(view);
    } else if (view.tipTarget && view.tipLayer) {
      showSwatchTip(view, view.tipTarget, view.tipLayer);
    }
  }
  const { canvas } = view;
  const ratio = view.window.devicePixelRatio || 1;
  const width = Math.max(1, Math.round(canvas.clientWidth * ratio));
  const height = Math.max(1, Math.round(canvas.clientHeight * ratio));
  const hasSize = canvas.clientWidth > 0 && canvas.clientHeight > 0;
  if (
    canvas.width === width &&
    canvas.height === height &&
    view.ratio === ratio
  ) {
    if (view.pendingReveal && hasSize) {
      const box = view.pendingReveal;
      view.pendingReveal = null;
      reveal(view, box);
    }
    return false;
  }
  const centre = [
    (canvas.width / 2 - view.x) / view.scale,
    (canvas.height / 2 - view.y) / view.scale,
  ];
  const ratioScale = ratio / view.ratio;
  const scale = view.scale * ratioScale;
  canvas.width = width;
  canvas.height = height;
  view.ratio = ratio;
  if (view.pendingReveal && hasSize) {
    const box = view.pendingReveal;
    view.pendingReveal = null;
    reveal(view, box);
  } else if (view.fitted) {
    applyFit(view);
  } else {
    const fitted = fitMetrics(view);
    view.fitScale = fitted.scale;
    view.stippleX *= ratioScale;
    view.stippleY *= ratioScale;
    if (scale <= fitted.scale * 1.001) {
      applyFit(view);
    } else {
      view.scale = Math.min(maxScaleFor(view), scale);
      [view.x, view.y] = clamp(
        view,
        width / 2 - centre[0] * view.scale,
        height / 2 - centre[1] * view.scale,
      );
      syncAnimCam(view);
      syncScroller(view);
      syncControls(view);
      refreshReadout(view);
    }
  }
  return true;
}

// Copies the canvas into a transition picture's own canvas.
function copyCanvasToOverlay(view, picture) {
  const { canvas } = view;
  if (!picture.canvas) {
    picture.canvas = canvas.ownerDocument.createElement("canvas");
  }
  const target = picture.canvas;
  if (target.width !== canvas.width) target.width = canvas.width;
  if (target.height !== canvas.height) target.height = canvas.height;
  target
    .getContext("2d")
    .putImageData(
      view.context.getImageData(0, 0, canvas.width, canvas.height),
      0,
      0,
    );
}

// Draws the snapshot scene that a morph arrives in as it will stand when the
// morph ends, and keeps it as the picture that dissolves in over the morph's
// last frames: the last of them then equals the scene drawn at rest. The
// canvas is drawn over again by the frame that follows.
function renderArrivalOverlay(view) {
  const overlay = view.morphOverlay;
  const picture = overlay && overlay.pictures.find((p) => p.kind === "in");
  if (!picture) return;
  if (morphOverlayAlpha("in", overlay.progress) <= 0) return;
  const { canvas } = view;
  const cam = view.animCam;
  const fitted = !cam || cam.fitted;
  const camKey = fitted ? "fit" : `${cam.zoomRatio} ${cam.u} ${cam.v}`;
  if (
    picture.cam === camKey &&
    picture.canvas &&
    picture.canvas.width === canvas.width &&
    picture.canvas.height === canvas.height
  ) {
    return;
  }
  picture.cam = camKey;
  const end = cameraAt(view, cam, 1);
  const saved = {
    animating: view.animating,
    stippleX: view.stippleX,
    stippleY: view.stippleY,
    hitTargets: view.hitTargets,
  };
  // The scene at rest, with none of the transition's pictures over it.
  view.animating = false;
  view.morphOverlay = null;
  if (fitted) {
    view.stippleX = end.x;
    view.stippleY = end.y;
  }
  try {
    withCamera(view, { modeT: 1, ...end }, () => draw(view));
    copyCanvasToOverlay(view, picture);
  } finally {
    view.animating = saved.animating;
    view.morphOverlay = overlay;
    view.stippleX = saved.stippleX;
    view.stippleY = saved.stippleY;
    view.hitTargets = saved.hitTargets;
  }
}

// Whether the reader asks for less motion. A host that cannot say does not.
function motionReduced(view) {
  const win = view.window;
  return (
    typeof win.matchMedia === "function" &&
    Boolean(win.matchMedia("(prefers-reduced-motion: reduce)")?.matches)
  );
}

// Stops the transition that runs, if one does: its frames and its pictures.
function stopTransition(view) {
  view.animGen += 1;
  if (
    view.animRafId !== null &&
    typeof view.window.cancelAnimationFrame === "function"
  ) {
    view.window.cancelAnimationFrame(view.animRafId);
  }
  view.animRafId = null;
  view.animStart = null;
  view.animating = false;
  view.animCam = null;
  view.morphOverlay = null;
}

// How a switch from the view's mode to `mode` is shown:
//
// - `"dissolve"`: both modes stand in the physical frame and the view is at
//   rest in it. The camera stays, and the picture of what the view left
//   dissolves out over the scene it arrives in.
// - `"morph"`: one of the modes is Logical. The routing scene, which the
//   view holds in both frames, is drawn between its two ends. A snapshot
//   scene's picture dissolves out of the first frames or into the last.
// - `"cut"`: at once. Where the caller or the reader asks for no motion,
//   where the host runs no frames, where one of the modes is an Interface
//   in a frame of its own, and where the view has no routing scene in both
//   frames to morph through.
export function modeTransition(view, mode, instant) {
  const prevMode = view.mode;
  const prevFrame = modeFrame(view, prevMode);
  const nextFrame = modeFrame(view, mode);
  const sameFrame =
    prevFrame === "physical" &&
    nextFrame === "physical" &&
    Math.abs(view.modeT - 1) < 1e-4;
  const still =
    Boolean(instant) ||
    prevMode === mode ||
    !view.window.requestAnimationFrame ||
    motionReduced(view);
  if (sameFrame) return { sameFrame, kind: still ? "cut" : "dissolve" };
  const ownFrame = prevFrame === "own" || nextFrame === "own";
  const canMorph = Boolean(view.data.hasLogical && view.data.hasProp);
  const atEnd = Math.abs(view.modeT - modeRestT(mode)) < 1e-4;
  return {
    sameFrame,
    ownFrame,
    kind: still || ownFrame || !canMorph || atEnd ? "cut" : "morph",
  };
}

export function setMode(view, mode, instant) {
  if (view.destroyed || !modeAvailable(view, mode)) return;
  const prevMode = view.mode;
  const nextTargetT = modeRestT(mode);
  if (
    prevMode === mode &&
    (view.animating
      ? view.targetT === nextTargetT && !instant
      : Math.abs(view.modeT - nextTargetT) < 1e-4)
  ) {
    // The mode it is in already. A dissolve into it that still runs ends
    // here where the caller asks for the mode at once.
    if (instant && view.morphOverlay) {
      stopTransition(view);
      draw(view);
    }
    return;
  }
  const cam = captureCamera(view);
  const transition = modeTransition(view, mode, instant);
  // What the canvas shows now, where that is more than the routing scene
  // alone: a snapshot scene, or a transition's pictures over the scene, as
  // when a switch interrupts another. It dissolves out of the transition.
  let departure = null;
  if (
    transition.kind === "dissolve" ||
    (transition.kind === "morph" &&
      (showsSnapshotScene(view) || morphOverlayVisible(view)))
  ) {
    departure = {
      kind: transition.kind === "dissolve" ? "cross" : "out",
      canvas: null,
      cam: null,
    };
    copyCanvasToOverlay(view, departure);
  }
  stopTransition(view);
  const gen = view.animGen;
  view.mode = mode;
  if (view.root) {
    view.root.classList.toggle("mode-interface", mode === "interface");
  }
  if (view.btnInterface) {
    view.btnInterface.classList.toggle("active", mode === "interface");
  }
  if (view.btnLogical) {
    view.btnLogical.classList.toggle("active", mode === "logical");
  }
  if (view.btnProp) {
    view.btnProp.classList.toggle("active", mode === "prop");
  }
  if (view.btnMask) {
    view.btnMask.classList.toggle("active", mode === "mask");
  }
  // A snapshot scene has targets of its own, and Mask layers of its own.
  if (prevMode !== mode && (isSnapshotMode(prevMode) || isSnapshotMode(mode))) {
    hideSwatchTip(view);
    view.hover = null;
    view.focusedLayer = null;
    if (view.pinned && view.pinned.kind === "layer") view.pinned = null;
  }

  const preservePhysicalCamera = () => {
    view.carryBounds = null;
    const fitted = fitMetrics(view);
    view.fitScale = fitted.scale;
    const oldScale = view.scale;
    const centerX = (view.canvas.width / 2 - view.x) / oldScale;
    const centerY = (view.y - view.canvas.height / 2) / oldScale;
    const newScale = Math.max(
      fitted.scale,
      Math.min(maxScaleFor(view), oldScale),
    );
    view.scale = newScale;
    const rawX =
      Math.abs(newScale - oldScale) > 1e-9
        ? view.canvas.width / 2 - centerX * newScale
        : view.x;
    const rawY =
      Math.abs(newScale - oldScale) > 1e-9
        ? view.canvas.height / 2 + centerY * newScale
        : view.y;
    const native = panBounds(view);
    if (
      rawX < native.minX - 0.5 ||
      rawX > native.maxX + 0.5 ||
      rawY < native.minY - 0.5 ||
      rawY > native.maxY + 0.5
    ) {
      view.carryBounds = {
        minX: Math.min(native.minX, rawX),
        maxX: Math.max(native.maxX, rawX),
        minY: Math.min(native.minY, rawY),
        maxY: Math.max(native.maxY, rawY),
      };
    }
    [view.x, view.y] = clamp(view, rawX, rawY);
    syncScroller(view);
    syncControls(view);
    refreshReadout(view);
  };

  const activeBefore = view.sr ? view.sr.activeElement : null;
  const panelBefore = view.sidebar
    ? view.sidebar.querySelector("ul.panel")
    : null;
  const inPanelBefore = Boolean(
    activeBefore && panelBefore && panelBefore.contains(activeBefore),
  );
  const inspFocusBefore = inspectorFocusState(view);

  const syncAndPreserveFocus = () => {
    syncChrome(view);
    if (!inPanelBefore && !inspFocusBefore.inInspector) return;
    const restore = () => {
      if (view.destroyed) return;
      if (inPanelBefore) {
        const cur = view.sr ? view.sr.activeElement : null;
        const panelNow = view.sidebar
          ? view.sidebar.querySelector("ul.panel")
          : null;
        if (
          cur &&
          panelNow &&
          panelNow.contains(cur) &&
          cur.isConnected &&
          !cur.disabled
        ) {
          return;
        }
        const next =
          (view.sidebar &&
            view.sidebar.querySelector(
              'ul.panel input[type="checkbox"][tabindex="0"]:not(:disabled), ul.panel button.row-btn[tabindex="0"]:not(:disabled)',
            )) ||
          (view.sidebar &&
            view.sidebar.querySelector('.tabs button.tab[tabindex="0"]')) ||
          view.shell;
        focusWithoutScroll(next);
      } else if (
        inspFocusBefore.inInspector &&
        (!activeBefore || !activeBefore.isConnected || activeBefore.disabled)
      ) {
        restoreFocusFromInspector(view, inspFocusBefore);
      }
    };
    // Alpine's `x-for` flushes via `queueMicrotask` while pausing its
    // MutationObserver, so `$nextTick` falls back to `setTimeout(0)`. Queue a
    // microtask after `syncChrome` so focus restores right after `x-for`
    // reconciles (before the next paint), with `$nextTick` as a fallback.
    restore();
    Promise.resolve().then(restore);
    if (view.chrome && typeof view.chrome.$nextTick === "function") {
      view.chrome.$nextTick(restore);
    }
  };

  // Runs a transition's frames over `durationMs`: `frame(u)` at each time
  // `u` in `[0, 1)`, then `end()`. A later switch of mode stops it.
  const run = (durationMs, frame, end) => {
    const step = (now) => {
      if (gen !== view.animGen) return;
      view.animRafId = null;
      if (view.destroyed || !view.root.isConnected) {
        if (view.destroy) view.destroy();
        return;
      }
      if (view.animStart === null) view.animStart = now;
      const u = Math.min(1, (now - view.animStart) / durationMs);
      if (u < 1) {
        frame(u);
        view.animRafId = view.window.requestAnimationFrame(step);
      } else {
        view.animStart = null;
        end();
      }
    };
    view.animRafId = view.window.requestAnimationFrame(step);
  };

  syncDeclarationBanner(view);

  if (transition.kind !== "morph") {
    // The mode at rest, at once: its own end of the morph, with the camera
    // of the frame it stands in.
    view.animStart = null;
    view.modeT = nextTargetT;
    view.targetT = nextTargetT;
    if (transition.sameFrame) {
      // Among Mask, Interface and Proportional: the same frame, so the same
      // scale and position, as they stand.
      if (cam.fitted) applyFit(view);
      else preservePhysicalCamera();
    } else if (transition.ownFrame) {
      // An Interface that frames itself alone has no frame to carry a
      // camera into or out of.
      applyFit(view);
    } else {
      applyCamera(view, cam);
    }
    if (departure) {
      departure.cam = overlayCameraKey(view);
      view.morphOverlay = { progress: 0, pictures: [departure] };
    }
    syncAndPreserveFocus();
    draw(view);
    finishPendingReveal(view);
    if (departure) {
      const overlay = view.morphOverlay;
      run(
        DISSOLVE_MS,
        (u) => {
          overlay.progress = u;
          draw(view);
        },
        () => {
          view.morphOverlay = null;
          draw(view);
        },
      );
    }
    return;
  }

  view.targetT = nextTargetT;
  syncAndPreserveFocus();
  view.animFrom = visualFromModeT(view, view.modeT);
  view.animStart = null;
  view.animating = true;
  view.animCam = cam;
  const pictures = departure ? [departure] : [];
  if (isSnapshotMode(mode))
    pictures.push({ kind: "in", canvas: null, cam: null });
  const overlay = pictures.length > 0 ? { progress: 0, pictures } : null;
  view.morphOverlay = overlay;
  run(
    ANIM_MS,
    (u) => {
      const w = lerp(view.animFrom, view.targetT, easeInOutCubic(u));
      view.modeT = modeTFromVisual(view, w);
      if (overlay) overlay.progress = u;
      applyCamera(view, view.animCam);
      renderArrivalOverlay(view);
      draw(view);
    },
    () => {
      // The last frame is the mode at rest, drawn as any later frame is.
      const frameCam = view.animCam;
      view.modeT = view.targetT;
      view.animating = false;
      view.animCam = null;
      view.morphOverlay = null;
      applyCamera(view, frameCam);
      syncChrome(view);
      refreshReadout(view);
      draw(view);
      finishPendingReveal(view);
    },
  );
}

// Brings the selection that a mode switch was made for into view once the
// view has arrived in the mode, where its place is known.
function finishPendingReveal(view) {
  const target = view.pendingSelectionReveal;
  if (!target) return;
  view.pendingSelectionReveal = null;
  if (view.destroyed || !sameFocus(view.pinned, target)) return;
  if (revealSelectionIfOffscreen(view, target)) draw(view);
}

export function devicePoint(view, event) {
  const box = view.canvas.getBoundingClientRect();
  return [
    (event.clientX - box.left) * view.ratio,
    (event.clientY - box.top) * view.ratio,
  ];
}
