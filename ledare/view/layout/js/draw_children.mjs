// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Placed child `PhysicalInterface` boundary rendering in Logical and
// Proportional views, and in the morph frames between them. A child's sites,
// attachments and labels are given in each frame's own coordinates; between
// the frames every one of them is drawn at its interpolated place, never in
// one frame's coordinates under the other's camera:
// - transformed child outlines, abutting edges, landmarks, and `line_at` ticks;
// - exact transformed site polygons in Proportional (seam-free, cavity-preserving)
//   and solved logical site boxes in Logical;
// - actual parent attachments (pads & cuts) visually distinct from unoccupied
//   site metal;
// - offered vs parent-used mating and continuable ends, plus continued-route
//   width-constrained highlights up to their stopping terminal;
// - the labels of the sites that the focus lights, deconflicted, distinguishing
//   child-local pin names from parent nets, and physical-scale detail
//   indicators. Without a focus no site is labelled.
//
// What a child draws across the diagram (its sites' metal, their mating ends
// and seams, its landmarks' lines, its abutting edges, its continued routes)
// is hit by a click alone (`clickOnly`): the pointer hovers its name, its
// `line_at` ticks and its `detail` badges.

import { MONO, lerp } from "./constants.mjs";
import {
  atLogicalEnd,
  atPhysicalEnd,
  cameraAt,
  visualFromModeT,
  withCamera,
  worldToDevice,
} from "./camera.mjs";
import {
  anyAttachmentCutVisible,
  drawAttachmentRectOrSeam,
  isAttachmentCutVisible,
  isLayerVisible,
  isValidRectOrSeam,
  layerStackRank,
  resolveSiteLayerStyle,
  traceInterfaceLoops,
} from "./interface_geom.mjs";
import { resolveSelectionFocus, selectionKeyId } from "./interface_model.mjs";
import { FOCUS_GOLD, portFocusNets, repelLabels } from "./labels.mjs";

const CHILD_FILL = "rgba(25, 47, 70, 0.34)";
const CHILD_STROKE = "#64748b";
const ABUT_STROKE = "#6ee7b7";
const LANDMARK_STROKE = "#c4a0ff";
const OFFER_STROKE = "#34d399";
const CONT_STROKE = "#2dd4bf";
const VIOLATED_STROKE = "#f87171";
const DETAIL_STROKE = "#fbbf24";

function lerpRect(l, p, t) {
  return [
    lerp(l[0], p[0], t),
    lerp(l[1], p[1], t),
    lerp(l[2], p[2], t),
    lerp(l[3], p[3], t),
  ];
}

function drawBadge(ctx, cx, cy, text, stroke, textColor, r) {
  ctx.save();
  ctx.font = `600 ${8 * r}px ${MONO}`;
  const tw = ctx.measureText(text).width;
  const w = tw + 7 * r;
  const h = 12.5 * r;
  const x = cx - w * 0.5;
  const y = cy - h * 0.5;
  ctx.fillStyle = "rgba(11, 18, 32, 0.92)";
  ctx.strokeStyle = stroke;
  ctx.lineWidth = 0.9 * r;
  ctx.fillRect(x, y, w, h);
  ctx.strokeRect(x, y, w, h);
  ctx.fillStyle = textColor;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(text, cx, cy + 0.3 * r);
  ctx.restore();
  return { x0: x, y0: y, x1: x + w, y1: y + h };
}

// The via, free end or edge pin that an entity focus is, as the scene's
// entity: its net and the box it stands in in Logical. None for another focus.
function focusedVia(data, focus) {
  if (!focus || focus.kind !== "entity") return null;
  if (!(data.vias || []).some((via) => via.entity === focus.index)) return null;
  const ent = (data.entities || [])[focus.index];
  return ent && Array.isArray(ent.lBox) && ent.lBox.length >= 4 ? ent : null;
}

// The nets whose every child site a focus takes: a net's own, and those of a
// port of the block's or of a group of its ports, whose wires reach the
// children's sites whether the port forwards one or not. A focus on a child,
// on a child's port or on a site takes the sites of its selection alone,
// though the net of one is lit with it.
function focusedSiteNets(data, focus, resolved) {
  if (focus.kind === "net") return [focus.index];
  if (focus.kind === "port" || focus.kind === "port-group") {
    return portFocusNets(focus, data);
  }
  const type = resolved.entry?.itemType;
  return type === "port" || type === "port_group" ? resolved.netIndices : [];
}

// What a focus lights of the placed children's sites. `selected` are the sites
// of the focus's selection and those on its nets (`focusedSiteNets`), which
// take its gold. `landed` are the sites that a focused via lands on, each
// holding an attachment of the via's net at the via's place: they keep their
// own colours, as the via's wires do. `lit` is either: the sites that the
// focus leaves undimmed, and names with a label.
function childSiteFocus(data, focus) {
  const hasFocus = Boolean(focus && focus.kind !== "layer");
  const resolved = hasFocus ? resolveSelectionFocus(focus, data) : null;
  const isSel = (sel) =>
    Boolean(resolved && sel && resolved.selIds.has(selectionKeyId(sel)));
  const nets = hasFocus ? focusedSiteNets(data, focus, resolved) : [];
  const onNet = (port) => {
    if (nets.length === 0) return false;
    const net =
      port.parentNetIndex ??
      data.ifaceIndex?.netIdxByName.get(port.parentNet) ??
      null;
    return net !== null && nets.includes(net);
  };
  const via = hasFocus ? focusedVia(data, focus) : null;
  const viaNet = via ? ((data.nets || [])[via.net]?.name ?? "") : "";
  const selected = (port, site) =>
    isSel(port.selectionKey) || isSel(site.selectionKey) || onNet(port);
  const landed = (port, site) => {
    if (!via) return false;
    if (viaNet && port.parentNet && viaNet !== port.parentNet) return false;
    const [x0, y0, x1, y1] = via.lBox;
    return (site.attachments || []).some(
      (att) =>
        Array.isArray(att.lPoint) &&
        att.lPoint[0] >= x0 &&
        att.lPoint[0] <= x1 &&
        att.lPoint[1] >= y0 &&
        att.lPoint[1] <= y1,
    );
  };
  return {
    hasFocus,
    isSel,
    selected,
    lit: (port, site) => selected(port, site) || landed(port, site),
  };
}

// Backdrop pass: draws each placed child's boundary frame, abutting second
// outline, transformed landmarks (`promisedCoincident` emphasized), and
// `line_at` ticks behind parent routing wires.
export function drawChildBoundariesBackdrop(view, focus) {
  const children = view.data.childBoundaries || [];
  if (children.length === 0) return;

  const ctx = view.context;
  const t = view.modeT;
  const r = view.ratio;
  const siteFocus = childSiteFocus(view.data, focus);
  const { hasFocus, isSel } = siteFocus;

  ctx.save();
  for (const cb of children) {
    const out = lerpRect(cb.lOutline, cb.pOutline, t);
    const [x0, y1] = worldToDevice(view, out[0], out[1]);
    const [x1, y0] = worldToDevice(view, out[2], out[3]);
    const instHi = isSel(cb.selectionKey);
    const childHasActive =
      instHi ||
      (cb.portGroups || []).some((pg) => isSel(pg.selectionKey)) ||
      (cb.ports || []).some(
        (cp) =>
          isSel(cp.selectionKey) ||
          (cp.sites || []).some((cs) => siteFocus.lit(cp, cs)) ||
          (cp.policyRows || []).some((pr) => isSel(pr.selectionKey)),
      ) ||
      (cb.landmarks || []).some((lm) => isSel(lm.selectionKey)) ||
      (cb.continuedRoutes || []).some((cr) => isSel(cr.selectionKey)) ||
      (cb.detailIndicators || []).some((d) => isSel(d.selectionKey));

    ctx.globalAlpha = hasFocus && !childHasActive ? 0.38 : 1;
    ctx.fillStyle = CHILD_FILL;
    ctx.fillRect(x0, y0, x1 - x0, y1 - y0);

    const frameCol = instHi
      ? FOCUS_GOLD
      : cb.inspector?.status === "violated"
        ? VIOLATED_STROKE
        : CHILD_STROKE;
    ctx.strokeStyle = frameCol;
    ctx.lineWidth = (instHi ? 2.2 : 1.35) * r;
    ctx.setLineDash([]);
    ctx.strokeRect(x0, y0, x1 - x0, y1 - y0);

    // Instance header caption (with mirror/rotation indicator).
    const orientParts = [];
    if (cb.rotation) orientParts.push(`${cb.rotation}°`);
    if (cb.mirror) orientParts.push("mirrored");
    const caption =
      orientParts.length > 0
        ? `${cb.instance} · ${orientParts.join(" ")}`
        : cb.instance;
    const named = x1 - x0 >= 32 * r && y1 - y0 >= 18 * r;
    let nameWidth = 0;
    if (named) {
      ctx.font = `600 ${8.5 * r}px ${MONO}`;
      ctx.fillStyle = instHi ? FOCUS_GOLD : "#cbd5e1";
      ctx.textAlign = "left";
      ctx.textBaseline = "top";
      ctx.fillText(caption, x0 + 4 * r, y0 + 3 * r);
      nameWidth = ctx.measureText(caption).width;
    }

    if (cb.selectionKey) {
      // The child's name is hovered where it is drawn, and no further into
      // the child's metal. A child too small for its name keeps its corner
      // for a click.
      view.hitTargets.push({
        kind: "selection",
        sel: cb.selectionKey,
        id: selectionKeyId(cb.selectionKey),
        x0,
        y0,
        x1: Math.min(x1, x0 + (named ? nameWidth + 8 * r : 88 * r)),
        y1: Math.min(y1, y0 + 16 * r),
        priority: 5,
        clickOnly: !named,
      });
    }

    // Child abutting edges (second outline offset outward).
    for (const abut of cb.abuttingEdges || []) {
      const ln = lerpRect(abut.lLine, abut.pLine, t);
      const [ax0, ay0] = worldToDevice(view, ln[0], ln[1]);
      const [ax1, ay1] = worldToDevice(view, ln[2], ln[3]);
      const aHi = isSel(abut.selectionKey);
      const off = 3.5 * r;
      let dx = 0;
      let dy = 0;
      if (abut.edge === "left") dx = -off;
      else if (abut.edge === "right") dx = off;
      else if (abut.edge === "top") dy = -off;
      else if (abut.edge === "bottom") dy = off;
      ctx.strokeStyle = aHi ? FOCUS_GOLD : ABUT_STROKE;
      ctx.lineWidth = (aHi ? 2.2 : 1.5) * r;
      ctx.beginPath();
      ctx.moveTo(ax0 + dx, ay0 + dy);
      ctx.lineTo(ax1 + dx, ay1 + dy);
      ctx.stroke();

      if (abut.selectionKey) {
        view.hitTargets.push({
          kind: "selection",
          sel: abut.selectionKey,
          id: selectionKeyId(abut.selectionKey),
          hitType: "segment",
          x0: ax0 + dx,
          y0: ay0 + dy,
          x1: ax1 + dx,
          y1: ay1 + dy,
          tol: 5 * r,
          priority: 6,
          clickOnly: true,
        });
      }
    }

    // Transformed child landmarks & `line_at` ticks.
    for (const lm of cb.landmarks || []) {
      const ln = lerpRect(lm.lLine, lm.pLine, t);
      const [lx0, ly0] = worldToDevice(view, ln[0], ln[1]);
      const [lx1, ly1] = worldToDevice(view, ln[2], ln[3]);
      const lmHi =
        isSel(lm.selectionKey) ||
        Boolean(
          lm.publishedPosition && isSel(lm.publishedPosition.selectionKey),
        );
      const strokeCol = lmHi
        ? FOCUS_GOLD
        : lm.promisedCoincident
          ? "#d8b4fe"
          : LANDMARK_STROKE;
      ctx.strokeStyle = strokeCol;
      ctx.lineWidth = (lmHi ? 2.1 : lm.promisedCoincident ? 1.6 : 1.1) * r;
      ctx.setLineDash([5 * r, 3.5 * r]);
      ctx.beginPath();
      ctx.moveTo(lx0, ly0);
      ctx.lineTo(lx1, ly1);
      ctx.stroke();
      ctx.setLineDash([]);

      if (lm.publishedPosition) {
        const tick = lm.publishedPosition;
        const [tx, ty] = worldToDevice(
          view,
          lerp(tick.lTick[0], tick.pTick[0], t),
          lerp(tick.lTick[1], tick.pTick[1], t),
        );
        const sz = 4 * r;
        ctx.fillStyle = "#0b1220";
        ctx.strokeStyle = strokeCol;
        ctx.lineWidth = 1.3 * r;
        ctx.beginPath();
        ctx.moveTo(tx, ty - sz);
        ctx.lineTo(tx + sz, ty);
        ctx.lineTo(tx, ty + sz);
        ctx.lineTo(tx - sz, ty);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
        if (tick.selectionKey) {
          view.hitTargets.push({
            kind: "selection",
            sel: tick.selectionKey,
            id: selectionKeyId(tick.selectionKey),
            x0: tx - 7 * r,
            y0: ty - 7 * r,
            x1: tx + 7 * r,
            y1: ty + 7 * r,
            priority: 8,
          });
        }
      }

      if (lm.selectionKey) {
        view.hitTargets.push({
          kind: "selection",
          sel: lm.selectionKey,
          id: selectionKeyId(lm.selectionKey),
          hitType: "segment",
          x0: lx0,
          y0: ly0,
          x1: lx1,
          y1: ly1,
          tol: 5 * r,
          priority: 6,
          clickOnly: true,
        });
      }
    }
  }
  ctx.restore();
}

function detailIndicatorVisible(data, ind) {
  const keys = ind.selectionKeys || [];
  if (keys.length === 0) return true;
  const index = data.ifaceIndex;
  if (!index) return true;
  let referencedSites = 0;
  let visibleSites = 0;
  for (const sk of keys) {
    const entry = index.byId.get(selectionKeyId(sk));
    if (entry && entry.site) {
      referencedSites += 1;
      if (isLayerVisible(data, entry.site.layer)) visibleSites += 1;
    }
  }
  return referencedSites === 0 || visibleSites > 0;
}

// A placed child's site between the ends of the morph: the map that carries
// the site's physical bounds onto its box as it stands now, between its
// Logical box and those bounds. The site's polygon, pads and cuts keep their
// places within the site through it. None where the site lacks either end.
function siteMorph(site, t) {
  const pB = site._pBounds;
  const lB = site.lBox;
  if (
    !Array.isArray(pB) ||
    pB.length < 4 ||
    !Array.isArray(lB) ||
    lB.length < 4
  ) {
    return null;
  }
  const box = lerpRect(lB, pB, t);
  const pw = pB[2] - pB[0];
  const ph = pB[3] - pB[1];
  const sx = pw > 0 ? (box[2] - box[0]) / pw : 1;
  const sy = ph > 0 ? (box[3] - box[1]) / ph : 1;
  const mapX = (x) => box[0] + (x - pB[0]) * sx;
  const mapY = (y) => box[1] + (y - pB[1]) * sy;
  return {
    box,
    point: (pt) => [mapX(pt[0]), mapY(pt[1])],
    rect: (rc) => [mapX(rc[0]), mapY(rc[1]), mapX(rc[2]), mapY(rc[3])],
    loops: (loops) =>
      loops.map((ring) => {
        const out = new Array(ring.length);
        for (let k = 0; k + 1 < ring.length; k += 2) {
          out[k] = mapX(ring[k]);
          out[k + 1] = mapY(ring[k + 1]);
        }
        return out;
      }),
  };
}

// A point given at both ends of the morph, where it stands now.
function morphPoint(l, p, view) {
  if (atPhysicalEnd(view)) return p || l || null;
  if (atLogicalEnd(view)) return l || null;
  if (!l || !p) return null;
  return [lerp(l[0], p[0], view.modeT), lerp(l[1], p[1], view.modeT)];
}

function validRect(rect) {
  return Array.isArray(rect) && rect[2] > rect[0] && rect[3] > rect[1];
}

function labelKey(instance, port, siteKey) {
  return `${instance}\0${port}\0${siteKey}`;
}

// A context that measures text as `real` does and draws nothing, for laying
// the labels out as they stand at a morph's end.
function measuringContext(real) {
  const noop = () => {};
  return new Proxy(
    {},
    {
      get(_target, prop) {
        if (prop === "measureText") return (text) => real.measureText(text);
        if (prop === "font") return real.font;
        return noop;
      },
      set(_target, prop, value) {
        if (prop === "font") real.font = value;
        return true;
      },
    },
  );
}

// Where each child site label stands from its anchor at the morph's Logical
// end and at its physical end, in device pixels: the labels are placed clear
// of one another there, and between the ends each keeps to its anchor at an
// offset between the two. Laid out once for a morph, and again when its
// camera, the canvas, the focus or the shown layers change.
function childLabelEnds(view, focus) {
  const cam = view.animCam || null;
  const camKey =
    !cam || cam.fitted ? "fit" : `${cam.zoomRatio} ${cam.u} ${cam.v}`;
  const focusKey = !focus
    ? ""
    : focus.kind === "selection"
      ? `s ${focus.id}`
      : `${focus.kind} ${focus.index}`;
  const key = [
    camKey,
    view.canvas.width,
    view.canvas.height,
    view.ratio,
    focusKey,
    view.data.layers.map((layer) => (layer.visible ? "1" : "0")).join(""),
  ].join("|");
  const cached = view.childLabelMorph;
  if (cached && cached.key === key && cached.focus === focus) return cached;

  const real = view.context;
  const layoutAt = (t) => {
    const end = cameraAt(view, cam, t);
    const saved = {
      context: view.context,
      hitTargets: view.hitTargets,
      childLabelBoxes: view.childLabelBoxes,
      childAttachmentBoxes: view.childAttachmentBoxes,
      font: real.font,
    };
    view.context = measuringContext(real);
    view.hitTargets = [];
    try {
      withCamera(view, { modeT: t, ...end }, () =>
        drawChildBoundariesForeground(view, focus),
      );
      const offsets = new Map();
      for (const box of view.childLabelBoxes) {
        offsets.set(labelKey(box.instance, box.port, box.siteKey), {
          dx: (box.x0 + box.x1) * 0.5 - box.ax,
          dy: (box.y0 + box.y1) * 0.5 - box.ay,
        });
      }
      return offsets;
    } finally {
      view.context = saved.context;
      view.hitTargets = saved.hitTargets;
      view.childLabelBoxes = saved.childLabelBoxes;
      view.childAttachmentBoxes = saved.childAttachmentBoxes;
      real.font = saved.font;
    }
  };
  const next = { key, focus, l: layoutAt(0), p: layoutAt(1) };
  view.childLabelMorph = next;
  return next;
}

// The metal of one placed child's site: its exact transformed polygon
// (Proportional), its solved box (Logical), or the polygon carried by the
// site's box between the two, and the site's hit target. `dim` draws it as a
// focus on something else leaves it.
function drawSiteMetal(view, entry, dim) {
  const { site, style, siteHi } = entry;
  const ctx = view.context;
  const t = view.modeT;
  const r = view.ratio;
  const atL = atLogicalEnd(view);
  const atP = atPhysicalEnd(view);
  const mid = !atL && !atP;
  const w = atL ? 0 : atP ? 1 : visualFromModeT(view, t);
  const isViol = site.status === "violated";
  const pLoops = site._pLoops || [];
  const morph = mid ? siteMorph(site, t) : null;
  const exact = atP && pLoops.length > 0;
  const morphed = morph !== null && pLoops.length > 0;
  const strokeCol = siteHi
    ? FOCUS_GOLD
    : isViol
      ? VIOLATED_STROKE
      : style.frame;
  const markAlpha = dim ? 0.35 : 1;

  ctx.save();
  ctx.globalAlpha = dim ? 0.32 : 1;

  if (exact || morphed) {
    // Exact seam-free transformed union polygon preserving holes/notches:
    // as it lies in Proportional, or carried by the site's box on the
    // way there.
    traceInterfaceLoops(view, ctx, exact ? pLoops : morph.loops(pLoops));
    const fillP = site.unoccupiedMetalPresent ? (dim ? 0.25 : 0.45) : 0;
    const fillAlpha = exact ? fillP : lerp(dim ? 0.22 : 0.38, fillP, w);
    if (fillAlpha > 0) {
      ctx.fillStyle = style.fill;
      ctx.globalAlpha = fillAlpha;
      ctx.fill("evenodd");
    }
    if (!exact || site.unoccupiedMetalPresent) {
      ctx.globalAlpha = markAlpha;
    }
    const widthP = siteHi ? 2.2 : isViol ? 1.8 : 1.3;
    const widthL = siteHi ? 2.1 : isViol ? 1.7 : 1.2;
    ctx.strokeStyle = strokeCol;
    ctx.lineWidth = (exact ? widthP : lerp(widthL, widthP, w)) * r;
    ctx.setLineDash(site.optionalSite ? [4 * r, 3 * r] : []);
    ctx.stroke();
    ctx.setLineDash([]);

    if (site.selectionKey && exact) {
      view.hitTargets.push({
        kind: "selection",
        sel: site.selectionKey,
        id: selectionKeyId(site.selectionKey),
        hitType: "site-loops",
        loops: pLoops,
        hitRects: site.pHitRects || [],
        priority: 7,
        clickOnly: true,
        area: siteArea(site),
        rank: style.index,
      });
    } else if (site.selectionKey) {
      const [hx0, hy1] = worldToDevice(view, morph.box[0], morph.box[1]);
      const [hx1, hy0] = worldToDevice(view, morph.box[2], morph.box[3]);
      view.hitTargets.push({
        kind: "selection",
        sel: site.selectionKey,
        id: selectionKeyId(site.selectionKey),
        x0: hx0 - 2 * r,
        y0: hy0 - 2 * r,
        x1: hx1 + 2 * r,
        y1: hy1 + 2 * r,
        priority: 7,
        clickOnly: true,
      });
    }
  } else {
    // Logical projection (or mid-morph toward physical bounds).
    const box =
      site._pBounds && t > 0
        ? lerpRect(site.lBox, site._pBounds, t)
        : site.lBox;
    const [sx0, sy1] = worldToDevice(view, box[0], box[1]);
    const [sx1, sy0] = worldToDevice(view, box[2], box[3]);
    const rw = Math.max(5 * r, sx1 - sx0);
    const rh = Math.max(5 * r, sy1 - sy0);
    const bx = (sx0 + sx1 - rw) * 0.5;
    const by = (sy0 + sy1 - rh) * 0.5;
    ctx.fillStyle = style.fill;
    ctx.globalAlpha = dim ? 0.22 : 0.38;
    ctx.fillRect(bx, by, rw, rh);
    ctx.globalAlpha = markAlpha;
    ctx.strokeStyle = strokeCol;
    ctx.lineWidth = (siteHi ? 2.1 : isViol ? 1.7 : 1.2) * r;
    ctx.setLineDash(site.optionalSite ? [3.5 * r, 2.5 * r] : []);
    ctx.strokeRect(bx, by, rw, rh);
    ctx.setLineDash([]);

    if (site.selectionKey) {
      view.hitTargets.push({
        kind: "selection",
        sel: site.selectionKey,
        id: selectionKeyId(site.selectionKey),
        x0: bx - 2 * r,
        y0: by - 2 * r,
        x1: bx + rw + 2 * r,
        y1: by + rh + 2 * r,
        priority: 7,
        clickOnly: true,
      });
    }
  }

  ctx.restore();
}

// The metal of the placed children's sites, for drawing among the block's own
// shapes in the stack's order: `layer(i)` draws the sites on the view's layer
// `i`, and `rest()` those on layers that the palette does not hold, above them
// all. A higher layer's metal then lies over a lower's, whichever of the
// child and the block it is, and whatever the order of the child's ports. The
// marks on the sites (attachments, mating ends, labels) are drawn over the
// whole (`drawChildBoundariesForeground`).
//
// With a focus that dims the scene, `part` names the sites to draw: `"dimmed"`
// the ones that the focus leaves, drawn in full under the scene's veil, which
// dims them with the shapes about them; `"lit"` the ones it lights, drawn
// over the veil. Without one every site is drawn, as it is.
export function childSiteMetal(view, focus) {
  const data = view.data;
  const siteFocus = childSiteFocus(data, focus);
  const entries = [];
  for (const cb of data.childBoundaries || []) {
    for (const cp of cb.ports || []) {
      for (const site of cp.sites || []) {
        const style = resolveSiteLayerStyle(data, site.layer);
        if (!style.visible) continue;
        entries.push({
          site,
          style,
          siteHi: siteFocus.selected(cp, site),
          dimmed: siteFocus.hasFocus && !siteFocus.lit(cp, site),
          rank: layerStackRank(data, site.layer),
        });
      }
    }
  }
  const top = data.layers.length;
  const drawWhere = (onLayer, part) => {
    for (const entry of entries) {
      if (!onLayer(entry.rank)) continue;
      if (part === "dimmed" ? !entry.dimmed : part === "lit" && entry.dimmed) {
        continue;
      }
      drawSiteMetal(view, entry, entry.dimmed && part !== "dimmed");
    }
  };
  // Layers that the palette does not hold, in their own order.
  const above = [...new Set(entries.map((entry) => entry.rank))]
    .filter((rank) => rank >= top)
    .sort((a, b) => a - b);
  return {
    layer: (index, part = "all") => drawWhere((rank) => rank === index, part),
    rest: (part = "all") => {
      for (const rank of above) drawWhere((own) => own === rank, part);
    },
  };
}

// Foreground pass: draws, over the sites' metal (`childSiteMetal`) and the
// block's own shapes, the actual parent attachments (pads & cuts), mating and
// continuable end marks, continued-route highlights, the deconflicted labels
// of the sites that the focus lights, and physical-scale detail indicators.
// Without a focus no site is labelled. Between Logical and Proportional a
// site's pads and cuts ride the site's own box from the one to the other, and
// the marks that one end alone draws fade into the other's.
export function drawChildBoundariesForeground(view, focus) {
  view.childLabelBoxes = [];
  view.childAttachmentBoxes = [];
  const children = view.data.childBoundaries || [];
  if (children.length === 0) return;

  const ctx = view.context;
  const t = view.modeT;
  const r = view.ratio;
  const atL = atLogicalEnd(view);
  const atP = atPhysicalEnd(view);
  const mid = !atL && !atP;
  // The morph's progress as the eye sees it: 0 at Logical, 1 at physical.
  const w = atL ? 0 : atP ? 1 : visualFromModeT(view, t);
  const siteFocus = childSiteFocus(view.data, focus);
  const { hasFocus, isSel } = siteFocus;

  const inlineLabels = [];
  const morphLabels = [];
  const labelObstacles = [];

  ctx.save();
  for (const cb of children) {
    // 0. Lift focused child boundary frame above the dimming veil when selected.
    if (hasFocus && isSel(cb.selectionKey)) {
      const out = lerpRect(cb.lOutline, cb.pOutline, t);
      const [ox0, oy1] = worldToDevice(view, out[0], out[1]);
      const [ox1, oy0] = worldToDevice(view, out[2], out[3]);
      ctx.save();
      ctx.strokeStyle = FOCUS_GOLD;
      ctx.lineWidth = 2.2 * r;
      ctx.strokeRect(ox0, oy0, ox1 - ox0, oy1 - oy0);
      ctx.restore();
    }

    // 1. Continued-route highlights (width-constrained parent segments from a
    //    child's continuable end up to its stopping terminal).
    for (const cr of cb.continuedRoutes || []) {
      if (!isLayerVisible(view.data, cr.layer)) continue;
      const crHi = isSel(cr.selectionKey);
      const pieceRect = (piece) => {
        if (atP) return piece.pRect;
        if (atL) return piece.lRect;
        return validRect(piece.lRect) && validRect(piece.pRect)
          ? lerpRect(piece.lRect, piece.pRect, t)
          : null;
      };
      ctx.save();
      ctx.globalAlpha = hasFocus && !crHi ? 0.32 : 1;
      for (const piece of cr.pieces || []) {
        const rect = pieceRect(piece);
        if (!validRect(rect)) continue;
        const [px0, py1] = worldToDevice(view, rect[0], rect[1]);
        const [px1, py0] = worldToDevice(view, rect[2], rect[3]);
        const pw = Math.max(4 * r, px1 - px0);
        const ph = Math.max(4 * r, py1 - py0);
        ctx.fillStyle = crHi
          ? "rgba(250, 204, 21, 0.22)"
          : "rgba(45, 212, 191, 0.2)";
        ctx.fillRect(px0, py0, pw, ph);
        ctx.strokeStyle = crHi ? FOCUS_GOLD : CONT_STROKE;
        ctx.lineWidth = (crHi ? 2.2 : 1.5) * r;
        ctx.setLineDash([4 * r, 2.5 * r]);
        ctx.strokeRect(px0, py0, pw, ph);
        ctx.setLineDash([]);

        if (cr.selectionKey) {
          view.hitTargets.push({
            kind: "selection",
            sel: cr.selectionKey,
            id: selectionKeyId(cr.selectionKey),
            x0: px0 - 3 * r,
            y0: py0 - 3 * r,
            x1: px0 + pw + 3 * r,
            y1: py0 + ph + 3 * r,
            priority: 7,
            clickOnly: true,
          });
        }
      }
      if (crHi && (cr.pieces || []).length > 0) {
        const rect = pieceRect(cr.pieces[0]);
        if (rect && rect[2] > rect[0]) {
          const [mx, my] = worldToDevice(
            view,
            (rect[0] + rect[2]) * 0.5,
            (rect[1] + rect[3]) * 0.5,
          );
          drawBadge(
            ctx,
            mx,
            my - 12 * r,
            `cont ${cr.widthNm} nm → ${cr.stoppingTerminal || "end"}`,
            FOCUS_GOLD,
            FOCUS_GOLD,
            r,
          );
        }
      }
      ctx.restore();
    }

    // 2. Child ports, sites, attachments, mating ends, and labels.
    for (const cp of cb.ports || []) {
      for (const site of cp.sites || []) {
        const style = resolveSiteLayerStyle(view.data, site.layer);
        if (!style.visible) continue;
        const siteHi = siteFocus.selected(cp, site);
        const siteLit = siteFocus.lit(cp, site);
        const isViol = site.status === "violated";
        const dim = hasFocus && !siteLit;
        const pLoops = site._pLoops || [];
        const morph = mid ? siteMorph(site, t) : null;
        const exact = atP && pLoops.length > 0;
        // What marks at either end's own coordinates are drawn with now. The
        // site's metal is drawn before them, in the stack's order
        // (`childSiteMetal`).
        const markAlpha = dim ? 0.35 : 1;

        ctx.save();
        ctx.globalAlpha =
          exact && !site.unoccupiedMetalPresent ? (dim ? 0.32 : 1) : markAlpha;

        // Actual parent attachments (distinct from unoccupied metal!): pads
        // and cuts as Proportional draws them, a square at the attachment's
        // point as Logical does. Between the two the pads and cuts ride the
        // site's box and the one fades into the other.
        const baseAlpha = ctx.globalAlpha;
        const drawPhysicalAttachment = (att, attLayerVis) => {
          const mapRect = morph ? morph.rect : (rc) => rc;
          let drewPad = false;
          if (attLayerVis) {
            const pads =
              (att.padRects || []).length > 0
                ? att.padRects
                : isValidRectOrSeam(att.pRect)
                  ? [att.pRect]
                  : [];
            for (const pr of pads) {
              const drawnBox = drawAttachmentRectOrSeam(
                view,
                ctx,
                mapRect(pr),
                {
                  strokeColor: siteHi ? FOCUS_GOLD : "#f8fafc",
                  fillColor: "rgba(248, 250, 252, 0.28)",
                  selected: siteHi,
                },
              );
              if (!drawnBox) continue;
              drewPad = true;
              if (mid) continue;
              view.childAttachmentBoxes.push({
                instance: cb.instance,
                port: cp.childPort,
                siteKey: site.key,
                x0: drawnBox.x0,
                y0: drawnBox.y0,
                x1: drawnBox.x1,
                y1: drawnBox.y1,
              });
              labelObstacles.push({
                x0: drawnBox.x0 - 1.5 * r,
                y0: drawnBox.y0 - 1.5 * r,
                x1: drawnBox.x1 + 1.5 * r,
                y1: drawnBox.y1 + 1.5 * r,
              });
              if (
                site.selectionKey &&
                (drawnBox.kind === "vertical_seam" ||
                  drawnBox.kind === "horizontal_seam")
              ) {
                view.hitTargets.push({
                  kind: "selection",
                  sel: site.selectionKey,
                  id: selectionKeyId(site.selectionKey),
                  hitType: "segment",
                  x0: drawnBox.ax,
                  y0: drawnBox.ay,
                  x1: drawnBox.bx,
                  y1: drawnBox.by,
                  tol: 6 * r,
                  priority: 8,
                  clickOnly: true,
                  ownerLoops: pLoops,
                  ownerRects: site.pHitRects || [],
                });
              }
            }
          }
          ctx.fillStyle = "#facc15";
          const cuts = att.cutRects || [];
          for (let ci = 0; ci < cuts.length; ci++) {
            if (!isAttachmentCutVisible(view.data, att, cuts[ci], ci)) continue;
            const cr = mapRect(cuts[ci]);
            const [cx0, cy1] = worldToDevice(view, cr[0], cr[1]);
            const [cx1, cy0] = worldToDevice(view, cr[2], cr[3]);
            const cw = Math.max(2.5 * r, cx1 - cx0);
            const ch = Math.max(2.5 * r, cy1 - cy0);
            ctx.fillRect(cx0, cy0, cw, ch);
            if (mid) continue;
            labelObstacles.push({
              x0: cx0 - 1.5 * r,
              y0: cy0 - 1.5 * r,
              x1: cx0 + cw + 1.5 * r,
              y1: cy0 + ch + 1.5 * r,
            });
            if (!drewPad) {
              view.childAttachmentBoxes.push({
                instance: cb.instance,
                port: cp.childPort,
                siteKey: site.key,
                x0: cx0,
                y0: cy0,
                x1: cx0 + cw,
                y1: cy0 + ch,
              });
            }
          }
        };
        const drawLogicalAttachment = (att, point) => {
          const [ax, ay] = worldToDevice(view, point[0], point[1]);
          const hs = 3.6 * r;
          ctx.fillStyle = "#0b1220";
          ctx.strokeStyle = siteHi ? FOCUS_GOLD : "#f8fafc";
          ctx.lineWidth = 1.4 * r;
          ctx.fillRect(ax - hs, ay - hs, hs * 2, hs * 2);
          ctx.strokeRect(ax - hs, ay - hs, hs * 2, hs * 2);
          if (att.cutCount > 0 && anyAttachmentCutVisible(view.data, att)) {
            ctx.fillStyle = "#facc15";
            ctx.beginPath();
            ctx.arc(ax, ay, 1.4 * r, 0, Math.PI * 2);
            ctx.fill();
          }
          if (mid) return;
          view.childAttachmentBoxes.push({
            instance: cb.instance,
            port: cp.childPort,
            siteKey: site.key,
            x0: ax - hs,
            y0: ay - hs,
            x1: ax + hs,
            y1: ay + hs,
          });
          labelObstacles.push({
            x0: ax - hs - 1.5 * r,
            y0: ay - hs - 1.5 * r,
            x1: ax + hs + 1.5 * r,
            y1: ay + hs + 1.5 * r,
          });
        };
        for (const att of site.attachments || []) {
          const attLayerVis = isLayerVisible(
            view.data,
            att.layer || site.layer,
          );
          if (atP) {
            drawPhysicalAttachment(att, attLayerVis);
          } else if (atL) {
            if (attLayerVis && Array.isArray(att.lPoint)) {
              drawLogicalAttachment(att, att.lPoint);
            }
          } else if (morph) {
            ctx.globalAlpha = baseAlpha * w;
            drawPhysicalAttachment(att, attLayerVis);
            if (attLayerVis && Array.isArray(att.lPoint)) {
              // The square travels from its Logical point to the attachment's
              // own place as it fades.
              const first =
                (att.padRects || [])[0] ||
                (isValidRectOrSeam(att.pRect) ? att.pRect : null) ||
                (att.cutRects || [])[0] ||
                null;
              const target = first
                ? [(first[0] + first[2]) * 0.5, (first[1] + first[3]) * 0.5]
                : site.pAnchor || null;
              const point = target
                ? [
                    lerp(att.lPoint[0], target[0], t),
                    lerp(att.lPoint[1], target[1], t),
                  ]
                : null;
              if (point) {
                ctx.globalAlpha = baseAlpha * (1 - w);
                drawLogicalAttachment(att, point);
              }
            }
            ctx.globalAlpha = baseAlpha;
          }
        }

        // Missing required feed marker (`×`) when violated and unattached.
        if (isViol && (site.attachments || []).length === 0) {
          const anchor = morphPoint(site.lAnchor, site.pAnchor, view);
          if (anchor) {
            const [vx, vy] = worldToDevice(view, anchor[0], anchor[1]);
            ctx.strokeStyle = VIOLATED_STROKE;
            ctx.lineWidth = 1.8 * r;
            const d = 3.5 * r;
            ctx.beginPath();
            ctx.moveTo(vx - d, vy - d);
            ctx.lineTo(vx + d, vy + d);
            ctx.moveTo(vx + d, vy - d);
            ctx.lineTo(vx - d, vy + d);
            ctx.stroke();
            labelObstacles.push({
              x0: vx - d - 1.5 * r,
              y0: vy - d - 1.5 * r,
              x1: vx + d + 1.5 * r,
              y1: vy + d + 1.5 * r,
            });
          }
        }

        // Offered / used mating and continuable end marks.
        for (const end of site.designated?.matingEnds || []) {
          const seg = lerpRect(end.lEndSegment, end.pEndSegment, t);
          const [ex0, ey0] = worldToDevice(view, seg[0], seg[1]);
          const [ex1, ey1] = worldToDevice(view, seg[2], seg[3]);
          const endHi = siteHi || isSel(end.selectionKey);
          const dir = end.outwardDirection || [0, 0];
          const dx = dir[0] || 0;
          const dy = -(dir[1] || 0);
          const col = endHi
            ? FOCUS_GOLD
            : end.usedByParent
              ? CONT_STROKE
              : OFFER_STROKE;
          ctx.strokeStyle = col;
          ctx.fillStyle = col;
          ctx.lineWidth = (endHi ? 2.6 : 1.9) * r;
          ctx.beginPath();
          ctx.moveTo(ex0, ey0);
          ctx.lineTo(ex1, ey1);
          ctx.stroke();
          if (end.continuable) {
            const mx = (ex0 + ex1) * 0.5;
            const my = (ey0 + ey1) * 0.5;
            const tipX = mx + dx * 8 * r;
            const tipY = my + dy * 8 * r;
            ctx.lineWidth = 1.4 * r;
            ctx.beginPath();
            ctx.moveTo(mx, my);
            ctx.lineTo(tipX, tipY);
            ctx.stroke();
            const px = -dy * 2.8 * r;
            const py = dx * 2.8 * r;
            ctx.beginPath();
            ctx.moveTo(tipX, tipY);
            ctx.lineTo(tipX - dx * 3.5 * r + px, tipY - dy * 3.5 * r + py);
            ctx.lineTo(tipX - dx * 3.5 * r - px, tipY - dy * 3.5 * r - py);
            ctx.closePath();
            if (end.usedByParent) ctx.fill();
            else {
              ctx.fillStyle = "#0b1220";
              ctx.fill();
              ctx.stroke();
            }
          }
          if (end.selectionKey) {
            view.hitTargets.push({
              kind: "selection",
              sel: end.selectionKey,
              id: selectionKeyId(end.selectionKey),
              hitType: "segment",
              x0: ex0,
              y0: ey0,
              x1: ex1,
              y1: ey1,
              tol: 6 * r,
              priority: 8,
              clickOnly: true,
            });
          }
        }

        // The label of a site that the focus lights (`inline` or `leader`),
        // anchored where the site's anchor stands now. A child's interior
        // holds no label at rest: its sites are named by the focus that
        // lights them, in the lists and in Interface mode.
        const anchorWorld = siteLit
          ? morphPoint(site.lAnchor, site.pAnchor, view)
          : null;
        if (anchorWorld && site.labelText) {
          const [ax, ay] = worldToDevice(view, anchorWorld[0], anchorWorld[1]);
          if (mid) {
            morphLabels.push({
              instance: cb.instance,
              port: cp.childPort,
              siteKey: site.key,
              ax,
              ay,
              text: site.labelText,
              siteHi,
              isViol,
            });
          } else if (site.labelPlacement === "leader" && atL && site.leaderL) {
            const [lx, ly] = worldToDevice(
              view,
              site.leaderL[0],
              site.leaderL[1],
            );
            ctx.strokeStyle = siteHi ? FOCUS_GOLD : "rgba(148, 163, 184, 0.75)";
            ctx.lineWidth = 0.9 * r;
            ctx.setLineDash([2 * r, 2 * r]);
            ctx.beginPath();
            ctx.moveTo(ax, ay);
            ctx.lineTo(lx, ly);
            ctx.stroke();
            ctx.setLineDash([]);
            const box = drawBadge(
              ctx,
              lx,
              ly,
              site.labelText,
              siteHi ? FOCUS_GOLD : "#64748b",
              siteHi ? FOCUS_GOLD : "#e2e8f0",
              r,
            );
            view.childLabelBoxes.push({
              instance: cb.instance,
              port: cp.childPort,
              siteKey: site.key,
              text: site.labelText,
              ...box,
              ax,
              ay,
            });
            labelObstacles.push(box);
          } else {
            ctx.font = `600 ${8 * r}px ${MONO}`;
            inlineLabels.push({
              instance: cb.instance,
              port: cp.childPort,
              siteKey: site.key,
              ax,
              ay,
              w: ctx.measureText(site.labelText).width + 7 * r,
              h: 12.5 * r,
              text: site.labelText,
              siteHi,
              isViol,
              priority: 10,
            });
          }
        }
        ctx.restore();
      }
    }

    // 3. Physical-scale detail indicators (nonrectangular cavity or unpreserved
    //    Logical relation): a box around the detail in Proportional, a badge
    //    at its place in Logical, and between them the box growing out of
    //    that place as the badge fades.
    for (const ind of cb.detailIndicators || []) {
      if (!detailIndicatorVisible(view.data, ind)) continue;
      const indHi = isSel(ind.selectionKey);
      const hasBox = Array.isArray(ind.pBox);
      const hasAnchor = Array.isArray(ind.lAnchor);
      if (mid && !(hasBox && hasAnchor)) continue;
      const indAlpha = hasFocus && !indHi ? 0.45 : 1;
      ctx.save();
      if (!atL && hasBox) {
        const box = atP
          ? ind.pBox
          : lerpRect(
              [ind.lAnchor[0], ind.lAnchor[1], ind.lAnchor[0], ind.lAnchor[1]],
              ind.pBox,
              t,
            );
        const [bx0, by1] = worldToDevice(view, box[0], box[1]);
        const [bx1, by0] = worldToDevice(view, box[2], box[3]);
        ctx.globalAlpha = indAlpha * w;
        ctx.strokeStyle = indHi ? FOCUS_GOLD : DETAIL_STROKE;
        ctx.lineWidth = (indHi ? 2 : 1.3) * r;
        ctx.setLineDash([3 * r, 2 * r]);
        ctx.strokeRect(
          bx0,
          by0,
          Math.max(6 * r, bx1 - bx0),
          Math.max(6 * r, by1 - by0),
        );
        ctx.setLineDash([]);
        if (indHi && atP) {
          drawBadge(
            ctx,
            (bx0 + bx1) * 0.5,
            by0 - 10 * r,
            `detail: ${ind.kind}`,
            FOCUS_GOLD,
            FOCUS_GOLD,
            r,
          );
        }
      }
      if (hasAnchor && (atL || mid || !hasBox)) {
        const at = mid
          ? [
              lerp(ind.lAnchor[0], (ind.pBox[0] + ind.pBox[2]) * 0.5, t),
              lerp(ind.lAnchor[1], ind.pBox[3], t),
            ]
          : ind.lAnchor;
        const [dx, dy] = worldToDevice(view, at[0], at[1]);
        ctx.globalAlpha = indAlpha * (mid ? 1 - w : 1);
        const box = drawBadge(
          ctx,
          dx,
          dy - 13 * r,
          "detail",
          indHi ? FOCUS_GOLD : DETAIL_STROKE,
          indHi ? FOCUS_GOLD : "#fde68a",
          r,
        );
        if (!mid) {
          labelObstacles.push(box);
          if (ind.selectionKey) {
            view.hitTargets.push({
              kind: "selection",
              sel: ind.selectionKey,
              id: selectionKeyId(ind.selectionKey),
              x0: box.x0,
              y0: box.y0,
              x1: box.x1,
              y1: box.y1,
              priority: 8,
            });
          }
        }
      }
      ctx.restore();
    }
  }

  const drawLabel = (lbl, x, y, alpha) => {
    ctx.globalAlpha = alpha;
    const dist = Math.hypot(x - lbl.ax, y - lbl.ay);
    if (dist > 4 * r) {
      // Draw a subtle leader from the shifted label stopping short of any
      // attachment marker centered at the anchor.
      const stopBack = Math.min(dist * 0.45, 5.5 * r);
      const ux = (lbl.ax - x) / dist;
      const uy = (lbl.ay - y) / dist;
      ctx.save();
      ctx.strokeStyle = lbl.siteHi ? FOCUS_GOLD : "rgba(148, 163, 184, 0.65)";
      ctx.lineWidth = 0.85 * r;
      ctx.setLineDash([2 * r, 2 * r]);
      ctx.beginPath();
      ctx.moveTo(x, y);
      ctx.lineTo(lbl.ax - ux * stopBack, lbl.ay - uy * stopBack);
      ctx.stroke();
      ctx.restore();
    }
    const box = drawBadge(
      ctx,
      x,
      y,
      lbl.text,
      lbl.siteHi ? FOCUS_GOLD : lbl.isViol ? VIOLATED_STROKE : "#64748b",
      lbl.siteHi ? FOCUS_GOLD : lbl.isViol ? VIOLATED_STROKE : "#e2e8f0",
      r,
    );
    view.childLabelBoxes.push({
      instance: lbl.instance,
      port: lbl.port,
      siteKey: lbl.siteKey,
      text: lbl.text,
      ...box,
      ax: lbl.ax,
      ay: lbl.ay,
    });
  };

  if (mid) {
    // Between the ends each label keeps to its anchor, at an offset between
    // the ones it is placed at where the morph starts and where it ends. A
    // label that one end alone shows fades toward the other. The ends are
    // laid out under this focus, so that they hold the labels that it shows.
    const ends = childLabelEnds(view, focus);
    for (const lbl of morphLabels) {
      const key = labelKey(lbl.instance, lbl.port, lbl.siteKey);
      const offL = ends.l.get(key) || null;
      const offP = ends.p.get(key) || null;
      if (!offL && !offP) continue;
      const from = offL || offP;
      const to = offP || offL;
      const shown = offL && offP ? 1 : offL ? 1 - w : w;
      drawLabel(
        lbl,
        lbl.ax + lerp(from.dx, to.dx, w),
        lbl.ay + lerp(from.dy, to.dy, w),
        shown,
      );
    }
    ctx.restore();
    return;
  }

  // Place the lit sites' inline labels with 2D collision repulsion while
  // keeping reserved attachment markers, missing-feed marks, and detail badges
  // clear.
  const placed = repelLabels(
    inlineLabels,
    view.canvas.width,
    view.canvas.height,
    r,
    labelObstacles,
  );
  for (const lbl of placed) drawLabel(lbl, lbl.x, lbl.y, 1);
  ctx.restore();
}

// A child site's extent in square nanometres, by which overlapping sites are
// told apart under the pointer.
function siteArea(site) {
  const rects = site.pHitRects || [];
  if (rects.length > 0) {
    let sum = 0;
    for (const b of rects) {
      sum += Math.abs((b[2] - b[0]) * (b[3] - b[1]));
    }
    return sum;
  }
  const b = site._pBounds;
  return Array.isArray(b) ? Math.abs((b[2] - b[0]) * (b[3] - b[1])) : Infinity;
}
