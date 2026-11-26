// The interactive routing / stick view script (docs/proposals/routing_view.md):
// a self-contained browser script with no build step, placed inline inside each
// view's root element. Defines no globals so multiple fragments coexist cleanly.
(function (gdsRenderFactory) {
  "use strict";

  const G = gdsRenderFactory();

  const BG = "#000000";
  const MAX_SCROLL = 1_000_000;
  const MAX_ZOOM_MULT = 64;
  const COMPACT_WIDTH = 860;
  const ANIM_MS = 450;
  const SVG_NS = "http://www.w3.org/2000/svg";
  const MONO = "ui-monospace, SFMono-Regular, Menlo, monospace";

  const BADGE_STYLE = {
    pmos: {
      fill: "rgba(244, 114, 182, 0.18)",
      stroke: "rgba(244, 114, 182, 0.72)",
      text: "#f9a8d4",
    },
    nmos: {
      fill: "rgba(96, 165, 250, 0.16)",
      stroke: "rgba(96, 165, 250, 0.68)",
      text: "#93c5fd",
    },
    cap: {
      fill: "rgba(45, 212, 191, 0.16)",
      stroke: "rgba(45, 212, 191, 0.7)",
      text: "#5eead4",
    },
    res: {
      fill: "rgba(251, 146, 60, 0.18)",
      stroke: "rgba(251, 146, 60, 0.7)",
      text: "#fdba74",
    },
    diode: {
      fill: "rgba(192, 132, 252, 0.18)",
      stroke: "rgba(192, 132, 252, 0.7)",
      text: "#d8b4fe",
    },
    cell: {
      fill: "rgba(129, 140, 248, 0.18)",
      stroke: "rgba(129, 140, 248, 0.7)",
      text: "#c7d2fe",
    },
    tap: {
      fill: "rgba(234, 179, 8, 0.15)",
      stroke: "rgba(234, 179, 8, 0.65)",
      text: "#fde047",
    },
    other: {
      fill: "rgba(148, 163, 184, 0.16)",
      stroke: "rgba(148, 163, 184, 0.65)",
      text: "#cbd5e1",
    },
  };
  const COL_ANGLE = 0.84;
  const COL_COS = Math.cos(COL_ANGLE);
  const COL_SIN = Math.sin(COL_ANGLE);

  function lerp(a, b, t) {
    return a + (b - a) * t;
  }

  function easeInOutCubic(t) {
    return t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2;
  }

  // Spread 1D sorted coordinates so neighbours stay at least `minGap` apart
  // while staying close to their target coordinates inside `[lo, hi]`.
  function spreadPositions(xs, minGap, lo, hi) {
    const n = xs.length;
    if (n === 0) return [];
    const order = xs.map((v, i) => ({ v, i })).sort((a, b) => a.v - b.v);
    const out = order.map((o) => o.v);
    for (let k = 1; k < n; k++) {
      if (out[k] - out[k - 1] < minGap) out[k] = out[k - 1] + minGap;
    }
    if (out[n - 1] > hi) {
      out[n - 1] = hi;
      for (let k = n - 2; k >= 0; k--) {
        if (out[k + 1] - out[k] < minGap) out[k] = out[k + 1] - minGap;
      }
    }
    if (out[0] < lo) {
      out[0] = lo;
      for (let k = 1; k < n; k++) {
        if (out[k] - out[k - 1] < minGap) out[k] = out[k - 1] + minGap;
      }
    }
    const res = new Array(n);
    for (let k = 0; k < n; k++) res[order[k].i] = out[k];
    return res;
  }

  function activeLayers(view) {
    return view.mode === "mask" && view.data.mask
      ? view.data.mask.layers
      : view.data.layers;
  }

  function activeStipples(view) {
    return view.mode === "mask" && view.data.mask
      ? view.data.mask.stipples
      : view.data.stipples;
  }

  function activeGroups(view) {
    return view.mode === "mask" && view.data.mask
      ? view.data.mask.groups
      : view.data.groups;
  }

  // Cached CanvasPattern for one KLayout stipple index & fill colour.
  function stipplePatternFrom(view, stipples, cache, index, colour) {
    const key = `${index} ${colour}`;
    let pattern = cache.get(key);
    if (pattern) return pattern;
    const rows = stipples[index];
    if (!rows || rows.length === 0 || rows[0].length === 0) return null;
    const source = view.canvas.ownerDocument.createElement("canvas");
    source.width = rows[0].length;
    source.height = rows.length;
    const ctx = source.getContext("2d");
    ctx.fillStyle = colour;
    for (let y = 0; y < rows.length; y++) {
      const row = rows[y];
      for (let x = 0; x < row.length; x++) {
        if (row[x] === "*") ctx.fillRect(x, y, 1, 1);
      }
    }
    pattern = {
      canvasPattern: view.context.createPattern(source, "repeat"),
      period: [rows[0].length, rows.length],
    };
    cache.set(key, pattern);
    return pattern;
  }

  function fillLayerPathWith(view, ctx, layer, stipples, cache) {
    if (layer.stipple === -1) return;
    if (layer.stipple === null) {
      ctx.save();
      ctx.globalAlpha = 0.35;
      ctx.fillStyle = layer.fill;
      ctx.fill("nonzero");
      ctx.restore();
      return;
    }
    const pattern = stipplePatternFrom(
      view,
      stipples,
      cache,
      layer.stipple,
      layer.fill,
    );
    if (!pattern) return;
    const ratio = view.ratio;
    const [w, h] = pattern.period;
    if (pattern.canvasPattern && pattern.canvasPattern.setTransform) {
      pattern.canvasPattern.setTransform({
        a: ratio,
        b: 0,
        c: 0,
        d: ratio,
        e: G.modulo(Math.round(view.stippleX), w * ratio),
        f: G.modulo(
          Math.round(view.stippleY) + layer.offset * ratio,
          h * ratio,
        ),
      });
    }
    ctx.imageSmoothingEnabled = false;
    ctx.fillStyle = pattern.canvasPattern;
    ctx.fill("nonzero");
  }

  function fillLayerPath(view, ctx, layer) {
    fillLayerPathWith(view, ctx, layer, view.data.stipples, view.patterns);
  }

  function strokeLayerPath(view, ctx, layer) {
    if (layer.width <= 0) return;
    const lw = layer.width * Math.max(1, Math.round(view.ratio));
    ctx.save();
    ctx.strokeStyle = layer.frame;
    ctx.lineWidth = lw === 1 ? 1 + 1 / 1024 : lw;
    if (layer.dash) {
      const pattern = G.dashes(layer.dash, lw);
      if (pattern.length > 0) ctx.setLineDash(pattern);
    }
    ctx.stroke();
    ctx.restore();
  }

  function decodeMask(raw) {
    const mask = G.decode(raw);
    if (!mask) return null;
    const usedMaskSources = new Set();
    for (const st of mask.structures) {
      for (const [src, sh] of st.byLayer.entries()) {
        if (
          sh.rectangles.length > 0 ||
          sh.polygons.length > 0 ||
          sh.absolute.length > 0
        ) {
          usedMaskSources.add(src);
        }
      }
      for (const lbl of st.labels) {
        usedMaskSources.add(lbl.layer);
      }
    }
    for (const layer of mask.layers) {
      layer.empty = !layer.sources.some((src) => usedMaskSources.has(src));
      if (layer.empty) layer.visible = false;
    }
    return mask;
  }

  function decode(raw) {
    const layers = (raw.layers || []).map(
      ([
        layer,
        datatype,
        name,
        fill,
        frame,
        visible,
        stipple,
        width,
        dash,
        transparent,
        xfill,
        group,
        sources,
        offset,
      ]) => ({
        layer,
        datatype,
        name,
        fill,
        frame,
        visible: visible === 1,
        stipple,
        width,
        dash,
        transparent: transparent === 1,
        xfill: xfill === 1,
        group,
        sources,
        offset,
      }),
    );
    const decodePolys = (list) =>
      list.map(([layer, loops, net, device, entity, gdsKey = null]) => ({
        layer,
        loops,
        net,
        device,
        entity,
        gdsKey,
      }));
    const morph = (raw.morph || []).map(
      ([
        layer,
        l0,
        l1,
        l2,
        l3,
        p0,
        p1,
        p2,
        p3,
        net,
        device,
        entity,
        group,
      ]) => ({
        layer,
        l: [l0, l1, l2, l3],
        p: [p0, p1, p2, p3],
        net,
        device,
        entity,
        group: group === undefined ? null : group,
      }),
    );
    const morphByLayer = layers.map(() => []);
    for (const item of morph) {
      if (item.layer >= 0 && item.layer < morphByLayer.length) {
        morphByLayer[item.layer].push(item);
      }
    }
    const labels = (raw.labels || []).map(
      ([
        text,
        kind,
        lx,
        ly,
        px,
        py,
        color,
        layer,
        net,
        device,
        entity,
        priority,
      ]) => ({
        text,
        kind,
        l: [lx, ly],
        p: [px, py],
        color,
        layer,
        net,
        device,
        entity,
        priority,
      }),
    );
    const entities = (raw.entities || []).map((e) => ({
      ...e,
      freedom: e.freedom || "",
      heldBy: e.heldBy || [],
      leftOpen: e.leftOpen || [],
      propNote: e.propNote || "",
      mates: e.mates || [],
      nbrs: e.nbrs || [],
      unord: e.unord || [],
      statements: e.statements || [],
      overlays: e.overlays || [],
    }));
    const lPolys = decodePolys(raw.lPolys || []);
    const pPolys = decodePolys(raw.pPolys || []);
    const lMerged = raw.lMerged ? decodePolys(raw.lMerged) : lPolys;
    const pMerged = raw.pMerged ? decodePolys(raw.pMerged) : pPolys;
    const maskPolys = decodePolys(raw.maskPolys || []);
    const maskKeyLayers =
      raw.maskKeyLayers && typeof raw.maskKeyLayers === "object"
        ? raw.maskKeyLayers
        : null;
    const usedLayers = new Set();
    for (const item of lPolys) usedLayers.add(item.layer);
    for (const item of pPolys) usedLayers.add(item.layer);
    for (const item of lMerged) usedLayers.add(item.layer);
    for (const item of pMerged) usedLayers.add(item.layer);
    for (const item of morph) usedLayers.add(item.layer);
    layers.forEach((layer, idx) => {
      layer.empty = !usedLayers.has(idx);
      if (layer.empty) layer.visible = false;
    });
    const hasLogical = raw.hasLogical !== false;
    const hasProp = Boolean(raw.hasProp);
    const hasMaskGeometry =
      raw.hasMaskGeometry === undefined ? null : Boolean(raw.hasMaskGeometry);
    const mask = decodeMask(raw.mask);
    const initialMode =
      raw.initialMode ||
      (hasLogical ? "logical" : hasProp ? "prop" : mask ? "mask" : "logical");
    return {
      title: raw.title || "",
      pdk: raw.pdk || "",
      hasLogical,
      hasProp,
      hasMaskGeometry,
      initialMode,
      unit: raw.unit || 1e-3,
      lExtent: raw.lExtent || [-100, -100, 100, 100],
      pExtent: raw.pExtent || [-1000, -1000, 1000, 1000],
      cellL: raw.cellL || raw.lExtent || [-100, -100, 100, 100],
      cellP: raw.cellP || raw.pExtent || [-1000, -1000, 1000, 1000],
      layers,
      stipples: raw.stipples || [],
      groups: raw.groups || [],
      frames: raw.frames || [],
      rowGroups: raw.rowGroups || [],
      axes: raw.axes || [],
      colHeaders: raw.colHeaders || [],
      trackHeaders: raw.trackHeaders || [],
      rowHeaders: raw.rowHeaders || [],
      gapLabels: raw.gapLabels || [],
      vias: raw.vias || [],
      morph,
      morphByLayer,
      lPolys,
      pPolys,
      lMerged,
      pMerged,
      maskPolys,
      maskKeyLayers,
      devices: raw.devices || [],
      nets: raw.nets || [],
      statements: raw.statements || [],
      entities,
      labels,
      mask,
    };
  }

  // Reserve dynamic CSS-pixel margins for top column headers, left tracks,
  // right rows, and bottom multi-frame captions. Shared across Logical,
  // Proportional, and Mask modes so Mask's Fit zoom and position match
  // Proportional 1:1 with zero shift when toggling between them.
  function marginBox(view) {
    const r = view.ratio;
    const d = view.data;
    if (!d.hasLogical && !d.hasProp) {
      const m = 10 * r;
      return { left: m, right: m, top: m, bottom: m };
    }
    const cw = view.canvas.width / r;
    const ch = view.canvas.height / r;
    const hasCols = d.colHeaders.length > 0;
    const hasLeftTracks = d.trackHeaders.some((tr) => tr.margin);
    const hasRightRows = d.rowHeaders.some((rh) => rh.margin);
    const hasFrameCaps = d.frames.length > 1;
    const topCss = hasCols
      ? d.colHeaders.length <= 5
        ? 46
        : Math.min(112, Math.max(86, ch * 0.23))
      : 18;
    const leftCss = hasLeftTracks
      ? cw < 520
        ? Math.max(46, Math.min(78, cw * 0.17))
        : Math.min(132, Math.max(80, cw * 0.16))
      : 18;
    const rightCss = hasRightRows
      ? cw < 520
        ? Math.max(52, Math.min(82, cw * 0.19))
        : Math.min(118, Math.max(82, cw * 0.15))
      : 18;
    const bottomCss = hasFrameCaps ? 30 : 18;
    return {
      left: leftCss * r,
      right: rightCss * r,
      top: topCss * r,
      bottom: bottomCss * r,
    };
  }

  // World-relative spread X positions and horizontal label extent for the top
  // column header strip. Independent of `view.x` and `view.y` so `panBounds`
  // and `drawRails` agree cleanly with no feedback or jumps.
  function columnLayout(view) {
    const d = view.data;
    if (view.mode === "mask" || d.colHeaders.length === 0) return null;
    const t = view.modeT;
    const r = view.ratio;
    const angled = d.colHeaders.length > 5;
    const cb = currentCellBox(view);
    const cellLeftRel = cb[0] * view.scale;
    const cellRightRel = cb[2] * view.scale;
    const rawRelXs = d.colHeaders.map((c) => lerp(c.lx, c.px, t) * view.scale);
    const ctx = view.context;
    ctx.save();
    ctx.font = `500 ${9.5 * r}px ${MONO}`;
    const textWs = new Array(d.colHeaders.length);
    let maxHorizW = 48 * r;
    for (let i = 0; i < d.colHeaders.length; i++) {
      const c = d.colHeaders[i];
      const txt = c.pin ? `${c.name} · pin` : c.name;
      const tw = ctx.measureText(txt).width;
      textWs[i] = tw;
      if (!angled) {
        maxHorizW = Math.max(maxHorizW, tw + 18 * r);
      }
    }
    ctx.restore();
    const minPitch = angled ? 15 * r : maxHorizW;
    let lo = cellLeftRel - 6 * r;
    let hi = cellRightRel + 6 * r;
    const need = (d.colHeaders.length - 1) * minPitch;
    if (need > hi - lo) {
      const mid = (lo + hi) * 0.5;
      lo = mid - need * 0.5;
      hi = mid + need * 0.5;
    }
    const spreadRelXs = spreadPositions(rawRelXs, minPitch, lo, hi);
    let minHeaderRel = Infinity;
    let maxHeaderRel = -Infinity;
    for (let i = 0; i < d.colHeaders.length; i++) {
      const sx = spreadRelXs[i];
      const tw = textWs[i];
      const leftEdge = angled ? sx - 8 * r : sx - tw * 0.5 - 6 * r;
      const rightEdge = angled
        ? sx + tw * COL_COS + 10 * r
        : sx + tw * 0.5 + 6 * r;
      if (leftEdge < minHeaderRel) minHeaderRel = leftEdge;
      if (rightEdge > maxHeaderRel) maxHeaderRel = rightEdge;
    }
    return {
      angled,
      rawRelXs,
      spreadRelXs,
      textWs,
      minHeaderRel,
      maxHeaderRel,
    };
  }

  // Shared physical world extent `[x0, y0, x1, y1]` for Proportional and Mask
  // modes so both share the exact same Fit scale, position, and zoom bounds.
  function physicalExtent(view) {
    const p = view.data.pExtent;
    if (!view.data.mask) return p;
    const m = view.data.mask;
    const s = m.unit / view.data.unit;
    const e = m.extent || [0, 0, 0, 0];
    if (!view.data.hasProp) {
      return [e[0] * s, e[1] * s, e[2] * s, e[3] * s];
    }
    return [
      Math.min(p[0], e[0] * s),
      Math.min(p[1], e[1] * s),
      Math.max(p[2], e[2] * s),
      Math.max(p[3], e[3] * s),
    ];
  }

  // Current scene extent `[x0, y0, x1, y1]` in active world coordinates.
  function currentExtent(view) {
    const P = physicalExtent(view);
    if (view.mode === "mask") return P;
    const L = view.data.lExtent;
    const t = view.modeT;
    if (t <= 0) return L;
    if (t >= 1) return P;
    return [
      lerp(L[0], P[0], t),
      lerp(L[1], P[1], t),
      lerp(L[2], P[2], t),
      lerp(L[3], P[3], t),
    ];
  }

  function currentCellBox(view) {
    const L = view.data.cellL;
    const P = view.data.cellP;
    const t = view.modeT;
    if (t <= 0) return L;
    if (t >= 1) return P;
    return [
      lerp(L[0], P[0], t),
      lerp(L[1], P[1], t),
      lerp(L[2], P[2], t),
      lerp(L[3], P[3], t),
    ];
  }

  function fitMetrics(view) {
    const { canvas } = view;
    const m = marginBox(view);
    const [x0, y0, x1, y1] = currentExtent(view);
    const w = Math.max(x1 - x0, 1);
    const h = Math.max(y1 - y0, 1);
    const availW = Math.max(24, canvas.width - m.left - m.right);
    const availH = Math.max(24, canvas.height - m.top - m.bottom);
    const scale = Math.max(Math.min(availW / w, availH / h), Number.MIN_VALUE);
    return {
      scale,
      x: m.left + availW / 2 - ((x0 + x1) / 2) * scale,
      y: m.top + availH / 2 + ((y0 + y1) / 2) * scale,
    };
  }

  // Ratio `fitScale(Logical) / fitScale(Proportional)` used to reparameterize
  // `modeT` so screen-space visual progress `w ∈ [0, 1]` eases symmetrically in
  // both Logical -> Proportional and Proportional -> Logical directions despite
  // the large coordinate scale ratio between logical units and nanometers.
  function morphScaleRatio(view) {
    const m = marginBox(view);
    const availW = Math.max(24, view.canvas.width - m.left - m.right);
    const availH = Math.max(24, view.canvas.height - m.top - m.bottom);
    const L = view.data.lExtent;
    const P = physicalExtent(view);
    const sL = Math.min(
      availW / Math.max(L[2] - L[0], 1),
      availH / Math.max(L[3] - L[1], 1),
    );
    const sP = Math.min(
      availW / Math.max(P[2] - P[0], 1),
      availH / Math.max(P[3] - P[1], 1),
    );
    if (!(sL > 0 && sP > 0)) return 1;
    return Math.max(1e-3, sL / sP);
  }

  function modeTFromVisual(view, w) {
    if (w <= 0) return 0;
    if (w >= 1) return 1;
    const ratio = morphScaleRatio(view);
    return w / (ratio * (1 - w) + w);
  }

  function visualFromModeT(view, t) {
    if (t <= 0) return 0;
    if (t >= 1) return 1;
    const ratio = morphScaleRatio(view);
    return (ratio * t) / (1 - t + ratio * t);
  }

  function maxScaleFor(view) {
    const { canvas } = view;
    const m = marginBox(view);
    const [x0, y0, x1, y1] = currentExtent(view);
    const spanX = Math.max(x1 - x0, 1);
    const spanY = Math.max(y1 - y0, 1);
    const boxW = Math.max(24, canvas.width - m.left - m.right);
    const boxH = Math.max(24, canvas.height - m.top - m.bottom);
    const scrollRoom = (MAX_SCROLL - 1) * view.ratio;
    const byScroll = Math.min(
      (boxW + scrollRoom) / spanX,
      (boxH + scrollRoom) / spanY,
    );
    if (view.mode === "mask") {
      const mask = view.data.mask;
      const scaleToWorld = mask ? mask.unit / view.data.unit : 1;
      const byDbu =
        (100 * view.ratio) / Math.max(scaleToWorld, Number.MIN_VALUE);
      return Math.max(view.fitScale, Math.min(byScroll, byDbu));
    }
    const byMult = view.fitScale * MAX_ZOOM_MULT;
    return Math.max(view.fitScale, Math.min(byMult, byScroll));
  }

  function panBounds(view) {
    const { canvas } = view;
    const m = marginBox(view);
    const [x0, y0, x1, y1] = currentExtent(view);
    const w = (x1 - x0) * view.scale;
    const h = (y1 - y0) * view.scale;
    const boxW = Math.max(24, canvas.width - m.left - m.right);
    const boxH = Math.max(24, canvas.height - m.top - m.bottom);
    let minX;
    let maxX;
    if (w <= boxW + 1e-6) {
      minX = maxX = m.left + boxW / 2 - ((x0 + x1) / 2) * view.scale;
    } else {
      minX = canvas.width - m.right - x1 * view.scale;
      maxX = m.left - x0 * view.scale;
    }
    let minY;
    let maxY;
    if (h <= boxH + 1e-6) {
      minY = maxY = m.top + boxH / 2 + ((y0 + y1) / 2) * view.scale;
    } else {
      minY = canvas.height - m.bottom + y0 * view.scale;
      maxY = m.top + y1 * view.scale;
    }
    const colLay = columnLayout(view);
    if (colLay) {
      const pad = 8 * view.ratio;
      if (maxX + colLay.minHeaderRel < pad) {
        maxX = pad - colLay.minHeaderRel;
      }
      if (minX + colLay.maxHeaderRel > canvas.width - pad) {
        minX = canvas.width - pad - colLay.maxHeaderRel;
      }
    }
    // While carrying camera coordinates across a zoomed Proportional <-> Mask
    // toggle, expand panBounds just enough to hold the carried origin so the
    // diagram never jumps vertically or horizontally at margins.
    if (view.carryBounds && !view.fitted) {
      const cb = view.carryBounds;
      if (cb.minX < minX) minX = cb.minX;
      if (cb.maxX > maxX) maxX = cb.maxX;
      if (cb.minY < minY) minY = cb.minY;
      if (cb.maxY > maxY) maxY = cb.maxY;
    }
    return {
      minX,
      maxX,
      rangeX: maxX - minX,
      minY,
      maxY,
      rangeY: maxY - minY,
    };
  }

  function relaxCarryBounds(view) {
    if (!view.carryBounds) return;
    const saved = view.carryBounds;
    view.carryBounds = null;
    const native = panBounds(view);
    const next = {
      minX: Math.min(native.minX, Math.max(saved.minX, view.x)),
      maxX: Math.max(native.maxX, Math.min(saved.maxX, view.x)),
      minY: Math.min(native.minY, Math.max(saved.minY, view.y)),
      maxY: Math.max(native.maxY, Math.min(saved.maxY, view.y)),
    };
    if (
      next.minX >= native.minX - 0.5 &&
      next.maxX <= native.maxX + 0.5 &&
      next.minY >= native.minY - 0.5 &&
      next.maxY <= native.maxY + 0.5
    ) {
      view.carryBounds = null;
    } else {
      view.carryBounds = next;
    }
  }

  function clamp(view, x, y) {
    const b = panBounds(view);
    return [
      Math.min(b.maxX, Math.max(b.minX, x)),
      Math.min(b.maxY, Math.max(b.minY, y)),
    ];
  }

  function canPan(view) {
    const b = panBounds(view);
    return b.rangeX > 0 || b.rangeY > 0;
  }

  function syncControls(view) {
    const maxS = maxScaleFor(view);
    const atFit = view.fitted || view.scale <= view.fitScale * 1.001;
    const atMax = view.scale >= maxS / 1.001;
    if (view.zoomOut) view.zoomOut.disabled = atFit;
    if (view.fitBtn) view.fitBtn.disabled = atFit;
    if (view.zoomIn) view.zoomIn.disabled = atMax;
    if (view.legend) {
      // Preserve legend layout height across mode switches so toggling
      // Proportional <-> Mask never resizes the canvas or shifts the diagram.
      view.legend.style.visibility = view.mode === "mask" ? "hidden" : "";
      view.legend.setAttribute(
        "aria-hidden",
        view.mode === "mask" ? "true" : "false",
      );
    }
    if (!view.dragging) {
      const cursor = view.hoverHit ? "pointer" : canPan(view) ? "" : "default";
      if (view.scroller) view.scroller.style.cursor = cursor;
      view.canvas.style.cursor = cursor;
    }
  }

  function syncScroller(view) {
    const { scroller, spacer, canvas } = view;
    if (!scroller || !spacer) return;
    const b = panBounds(view);
    const viewW = canvas.width / view.ratio;
    const viewH = canvas.height / view.ratio;
    const targetMaxX =
      b.rangeX > 0 ? Math.min(MAX_SCROLL, Math.ceil(b.rangeX / view.ratio)) : 0;
    const targetMaxY =
      b.rangeY > 0 ? Math.min(MAX_SCROLL, Math.ceil(b.rangeY / view.ratio)) : 0;
    if (targetMaxX === 0 && targetMaxY === 0) {
      spacer.style.width = "0px";
      spacer.style.height = "0px";
    } else {
      spacer.style.width = `${targetMaxX > 0 ? viewW + targetMaxX : 1}px`;
      spacer.style.height = `${targetMaxY > 0 ? viewH + targetMaxY : 1}px`;
    }
    const maxScrollX =
      targetMaxX > 0
        ? scroller.scrollWidth > scroller.clientWidth
          ? scroller.scrollWidth - scroller.clientWidth
          : targetMaxX
        : 0;
    const maxScrollY =
      targetMaxY > 0
        ? scroller.scrollHeight > scroller.clientHeight
          ? scroller.scrollHeight - scroller.clientHeight
          : targetMaxY
        : 0;
    view.scrollMaxX = maxScrollX;
    view.scrollMaxY = maxScrollY;
    scroller.scrollLeft =
      maxScrollX > 0 ? ((b.maxX - view.x) / b.rangeX) * maxScrollX : 0;
    scroller.scrollTop =
      maxScrollY > 0 ? ((b.maxY - view.y) / b.rangeY) * maxScrollY : 0;
    view.syncedLeft = scroller.scrollLeft;
    view.syncedTop = scroller.scrollTop;
  }

  function viewportAnchor(view) {
    const m = marginBox(view);
    const availW = Math.max(24, view.canvas.width - m.left - m.right);
    const availH = Math.max(24, view.canvas.height - m.top - m.bottom);
    return [m.left + availW * 0.5, m.top + availH * 0.5];
  }

  function captureCamera(view) {
    if (view.fitted) {
      return { fitted: true };
    }
    const fitted = fitMetrics(view);
    const ext = currentExtent(view);
    const w = Math.max(ext[2] - ext[0], 1);
    const h = Math.max(ext[3] - ext[1], 1);
    const [cx, cy] = viewportAnchor(view);
    const [wx, wy] = deviceToWorld(view, cx, cy);
    return {
      fitted: false,
      zoomRatio: Math.max(1, view.scale / fitted.scale),
      u: (wx - ext[0]) / w,
      v: (wy - ext[1]) / h,
    };
  }

  function syncAnimCam(view) {
    if (view.animating) {
      view.animCam = captureCamera(view);
    }
  }

  function applyFit(view) {
    if (view.destroyed) return false;
    view.carryBounds = null;
    const fitted = fitMetrics(view);
    const changed =
      !view.fitted ||
      view.scale !== fitted.scale ||
      view.x !== fitted.x ||
      view.y !== fitted.y ||
      view.stippleX !== fitted.x ||
      view.stippleY !== fitted.y;
    view.scale = fitted.scale;
    view.fitScale = fitted.scale;
    view.x = fitted.x;
    view.y = fitted.y;
    view.stippleX = fitted.x;
    view.stippleY = fitted.y;
    view.fitted = true;
    syncAnimCam(view);
    syncScroller(view);
    syncControls(view);
    refreshReadout(view);
    return changed;
  }

  function applyCamera(view, cam) {
    if (!cam || cam.fitted || cam.zoomRatio <= 1.001) {
      return applyFit(view);
    }
    view.carryBounds = null;
    const fitted = fitMetrics(view);
    view.fitScale = fitted.scale;
    const maxS = maxScaleFor(view);
    const scale = Math.min(
      maxS,
      Math.max(fitted.scale, fitted.scale * cam.zoomRatio),
    );
    view.scale = scale;
    view.fitted = false;
    const ext = currentExtent(view);
    const w = Math.max(ext[2] - ext[0], 1);
    const h = Math.max(ext[3] - ext[1], 1);
    const [cx, cy] = viewportAnchor(view);
    const wx = ext[0] + cam.u * w;
    const wy = ext[1] + cam.v * h;
    [view.x, view.y] = clamp(view, cx - wx * scale, cy + wy * scale);
    syncScroller(view);
    syncControls(view);
    refreshReadout(view);
    return true;
  }

  function zoom(view, factor, px, py) {
    if (!(factor > 0)) return false;
    view.carryBounds = null;
    const maxS = maxScaleFor(view);
    const raw = view.scale * factor;
    let target = Number.isFinite(raw)
      ? Math.min(maxS, Math.max(view.fitScale, raw))
      : maxS;
    if (factor < 1 && target <= view.fitScale * 1.001) {
      return applyFit(view);
    }
    if (factor > 1 && target >= maxS / 1.001) {
      target = maxS;
    }
    const actual = target / view.scale;
    if (Math.abs(actual - 1) <= 1e-9) return false;
    const nx = px - (px - view.x) * actual;
    const ny = py - (py - view.y) * actual;
    view.scale = target;
    view.fitted = false;
    [view.x, view.y] = clamp(view, nx, ny);
    syncAnimCam(view);
    syncScroller(view);
    syncControls(view);
    refreshReadout(view);
    return true;
  }

  function pinchTransform(view, factor, prevX, prevY, curX, curY) {
    if (!(factor > 0)) return false;
    view.carryBounds = null;
    const maxS = maxScaleFor(view);
    const raw = view.scale * factor;
    let target = Number.isFinite(raw)
      ? Math.min(maxS, Math.max(view.fitScale, raw))
      : maxS;
    if (factor < 1 && target <= view.fitScale * 1.001) {
      return applyFit(view);
    }
    if (factor > 1 && target >= maxS / 1.001) {
      target = maxS;
    }
    const actual = target / view.scale;
    const zoomOnlyX = prevX - (prevX - view.x) * actual;
    const zoomOnlyY = prevY - (prevY - view.y) * actual;
    const nx = curX - (prevX - view.x) * actual;
    const ny = curY - (prevY - view.y) * actual;
    const prevScale = view.scale;
    const prevViewX = view.x;
    const prevViewY = view.y;
    view.scale = target;
    const [cx, cy] = clamp(view, nx, ny);
    if (
      Math.abs(actual - 1) <= 1e-9 &&
      Math.abs(cx - prevViewX) <= 1e-6 &&
      Math.abs(cy - prevViewY) <= 1e-6
    ) {
      view.scale = prevScale;
      return false;
    }
    const [zx, zy] =
      curX === prevX && curY === prevY
        ? [cx, cy]
        : clamp(view, zoomOnlyX, zoomOnlyY);
    view.x = cx;
    view.y = cy;
    view.stippleX += cx - zx;
    view.stippleY += cy - zy;
    view.fitted = false;
    syncAnimCam(view);
    syncScroller(view);
    syncControls(view);
    refreshReadout(view);
    return true;
  }

  function translate(view, dx, dy) {
    const [nx, ny] = clamp(view, view.x + dx, view.y + dy);
    const actualX = nx - view.x;
    const actualY = ny - view.y;
    if (Math.abs(actualX) <= 1e-6 && Math.abs(actualY) <= 1e-6) return false;
    view.x = nx;
    view.y = ny;
    view.stippleX += actualX;
    view.stippleY += actualY;
    relaxCarryBounds(view);
    syncAnimCam(view);
    syncScroller(view);
    refreshReadout(view);
    return true;
  }

  function worldToDevice(view, wx, wy) {
    return [wx * view.scale + view.x, view.y - wy * view.scale];
  }

  function deviceToWorld(view, px, py) {
    return [(px - view.x) / view.scale, (view.y - py) / view.scale];
  }

  function refreshReadout(view) {
    if (!view.readout) return;
    const visT = visualFromModeT(view, view.modeT);
    if (!view.lastPointer) {
      if (!view.data.hasLogical && !view.data.hasProp) {
        const [x0, y0, x1, y1] = physicalExtent(view);
        const u = view.data.unit;
        view.readout.textContent = `${((x1 - x0) * u).toFixed(2)} × ${((y1 - y0) * u).toFixed(2)} µm`;
        return;
      }
      view.readout.textContent =
        view.mode === "mask"
          ? "Mask (µm)"
          : visT >= 0.5
            ? "Proportional (µm)"
            : "Logical";
      return;
    }
    const box = view.canvas.getBoundingClientRect();
    const px = (view.lastPointer.clientX - box.left) * view.ratio;
    const py = (view.lastPointer.clientY - box.top) * view.ratio;
    const [wx, wy] = deviceToWorld(view, px, py);
    if (view.mode === "mask" || visT >= 0.5) {
      const u = view.data.unit;
      view.readout.textContent = `${(wx * u).toFixed(3)}, ${(wy * u).toFixed(3)} µm`;
    } else {
      view.readout.textContent = `${wx.toFixed(0)}, ${wy.toFixed(0)}`;
    }
  }

  // Deterministic priority-ordered 2D screen-space label placement so dense
  // diagrams never show overlapping labels at any zoom level.
  function repelLabels(items, canvasW, canvasH, ratio) {
    const pad = 3 * ratio;
    const ordered = items
      .map((item, idx) => ({ ...item, _idx: idx }))
      .sort((a, b) => b.priority - a.priority || a._idx - b._idx);

    const placed = [];
    const collides = (x, y, w, h) => {
      for (const p of placed) {
        if (
          Math.abs(x - p.x) < (w + p.w) * 0.5 + pad &&
          Math.abs(y - p.y) < (h + p.h) * 0.5 + pad
        ) {
          return true;
        }
      }
      return false;
    };

    for (const item of ordered) {
      const hw = item.w * 0.5 + pad;
      const hh = item.h * 0.5 + pad;
      const clampX = (v) => Math.max(hw, Math.min(canvasW - hw, v));
      const clampY = (v) => Math.max(hh, Math.min(canvasH - hh, v));
      const stepY = item.h + pad;
      const stepX = item.w * 0.6 + pad;
      const offsets = [
        [0, 0],
        [0, -stepY],
        [0, stepY],
        [-stepX, 0],
        [stepX, 0],
        [0, -2 * stepY],
        [0, 2 * stepY],
        [-stepX, -stepY],
        [stepX, -stepY],
        [-stepX, stepY],
        [stepX, stepY],
      ];
      if (item.priority >= 8) {
        offsets.push(
          [0, -3 * stepY],
          [0, 3 * stepY],
          [-2 * stepX, 0],
          [2 * stepX, 0],
        );
      }

      let found = null;
      for (const [ox, oy] of offsets) {
        const cx = clampX(item.ax + ox);
        const cy = clampY(item.ay + oy);
        if (!collides(cx, cy, item.w, item.h)) {
          found = { ...item, x: cx, y: cy };
          break;
        }
      }
      if (found) {
        placed.push(found);
      } else if (item.priority >= 9) {
        placed.push({ ...item, x: clampX(item.ax), y: clampY(item.ay) });
      }
    }
    return placed;
  }

  function activeFocus(view) {
    if (view.hover) return view.hover;
    if (view.focusedLayer !== null) {
      return { kind: "layer", index: view.focusedLayer };
    }
    return view.pinned || null;
  }

  // Classify how an entity relates to the active focus:
  // "hi" | "mate" | "nbr" | "unord" | null
  function entityRelation(entityIdx, focus, data) {
    if (!focus || entityIdx === null || entityIdx === undefined) return null;
    if (focus.kind === "entity") {
      if (entityIdx === focus.index) return "hi";
      const ent = data.entities[focus.index];
      if (!ent) return null;
      if (ent.mates.includes(entityIdx)) return "mate";
      if (ent.nbrs.includes(entityIdx)) return "nbr";
      if (ent.unord.includes(entityIdx)) return "unord";
      return null;
    }
    if (focus.kind === "statement") {
      const st = data.statements[focus.index];
      if (st && st.entities.includes(entityIdx)) return "hi";
      return null;
    }
    if (focus.kind === "net") {
      const ent = data.entities[entityIdx];
      if (ent && ent.net === focus.index) return "hi";
      return null;
    }
    return null;
  }

  // Classify a shape (poly or morph rect) relative to focus:
  // "hi" | "mate" | "nbr" | "unord" | null
  function shapeRelation(item, focus, data) {
    if (!focus) return "hi";
    if (focus.kind === "layer") return item.layer === focus.index ? "hi" : null;
    if (focus.kind === "device") {
      if (item.device === focus.index) return "hi";
      const dev = data.devices[focus.index];
      if (dev && dev.mate && item.device !== null) {
        const other = data.devices[item.device];
        if (other && other.name === dev.mate) return "mate";
      }
      return null;
    }
    if (focus.kind === "net") {
      if (item.net === focus.index) return "hi";
      const net = data.nets[focus.index];
      if (net && net.mate && item.net !== null) {
        const other = data.nets[item.net];
        if (other && other.name === net.mate) return "mate";
      }
      return null;
    }
    if (focus.kind === "entity") {
      const rel = entityRelation(item.entity, focus, data);
      if (rel) return rel;
      return null;
    }
    if (focus.kind === "statement") {
      const st = data.statements[focus.index];
      if (!st) return null;
      if (item.net !== null && st.nets.includes(item.net)) return "hi";
      if (item.device !== null && st.devices.includes(item.device)) return "hi";
      if (item.entity !== null && st.entities.includes(item.entity))
        return "hi";
      return null;
    }
    return "hi";
  }

  const MORPH_UNION_SCALE = 10;

  function mergeSpans(spans) {
    if (spans.length === 0) return spans;
    spans.sort((a, b) => a[0] - b[0] || a[1] - b[1]);
    let write = 0;
    for (let read = 1; read < spans.length; read++) {
      if (spans[read][0] <= spans[write][1]) {
        if (spans[read][1] > spans[write][1]) {
          spans[write][1] = spans[read][1];
        }
      } else {
        write += 1;
        spans[write] = spans[read];
      }
    }
    spans.length = write + 1;
    return spans;
  }

  function diffSpans(a, b) {
    const out = [];
    let j = 0;
    for (let i = 0; i < a.length; i++) {
      let lo = a[i][0];
      const hi = a[i][1];
      while (j < b.length && b[j][1] <= lo) j += 1;
      let k = j;
      while (k < b.length && b[k][0] < hi) {
        if (b[k][0] > lo) out.push([lo, b[k][0]]);
        if (b[k][1] > lo) lo = b[k][1];
        if (lo >= hi) break;
        k += 1;
      }
      if (lo < hi) out.push([lo, hi]);
    }
    return out;
  }

  function pickTurn(currX, currY, inDx, inDy, candidates) {
    if (candidates.length === 1) return 0;
    const leftX = -inDy;
    const leftY = inDx;
    const rightX = inDy;
    const rightY = -inDx;
    let bestIdx = 0;
    let bestScore = 4;
    for (let i = 0; i < candidates.length; i++) {
      const dx = Math.sign(candidates[i][0] - currX);
      const dy = Math.sign(candidates[i][1] - currY);
      const score =
        dx === leftX && dy === leftY
          ? 0
          : dx === inDx && dy === inDy
            ? 1
            : dx === rightX && dy === rightY
              ? 2
              : 3;
      if (score < bestScore) {
        bestScore = score;
        bestIdx = i;
      }
    }
    return bestIdx;
  }

  function simplifyLoop(ring) {
    if (ring.length < 3) return ring;
    let cur = ring;
    let changed = true;
    while (changed && cur.length >= 3) {
      changed = false;
      const next = [];
      const n = cur.length;
      for (let i = 0; i < n; i++) {
        const prev = cur[(i + n - 1) % n];
        const pt = cur[i];
        const after = cur[(i + 1) % n];
        const collinear =
          (prev[0] === pt[0] && pt[0] === after[0]) ||
          (prev[1] === pt[1] && pt[1] === after[1]);
        const dup = prev[0] === pt[0] && prev[1] === pt[1];
        if (!collinear && !dup) {
          next.push(pt);
        } else {
          changed = true;
        }
      }
      cur = next;
    }
    return cur;
  }

  // Exact orthogonal rectangle union in quantized integer coordinates (port of
  // `union.rs`) so morph frames `0 < t < 1` have zero interior metal seams.
  function unionRects(rects, invScale) {
    if (rects.length === 0) return [];
    if (rects.length === 1) {
      const [x0, y0, x1, y1] = rects[0];
      return [
        [
          x0 * invScale,
          y0 * invScale,
          x1 * invScale,
          y0 * invScale,
          x1 * invScale,
          y1 * invScale,
          x0 * invScale,
          y1 * invScale,
        ],
      ];
    }
    const rawYs = new Array(rects.length * 2);
    for (let i = 0; i < rects.length; i++) {
      rawYs[i * 2] = rects[i][1];
      rawYs[i * 2 + 1] = rects[i][3];
    }
    rawYs.sort((a, b) => a - b);
    const ys = [rawYs[0]];
    for (let i = 1; i < rawYs.length; i++) {
      if (rawYs[i] !== rawYs[i - 1]) ys.push(rawYs[i]);
    }

    const horizontal = [];
    const verticalByX = new Map();
    const pushVert = (x, seg) => {
      let arr = verticalByX.get(x);
      if (!arr) {
        arr = [];
        verticalByX.set(x, arr);
      }
      arr.push(seg);
    };

    let prev = [];
    for (let slab = 0; slab < ys.length; slab++) {
      const y = ys[slab];
      let cur = [];
      if (slab + 1 < ys.length) {
        const yNext = ys[slab + 1];
        for (let i = 0; i < rects.length; i++) {
          const r = rects[i];
          if (r[1] <= y && r[3] >= yNext) cur.push([r[0], r[2]]);
        }
        cur = mergeSpans(cur);
        for (let i = 0; i < cur.length; i++) {
          const [x0, x1] = cur[i];
          pushVert(x1, [y, yNext, 1]);
          pushVert(x0, [y, yNext, 0]);
        }
      }
      for (const [a, b] of diffSpans(cur, prev)) {
        horizontal.push([a, y, b, y]);
      }
      for (const [a, b] of diffSpans(prev, cur)) {
        horizontal.push([b, y, a, y]);
      }
      prev = cur;
    }

    const adj = new Map();
    const startCoords = new Map();
    const addEdge = (sx, sy, ex, ey) => {
      const k = `${sx},${sy}`;
      let list = adj.get(k);
      if (!list) {
        list = [];
        adj.set(k, list);
        startCoords.set(k, [sx, sy]);
      }
      list.push([ex, ey]);
    };
    for (const [sx, sy, ex, ey] of horizontal) {
      addEdge(sx, sy, ex, ey);
    }
    for (const [x, segs] of verticalByX) {
      segs.sort((a, b) => a[2] - b[2] || a[0] - b[0]);
      let idx = 0;
      while (idx < segs.length) {
        const y0 = segs[idx][0];
        let y1 = segs[idx][1];
        const up = segs[idx][2];
        idx += 1;
        while (
          idx < segs.length &&
          segs[idx][2] === up &&
          segs[idx][0] === y1
        ) {
          y1 = segs[idx][1];
          idx += 1;
        }
        if (up) {
          addEdge(x, y0, x, y1);
        } else {
          addEdge(x, y1, x, y0);
        }
      }
    }

    const loops = [];
    for (const [startKey, startPt] of startCoords) {
      const startList = adj.get(startKey);
      while (startList && startList.length > 0) {
        let curr = startList.shift();
        let prevPt = startPt;
        const ring = [startPt];
        while (curr[0] !== startPt[0] || curr[1] !== startPt[1]) {
          ring.push(curr);
          const inDx = Math.sign(curr[0] - prevPt[0]);
          const inDy = Math.sign(curr[1] - prevPt[1]);
          const candidates = adj.get(`${curr[0]},${curr[1]}`);
          if (!candidates || candidates.length === 0) break;
          const pick = pickTurn(curr[0], curr[1], inDx, inDy, candidates);
          const next = candidates.splice(pick, 1)[0];
          prevPt = curr;
          curr = next;
        }
        const clean = simplifyLoop(ring);
        if (clean.length >= 4) {
          const flat = new Array(clean.length * 2);
          for (let i = 0; i < clean.length; i++) {
            flat[i * 2] = clean[i][0] * invScale;
            flat[i * 2 + 1] = clean[i][1] * invScale;
          }
          loops.push(flat);
        }
      }
    }
    return loops;
  }

  function collectShapeLoops(view, layerIndex, predicate, merged) {
    const t = view.modeT;
    const out = [];
    if (t <= 1e-9 || t >= 1 - 1e-9) {
      const polys =
        t <= 1e-9
          ? merged
            ? view.data.lMerged
            : view.data.lPolys
          : merged
            ? view.data.pMerged
            : view.data.pPolys;
      for (const poly of polys) {
        if (poly.layer !== layerIndex || !predicate(poly)) continue;
        for (const ring of poly.loops) {
          if (ring.length >= 6) out.push(ring);
        }
      }
      return out;
    }

    const list = view.data.morphByLayer[layerIndex];
    if (!list || list.length === 0) return out;
    const buckets = new Map();
    for (let i = 0; i < list.length; i++) {
      const m = list[i];
      if (!predicate(m)) continue;
      const x0 = lerp(m.l[0], m.p[0], t);
      const y0 = lerp(m.l[1], m.p[1], t);
      const x1 = lerp(m.l[2], m.p[2], t);
      const y1 = lerp(m.l[3], m.p[3], t);
      if (x1 <= x0 || y1 <= y0) continue;
      const qx0 = Math.round(x0 * MORPH_UNION_SCALE);
      const qy0 = Math.round(y0 * MORPH_UNION_SCALE);
      let qx1 = Math.round(x1 * MORPH_UNION_SCALE);
      let qy1 = Math.round(y1 * MORPH_UNION_SCALE);
      if (qx1 <= qx0) qx1 = qx0 + 1;
      if (qy1 <= qy0) qy1 = qy0 + 1;
      const entityKey = !merged || m.device !== null ? m.entity : null;
      const key = `${m.group ?? ""}|${m.net ?? ""}|${m.device ?? ""}|${entityKey ?? ""}`;
      let arr = buckets.get(key);
      if (!arr) {
        arr = [];
        buckets.set(key, arr);
      }
      arr.push([qx0, qy0, qx1, qy1]);
    }
    const inv = 1 / MORPH_UNION_SCALE;
    for (const rects of buckets.values()) {
      for (const ring of unionRects(rects, inv)) {
        out.push(ring);
      }
    }
    return out;
  }

  function loopsBounds(view, loops) {
    let drawn = false;
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (let i = 0; i < loops.length; i++) {
      const ring = loops[i];
      if (ring.length < 6) continue;
      for (let k = 0; k < ring.length; k += 2) {
        const [sx, sy] = worldToDevice(view, ring[k], ring[k + 1]);
        if (sx < minX) minX = sx;
        if (sy < minY) minY = sy;
        if (sx > maxX) maxX = sx;
        if (sy > maxY) maxY = sy;
      }
      drawn = true;
    }
    return { drawn, minX, minY, maxX, maxY };
  }

  function traceShapeLoops(view, ctx, loops) {
    let drawn = false;
    ctx.beginPath();
    for (let i = 0; i < loops.length; i++) {
      const ring = loops[i];
      if (ring.length < 6) continue;
      const [sx, sy] = worldToDevice(view, ring[0], ring[1]);
      ctx.moveTo(Math.round(sx), Math.round(sy));
      for (let k = 2; k < ring.length; k += 2) {
        const [px, py] = worldToDevice(view, ring[k], ring[k + 1]);
        ctx.lineTo(Math.round(px), Math.round(py));
      }
      ctx.closePath();
      drawn = true;
    }
    return drawn;
  }

  function useMergedShapes(focus, data) {
    if (!focus) return true;
    if (
      focus.kind === "layer" ||
      focus.kind === "net" ||
      focus.kind === "device"
    ) {
      return true;
    }
    if (focus.kind === "statement") {
      const st = data.statements[focus.index];
      return Boolean(st && (!st.entities || st.entities.length === 0));
    }
    return false;
  }

  function drawShapeSet(view, layerIndex, predicate, merged, ignoreVisible) {
    const layer = view.data.layers[layerIndex];
    if (!layer || (!ignoreVisible && !layer.visible)) return false;
    const loops = collectShapeLoops(view, layerIndex, predicate, merged);
    if (loops.length === 0) return false;
    const ctx = layer.transparent ? G.scratch(view) : view.context;

    if (layer.transparent) {
      const b = loopsBounds(view, loops);
      if (!b.drawn) return false;
      const pad = Math.ceil((layer.width + 2) * view.ratio);
      const bx = Math.max(0, Math.floor(b.minX - pad));
      const by = Math.max(0, Math.floor(b.minY - pad));
      const br = Math.min(view.canvas.width, Math.ceil(b.maxX + pad));
      const bb = Math.min(view.canvas.height, Math.ceil(b.maxY + pad));
      if (br <= bx || bb <= by) return false;
      ctx.clearRect(bx, by, br - bx, bb - by);
      traceShapeLoops(view, ctx, loops);
      fillLayerPath(view, ctx, layer);
      strokeLayerPath(view, ctx, layer);
      G.combine(view, ctx, [bx, by, br - bx, bb - by]);
      return true;
    }
    if (!traceShapeLoops(view, ctx, loops)) return false;
    fillLayerPath(view, ctx, layer);
    strokeLayerPath(view, ctx, layer);
    return true;
  }

  // Draw outline-only emphasis strokes for focused / mate / coupled-free /
  // unordered peer columns and wires (matching the mock's `.bar.hi`,
  // `.bar.hi-mate`, `.bar.hi-nbr`, `.bar.unord` grammar).
  function drawShapeEmphasis(
    view,
    predicate,
    strokeColor,
    lineWidth,
    dash,
    merged,
    layerVisibleFn,
  ) {
    const ctx = view.context;
    const r = view.ratio;
    let drawn = false;
    ctx.save();
    ctx.strokeStyle = strokeColor;
    ctx.lineWidth = lineWidth * r;
    if (dash) ctx.setLineDash(dash.map((d) => d * r));
    for (let i = 0; i < view.data.layers.length; i++) {
      const vis = layerVisibleFn
        ? layerVisibleFn(i)
        : Boolean(view.data.layers[i]?.visible);
      if (!vis) continue;
      const loops = collectShapeLoops(view, i, predicate, merged);
      if (traceShapeLoops(view, ctx, loops)) {
        ctx.stroke();
        drawn = true;
      }
    }
    ctx.restore();
    return drawn;
  }

  function drawBackdrop(view) {
    const ctx = view.context;
    const t = view.modeT;
    const r = view.ratio;
    ctx.save();

    // 1. Subtle dashed cell outline (`cell-box`).
    const cb = currentCellBox(view);
    const [cx0, cy1] = worldToDevice(view, cb[0], cb[1]);
    const [cx1, cy0] = worldToDevice(view, cb[2], cb[3]);
    ctx.strokeStyle = "#2a303b";
    ctx.lineWidth = Math.max(1, r);
    ctx.setLineDash([4 * r, 4 * r]);
    ctx.strokeRect(cx0, cy0, cx1 - cx0, cy1 - cy0);

    // 2. Multi-frame outline boxes + bottom `frame: <name>` captions.
    if (view.data.frames.length > 1) {
      for (const f of view.data.frames) {
        const [fx0, fy1] = worldToDevice(
          view,
          lerp(f.l[0], f.p[0], t),
          lerp(f.l[1], f.p[1], t),
        );
        const [fx1, fy0] = worldToDevice(
          view,
          lerp(f.l[2], f.p[2], t),
          lerp(f.l[3], f.p[3], t),
        );
        ctx.fillStyle = "rgba(255, 255, 255, 0.015)";
        ctx.fillRect(fx0, fy0, fx1 - fx0, fy1 - fy0);
        ctx.strokeStyle = "#334155";
        ctx.lineWidth = Math.max(1, r);
        ctx.setLineDash([5 * r, 3 * r]);
        ctx.strokeRect(fx0, fy0, fx1 - fx0, fy1 - fy0);
        if (f.name) {
          ctx.setLineDash([]);
          ctx.fillStyle = "#94a3b8";
          ctx.font = `600 ${9 * r}px ${MONO}`;
          ctx.textAlign = "center";
          ctx.textBaseline = "top";
          ctx.fillText(`frame: ${f.name}`, (fx0 + fx1) * 0.5, fy1 + 6 * r);
        }
      }
    }

    // 3. Row-owned track territory boxes (`{row} + own tracks`), fading softly
    //    in Proportional mode (`1 - 0.65 * w`).
    const groupAlpha = Math.max(0.25, 1 - 0.65 * visualFromModeT(view, t));
    for (const rg of view.data.rowGroups) {
      const [gx0, gy1] = worldToDevice(
        view,
        lerp(rg.l[0], rg.p[0], t),
        lerp(rg.l[1], rg.p[1], t),
      );
      const [gx1, gy0] = worldToDevice(
        view,
        lerp(rg.l[2], rg.p[2], t),
        lerp(rg.l[3], rg.p[3], t),
      );
      ctx.fillStyle = `rgba(255, 255, 255, ${(0.028 * groupAlpha).toFixed(3)})`;
      ctx.fillRect(gx0, gy0, gx1 - gx0, gy1 - gy0);
      ctx.strokeStyle = `rgba(255, 255, 255, ${(0.14 * groupAlpha).toFixed(3)})`;
      ctx.lineWidth = 0.9 * r;
      ctx.setLineDash([3 * r, 3 * r]);
      ctx.strokeRect(gx0, gy0, gx1 - gx0, gy1 - gy0);
      ctx.setLineDash([]);
      ctx.fillStyle = `rgba(105, 115, 132, ${groupAlpha.toFixed(2)})`;
      ctx.font = `${8 * r}px ${MONO}`;
      ctx.textAlign = "left";
      ctx.textBaseline = "top";
      ctx.fillText(rg.label, gx0 + 4 * r, gy0 + 2 * r);
    }

    // 4. Always-visible faint dash-dot symmetry axis line(s).
    for (const ax of view.data.axes) {
      const [ax0, ay0] = worldToDevice(
        view,
        lerp(ax.l[0], ax.p[0], t),
        lerp(ax.l[1], ax.p[1], t),
      );
      const [ax1, ay1] = worldToDevice(
        view,
        lerp(ax.l[2], ax.p[2], t),
        lerp(ax.l[3], ax.p[3], t),
      );
      ctx.strokeStyle = "#768092";
      ctx.lineWidth = 0.9 * r;
      ctx.setLineDash([8 * r, 3 * r, 2 * r, 3 * r]);
      ctx.beginPath();
      ctx.moveTo(ax0, ay0);
      ctx.lineTo(ax1, ay1);
      ctx.stroke();
    }
    ctx.restore();
  }

  // Calm informative via, free-end, and edge-triangle glyphs matching mock.
  function drawVias(view, focus) {
    const vias = view.data.vias;
    if (!vias || vias.length === 0) return;
    const ctx = view.context;
    const t = view.modeT;
    const r = view.ratio;
    const hasFocus = focus !== null && focus.kind !== "layer";

    ctx.save();
    for (const v of vias) {
      const [vx, vy] = worldToDevice(
        view,
        lerp(v.lx, v.px, t),
        lerp(v.ly, v.py, t),
      );
      if (
        vx < -16 * r ||
        vy < -16 * r ||
        vx > view.canvas.width + 16 * r ||
        vy > view.canvas.height + 16 * r
      ) {
        continue;
      }

      const rel = hasFocus ? entityRelation(v.entity, focus, view.data) : null;
      const netMatch =
        hasFocus && focus.kind === "net" && v.net === focus.index;
      const active = rel !== null || netMatch;
      ctx.globalAlpha = hasFocus && !active ? 0.42 : 1;

      if (v.kind === "via") {
        const hs = (v.colVia ? 4.2 : 3.5) * r;
        if (v.noEndPad) {
          ctx.strokeStyle = "rgba(245, 158, 11, 0.78)";
          ctx.lineWidth = 0.9 * r;
          ctx.setLineDash([]);
          ctx.strokeRect(
            vx - hs - 1.6 * r,
            vy - hs - 1.6 * r,
            (hs + 1.6 * r) * 2,
            (hs + 1.6 * r) * 2,
          );
        }
        ctx.fillStyle = rel === "hi" ? "#1e293b" : "#0b0d11";
        ctx.fillRect(vx - hs, vy - hs, hs * 2, hs * 2);

        if (rel === "hi") {
          ctx.strokeStyle = "#ffffff";
          ctx.lineWidth = 1.9 * r;
          ctx.setLineDash([]);
        } else if (rel === "mate") {
          ctx.strokeStyle = "#93c5fd";
          ctx.lineWidth = 1.7 * r;
          ctx.setLineDash([]);
        } else if (rel === "nbr") {
          ctx.strokeStyle = "#fde68a";
          ctx.lineWidth = 1.5 * r;
          ctx.setLineDash([]);
        } else if (rel === "unord") {
          ctx.strokeStyle = "#d1d5db";
          ctx.lineWidth = 1.2 * r;
          ctx.setLineDash([2 * r, 2 * r]);
        } else if (v.freeX) {
          ctx.strokeStyle = "#f8fafc";
          ctx.lineWidth = 1.15 * r;
          ctx.setLineDash([2 * r, 1.3 * r]);
        } else {
          ctx.strokeStyle = "#cbd5e1";
          ctx.lineWidth = 1.1 * r;
          ctx.setLineDash([]);
        }
        ctx.strokeRect(vx - hs, vy - hs, hs * 2, hs * 2);
        ctx.setLineDash([]);

        // Cut dots: `·` 1-cut, `··` 2×X, `:` 2×Y
        ctx.fillStyle = "#e2e8f0";
        const dr = 1.1 * r;
        const off = 1.65 * r;
        if (v.way === "x") {
          ctx.beginPath();
          ctx.arc(vx - off, vy, dr, 0, Math.PI * 2);
          ctx.arc(vx + off, vy, dr, 0, Math.PI * 2);
          ctx.fill();
        } else if (v.way === "y") {
          ctx.beginPath();
          ctx.arc(vx, vy - off, dr, 0, Math.PI * 2);
          ctx.arc(vx, vy + off, dr, 0, Math.PI * 2);
          ctx.fill();
        } else {
          ctx.beginPath();
          ctx.arc(vx, vy, dr, 0, Math.PI * 2);
          ctx.fill();
        }
      } else if (v.kind === "end") {
        ctx.beginPath();
        ctx.arc(vx, vy, 3.2 * r, 0, Math.PI * 2);
        ctx.fillStyle = rel === "hi" ? "#334155" : "#0b0d11";
        ctx.fill();
        ctx.strokeStyle = rel === "mate" ? "#93c5fd" : "#ffffff";
        ctx.lineWidth = (rel === "hi" ? 2.2 : 1.4) * r;
        ctx.stroke();
      } else if (v.kind === "top" || v.kind === "bot") {
        const dir = v.kind === "top" ? -1 : 1;
        ctx.beginPath();
        ctx.moveTo(vx, vy + dir * 4 * r);
        ctx.lineTo(vx - 3.6 * r, vy - dir * 2.5 * r);
        ctx.lineTo(vx + 3.6 * r, vy - dir * 2.5 * r);
        ctx.closePath();
        ctx.fillStyle = rel === "hi" ? "#ffffff" : "#cbd5e1";
        ctx.fill();
      }

      view.hitTargets.push({
        kind: "entity",
        index: v.entity,
        x0: vx - 7 * r,
        y0: vy - 7 * r,
        x1: vx + 7 * r,
        y1: vy + 7 * r,
        priority: 10,
      });
    }
    ctx.restore();
  }

  function labelColorForRel(rel, hasFocus, baseColor) {
    if (rel === "hi") return "#ffffff";
    if (rel === "mate") return "#e0f2fe";
    if (rel === "nbr") return "#fde68a";
    if (rel === "unord") return "#7f8899";
    return hasFocus ? "rgba(198, 205, 216, 0.45)" : baseColor;
  }

  function drawPillBadge(ctx, x, y, w, h, text, style, r) {
    const rad = 2.5 * r;
    ctx.beginPath();
    ctx.moveTo(x + rad, y);
    ctx.lineTo(x + w - rad, y);
    ctx.quadraticCurveTo(x + w, y, x + w, y + rad);
    ctx.lineTo(x + w, y + h - rad);
    ctx.quadraticCurveTo(x + w, y + h, x + w - rad, y + h);
    ctx.lineTo(x + rad, y + h);
    ctx.quadraticCurveTo(x, y + h, x, y + h - rad);
    ctx.lineTo(x, y + rad);
    ctx.quadraticCurveTo(x, y, x + rad, y);
    ctx.closePath();
    ctx.fillStyle = style.fill;
    ctx.fill();
    ctx.strokeStyle = style.stroke;
    ctx.lineWidth = 0.9 * r;
    ctx.stroke();
    ctx.fillStyle = style.text;
    ctx.font = `700 ${8 * r}px ${MONO}`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(text, x + w * 0.5, y + h * 0.5 + 0.4 * r);
  }

  function badgeStyleFor(kind, rel) {
    const base = BADGE_STYLE[kind] || BADGE_STYLE.other;
    if (rel === "hi") {
      return { fill: base.fill, stroke: "#ffffff", text: "#ffffff" };
    }
    if (rel === "mate") {
      return { fill: base.fill, stroke: "#93c5fd", text: "#e0f2fe" };
    }
    if (rel === "nbr") {
      return { fill: base.fill, stroke: "#fde68a", text: "#fef08a" };
    }
    return base;
  }

  // Draw a focus-styled leader line (white solid for focused, sky-blue dashed
  // for symmetry mate, amber dashed for coupled-free neighbor, faint slate
  // dotted when idle).
  function strokeRailLeader(ctx, rel, hasFocus, r, idleAlpha) {
    if (rel === "hi") {
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 1.2 * r;
      ctx.setLineDash([]);
    } else if (rel === "mate") {
      ctx.strokeStyle = "#93c5fd";
      ctx.lineWidth = 1.1 * r;
      ctx.setLineDash([2 * r, 2 * r]);
    } else if (rel === "nbr") {
      ctx.strokeStyle = "#fde68a";
      ctx.lineWidth = 1.1 * r;
      ctx.setLineDash([2 * r, 2 * r]);
    } else {
      ctx.strokeStyle = `rgba(100, 116, 139, ${idleAlpha.toFixed(2)})`;
      ctx.lineWidth = 0.85 * r;
      ctx.setLineDash([1.5 * r, 2.5 * r]);
    }
  }

  // Draw top column header rail, left track margin, right row margin with
  // polarity badges + gap annotations, and inter-frame gap badges.
  // Headers track the cell's world extent (never clamping off-screen entries
  // into view); when zoomed so the text margin scrolls past a canvas edge,
  // only compact icons stay docked along that edge (with name pills and focus
  // leader lines on hover/pin).
  function drawRails(view, focus) {
    const ctx = view.context;
    const d = view.data;
    const t = view.modeT;
    const r = view.ratio;
    const cw = view.canvas.width;
    const ch = view.canvas.height;
    const hasFocus = focus !== null && focus.kind !== "layer";
    const cb = currentCellBox(view);
    const [cellLeftPx, cellBotPx] = worldToDevice(view, cb[0], cb[1]);
    const [cellRightPx, cellTopPx] = worldToDevice(view, cb[2], cb[3]);
    const deferredTags = [];

    const naturalGlyphY = cellTopPx - 12 * r;
    const colDockY = 10 * r;
    const colDocked = d.colHeaders.length > 0 && naturalGlyphY < colDockY;
    const topSafeY = colDocked ? 24 * r : 8 * r;

    ctx.save();

    // 1. Top Column Header Rail (`●` anchored / `◐` slot / `○` free).
    const colLay = columnLayout(view);
    if (colLay && naturalGlyphY <= ch + 24 * r) {
      const { angled, rawRelXs, spreadRelXs, textWs } = colLay;
      const rawXs = rawRelXs.map((rx) => rx + view.x);
      const colMeta = d.colHeaders.map((c, i) => {
        const wx = lerp(c.lx, c.px, t);
        const yA = worldToDevice(view, wx, lerp(c.ly1, c.py1, t))[1];
        const yB = worldToDevice(view, wx, lerp(c.ly0, c.py0, t))[1];
        const colTopPx = Math.min(yA, yB);
        const colBotPx = Math.max(yA, yB);
        const rel = hasFocus ? entityRelation(c.entity, focus, d) : null;
        const keepOffscreen = rel === "hi" || rel === "mate" || rel === "nbr";
        const visibleY = colBotPx >= 0 && colTopPx <= ch;
        return {
          i,
          c,
          cxPx: rawXs[i],
          colTopPx,
          colBotPx,
          rel,
          keepOffscreen,
          visibleY,
        };
      });

      const dockXByIndex = new Map();
      if (colDocked) {
        const visibleCols = colMeta.filter(
          (m) => m.visibleY || m.keepOffscreen,
        );
        if (visibleCols.length > 0) {
          let dLo = cellLeftPx - 4 * r;
          let dHi = cellRightPx + 4 * r;
          const dNeed = (visibleCols.length - 1) * 9 * r;
          if (dNeed > dHi - dLo) {
            const dMid = (dLo + dHi) * 0.5;
            dLo = dMid - dNeed * 0.5;
            dHi = dMid + dNeed * 0.5;
          }
          const spread = spreadPositions(
            visibleCols.map((m) => m.cxPx),
            9 * r,
            dLo,
            dHi,
          );
          for (let k = 0; k < visibleCols.length; k++) {
            dockXByIndex.set(visibleCols[k].i, spread[k]);
          }
        }
      }

      for (const cm of colMeta) {
        const { i, c, cxPx, colTopPx, rel, keepOffscreen, visibleY } = cm;
        if (!visibleY && !keepOffscreen) continue;
        const active =
          rel !== null ||
          (hasFocus && focus.kind === "net" && c.net === focus.index);
        const txt = c.pin ? `${c.name} · pin` : c.name;
        const glyphCol =
          rel === "hi"
            ? "#ffffff"
            : rel === "mate"
              ? "#93c5fd"
              : rel === "nbr"
                ? "#fde68a"
                : hasFocus && !active
                  ? "rgba(209, 213, 219, 0.4)"
                  : "#d1d5db";

        if (colDocked) {
          const dxPx = dockXByIndex.get(i);
          if (dxPx === undefined || dxPx < -6 * r || dxPx > cw + 6 * r) {
            continue;
          }

          // When focused/mate/coupled-free, draw the crisp leader line from the
          // docked circle down to the column top (matching unzoomed hover!).
          if (keepOffscreen) {
            const leadEndY =
              colTopPx > colDockY + 4.5 * r
                ? Math.min(ch, colTopPx)
                : Math.abs(dxPx - cxPx) > 1.5 * r
                  ? colDockY + 12 * r
                  : null;
            if (leadEndY !== null) {
              ctx.save();
              strokeRailLeader(ctx, rel, hasFocus, r, 0.55);
              ctx.beginPath();
              ctx.moveTo(dxPx, colDockY + 4.5 * r);
              if (colTopPx > colDockY + 10 * r) {
                ctx.lineTo(cxPx, Math.min(leadEndY, colDockY + 14 * r));
              }
              ctx.lineTo(cxPx, leadEndY);
              ctx.stroke();
              ctx.restore();
            }
          }

          // Compact icon-only docked circle with dark halo backing.
          ctx.beginPath();
          ctx.arc(dxPx, colDockY, 5.2 * r, 0, Math.PI * 2);
          ctx.fillStyle = "rgba(6, 7, 9, 0.9)";
          ctx.fill();

          const gr = 3.3 * r;
          ctx.beginPath();
          ctx.arc(dxPx, colDockY, gr, 0, Math.PI * 2);
          if (c.freedom === "anchored") {
            ctx.fillStyle = glyphCol;
            ctx.fill();
          } else if (c.freedom === "slot") {
            ctx.fillStyle = "#060709";
            ctx.fill();
            ctx.strokeStyle = glyphCol;
            ctx.lineWidth = 1.2 * r;
            ctx.stroke();
            ctx.beginPath();
            ctx.arc(dxPx, colDockY, gr, Math.PI * 0.5, Math.PI * 1.5);
            ctx.closePath();
            ctx.fillStyle = glyphCol;
            ctx.fill();
          } else {
            ctx.fillStyle = "#060709";
            ctx.fill();
            ctx.strokeStyle = glyphCol;
            ctx.lineWidth = 1.2 * r;
            ctx.stroke();
          }

          if (rel === "hi") {
            deferredTags.push({
              x: dxPx,
              y: 25 * r,
              text: txt,
              tone: "info",
              align: "mid",
            });
          }
          view.hitTargets.push({
            kind: "entity",
            index: c.entity,
            x0: dxPx - 6 * r,
            y0: 0,
            x1: dxPx + 6 * r,
            y1: 20 * r,
            priority: 11,
          });
          continue;
        }

        const lxPx = spreadRelXs[i] + view.x;
        const tw = textWs[i];
        const leftX = angled ? lxPx - 10 * r : lxPx - tw * 0.5 - 6 * r;
        const rightX = angled
          ? lxPx + tw * COL_COS + 12 * r
          : lxPx + tw * 0.5 + 6 * r;
        if (rightX < -4 * r || leftX > cw + 4 * r) continue;

        const glyphY = naturalGlyphY;

        // Dotted leader guide bending from spread header X to true column X.
        ctx.save();
        strokeRailLeader(ctx, rel, hasFocus, r, hasFocus ? 0.35 : 0.55);
        ctx.beginPath();
        ctx.moveTo(lxPx, glyphY + 4.5 * r);
        ctx.lineTo(cxPx, Math.min(colTopPx, cellTopPx - 2 * r));
        ctx.lineTo(cxPx, colTopPx);
        ctx.stroke();
        ctx.restore();

        // 3-state freedom glyph (`●`, `◐`, `○`).
        const gr = 3.2 * r;
        ctx.beginPath();
        ctx.arc(lxPx, glyphY, gr, 0, Math.PI * 2);
        if (c.freedom === "anchored") {
          ctx.fillStyle = glyphCol;
          ctx.fill();
        } else if (c.freedom === "slot") {
          ctx.fillStyle = "#060709";
          ctx.fill();
          ctx.strokeStyle = glyphCol;
          ctx.lineWidth = 1.2 * r;
          ctx.stroke();
          ctx.beginPath();
          ctx.arc(lxPx, glyphY, gr, Math.PI * 0.5, Math.PI * 1.5);
          ctx.closePath();
          ctx.fillStyle = glyphCol;
          ctx.fill();
        } else {
          ctx.fillStyle = "#060709";
          ctx.fill();
          ctx.strokeStyle = glyphCol;
          ctx.lineWidth = 1.2 * r;
          ctx.stroke();
        }

        // Column text label (`name` + `· pin` when exported).
        const weight = rel === "hi" ? "700" : rel === "mate" ? "600" : "500";
        const italic = rel === "unord" ? "italic " : "";
        ctx.font = `${italic}${weight} ${9.5 * r}px ${MONO}`;
        ctx.fillStyle = labelColorForRel(
          rel || (active ? "hi" : null),
          hasFocus,
          "#c6cdd8",
        );

        if (angled) {
          ctx.save();
          ctx.translate(lxPx, glyphY - 7 * r);
          ctx.rotate(-COL_ANGLE);
          ctx.textAlign = "left";
          ctx.textBaseline = "middle";
          ctx.fillText(txt, 0, 0);
          ctx.restore();
          view.hitTargets.push({
            kind: "entity",
            index: c.entity,
            angled: true,
            cx: lxPx,
            cy: glyphY,
            ax: lxPx,
            ay: glyphY - 7 * r,
            len: tw,
            pad: 6.5 * r,
            r,
            priority: 9,
          });
        } else {
          ctx.textAlign = "center";
          ctx.textBaseline = "bottom";
          ctx.fillText(txt, lxPx, glyphY - 7 * r);
          view.hitTargets.push({
            kind: "entity",
            index: c.entity,
            x0: lxPx - Math.max(tw * 0.5 + 4 * r, 10 * r),
            y0: Math.max(0, glyphY - 20 * r),
            x1: lxPx + Math.max(tw * 0.5 + 4 * r, 10 * r),
            y1: glyphY + 8 * r,
            priority: 9,
          });
        }
      }
    }

    // 2. Left Track Margin (outer left for frame 0; halo-stroked inline for inner frames).
    const visT = visualFromModeT(view, t);
    const outerTracks = d.trackHeaders.filter((tr) => tr.margin);
    const innerTracks = d.trackHeaders.filter((tr) => !tr.margin);
    if (outerTracks.length > 0) {
      const trueYs = outerTracks.map(
        (tr) =>
          worldToDevice(view, lerp(tr.lx, tr.px, t), lerp(tr.ly, tr.py, t))[1],
      );
      // Never push dense track labels upward into the top column-header strip;
      // let overflow extend below the bottom edge (revealed when zooming in).
      const tLo = d.colHeaders.length > 0 ? cellTopPx : cellTopPx - 8 * r;
      const tNeed = (outerTracks.length - 1) * 10.5 * r;
      const tHi = Math.max(cellBotPx + 8 * r, tLo + tNeed);
      const spreadYs = spreadPositions(trueYs, 10.5 * r, tLo, tHi);
      const naturalTrackX = cellLeftPx - 9 * r;
      const trackDocked = naturalTrackX < 16 * r;

      for (let i = 0; i < outerTracks.length; i++) {
        const tr = outerTracks[i];
        const tyTrue = trueYs[i];
        const tyDraw = spreadYs[i];
        const rel = hasFocus ? entityRelation(tr.entity, focus, d) : null;
        const keepOffscreen = rel === "hi" || rel === "mate" || rel === "nbr";
        const active =
          rel !== null ||
          (hasFocus && focus.kind === "net" && tr.net === focus.index);
        const txt = tr.pin ? `${tr.name} · pin` : tr.name;
        const wireLeftPx = worldToDevice(
          view,
          lerp(tr.lx, tr.px, t),
          lerp(tr.ly, tr.py, t),
        )[0];

        if (trackDocked) {
          if (tyDraw < topSafeY || tyDraw > ch - 8 * r) continue;
          // Draw white/yellow/blue leader line from docked tick to wire start
          // when focused/mate/coupled-free (matching unzoomed tracklead!).
          if (keepOffscreen && wireLeftPx > 17 * r) {
            ctx.save();
            strokeRailLeader(ctx, rel, hasFocus, r, 0.52);
            ctx.beginPath();
            ctx.moveTo(15 * r, tyDraw);
            ctx.lineTo(Math.min(cw, wireLeftPx - 3 * r), tyTrue);
            ctx.stroke();
            ctx.restore();
          }

          ctx.fillStyle = "rgba(6, 7, 9, 0.9)";
          ctx.fillRect(2 * r, tyDraw - 4 * r, 14 * r, 8 * r);
          const tickCol =
            rel === "hi"
              ? "#ffffff"
              : rel === "mate"
                ? "#93c5fd"
                : rel === "nbr"
                  ? "#fde68a"
                  : hasFocus && !active
                    ? "rgba(148, 163, 184, 0.35)"
                    : "rgba(148, 163, 184, 0.85)";
          ctx.fillStyle = tickCol;
          ctx.fillRect(4 * r, tyDraw - 2 * r, 10 * r, 4 * r);
          if (rel === "hi") {
            deferredTags.push({
              x: 19 * r,
              y: tyDraw,
              text: txt,
              tone: "info",
              align: "start",
            });
          }
          view.hitTargets.push({
            kind: "entity",
            index: tr.entity,
            x0: 0,
            y0: tyDraw - 6 * r,
            x1: 18 * r,
            y1: tyDraw + 6 * r,
            priority: 11,
          });
          continue;
        }

        if (
          tyDraw < (colDocked ? topSafeY : -12 * r) ||
          tyDraw > ch - 5 * r ||
          naturalTrackX > cw + 120 * r
        ) {
          continue;
        }

        // Dotted `tracklead` whenever spread shifts a label, in Proportional, or on focus.
        const shifted = Math.abs(tyDraw - tyTrue) > 1.5 * r;
        if (shifted || visT > 0.02 || active) {
          ctx.save();
          strokeRailLeader(
            ctx,
            rel,
            hasFocus,
            r,
            0.52 * Math.max(visT, shifted ? 0.75 : 0, active ? 0.85 : 0),
          );
          ctx.beginPath();
          ctx.moveTo(naturalTrackX + 3 * r, tyDraw);
          ctx.lineTo(wireLeftPx - 3 * r, tyTrue);
          ctx.stroke();
          ctx.restore();
        }

        ctx.font = `${rel === "hi" ? "700" : "500"} ${9 * r}px ${MONO}`;
        ctx.fillStyle = labelColorForRel(
          rel || (active ? "hi" : null),
          hasFocus,
          "#94a3b8",
        );
        ctx.textAlign = "right";
        ctx.textBaseline = "middle";
        ctx.fillText(txt, naturalTrackX, tyDraw);
        const tw = ctx.measureText(txt).width;
        view.hitTargets.push({
          kind: "entity",
          index: tr.entity,
          x0: Math.max(0, naturalTrackX - tw - 4 * r),
          y0: tyDraw - 6.5 * r,
          x1: naturalTrackX + 4 * r,
          y1: tyDraw + 6.5 * r,
          priority: 8,
        });
      }
    }
    for (const tr of innerTracks) {
      const [fx, fy] = worldToDevice(
        view,
        lerp(tr.frameLx, tr.framePx, t),
        lerp(tr.ly, tr.py, t),
      );
      if (fx < 0 || fy < 4 * r || fx > cw || fy > ch) {
        continue;
      }
      const rel = hasFocus ? entityRelation(tr.entity, focus, d) : null;
      const txt = tr.pin ? `${tr.name} · pin` : tr.name;
      ctx.font = `${rel === "hi" ? "700" : "500"} ${8 * r}px ${MONO}`;
      ctx.textAlign = "left";
      ctx.textBaseline = "bottom";
      ctx.lineWidth = 3 * r;
      ctx.strokeStyle = "#060709";
      ctx.strokeText(txt, fx + 3 * r, fy - 2 * r);
      ctx.fillStyle = labelColorForRel(rel, hasFocus, "#94a3b8");
      ctx.fillText(txt, fx + 3 * r, fy - 2 * r);
      const tw = ctx.measureText(txt).width;
      view.hitTargets.push({
        kind: "entity",
        index: tr.entity,
        x0: fx,
        y0: fy - 12 * r,
        x1: fx + tw + 6 * r,
        y1: fy + 2 * r,
        priority: 8,
      });
    }

    // 3. Right Row Margin (`[P]`/`[N]`/`[T]`/`[C]`/`[R]`/`[D]`/`[X]`/`[·]` badges + names)
    //    and crisp pill-backed interior-frame row headers.
    const rowLabelYs = [];
    let topHiddenRowMaxY = -Infinity;
    let botHiddenRowMinY = Infinity;
    const rowTopClip = colDocked ? topSafeY : -12 * r;
    const rowBotClip = ch - 6 * r;
    const naturalRowX = cellRightPx + 10 * r;
    const rowDockX = cw - 21 * r;
    const rowDocked = naturalRowX > rowDockX;
    const marginRows = d.rowHeaders.filter((rh) => rh.margin);
    const innerRows = d.rowHeaders.filter((rh) => !rh.margin);
    if (marginRows.length > 0) {
      const rowTrueYs = marginRows.map(
        (rh) =>
          worldToDevice(view, lerp(rh.lx, rh.px, t), lerp(rh.ly, rh.py, t))[1],
      );
      const rowPitch = 14 * r;
      const rLo =
        d.colHeaders.length > 0 ? cellTopPx + 4 * r : cellTopPx - 4 * r;
      const rNeed = (marginRows.length - 1) * rowPitch;
      const rHi = Math.max(cellBotPx + 4 * r, rLo + rNeed);
      const rowSpreadYs = spreadPositions(rowTrueYs, rowPitch, rLo, rHi);

      for (let i = 0; i < marginRows.length; i++) {
        const rh = marginRows[i];
        const ryTrue = rowTrueYs[i];
        const ry = rowSpreadYs[i];
        const rel = hasFocus ? entityRelation(rh.entity, focus, d) : null;
        const keepOffscreen = rel === "hi" || rel === "mate" || rel === "nbr";
        const txt = rh.pin ? `${rh.name} · pin` : rh.name;
        const badge = rh.badge || "·";
        const bs = badgeStyleFor(rh.badgeKind, rel);
        if (rowDocked) {
          if (ry < topSafeY || ry > ch - 8 * r) continue;
          // Connect docked row badge back to the row's right edge when focused.
          const rowEnt = d.entities[rh.entity];
          if (keepOffscreen && rowEnt && rowEnt.lBox && rowEnt.pBox) {
            const rowRightPx = worldToDevice(
              view,
              lerp(rowEnt.lBox[2], rowEnt.pBox[2], t),
              0,
            )[0];
            if (rowRightPx < rowDockX - 6 * r) {
              ctx.save();
              strokeRailLeader(ctx, rel, hasFocus, r, 0.52);
              ctx.beginPath();
              ctx.moveTo(Math.max(0, rowRightPx + 3 * r), ryTrue);
              ctx.lineTo(rowDockX - 3 * r, ry);
              ctx.stroke();
              ctx.restore();
            }
          }
          const bw = 15 * r;
          const bh = 12 * r;
          ctx.fillStyle = "rgba(6, 7, 9, 0.9)";
          ctx.fillRect(
            rowDockX - 2 * r,
            ry - bh * 0.5 - 2 * r,
            bw + 4 * r,
            bh + 4 * r,
          );
          drawPillBadge(ctx, rowDockX, ry - bh * 0.5, bw, bh, badge, bs, r);
          if (rel === "hi") {
            deferredTags.push({
              x: rowDockX - 5 * r,
              y: ry,
              text: txt,
              tone: "info",
              align: "end",
            });
          }
          view.hitTargets.push({
            kind: "entity",
            index: rh.entity,
            x0: rowDockX - 3 * r,
            y0: ry - 8 * r,
            x1: cw,
            y1: ry + 8 * r,
            priority: 11,
          });
          continue;
        }

        // Always record every margin row's spread Y so a row hiding at the
        // viewport edge never frees room for a crowded gap label to pop back
        // in, and track hidden-row thresholds so no gap label above a top-hidden
        // row (or below a bottom-hidden row) can appear.
        rowLabelYs.push(ry);
        if (ry < rowTopClip) {
          topHiddenRowMaxY = Math.max(topHiddenRowMaxY, ryTrue, ry);
          continue;
        }
        if (ry > rowBotClip) {
          botHiddenRowMinY = Math.min(botHiddenRowMinY, ryTrue, ry);
          continue;
        }
        if (naturalRowX < -120 * r) {
          continue;
        }
        if (Math.abs(ry - ryTrue) > 1.5 * r) {
          ctx.save();
          strokeRailLeader(ctx, rel, hasFocus, r, 0.45);
          ctx.beginPath();
          ctx.moveTo(cellRightPx + 2 * r, ryTrue);
          ctx.lineTo(naturalRowX - 2 * r, ry);
          ctx.stroke();
          ctx.restore();
        }
        const bw = 15 * r;
        const bh = 12 * r;
        drawPillBadge(ctx, naturalRowX, ry - bh * 0.5, bw, bh, badge, bs, r);
        const textX = naturalRowX + bw + 5 * r;
        const isTap = rh.badgeKind === "tap";
        ctx.font = `${isTap ? "italic " : ""}${rel === "hi" ? "700" : "600"} ${(isTap ? 8.5 : 9.5) * r}px ${MONO}`;
        ctx.fillStyle = labelColorForRel(
          rel,
          hasFocus,
          isTap ? "#8b95a5" : "#d8dee9",
        );
        ctx.textAlign = "left";
        ctx.textBaseline = "middle";
        ctx.fillText(txt, textX, ry);
        const tw = ctx.measureText(txt).width;
        view.hitTargets.push({
          kind: "entity",
          index: rh.entity,
          x0: naturalRowX - 3 * r,
          y0: ry - 8 * r,
          x1: Math.min(cw, textX + tw + 4 * r),
          y1: ry + 8 * r,
          priority: 8,
        });
      }
    }
    for (const rh of innerRows) {
      const rel = hasFocus ? entityRelation(rh.entity, focus, d) : null;
      const txt = rh.pin ? `${rh.name} · pin` : rh.name;
      const badge = rh.badge || "·";
      const bs = badgeStyleFor(rh.badgeKind, rel);
      const [rx, ryTop] = worldToDevice(
        view,
        lerp(rh.lx, rh.px, t),
        lerp(rh.lTop, rh.pTop, t),
      );
      if (rx < 0 || ryTop < 4 * r || rx > cw || ryTop > ch) {
        continue;
      }
      let textX = rx + 3 * r;
      ctx.font = `${rel === "hi" ? "700" : "600"} ${8.5 * r}px ${MONO}`;
      const tw = ctx.measureText(txt).width;
      const bw = 13 * r;
      const bh = 11 * r;
      const totalW = bw + 3.5 * r + tw + 6 * r;
      ctx.fillStyle = "rgba(6, 7, 9, 0.84)";
      ctx.fillRect(rx + 1 * r, ryTop - bh - 3.5 * r, totalW, bh + 2.5 * r);
      drawPillBadge(ctx, textX, ryTop - bh - 2 * r, bw, bh, badge, bs, r);
      textX += bw + 3.5 * r;
      ctx.textAlign = "left";
      ctx.textBaseline = "bottom";
      ctx.fillStyle = labelColorForRel(rel, hasFocus, "#e2e8f0");
      ctx.fillText(txt, textX, ryTop - 2 * r);
      view.hitTargets.push({
        kind: "entity",
        index: rh.entity,
        x0: rx,
        y0: ryTop - 15 * r,
        x1: rx + totalW + 2 * r,
        y1: ryTop + 1 * r,
        priority: 8,
      });
    }

    // 4. Row gap annotations (in right margin, scrolling off with row names) &
    //    inter-frame gap badges.
    for (const g of d.gapLabels) {
      const txt = visT < 0.5 ? g.lText : g.pText;
      if (!txt) continue;
      if (g.vert) {
        if (rowDocked || naturalRowX + 2 * r > cw - 4 * r) continue;
        const [, gy] = worldToDevice(
          view,
          lerp(g.lx, g.px, t),
          lerp(g.ly, g.py, t),
        );
        const gapTopClip = colDocked ? topSafeY : 8 * r;
        if (
          gy < gapTopClip ||
          gy > rowBotClip ||
          gy <= topHiddenRowMaxY ||
          gy >= botHiddenRowMinY
        ) {
          continue;
        }
        if (rowLabelYs.some((ry) => Math.abs(ry - gy) < 10.5 * r)) continue;
        ctx.font = `${g.exact ? "600 " : ""}${8 * r}px ${MONO}`;
        ctx.fillStyle = g.exact ? "#fbbf24" : "#6b7485";
        ctx.textAlign = "left";
        ctx.textBaseline = "middle";
        ctx.fillText(txt, naturalRowX + 2 * r, gy);
      } else {
        const [gx, gy] = worldToDevice(
          view,
          lerp(g.lx, g.px, t),
          lerp(g.ly, g.py, t),
        );
        ctx.font = `600 ${8.5 * r}px ${MONO}`;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.lineWidth = 3 * r;
        ctx.strokeStyle = "#060709";
        ctx.strokeText(txt, gx, gy);
        ctx.fillStyle = "#fbbf24";
        ctx.fillText(txt, gx, gy);
      }
    }

    for (const tag of deferredTags) {
      const box = drawOverlayTag(
        ctx,
        tag.x,
        tag.y,
        tag.text,
        tag.tone,
        tag.align,
        cw,
        ch,
        r,
      );
      view.railTagBoxes.push(box);
    }

    ctx.restore();
  }

  function overlayTagColors(tone) {
    const stroke =
      tone === "nbr"
        ? "#fde68a"
        : tone === "sym"
          ? "#93c5fd"
          : tone === "stmt"
            ? "#fbbf24"
            : tone === "bnd"
              ? "#6ee7b7"
              : "#e2e8f0";
    const fill =
      tone === "nbr"
        ? "#fef08a"
        : tone === "sym"
          ? "#bfdbfe"
          : tone === "stmt"
            ? "#fde68a"
            : tone === "bnd"
              ? "#a7f3d0"
              : "#f8fafc";
    return { stroke, fill };
  }

  const OVERLAY_ICON_SPEC = {
    left_of: { key: "left_of", label: "left_of", order: 0 },
    right_of: { key: "right_of", label: "right_of", order: 1 },
    above: { key: "above", label: "above", order: 2 },
    below: { key: "below", label: "below", order: 3 },
    "1×": { key: "cut_1", label: "1× cut", order: 4 },
    "2×X": { key: "cut_2x", label: "2×X cuts", order: 5 },
    "2×Y": { key: "cut_2y", label: "2×Y cuts", order: 6 },
  };

  function iconKeysForLabels(labels) {
    const keys = [];
    for (const raw of labels) {
      const spec = OVERLAY_ICON_SPEC[raw];
      if (!spec) return null;
      if (!keys.includes(spec.key)) keys.push(spec.key);
    }
    return keys.length > 0 ? keys : null;
  }

  function paintOverlayIcon(ctx, cx, cy, size, iconKey, color, r) {
    const half = size * 0.5;
    const x = cx - half;
    const y = cy - half;
    ctx.save();
    ctx.strokeStyle = color;
    ctx.fillStyle = color;
    ctx.lineWidth = 0.9 * r;
    if (
      iconKey === "left_of" ||
      iconKey === "right_of" ||
      iconKey === "above" ||
      iconKey === "below"
    ) {
      ctx.strokeRect(x, y, size, size);
      if (iconKey === "left_of") {
        ctx.fillRect(x, y, half, size);
      } else if (iconKey === "right_of") {
        ctx.fillRect(x + half, y, half, size);
      } else if (iconKey === "above") {
        ctx.fillRect(x, y, size, half);
      } else {
        ctx.fillRect(x, y + half, size, half);
      }
    } else if (iconKey === "cut_1") {
      ctx.beginPath();
      ctx.arc(cx, cy, 1.8 * r, 0, Math.PI * 2);
      ctx.fill();
    } else if (iconKey === "cut_2x") {
      const off = 2.2 * r;
      ctx.beginPath();
      ctx.arc(cx - off, cy, 1.55 * r, 0, Math.PI * 2);
      ctx.arc(cx + off, cy, 1.55 * r, 0, Math.PI * 2);
      ctx.fill();
    } else if (iconKey === "cut_2y") {
      const off = 2.2 * r;
      ctx.beginPath();
      ctx.arc(cx, cy - off, 1.55 * r, 0, Math.PI * 2);
      ctx.arc(cx, cy + off, 1.55 * r, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.restore();
  }

  function overlayIconSvg(doc, iconKey, tone) {
    const { stroke, fill } = overlayTagColors(tone);
    const svg = doc.createElementNS(SVG_NS, "svg");
    svg.setAttribute("viewBox", "0 0 14 14");
    svg.setAttribute("aria-hidden", "true");
    const add = (tag, attrs) => {
      const el = doc.createElementNS(SVG_NS, tag);
      for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
      svg.append(el);
    };
    add("rect", {
      x: 0.75,
      y: 0.75,
      width: 12.5,
      height: 12.5,
      rx: 2,
      fill: "#0d1017",
      stroke,
      "stroke-width": 1,
    });
    if (
      iconKey === "left_of" ||
      iconKey === "right_of" ||
      iconKey === "above" ||
      iconKey === "below"
    ) {
      add("rect", {
        x: 3.25,
        y: 3.25,
        width: 7.5,
        height: 7.5,
        fill: "none",
        stroke: fill,
        "stroke-width": 1,
      });
      if (iconKey === "left_of") {
        add("rect", { x: 3.25, y: 3.25, width: 3.75, height: 7.5, fill });
      } else if (iconKey === "right_of") {
        add("rect", { x: 7, y: 3.25, width: 3.75, height: 7.5, fill });
      } else if (iconKey === "above") {
        add("rect", { x: 3.25, y: 3.25, width: 7.5, height: 3.75, fill });
      } else {
        add("rect", { x: 3.25, y: 7, width: 7.5, height: 3.75, fill });
      }
    } else if (iconKey === "cut_1") {
      add("circle", { cx: 7, cy: 7, r: 2.1, fill });
    } else if (iconKey === "cut_2x") {
      add("circle", { cx: 4.5, cy: 7, r: 1.75, fill });
      add("circle", { cx: 9.5, cy: 7, r: 1.75, fill });
    } else if (iconKey === "cut_2y") {
      add("circle", { cx: 7, cy: 4.5, r: 1.75, fill });
      add("circle", { cx: 7, cy: 9.5, r: 1.75, fill });
    }
    return svg;
  }

  function measureOverlayTag(ctx, text, r, icons) {
    if (icons && icons.length > 0) {
      const n = icons.length;
      return { w: (n === 1 ? 13 : n * 10 + 4) * r, h: 13 * r };
    }
    ctx.font = `600 ${8.5 * r}px ${MONO}`;
    const tw = ctx.measureText(text).width;
    return { w: Math.max(24 * r, tw + 10 * r), h: 14.5 * r };
  }

  function paintOverlayTag(ctx, bx, by, w, h, text, tone, r, icons) {
    const { stroke, fill } = overlayTagColors(tone);
    ctx.save();
    ctx.fillStyle = "#0d1017";
    ctx.strokeStyle = stroke;
    ctx.lineWidth = 0.9 * r;
    ctx.fillRect(bx, by, w, h);
    ctx.strokeRect(bx, by, w, h);
    if (icons && icons.length > 0) {
      const iconSize = 7.2 * r;
      const step = w / icons.length;
      for (let i = 0; i < icons.length; i++) {
        paintOverlayIcon(
          ctx,
          bx + step * (i + 0.5),
          by + h * 0.5,
          iconSize,
          icons[i],
          fill,
          r,
        );
      }
      ctx.restore();
      return;
    }
    ctx.font = `600 ${8.5 * r}px ${MONO}`;
    ctx.fillStyle = fill;
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText(text, bx + 5 * r, by + h * 0.5 + 0.3 * r);
    ctx.restore();
  }

  function drawOverlayTag(ctx, x, y, text, tone, align, canvasW, canvasH, r) {
    ctx.save();
    const { w, h } = measureOverlayTag(ctx, text, r);
    let bx = x;
    if (align === "end") bx = x - w;
    else if (align === "mid") bx = x - w * 0.5;
    bx = Math.max(4 * r, Math.min(canvasW - w - 4 * r, bx));
    const by = Math.max(4 * r, Math.min(canvasH - h - 4 * r, y - h * 0.5));
    ctx.restore();
    paintOverlayTag(ctx, bx, by, w, h, text, tone, r);
    return { x: bx + w * 0.5, y: by + h * 0.5, w, h, text };
  }

  // Place overlay tags without overlapping one another or docked rail pills.
  // Essential tags (focused entity/device/wall/mate/band, or sparse sets <= 8)
  // search a wider nearby spiral so every constraint label stays legible; dense
  // statement label sets (> 8) only nudge within a tight local radius and omit
  // redundant crowded boxes rather than scattering labels far from their arrows.
  function placeOverlayTags(ctx, candidates, cw, ch, r, occupied) {
    const hasIcons = candidates.some((c) => c.icons && c.icons.length > 0);
    const pad = (hasIcons ? 2 : 3) * r;
    const dense = candidates.length > 8;
    const ordered = candidates
      .filter(
        (c) =>
          c.anchorX >= -16 * r &&
          c.anchorX <= cw + 16 * r &&
          c.anchorY >= -16 * r &&
          c.anchorY <= ch + 16 * r,
      )
      .map((c, idx) => {
        const { w, h } = measureOverlayTag(ctx, c.text, r, c.icons);
        let prefX = c.x;
        if (c.align === "end") prefX = c.x - w * 0.5;
        else if (c.align === "start") prefX = c.x + w * 0.5;
        const hw = w * 0.5 + 4 * r;
        const hh = h * 0.5 + 4 * r;
        prefX = Math.max(hw, Math.min(cw - hw, prefX));
        const prefY = Math.max(hh, Math.min(ch - hh, c.y));
        return { ...c, w, h, prefX, prefY, _idx: idx };
      })
      .sort((a, b) => b.priority - a.priority || a._idx - b._idx);

    const boxes = occupied.map((b) => ({ x: b.x, y: b.y, w: b.w, h: b.h }));
    const overlapArea = (cx, cy, w, h) => {
      let total = 0;
      for (const b of boxes) {
        const ox = (w + b.w) * 0.5 + pad - Math.abs(cx - b.x);
        const oy = (h + b.h) * 0.5 + pad - Math.abs(cy - b.y);
        if (ox > 0 && oy > 0) total += ox * oy;
      }
      return total;
    };

    const placed = [];
    for (const item of ordered) {
      const hw = item.w * 0.5 + 4 * r;
      const hh = item.h * 0.5 + 4 * r;
      const clampX = (v) => Math.max(hw, Math.min(cw - hw, v));
      const clampY = (v) => Math.max(hh, Math.min(ch - hh, v));
      const stepY = item.h + pad;
      const stepX = item.icons
        ? item.w + pad
        : Math.max(item.w * 0.55 + pad, 20 * r);
      const keepAll = item.required || !dense;

      const offsets = [];
      if (keepAll) {
        const ys = [0, -1, 1, -2, 2, -3, 3, -4, 4];
        const xs = [0, -0.5, 0.5, -1, 1, -1.5, 1.5];
        for (const ky of ys) {
          for (const kx of xs) {
            const ox = kx * stepX;
            const oy = ky * stepY;
            offsets.push([ox, oy, Math.hypot(ox, oy)]);
          }
        }
      } else {
        const local = [
          [0, 0],
          [0, -stepY],
          [0, stepY],
          [-stepX, 0],
          [stepX, 0],
          [-stepX, -stepY],
          [stepX, -stepY],
          [-stepX, stepY],
          [stepX, stepY],
        ];
        for (const [ox, oy] of local) {
          offsets.push([ox, oy, Math.hypot(ox, oy)]);
        }
      }
      offsets.sort((a, b) => a[2] - b[2]);

      let chosen = null;
      let bestOverlap = Infinity;
      let bestFallback = null;
      for (const [ox, oy] of offsets) {
        const cx = clampX(item.prefX + ox);
        const cy = clampY(item.prefY + oy);
        const area = overlapArea(cx, cy, item.w, item.h);
        if (area === 0) {
          chosen = { ...item, cx, cy };
          break;
        }
        if (keepAll && area < bestOverlap) {
          bestOverlap = area;
          bestFallback = { ...item, cx, cy };
        }
      }
      if (!chosen && keepAll) {
        chosen = bestFallback;
      }
      if (chosen) {
        boxes.push({ x: chosen.cx, y: chosen.cy, w: chosen.w, h: chosen.h });
        placed.push(chosen);
      }
    }
    return placed;
  }

  function drawOverlays(view, focus) {
    view.lastOverlayTags = [];
    if (!focus) return;
    let overlays = [];
    if (focus.kind === "statement") {
      const st = view.data.statements[focus.index];
      const rawOverlays = st?.overlays || [];
      if (
        view.mode === "mask" &&
        st &&
        (st.devices || []).length > 0 &&
        (!st.entities || st.entities.length === 0) &&
        rawOverlays.length === st.devices.length &&
        rawOverlays.every((ov) => ov.k === "band")
      ) {
        overlays = [];
        for (let i = 0; i < st.devices.length; i++) {
          const box = maskBoxForDevice(view, st.devices[i], true);
          if (box) {
            overlays.push({ ...rawOverlays[i], l: box, p: box });
          }
        }
      } else {
        overlays = rawOverlays;
      }
    } else if (focus.kind === "entity") {
      overlays = view.data.entities[focus.index]?.overlays || [];
    } else if (focus.kind === "device") {
      const dev = view.data.devices[focus.index];
      if (view.mode === "mask") {
        const box = maskBoxForDevice(view, focus.index, true);
        if (dev && box) {
          overlays = [
            {
              k: "band",
              l: box,
              p: box,
              label: dev.name,
              tone: "info",
            },
          ];
          if (dev.mate) {
            const mateIdx = view.data.devices.findIndex(
              (d) => d.name === dev.mate,
            );
            const mateBox =
              mateIdx >= 0 ? maskBoxForDevice(view, mateIdx, true) : null;
            if (mateBox) {
              overlays.push({
                k: "band",
                l: mateBox,
                p: mateBox,
                label: dev.mate,
                tone: "sym",
              });
            }
          }
        }
      } else if (
        dev &&
        (dev.lBox[2] > dev.lBox[0] || dev.pBox[2] > dev.pBox[0])
      ) {
        overlays = [
          {
            k: "band",
            l: dev.lBox,
            p: dev.pBox,
            label: dev.name,
            tone: "info",
          },
        ];
        if (dev.mate) {
          const mate = view.data.devices.find((d) => d.name === dev.mate);
          if (
            mate &&
            (mate.lBox[2] > mate.lBox[0] || mate.pBox[2] > mate.pBox[0])
          ) {
            overlays.push({
              k: "band",
              l: mate.lBox,
              p: mate.pBox,
              label: mate.name,
              tone: "sym",
            });
          }
        }
      }
    }
    const ctx = view.context;
    const t = view.modeT;
    const r = view.ratio;
    const cw = view.canvas.width;
    const ch = view.canvas.height;
    const isEntityFocus = focus.kind === "entity";
    const isEssentialFocus = focus.kind === "entity" || focus.kind === "device";

    // Compute visible device span of the focused entity's range box so zoomed-in
    // horizontal/vertical constraint arrows stay visible on-screen.
    let entityRangeDev = null;
    if (isEntityFocus) {
      const rangeOv = overlays.find((ov) => ov.k === "range");
      const ent = view.data.entities[focus.index];
      const boxL = rangeOv ? rangeOv.l : ent?.lBox;
      const boxP = rangeOv ? rangeOv.p : ent?.pBox;
      if (boxL && boxP) {
        const [rx0, ry1] = worldToDevice(
          view,
          lerp(boxL[0], boxP[0], t),
          lerp(boxL[1], boxP[1], t),
        );
        const [rx1, ry0] = worldToDevice(
          view,
          lerp(boxL[2], boxP[2], t),
          lerp(boxL[3], boxP[3], t),
        );
        entityRangeDev = [
          Math.min(rx0, rx1),
          Math.min(ry0, ry1),
          Math.max(rx0, rx1),
          Math.max(ry0, ry1),
        ];
      }
    }

    const tagCandidates = [];
    const badgeGroups = new Map();
    let clampedHorizArrows = 0;
    let clampedVertArrows = 0;

    ctx.save();
    for (const ov of overlays) {
      if (ov.k === "range") {
        // Optional wider transitive hard-anchor dashed envelope.
        if (ov.hardL && ov.hardP) {
          const [hx0, hy1] = worldToDevice(
            view,
            lerp(ov.hardL[0], ov.hardP[0], t),
            lerp(ov.hardL[1], ov.hardP[1], t),
          );
          const [hx1, hy0] = worldToDevice(
            view,
            lerp(ov.hardL[2], ov.hardP[2], t),
            lerp(ov.hardL[3], ov.hardP[3], t),
          );
          const [rx0] = worldToDevice(
            view,
            lerp(ov.l[0], ov.p[0], t),
            lerp(ov.l[1], ov.p[1], t),
          );
          const [rx1] = worldToDevice(
            view,
            lerp(ov.l[2], ov.p[2], t),
            lerp(ov.l[3], ov.p[3], t),
          );
          if (Math.abs(hx1 - hx0) > Math.abs(rx1 - rx0) + 4 * r) {
            ctx.fillStyle = "rgba(255, 255, 255, 0.045)";
            ctx.fillRect(
              Math.min(hx0, hx1),
              Math.min(hy0, hy1),
              Math.abs(hx1 - hx0),
              Math.abs(hy1 - hy0),
            );
            ctx.strokeStyle = "rgba(255, 255, 255, 0.25)";
            ctx.lineWidth = 0.9 * r;
            ctx.setLineDash([2 * r, 3 * r]);
            ctx.strokeRect(
              Math.min(hx0, hx1),
              Math.min(hy0, hy1),
              Math.abs(hx1 - hx0),
              Math.abs(hy1 - hy0),
            );
            ctx.setLineDash([]);
          }
        }
        const [dx0, dy1] = worldToDevice(
          view,
          lerp(ov.l[0], ov.p[0], t),
          lerp(ov.l[1], ov.p[1], t),
        );
        const [dx1, dy0] = worldToDevice(
          view,
          lerp(ov.l[2], ov.p[2], t),
          lerp(ov.l[3], ov.p[3], t),
        );
        ctx.fillStyle = "rgba(255, 255, 255, 0.09)";
        ctx.fillRect(
          Math.min(dx0, dx1),
          Math.min(dy0, dy1),
          Math.abs(dx1 - dx0),
          Math.abs(dy1 - dy0),
        );
      } else if (ov.k === "axis") {
        const [x0, y0] = worldToDevice(
          view,
          lerp(ov.l[0], ov.p[0], t),
          lerp(ov.l[1], ov.p[1], t),
        );
        const [x1, y1] = worldToDevice(
          view,
          lerp(ov.l[2], ov.p[2], t),
          lerp(ov.l[3], ov.p[3], t),
        );
        ctx.strokeStyle = "#93c5fd";
        ctx.lineWidth = 1.6 * r;
        ctx.setLineDash([7 * r, 3 * r, 2 * r, 3 * r]);
        ctx.beginPath();
        ctx.moveTo(x0, y0);
        ctx.lineTo(x1, y1);
        ctx.stroke();
        ctx.setLineDash([]);
        if (ov.label) {
          const ty = Math.max(24 * r, Math.min(y0, y1) + 12 * r);
          tagCandidates.push({
            x: x1,
            y: ty,
            anchorX: x1,
            anchorY: ty,
            text: ov.label,
            tone: "sym",
            align: "mid",
            priority: 10,
            required: true,
          });
        }
      } else if (ov.k === "mate") {
        const [x0, y0] = worldToDevice(
          view,
          lerp(ov.l[0], ov.p[0], t),
          lerp(ov.l[1], ov.p[1], t),
        );
        const [x1, y1] = worldToDevice(
          view,
          lerp(ov.l[2], ov.p[2], t),
          lerp(ov.l[3], ov.p[3], t),
        );
        const mx = (x0 + x1) * 0.5;
        const dist = Math.hypot(x1 - x0, y1 - y0);
        const lift = Math.min(34 * r, Math.max(14 * r, dist * 0.16));
        const cy = Math.min(y0, y1) - lift;
        ctx.strokeStyle = "#93c5fd";
        ctx.lineWidth = 1.5 * r;
        ctx.setLineDash([4 * r, 2.5 * r]);
        ctx.beginPath();
        ctx.moveTo(x0, y0);
        ctx.quadraticCurveTo(mx, cy, x1, y1);
        ctx.stroke();
        ctx.setLineDash([]);
        if (ov.label) {
          tagCandidates.push({
            x: mx,
            y: cy + 4 * r,
            anchorX: mx,
            anchorY: (y0 + y1) * 0.5 - lift * 0.5,
            text: ov.label,
            tone: "sym",
            align: "mid",
            priority: 9,
            required: isEssentialFocus,
          });
        }
      } else if (ov.k === "wall") {
        const [x0, y0] = worldToDevice(
          view,
          lerp(ov.l[0], ov.p[0], t),
          lerp(ov.l[1], ov.p[1], t),
        );
        const [x1, y1] = worldToDevice(
          view,
          lerp(ov.l[2], ov.p[2], t),
          lerp(ov.l[3], ov.p[3], t),
        );
        const horiz = Boolean(ov.horiz);
        const side = ov.side || -1;
        ctx.strokeStyle = "#ffffff";
        ctx.lineWidth = 2 * r;
        ctx.setLineDash([]);
        ctx.beginPath();
        ctx.moveTo(x0, y0);
        ctx.lineTo(x1, y1);
        ctx.stroke();

        // Outward diagonal hatch ticks showing a hard anchor wall.
        ctx.strokeStyle = "rgba(255, 255, 255, 0.78)";
        ctx.lineWidth = 1.1 * r;
        if (horiz) {
          const loX = Math.min(x0, x1);
          const hiX = Math.max(x0, x1);
          const dir = side < 0 ? -4 * r : 4 * r;
          for (let xx = loX + 6 * r; xx < hiX - 4 * r; xx += 11 * r) {
            ctx.beginPath();
            ctx.moveTo(xx, y0);
            ctx.lineTo(xx - 3 * r, y0 + dir);
            ctx.stroke();
          }
          if (ov.label) {
            const ax = Math.max(24 * r, Math.min(cw - 24 * r, hiX - 4 * r));
            tagCandidates.push({
              x: ax,
              y: side < 0 ? y0 - 11 * r : y0 + 11 * r,
              anchorX: ax,
              anchorY: y0,
              text: ov.label,
              tone: "",
              align: "end",
              priority: 10,
              required: true,
            });
          }
        } else {
          const loY = Math.min(y0, y1);
          const hiY = Math.max(y0, y1);
          const dir = side < 0 ? -4 * r : 4 * r;
          for (let yy = loY + 5 * r; yy < hiY - 3 * r; yy += 9 * r) {
            ctx.beginPath();
            ctx.moveTo(x0, yy);
            ctx.lineTo(x0 + dir, yy - 3 * r);
            ctx.stroke();
          }
          if (ov.label) {
            const ay = Math.max(28 * r, Math.min(ch - 18 * r, hiY + 11 * r));
            tagCandidates.push({
              x: side < 0 ? x0 - 6 * r : x0 + 6 * r,
              y: ay,
              anchorX: x0,
              anchorY: Math.max(24 * r, Math.min(ch - 24 * r, hiY)),
              text: ov.label,
              tone: "",
              align: side < 0 ? "end" : "start",
              priority: 10,
              required: true,
            });
          }
        }
      } else if (ov.k === "arrow") {
        let [x0, y0] = worldToDevice(
          view,
          lerp(ov.l[0], ov.p[0], t),
          lerp(ov.l[1], ov.p[1], t),
        );
        let [x1, y1] = worldToDevice(
          view,
          lerp(ov.l[2], ov.p[2], t),
          lerp(ov.l[3], ov.p[3], t),
        );
        // When zoomed into part of a focused column/track, keep its yellow
        // constraint arrows riding inside the visible portion of its span.
        if (isEntityFocus && entityRangeDev) {
          const [rL, rT, rR, rB] = entityRangeDev;
          if (Math.abs(y1 - y0) < 0.5 * r) {
            if (y0 < 28 * r || y0 > ch - 20 * r) {
              const visT = Math.max(rT + 14 * r, 34 * r);
              const visB = Math.min(rB - 14 * r, ch - 20 * r);
              if (visT <= visB) {
                const base = Math.max(visT, Math.min(visB, y0));
                const shift = clampedHorizArrows * 18 * r;
                const ny =
                  base + shift <= visB
                    ? base + shift
                    : Math.max(visT, base - shift);
                y0 = ny;
                y1 = ny;
                clampedHorizArrows += 1;
              }
            }
          } else if (Math.abs(x1 - x0) < 0.5 * r) {
            if (x0 < 28 * r || x0 > cw - 28 * r) {
              const visL = Math.max(rL + 18 * r, 34 * r);
              const visR = Math.min(rR - 18 * r, cw - 34 * r);
              if (visL <= visR) {
                const base = Math.max(visL, Math.min(visR, x0));
                const shift = clampedVertArrows * 28 * r;
                const nx =
                  base + shift <= visR
                    ? base + shift
                    : Math.max(visL, base - shift);
                x0 = nx;
                x1 = nx;
                clampedVertArrows += 1;
              }
            }
          }
        }
        const dx = x1 - x0;
        const dy = y1 - y0;
        const dist = Math.hypot(dx, dy);
        if (dist > 2 * r) {
          const ux = dx / dist;
          const uy = dy / dist;
          const tipX = x1 - ux * 3.5 * r;
          const tipY = y1 - uy * 3.5 * r;
          ctx.strokeStyle = "#fde68a";
          ctx.fillStyle = "#fde68a";
          ctx.lineWidth = 1.35 * r;
          ctx.setLineDash([4 * r, 2.5 * r]);
          ctx.beginPath();
          ctx.moveTo(x0, y0);
          ctx.lineTo(tipX, tipY);
          ctx.stroke();
          ctx.setLineDash([]);
          const head = 5.5 * r;
          const ang = Math.atan2(dy, dx);
          ctx.beginPath();
          ctx.moveTo(tipX, tipY);
          ctx.lineTo(
            tipX - head * Math.cos(ang - 0.5),
            tipY - head * Math.sin(ang - 0.5),
          );
          ctx.lineTo(
            tipX - head * Math.cos(ang + 0.5),
            tipY - head * Math.sin(ang + 0.5),
          );
          ctx.closePath();
          ctx.fill();
        }
        if (ov.label) {
          const icons =
            focus.kind === "statement" ? iconKeysForLabels([ov.label]) : null;
          const isHoriz = Math.abs(dx) >= Math.abs(dy);
          let tx;
          let ty;
          let al;
          let anchorX;
          let anchorY;
          if (icons) {
            tx = (x0 + x1) * 0.5;
            ty = (y0 + y1) * 0.5;
            al = "mid";
            anchorX = tx;
            anchorY = ty;
          } else if (isHoriz) {
            const tight = dist < 64 * r;
            tx = tight ? (dx < 0 ? x1 - 4 * r : x1 + 4 * r) : (x0 + x1) * 0.5;
            ty = tight ? (dx < 0 ? y0 - 11 * r : y0 + 11 * r) : y0 - 10 * r;
            al = tight ? (dx < 0 ? "end" : "start") : "mid";
            anchorX = (x0 + x1) * 0.5;
            anchorY = y0;
          } else {
            // Vertical arrow: place upward arrow's label above its tip and
            // downward arrow's label below its tip so opposing track bounds
            // naturally sit apart instead of colliding.
            tx = x1;
            ty = dy < 0 ? Math.min(y0, y1) - 10 * r : Math.max(y0, y1) + 10 * r;
            al = "mid";
            anchorX = x1;
            anchorY = y1;
          }
          tagCandidates.push({
            x: tx,
            y: ty,
            anchorX,
            anchorY,
            text: ov.label,
            icons,
            tone: "nbr",
            align: al,
            priority: isEssentialFocus ? 9.5 : 5 + Math.min(3, dist / (40 * r)),
            required: isEssentialFocus,
          });
        }
      } else if (ov.k === "band") {
        const [dx0, dy1] = worldToDevice(
          view,
          lerp(ov.l[0], ov.p[0], t),
          lerp(ov.l[1], ov.p[1], t),
        );
        const [dx1, dy0] = worldToDevice(
          view,
          lerp(ov.l[2], ov.p[2], t),
          lerp(ov.l[3], ov.p[3], t),
        );
        const strokeCol =
          ov.tone === "warn"
            ? "#fbbf24"
            : ov.tone === "clear"
              ? "#34d399"
              : ov.tone === "sym"
                ? "#93c5fd"
                : "#ffffff";
        ctx.fillStyle =
          ov.tone === "sym"
            ? "rgba(147, 197, 253, 0.12)"
            : ov.tone === "warn"
              ? "rgba(251, 191, 36, 0.1)"
              : "rgba(255, 255, 255, 0.1)";
        ctx.fillRect(dx0, dy0, dx1 - dx0, dy1 - dy0);
        ctx.strokeStyle = strokeCol;
        ctx.lineWidth = 1.6 * r;
        ctx.setLineDash(
          ov.tone === "sym" || ov.tone === "warn" ? [4 * r, 2 * r] : [],
        );
        ctx.strokeRect(dx0, dy0, dx1 - dx0, dy1 - dy0);
        ctx.setLineDash([]);
        if (ov.label) {
          tagCandidates.push({
            x: (dx0 + dx1) * 0.5,
            y: dy0 - 9 * r,
            anchorX: (dx0 + dx1) * 0.5,
            anchorY: dy0,
            text: ov.label,
            tone:
              ov.tone === "sym" ? "sym" : ov.tone === "warn" ? "stmt" : "bnd",
            align: "mid",
            priority: 10,
            required: true,
          });
        }
      } else if (ov.k === "badge") {
        const [x, y] = worldToDevice(
          view,
          lerp(ov.l[0], ov.p[0], t),
          lerp(ov.l[1], ov.p[1], t),
        );
        const tone = ov.tone === "warn" ? "stmt" : "sym";
        const key = `${Math.round(x / (3 * r))},${Math.round(y / (3 * r))},${tone}`;
        const prev = badgeGroups.get(key);
        if (prev) {
          if (!prev.labels.includes(ov.label)) prev.labels.push(ov.label);
        } else {
          badgeGroups.set(key, { x, y, tone, labels: [ov.label] });
        }
      }
    }

    for (const bg of badgeGroups.values()) {
      const icons =
        focus.kind === "statement" ? iconKeysForLabels(bg.labels) : null;
      tagCandidates.push({
        x: bg.x,
        y: bg.y - (icons ? 12 : 14) * r,
        anchorX: bg.x,
        anchorY: bg.y,
        text: bg.labels.join(" · "),
        icons,
        tone: bg.tone,
        align: "mid",
        priority: 6,
        required: isEssentialFocus,
      });
    }

    const placed = placeOverlayTags(
      ctx,
      tagCandidates,
      cw,
      ch,
      r,
      view.railTagBoxes || [],
    );
    for (const p of placed) {
      const bx = p.cx - p.w * 0.5;
      const by = p.cy - p.h * 0.5;
      const nearX = Math.max(bx, Math.min(bx + p.w, p.anchorX));
      const nearY = Math.max(by, Math.min(by + p.h, p.anchorY));
      if (Math.hypot(nearX - p.anchorX, nearY - p.anchorY) > 12 * r) {
        const { stroke } = overlayTagColors(p.tone);
        ctx.save();
        ctx.strokeStyle = stroke;
        ctx.globalAlpha = 0.6;
        ctx.lineWidth = 0.85 * r;
        ctx.setLineDash([2 * r, 2 * r]);
        ctx.beginPath();
        ctx.moveTo(nearX, nearY);
        ctx.lineTo(p.anchorX, p.anchorY);
        ctx.stroke();
        ctx.restore();
      }
      paintOverlayTag(ctx, bx, by, p.w, p.h, p.text, p.tone, r, p.icons);
      view.lastOverlayTags.push({
        x: p.cx,
        y: p.cy,
        w: p.w,
        h: p.h,
        text: p.text,
        icons: p.icons || null,
      });
    }
    ctx.restore();
  }

  // Returns the Mask `.lyp` layer indices that draw `item`'s exact GDS source
  // key, or `null` when `item` has no GDS mapping (e.g. without a PDK
  // descriptor, or a synthetic child-cell footprint box), in which case
  // `maskItemVisible` shows it while at least one Mask layer is visible.
  function maskLayersForItem(view, item) {
    const maskLayers = view.data.mask?.layers;
    if (!maskLayers || maskLayers.length === 0) return null;
    const keyMap = view.data.maskKeyLayers;
    if (keyMap) {
      if (!item.gdsKey) return null;
      return keyMap[item.gdsKey] || [];
    }
    // Legacy fallback for hand-crafted JS fixtures that omit `maskKeyLayers`.
    const layer = view.data.layers[item.layer];
    if (!layer) return [];
    const matched = [];
    for (let i = 0; i < maskLayers.length; i++) {
      const ml = maskLayers[i];
      if (ml.layer === layer.layer && ml.datatype === layer.datatype) {
        matched.push(i);
      }
    }
    return matched.length > 0 ? matched : null;
  }

  function maskItemVisible(view, item) {
    const maskLayers = view.data.mask?.layers;
    if (!maskLayers || maskLayers.length === 0) return true;
    const indices = maskLayersForItem(view, item);
    if (indices === null) {
      // Unmapped items (e.g. without `--pdk-descriptor` or synthetic child-cell
      // footprints) stay hidden once every Mask layer is hidden.
      return maskLayers.some((ml) => Boolean(ml.visible));
    }
    return indices.some((idx) => Boolean(maskLayers[idx]?.visible));
  }

  function drawLoopsWithLayer(view, loops, layer, stipples, cache) {
    if (!layer || loops.length === 0) return false;
    const ctx = layer.transparent ? G.scratch(view) : view.context;
    if (layer.transparent) {
      const b = loopsBounds(view, loops);
      if (!b.drawn) return false;
      const pad = Math.ceil((layer.width + 2) * view.ratio);
      const bx = Math.max(0, Math.floor(b.minX - pad));
      const by = Math.max(0, Math.floor(b.minY - pad));
      const br = Math.min(view.canvas.width, Math.ceil(b.maxX + pad));
      const bb = Math.min(view.canvas.height, Math.ceil(b.maxY + pad));
      if (br <= bx || bb <= by) return false;
      ctx.clearRect(bx, by, br - bx, bb - by);
      traceShapeLoops(view, ctx, loops);
      fillLayerPathWith(view, ctx, layer, stipples, cache);
      strokeLayerPath(view, ctx, layer);
      G.combine(view, ctx, [bx, by, br - bx, bb - by]);
      return true;
    }
    if (!traceShapeLoops(view, ctx, loops)) return false;
    fillLayerPathWith(view, ctx, layer, stipples, cache);
    strokeLayerPath(view, ctx, layer);
    return true;
  }

  function strokeMaskItems(view, items, strokeColor, lineWidth, dash) {
    if (items.length === 0) return false;
    const ctx = view.context;
    const r = view.ratio;
    const loops = [];
    for (const item of items) {
      for (const ring of item.loops) {
        if (ring.length >= 6) loops.push(ring);
      }
    }
    if (loops.length === 0) return false;
    ctx.save();
    ctx.strokeStyle = strokeColor;
    ctx.lineWidth = lineWidth * r;
    if (dash) ctx.setLineDash(dash.map((d) => d * r));
    const drawn = traceShapeLoops(view, ctx, loops);
    if (drawn) ctx.stroke();
    ctx.restore();
    return drawn;
  }

  function nonDegenerateBox(box) {
    return (
      Array.isArray(box) &&
      box.length === 4 &&
      (box[2] > box[0] || box[3] > box[1])
    );
  }

  function maskBoxForDevice(view, devIndex, requireVisible = false) {
    const data = view.data;
    if (data.maskPolys.length > 0 || data.hasMaskGeometry !== null) {
      let x0 = Infinity;
      let y0 = Infinity;
      let x1 = -Infinity;
      let y1 = -Infinity;
      for (const p of data.maskPolys) {
        if (p.device !== devIndex) continue;
        if (requireVisible && !maskItemVisible(view, p)) continue;
        for (const ring of p.loops) {
          for (let k = 0; k + 1 < ring.length; k += 2) {
            const rx = ring[k];
            const ry = ring[k + 1];
            if (rx < x0) x0 = rx;
            if (ry < y0) y0 = ry;
            if (rx > x1) x1 = rx;
            if (ry > y1) y1 = ry;
          }
        }
      }
      return x1 > x0 || y1 > y0 ? [x0, y0, x1, y1] : null;
    }
    const dev = data.devices[devIndex];
    return dev && nonDegenerateBox(dev.pBox) ? dev.pBox : null;
  }

  function deviceHasMaskGeometry(view, devIndex) {
    const data = view.data;
    if (data.maskPolys.length > 0 || data.hasMaskGeometry !== null) {
      return data.maskPolys.some((p) => p.device === devIndex);
    }
    if (data.pMerged.some((p) => p.device === devIndex)) return true;
    const dev = data.devices[devIndex];
    return Boolean(dev && nonDegenerateBox(dev.pBox));
  }

  function drawMaskFocus(view, focus) {
    const { context, data } = view;
    const useMerged = useMergedShapes(focus, data);
    const st = focus.kind === "statement" ? data.statements[focus.index] : null;
    // Use the finished cell hierarchy (`maskPolys`) for net, device, and
    // net/device-only statements so Mask mode highlights child blocks
    // identically in both `<block>_<pdk>_view` and `<block>_<pdk>_gds_view`.
    // When `hasMaskGeometry` is explicit (all Rust-rendered views), devices
    // and device-only statements strictly require finished `maskPolys` rather
    // than falling back to potentially pre-lowering `pMerged` or `pBox`.
    // Keep lowered routing polygons (`pPolys`/`pMerged`) for entity and
    // entity-scoped statement overlays.
    const isDeviceOnlyStmt =
      focus.kind === "statement" &&
      st &&
      (!st.entities || st.entities.length === 0) &&
      (!st.nets || st.nets.length === 0) &&
      (st.devices || []).length > 0;
    const usePhysicalMask =
      (data.maskPolys.length > 0 &&
        (focus.kind === "net" ||
          focus.kind === "device" ||
          (focus.kind === "statement" &&
            st &&
            (!st.entities || st.entities.length === 0)))) ||
      (data.hasMaskGeometry !== null &&
        (focus.kind === "device" || isDeviceOnlyStmt));
    const sourcePolys = usePhysicalMask
      ? data.maskPolys
      : useMerged
        ? data.pMerged
        : data.pPolys;

    const unordItems = [];
    const nbrItems = [];
    const mateItems = [];
    const hiItems = [];
    let anyMatched = false;

    for (const item of sourcePolys) {
      const rel = shapeRelation(item, focus, data);
      if (!rel) continue;
      anyMatched = true;
      if (!maskItemVisible(view, item)) continue;
      if (rel === "unord") unordItems.push(item);
      else if (rel === "nbr") nbrItems.push(item);
      else if (rel === "mate") mateItems.push(item);
      else if (rel === "hi") hiItems.push(item);
    }

    // 1. Unordered peer columns: dashed outline only.
    strokeMaskItems(view, unordItems, "#d1d5db", 1.3, [3.5, 3]);

    // 2. Lift visible primary focus, symmetry mates, and coupled-free
    //    neighbors at full KLayout brightness in `.lyp` bottom-to-top order.
    const maskLayers = data.mask?.layers || [];
    const maskStipples = data.mask?.stipples || [];
    const liftItems = [...nbrItems, ...mateItems, ...hiItems];
    const byMaskLayer = new Map();
    const byPaletteLayer = new Map();
    for (const item of liftItems) {
      const indices = maskLayersForItem(view, item);
      if (indices !== null && data.maskKeyLayers) {
        for (const mlIdx of indices) {
          if (!maskLayers[mlIdx]?.visible) continue;
          let arr = byMaskLayer.get(mlIdx);
          if (!arr) {
            arr = [];
            byMaskLayer.set(mlIdx, arr);
          }
          for (const ring of item.loops) {
            if (ring.length >= 6) arr.push(ring);
          }
        }
      } else {
        let arr = byPaletteLayer.get(item.layer);
        if (!arr) {
          arr = [];
          byPaletteLayer.set(item.layer, arr);
        }
        for (const ring of item.loops) {
          if (ring.length >= 6) arr.push(ring);
        }
      }
    }
    for (let mlIdx = 0; mlIdx < maskLayers.length; mlIdx++) {
      const loops = byMaskLayer.get(mlIdx);
      if (!loops) continue;
      drawLoopsWithLayer(
        view,
        loops,
        maskLayers[mlIdx],
        maskStipples,
        view.maskPatterns,
      );
    }
    for (let i = 0; i < data.layers.length; i++) {
      const loops = byPaletteLayer.get(i);
      if (!loops) continue;
      drawLoopsWithLayer(
        view,
        loops,
        data.layers[i],
        data.stipples,
        view.patterns,
      );
    }

    // 3. Crisp semantic outlines over the lifted visible polygons.
    strokeMaskItems(view, nbrItems, "#fde68a", 1.4, null);
    strokeMaskItems(view, mateItems, "#93c5fd", 1.6, null);
    strokeMaskItems(
      view,
      hiItems,
      focus.kind === "entity" ? "#ffffff" : "#facc15",
      1.5,
      null,
    );
    if (anyMatched) return;

    // 4. Bounding-box fallback only when focus had zero polygons in the scene
    //    (e.g. a virtual edge pin or minimal test fixture), never when the
    //    user explicitly hid the layers carrying those polygons or when device
    //    ownership is ambiguous (`pBox = [0, 0, 0, 0]`).
    const boxes = [];
    if (focus.kind === "device") {
      if (!usePhysicalMask) {
        const dev = data.devices[focus.index];
        if (dev && nonDegenerateBox(dev.pBox)) boxes.push(dev.pBox);
      }
    } else if (focus.kind === "net") {
      data.entities.forEach((ent) => {
        if (ent.net === focus.index && nonDegenerateBox(ent.pBox)) {
          boxes.push(ent.pBox);
        }
      });
    } else if (focus.kind === "statement") {
      if (st) {
        if (!usePhysicalMask) {
          for (const di of st.devices || []) {
            const box = maskBoxForDevice(view, di, true);
            if (box) boxes.push(box);
          }
        }
        for (const ei of st.entities || []) {
          const ent = data.entities[ei];
          if (ent && nonDegenerateBox(ent.pBox)) boxes.push(ent.pBox);
        }
        if ((st.nets || []).length > 0) {
          const netSet = new Set(st.nets);
          data.entities.forEach((ent) => {
            if (
              ent.net !== null &&
              netSet.has(ent.net) &&
              nonDegenerateBox(ent.pBox)
            ) {
              boxes.push(ent.pBox);
            }
          });
        }
      }
    } else if (focus.kind === "entity") {
      const ent = data.entities[focus.index];
      if (ent && nonDegenerateBox(ent.pBox)) boxes.push(ent.pBox);
    }
    if (boxes.length === 0) return;
    context.save();
    context.strokeStyle = "#facc15";
    context.fillStyle = "rgba(250, 204, 21, 0.14)";
    context.lineWidth = Math.max(2, 2 * view.ratio);
    for (const box of boxes) {
      const [sx0, sy1] = worldToDevice(view, box[0], box[1]);
      const [sx1, sy0] = worldToDevice(view, box[2], box[3]);
      const rw = Math.max(4, sx1 - sx0);
      const rh = Math.max(4, sy1 - sy0);
      context.fillRect(sx0, sy0, rw, rh);
      context.strokeRect(sx0, sy0, rw, rh);
    }
    context.restore();
  }

  function statementHasTarget(st) {
    return Boolean(
      st &&
      ((st.nets && st.nets.length > 0) ||
        (st.devices && st.devices.length > 0) ||
        (st.entities && st.entities.length > 0) ||
        (st.overlays && st.overlays.length > 0)),
    );
  }

  function drawMask(view) {
    const { canvas, context, data } = view;
    const mask = data.mask;
    if (!mask) return;
    view.hitTargets = [];
    view.railTagBoxes = [];
    view.lastOverlayTags = [];

    const focus = activeFocus(view);
    const hlLayer =
      focus &&
      focus.kind === "layer" &&
      Boolean(mask.layers[focus.index]?.visible)
        ? focus.index
        : null;

    const scaleToWorld = mask.unit / data.unit;
    const maskView = {
      canvas,
      context,
      data: mask,
      ratio: view.ratio,
      scale: view.scale * scaleToWorld,
      x: view.x,
      y: view.y,
      stippleX: view.stippleX,
      stippleY: view.stippleY,
      highlighted: hlLayer,
      patterns: view.maskPatterns,
      scratch: view.scratch,
    };
    G.draw(maskView);
    view.scratch = maskView.scratch;

    if (hlLayer !== null) return;

    const hasMaskFocus =
      focus &&
      focus.kind !== "layer" &&
      (focus.kind !== "statement" ||
        statementHasTarget(data.statements[focus.index]));
    if (hasMaskFocus) {
      context.save();
      context.globalAlpha = G.HOVER_DIM;
      context.fillStyle = mask.style.background;
      context.fillRect(0, 0, canvas.width, canvas.height);
      context.restore();
      drawMaskFocus(view, focus);
      drawOverlays(view, focus);
    }
  }

  function draw(view) {
    if (view.destroyed) return;
    if (view.mode === "mask" && view.data.mask) {
      drawMask(view);
      return;
    }
    const { canvas, context, data } = view;
    view.hitTargets = [];
    view.railTagBoxes = [];
    view.lastOverlayTags = [];
    context.fillStyle = BG;
    context.fillRect(0, 0, canvas.width, canvas.height);

    drawBackdrop(view);

    const focus = activeFocus(view);
    const hasActiveHighlight =
      focus !== null &&
      (focus.kind !== "layer" || Boolean(data.layers[focus.index]?.visible)) &&
      (focus.kind !== "statement" ||
        statementHasTarget(data.statements[focus.index]));

    if (!hasActiveHighlight) {
      for (let i = 0; i < data.layers.length; i++) {
        drawShapeSet(view, i, () => true, true);
      }
      drawVias(view, null);
      drawRails(view, null);
      return;
    }

    const useMerged = useMergedShapes(focus, data);

    // 1. Background pass: keep merged net polygons (`lMerged` / `pMerged`) so
    //    hovering a via, column, or track never splits nearby metal traces back
    //    into per-entity seam boxes. Only nets/rows containing an `unord` peer
    //    split to per-entity polygons so unordered peers stay hollow dashed
    //    outlines instead of solid fills.
    const unordNets = new Set();
    let unordHasNullNet = false;
    if (!useMerged && focus.kind === "entity") {
      const ent = data.entities[focus.index];
      for (const ui of ent?.unord || []) {
        const uEnt = data.entities[ui];
        if (!uEnt) continue;
        if (uEnt.net === null || uEnt.net === undefined) {
          unordHasNullNet = true;
        } else {
          unordNets.add(uEnt.net);
        }
      }
    }
    const bgSplitNeeded = !useMerged && (unordNets.size > 0 || unordHasNullNet);
    for (let i = 0; i < data.layers.length; i++) {
      if (!bgSplitNeeded) {
        drawShapeSet(
          view,
          i,
          (item) =>
            useMerged ? shapeRelation(item, focus, data) === null : true,
          true,
        );
      } else {
        drawShapeSet(
          view,
          i,
          (item) =>
            item.net === null ? !unordHasNullNet : !unordNets.has(item.net),
          true,
        );
        drawShapeSet(
          view,
          i,
          (item) =>
            (item.net === null ? unordHasNullNet : unordNets.has(item.net)) &&
            shapeRelation(item, focus, data) === null,
          false,
        );
      }
    }

    // 2. Gentle dimming veil (`G.HOVER_DIM = 0.48`).
    context.save();
    context.globalAlpha = G.HOVER_DIM;
    context.fillStyle = BG;
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.restore();

    // 3. Unordered peer columns: dashed outline only (no solid fill!).
    drawShapeEmphasis(
      view,
      (item) => shapeRelation(item, focus, data) === "unord",
      "#d1d5db",
      1.3,
      [3.5, 3],
      useMerged,
    );

    // 4. Lifted foreground pass: coupled free neighbors, symmetry mates, and
    //    primary focus at full KLayout brightness.
    for (let i = 0; i < data.layers.length; i++) {
      drawShapeSet(
        view,
        i,
        (item) => {
          const rel = shapeRelation(item, focus, data);
          return rel === "hi" || rel === "mate" || rel === "nbr";
        },
        useMerged,
      );
    }

    // Emphasis strokes for coupled free neighbors (amber), symmetry mates
    // (sky blue), and primary hovered entity/net (crisp white).
    if (focus.kind !== "layer") {
      drawShapeEmphasis(
        view,
        (item) => shapeRelation(item, focus, data) === "nbr",
        "#fde68a",
        1.4,
        null,
        useMerged,
      );
      drawShapeEmphasis(
        view,
        (item) => shapeRelation(item, focus, data) === "mate",
        "#93c5fd",
        1.6,
        null,
        useMerged,
      );
      if (focus.kind === "entity") {
        drawShapeEmphasis(
          view,
          (item) => shapeRelation(item, focus, data) === "hi",
          "#ffffff",
          1.6,
          null,
          useMerged,
        );
      }
    }

    // 5. Static vias, header rails, and semantic constraint overlays.
    drawVias(view, focus);
    drawRails(view, focus);
    drawOverlays(view, focus);
  }

  function requestDraw(view) {
    if (view.destroyed) return;
    const raf = view.window.requestAnimationFrame;
    if (!raf) {
      draw(view);
      return;
    }
    if (view.pending) return;
    view.pending = true;
    view.drawRafId = raf.call(view.window, () => {
      view.pending = false;
      view.drawRafId = null;
      if (view.destroyed || !view.root.isConnected) {
        if (view.destroy) view.destroy();
        return;
      }
      draw(view);
    });
  }

  // Hit-tests explicit screen-space targets only: vias / free ends / edge pins
  // inside the diagram, plus margin headers (or docked edge icons) and
  // interior-frame header pills. Rows, columns, and tracks are not hoverable
  // across their in-diagram geometry.
  function hitTest(view, px, py) {
    let bestTarget = null;
    let bestDist = Infinity;
    for (const ht of view.hitTargets) {
      let hit = false;
      let dist = Infinity;
      if (ht.angled) {
        const cDist = Math.hypot(px - ht.cx, py - ht.cy);
        if (cDist <= 7 * ht.r) {
          hit = true;
          dist = cDist;
        } else {
          const dx = px - ht.ax;
          const dy = py - ht.ay;
          const u = dx * COL_COS - dy * COL_SIN;
          const v = dx * COL_SIN + dy * COL_COS;
          if (
            u >= -4 * ht.r &&
            u <= ht.len + 4 * ht.r &&
            Math.abs(v) <= ht.pad &&
            py >= 0
          ) {
            hit = true;
            dist = Math.abs(v);
          }
        }
      } else if (px >= ht.x0 && px <= ht.x1 && py >= ht.y0 && py <= ht.y1) {
        hit = true;
        const cx = (ht.x0 + ht.x1) * 0.5;
        const cy = (ht.y0 + ht.y1) * 0.5;
        dist = Math.hypot(px - cx, py - cy);
      }
      if (
        hit &&
        (!bestTarget ||
          ht.priority > bestTarget.priority ||
          (ht.priority === bestTarget.priority && dist < bestDist))
      ) {
        bestTarget = ht;
        bestDist = dist;
      }
    }
    if (bestTarget) {
      return { kind: bestTarget.kind, index: bestTarget.index };
    }
    return null;
  }

  // Safely render inline backtick spans (`foo`) as `<code>foo</code>`.
  function appendFormatted(doc, parent, text) {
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

  function addListener(bag, target, type, fn, opts) {
    target.addEventListener(type, fn, opts);
    bag.push(() => target.removeEventListener(type, fn, opts));
  }

  function clearListeners(bag) {
    while (bag.length > 0) {
      bag.pop()();
    }
  }

  function updateInspector(view) {
    if (view.destroyed) return;
    const box = view.inspector;
    if (!box) return;
    clearListeners(view.inspectorCleanups);
    const doc = box.ownerDocument;
    box.textContent = "";
    const focus = activeFocus(view);
    const isPinned =
      view.pinned !== null &&
      focus !== null &&
      view.pinned.kind === focus.kind &&
      view.pinned.index === focus.index;

    const makeHead = (title, tags, loc, extraEl) => {
      const head = doc.createElement("div");
      head.className = "head";
      const tEl = doc.createElement("span");
      tEl.className = "title";
      tEl.textContent = title;
      head.append(tEl);
      for (const tag of tags) {
        if (!tag) continue;
        const s = doc.createElement("span");
        s.className = "tag";
        s.textContent = tag;
        head.append(s);
      }
      if (extraEl) head.append(extraEl);
      if (loc) {
        const lEl = doc.createElement("span");
        lEl.className = "loc";
        lEl.textContent = loc;
        head.append(lEl);
      }
      if (isPinned) {
        const btn = doc.createElement("button");
        btn.type = "button";
        btn.className = "unpin";
        btn.textContent = "Unpin (Esc)";
        addListener(view.inspectorCleanups, btn, "click", () => {
          view.pinned = null;
          syncPinnedButtons(view);
          updateInspector(view);
          requestDraw(view);
        });
        head.append(btn);
      }
      box.append(head);
    };

    const addLine = (cls, text) => {
      if (!text) return;
      const p = doc.createElement("div");
      p.className = cls;
      appendFormatted(doc, p, text);
      box.append(p);
    };

    if (!focus) {
      const d = view.data;
      if (!d.hasLogical && !d.hasProp) {
        const [x0, y0, x1, y1] = physicalExtent(view);
        const u = d.unit;
        const tags = [
          `${((x1 - x0) * u).toFixed(2)} × ${((y1 - y0) * u).toFixed(2)} µm`,
        ];
        if (d.devices.length > 0) tags.push(`${d.devices.length} devices`);
        if (d.nets.length > 0) tags.push(`${d.nets.length} nets`);
        makeHead(`${d.title}${d.pdk ? ` (${d.pdk})` : ""}`, tags, "", null);
        addLine(
          "desc",
          "Hover or click any layer, device, or net in the sidebar to highlight it on the mask. Click a device's net chip to jump to that net.",
        );
        return;
      }
      makeHead(
        `${d.title}${d.pdk ? ` (${d.pdk})` : ""}`,
        [
          `${d.frames.length} frame${d.frames.length === 1 ? "" : "s"}`,
          `${d.colHeaders.length} cols`,
          `${d.trackHeaders.length} tracks`,
          `${d.devices.length} devices`,
          `${d.nets.length} nets`,
        ],
        "",
        null,
      );
      addLine(
        "desc",
        "Hover or click any column header (● anchored / ◐ slot / ○ free), track or row margin badge, via, or sidebar device, net, or statement to inspect what holds it vs. what stays open for lowering.",
      );
      return;
    }

    if (focus.kind === "layer") {
      const layer = activeLayers(view)[focus.index];
      if (!layer) return;
      makeHead(
        layer.name,
        [
          `GDS ${layer.layer}/${layer.datatype}`,
          layer.empty ? "empty" : layer.visible ? "visible" : "hidden",
        ],
        "",
        null,
      );
      if (layer.empty) {
        addLine(
          "desc",
          view.mode === "mask"
            ? "No polygon geometry on this layer in the GDS (cannot be shown)."
            : view.data.mask
              ? "No geometry on this layer in Logical / Proportional view (switch to Mask to inspect full GDS mask layers)."
              : "No geometry on this layer in this view.",
        );
      } else {
        addLine(
          "desc",
          "Click to toggle layer visibility. Hovering gently highlights shapes on this layer.",
        );
      }
    } else if (focus.kind === "device") {
      const dev = view.data.devices[focus.index];
      if (!dev) return;
      const chips = doc.createElement("span");
      chips.className = "net-chips";
      for (const nname of dev.nets || []) {
        const ni = view.data.nets.findIndex((n) => n.name === nname);
        if (ni < 0) continue;
        const btn = doc.createElement("button");
        btn.type = "button";
        btn.className = "net-jump";
        btn.textContent = nname;
        btn.title = `Jump to net ${nname}`;
        addListener(view.inspectorCleanups, btn, "click", () => {
          view.hover = null;
          view.pinned = { kind: "net", index: ni };
          view.activeTab = "nets";
          view.sr.querySelectorAll(".tabs>button").forEach((b) => {
            b.classList.toggle("active", b.dataset.tab === "nets");
          });
          renderTab(view);
          updateInspector(view);
          requestDraw(view);
        });
        chips.append(btn);
      }
      const noMaskGeom =
        view.mode === "mask" && !deviceHasMaskGeometry(view, focus.index);
      makeHead(
        dev.name,
        [
          dev.kind,
          dev.row ? `row: ${dev.row}` : "",
          dev.matched ? "matched" : "",
          dev.mate ? `mate: ${dev.mate}` : "",
          noMaskGeom ? "geometry unavailable" : "",
        ],
        "",
        chips.childNodes.length > 0 ? chips : null,
      );
      addLine(
        "desc",
        noMaskGeom
          ? `${dev.detail} Device geometry is unavailable or ambiguous from cell metadata alone; use the net chips above to highlight its nets.`
          : dev.detail,
      );
    } else if (focus.kind === "net") {
      const net = view.data.nets[focus.index];
      if (!net) return;
      makeHead(
        `Net ${net.name}`,
        [
          net.role,
          net.dir,
          net.edge ? `edge: ${net.edge}` : "",
          net.mate ? `mate: ${net.mate}` : "",
        ],
        "",
        null,
      );
      const parts = [];
      if (net.devices.length > 0) {
        parts.push(`Devices: ${net.devices.join(", ")}.`);
      }
      if (net.rules.length > 0) {
        parts.push(`Rules: ${net.rules.join("; ")}.`);
      }
      addLine(
        "desc",
        parts.length > 0 ? parts.join(" ") : "Connected routing net.",
      );
    } else if (focus.kind === "statement") {
      const st = view.data.statements[focus.index];
      if (!st) return;
      makeHead(st.title, [st.badge, st.kind], st.source, null);
      const seenIcons = new Map();
      for (const ov of st.overlays || []) {
        if (!ov.label) continue;
        const spec = OVERLAY_ICON_SPEC[ov.label];
        if (!spec || seenIcons.has(spec.key)) continue;
        const tone =
          ov.k === "arrow" ? "nbr" : ov.tone === "warn" ? "stmt" : "sym";
        seenIcons.set(spec.key, { ...spec, tone });
      }
      if (seenIcons.size > 0) {
        const keyBar = doc.createElement("div");
        keyBar.className = "icon-key";
        const items = [...seenIcons.values()].sort((a, b) => a.order - b.order);
        for (const item of items) {
          const span = doc.createElement("span");
          span.append(
            overlayIconSvg(doc, item.key, item.tone),
            doc.createTextNode(item.label),
          );
          keyBar.append(span);
        }
        box.append(keyBar);
      }
      addLine("desc", st.detail);
      if (st.why) addLine("why", `why: ${st.why}`);
    } else if (focus.kind === "entity") {
      const ent = view.data.entities[focus.index];
      if (!ent) return;
      const tags = [ent.kind];
      if (ent.freedom) tags.push(ent.freedom);
      else if (ent.anchored === true) tags.push("anchored");
      else if (ent.anchored === false) tags.push("free");
      if (ent.net !== null && view.data.nets[ent.net]) {
        tags.push(`net: ${view.data.nets[ent.net].name}`);
      }
      makeHead(ent.title, tags, ent.source, null);

      const hasCols =
        (ent.heldBy && ent.heldBy.length > 0) ||
        (ent.leftOpen && ent.leftOpen.length > 0);
      if (hasCols) {
        const cols = doc.createElement("div");
        cols.className = "cols";

        const makeCol = (heading, items) => {
          const col = doc.createElement("div");
          const k = doc.createElement("div");
          k.className = "col-k";
          k.textContent = heading;
          col.append(k);
          const ul = doc.createElement("ul");
          for (const item of items) {
            const li = doc.createElement("li");
            appendFormatted(doc, li, item);
            ul.append(li);
          }
          col.append(ul);
          return col;
        };

        const openItems = [...(ent.leftOpen || [])];
        if (view.modeT > 0.5 && ent.propNote) {
          openItems.push(ent.propNote);
        }
        cols.append(
          makeCol(
            "Held by",
            ent.heldBy.length > 0 ? ent.heldBy : ["No direct anchor."],
          ),
          makeCol(
            "Left open",
            openItems.length > 0 ? openItems : ["Fully anchored."],
          ),
        );
        box.append(cols);
      } else {
        addLine("desc", ent.detail);
      }
    }
  }

  function accentClassForDevice(kind) {
    if (kind === "PMOS") return "acc-pmos";
    if (kind === "NMOS") return "acc-nmos";
    if (kind === "CAP") return "acc-cap";
    if (kind === "RES") return "acc-res";
    if (kind === "CELL") return "acc-cell";
    return "";
  }

  function accentClassForStatement(kind) {
    if (
      kind === "symmetry" ||
      kind === "top_to_bottom" ||
      kind === "matched_group"
    ) {
      return "acc-sym";
    }
    if (
      kind === "unpaired" ||
      kind === "exclude_fill" ||
      kind === "same_metal"
    ) {
      return "acc-warn";
    }
    if (
      kind === "single_cuts" ||
      kind === "two_cuts" ||
      kind === "cut_choices" ||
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

  function hideSwatchTip(view) {
    view.tipTarget = null;
    view.tipLayer = null;
    if (!view.swatchTip) return;
    view.swatchTip.classList.remove("visible", "hidden");
    view.swatchTip.setAttribute("aria-hidden", "true");
  }

  function showSwatchTip(view, target, layer) {
    if (
      !view.swatchTip ||
      !view.body ||
      !view.root ||
      !view.root.classList.contains("compact")
    ) {
      hideSwatchTip(view);
      return;
    }
    view.tipTarget = target;
    view.tipLayer = layer;
    // Suppress the delayed native browser tooltip while the instant floating
    // label is shown in horizontal compact mode.
    target.removeAttribute("title");
    const tip = view.swatchTip;
    const doc = tip.ownerDocument;
    tip.textContent = "";
    const nameEl = doc.createElement("span");
    nameEl.className = "tip-name";
    nameEl.textContent = layer.name;
    tip.append(nameEl);
    if (layer.empty || !layer.visible) {
      const tag = doc.createElement("span");
      tag.className = "tip-tag";
      tag.textContent = layer.empty ? "empty" : "hidden";
      tip.append(tag);
    }
    tip.classList.toggle("hidden", Boolean(layer.empty || !layer.visible));
    tip.classList.add("visible");
    tip.setAttribute("aria-hidden", "false");

    const bodyBox = view.body.getBoundingClientRect();
    const targetBox = target.getBoundingClientRect();
    const sidebarBox = view.sidebar
      ? view.sidebar.getBoundingClientRect()
      : targetBox;
    const tipW = tip.offsetWidth || 0;
    const bodyW = view.body.clientWidth || bodyBox.width || 0;
    const centerX = targetBox.left - bodyBox.left + targetBox.width * 0.5;
    const maxLeft = Math.max(4, bodyW - tipW - 4);
    const left = Math.max(4, Math.min(maxLeft, centerX - tipW * 0.5));
    const top = Math.max(
      0,
      Math.max(targetBox.bottom, sidebarBox.bottom) - bodyBox.top + 3,
    );
    tip.style.left = `${Math.round(left)}px`;
    tip.style.top = `${Math.round(top)}px`;
  }

  function isSidebarHover(hover) {
    return Boolean(
      hover &&
      (hover.kind === "layer" ||
        hover.kind === "device" ||
        hover.kind === "net" ||
        hover.kind === "statement"),
    );
  }

  // Updates `.pinned` classes on existing sidebar item buttons in place so
  // clicking a button never tears down the hovered DOM node (preserving
  // `mouseleave` delivery, keyboard focus, and sidebar scroll position).
  function syncPinnedButtons(view) {
    if (!view.panel) return;
    view.panel.querySelectorAll(".row-btn").forEach((btn) => {
      const active = Boolean(
        view.pinned &&
        btn.dataset.kind === view.pinned.kind &&
        Number(btn.dataset.index) === view.pinned.index,
      );
      btn.classList.toggle("pinned", active);
    });
  }

  function renderTab(view) {
    if (view.destroyed) return;
    const list = view.panel;
    if (!list) return;
    clearListeners(view.panelCleanups);
    hideSwatchTip(view);
    let focusChanged = false;
    if (isSidebarHover(view.hover)) {
      view.hover = null;
      focusChanged = true;
    }
    if (view.activeTab !== "layers" && view.focusedLayer !== null) {
      view.focusedLayer = null;
      focusChanged = true;
    }
    const doc = list.ownerDocument;
    list.textContent = "";

    const isPinned = (kind, index) =>
      view.pinned && view.pinned.kind === kind && view.pinned.index === index;

    if (view.activeTab === "layers") {
      const compact = Boolean(
        view.root && view.root.classList.contains("compact"),
      );
      const groups = activeGroups(view);
      const stipples = activeStipples(view);
      let prevGroup = null;
      activeLayers(view).forEach((layer, index) => {
        if (
          layer.group !== null &&
          layer.group !== undefined &&
          layer.group !== prevGroup
        ) {
          const groupName = groups[layer.group];
          if (groupName) {
            const heading = doc.createElement("li");
            heading.className = "layer-group";
            heading.textContent = groupName;
            list.append(heading);
          }
        }
        prevGroup = layer.group;
        const li = doc.createElement("li");
        if (layer.group !== null && layer.group !== undefined) {
          li.className = "layer-member";
        }
        const label = doc.createElement("label");
        label.className = layer.empty ? "layer-row empty hidden" : "layer-row";
        const tipLabel = layer.empty
          ? `${layer.name} (empty in this view)`
          : layer.name;
        if (!compact) label.title = tipLabel;
        if (!layer.visible) label.classList.add("hidden");
        const box = doc.createElement("input");
        box.type = "checkbox";
        box.setAttribute("aria-label", tipLabel);
        box.checked = Boolean(layer.visible && !layer.empty);
        box.disabled = Boolean(layer.empty);
        addListener(view.panelCleanups, box, "change", () => {
          if (layer.empty) {
            box.checked = false;
            return;
          }
          layer.visible = box.checked;
          label.classList.toggle("hidden", !layer.visible);
          if (view.tipTarget === label) showSwatchTip(view, label, layer);
          updateInspector(view);
          requestDraw(view);
        });
        addListener(view.panelCleanups, box, "focus", () => {
          let visible = false;
          try {
            visible = box.matches(":focus-visible");
          } catch {
            // Ignore selector errors in environments without :focus-visible.
          }
          if (visible) {
            view.focusedLayer = index;
            showSwatchTip(view, label, layer);
            updateInspector(view);
            requestDraw(view);
          }
        });
        addListener(view.panelCleanups, box, "blur", () => {
          if (view.tipTarget === label) hideSwatchTip(view);
          if (view.focusedLayer === index) {
            view.focusedLayer = null;
            updateInspector(view);
            requestDraw(view);
          }
        });
        const swatch = doc.createElement("span");
        swatch.className = "swatch";
        swatch.append(G.swatchSvg(doc, layer, stipples, BG));
        const name = doc.createElement("span");
        name.className = "name";
        name.textContent = layer.name;
        label.append(box, swatch, name);
        if (layer.empty) {
          const emptyTag = doc.createElement("span");
          emptyTag.className = "empty-tag";
          emptyTag.textContent = "empty";
          label.append(emptyTag);
        }
        addListener(view.panelCleanups, label, "mousedown", (e) =>
          e.preventDefault(),
        );
        addListener(view.panelCleanups, label, "click", (e) => {
          if (e.detail > 0) {
            box.blur();
            const focused = view.sr.activeElement || doc.activeElement;
            if (view.sidebar && focused && view.sidebar.contains(focused)) {
              focused.blur();
            }
          }
        });
        addListener(view.panelCleanups, label, "mouseenter", () => {
          view.hover = { kind: "layer", index };
          showSwatchTip(view, label, layer);
          updateInspector(view);
          requestDraw(view);
        });
        addListener(view.panelCleanups, label, "mouseleave", () => {
          if (view.tipTarget === label) hideSwatchTip(view);
          if (
            view.hover &&
            view.hover.kind === "layer" &&
            view.hover.index === index
          ) {
            view.hover = null;
            updateInspector(view);
            requestDraw(view);
          }
        });
        li.append(label);
        list.append(li);
      });
      if (focusChanged) {
        updateInspector(view);
        requestDraw(view);
      }
      return;
    }

    const addItemButton = (
      kind,
      index,
      badge,
      mainText,
      subText,
      dotColor,
      accentCls,
    ) => {
      const li = doc.createElement("li");
      const btn = doc.createElement("button");
      btn.type = "button";
      btn.dataset.kind = kind;
      btn.dataset.index = String(index);
      const cls = ["row-btn"];
      if (accentCls) cls.push(accentCls);
      if (kind === "statement" && badge) cls.push("stmt-btn");
      btn.className = cls.join(" ");
      if (isPinned(kind, index)) btn.classList.add("pinned");
      btn.title = subText ? `${mainText} — ${subText}` : mainText;
      if (dotColor) {
        const dot = doc.createElement("span");
        dot.className = "dot";
        dot.style.background = dotColor;
        btn.append(dot);
      }
      if (badge) {
        const pill = doc.createElement("span");
        pill.className = "pill";
        pill.textContent = badge;
        btn.append(pill);
      }
      const lbl = doc.createElement("span");
      lbl.className = "main-lbl";
      lbl.textContent = mainText;
      btn.append(lbl);
      if (subText) {
        const sub = doc.createElement("span");
        sub.className = "sub";
        sub.textContent = subText;
        btn.append(sub);
      }
      addListener(view.panelCleanups, btn, "mouseenter", () => {
        view.hover = { kind, index };
        updateInspector(view);
        requestDraw(view);
      });
      addListener(view.panelCleanups, btn, "mouseleave", () => {
        if (
          view.hover &&
          view.hover.kind === kind &&
          view.hover.index === index
        ) {
          view.hover = null;
          updateInspector(view);
          requestDraw(view);
        }
      });
      addListener(view.panelCleanups, btn, "click", () => {
        if (isPinned(kind, index)) {
          view.pinned = null;
        } else {
          view.pinned = { kind, index };
        }
        syncPinnedButtons(view);
        updateInspector(view);
        requestDraw(view);
      });
      li.append(btn);
      list.append(li);
    };

    if (view.activeTab === "devices") {
      view.data.devices.forEach((dev, i) => {
        addItemButton(
          "device",
          i,
          dev.kind,
          dev.name,
          dev.summary,
          null,
          accentClassForDevice(dev.kind),
        );
      });
    } else if (view.activeTab === "nets") {
      view.data.nets.forEach((net, i) => {
        addItemButton(
          "net",
          i,
          net.role,
          net.name,
          net.mate ? `↔ ${net.mate}` : net.dir,
          net.color,
          "",
        );
      });
    } else if (view.activeTab === "statements") {
      view.data.statements.forEach((st, i) => {
        addItemButton(
          "statement",
          i,
          st.badge,
          st.title,
          st.source,
          null,
          accentClassForStatement(st.kind),
        );
      });
    }
    if (focusChanged) {
      updateInspector(view);
      requestDraw(view);
    }
  }

  function resize(view) {
    if (view.root) {
      const rootW = view.root.clientWidth;
      const isCompact = rootW > 0 && rootW < COMPACT_WIDTH;
      view.root.classList.toggle("compact", isCompact);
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
    if (
      canvas.width === width &&
      canvas.height === height &&
      view.ratio === ratio
    ) {
      return;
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
    if (view.fitted) {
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
  }

  function setMode(view, mode, instant) {
    if (view.destroyed) return;
    if (mode === "logical" && !view.data.hasLogical) return;
    if (mode === "prop" && !view.data.hasProp) return;
    if (mode === "mask" && !view.data.mask) return;
    const prevMode = view.mode;
    const nextTargetT = mode === "logical" ? 0 : 1;
    if (
      prevMode === mode &&
      (view.animating
        ? view.targetT === nextTargetT && !instant
        : Math.abs(view.modeT - nextTargetT) < 1e-4)
    ) {
      return;
    }
    const cam = captureCamera(view);
    const wasPhysical =
      prevMode === "mask" ||
      (prevMode === "prop" && Math.abs(view.modeT - 1) < 1e-4);
    view.animGen += 1;
    const gen = view.animGen;
    view.animating = false;
    view.animCam = null;
    view.mode = mode;
    if (view.btnLogical) {
      view.btnLogical.classList.toggle("active", mode === "logical");
    }
    if (view.btnProp) {
      view.btnProp.classList.toggle("active", mode === "prop");
    }
    if (view.btnMask) {
      view.btnMask.classList.toggle("active", mode === "mask");
    }
    if ((prevMode === "mask") !== (mode === "mask")) {
      hideSwatchTip(view);
      view.hover = null;
      view.focusedLayer = null;
      if (view.pinned && view.pinned.kind === "layer") view.pinned = null;
      if (view.activeTab === "layers") renderTab(view);
      updateInspector(view);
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

    if (mode === "mask") {
      view.animStart = null;
      view.modeT = 1;
      view.targetT = 1;
      if (wasPhysical && !cam.fitted) {
        preservePhysicalCamera();
      } else {
        applyCamera(view, cam);
      }
      draw(view);
      return;
    }

    view.targetT = nextTargetT;
    if (prevMode === "mask" && mode === "prop") {
      view.modeT = 1;
      view.animStart = null;
      if (!cam.fitted) {
        preservePhysicalCamera();
      } else {
        applyFit(view);
      }
      updateInspector(view);
      draw(view);
      return;
    }

    if (
      instant ||
      prevMode === "mask" ||
      prevMode === mode ||
      !view.window.requestAnimationFrame
    ) {
      view.modeT = view.targetT;
      view.animStart = null;
      applyCamera(view, cam);
      updateInspector(view);
      draw(view);
      return;
    }
    if (Math.abs(view.modeT - view.targetT) < 1e-4) {
      view.animStart = null;
      applyCamera(view, cam);
      updateInspector(view);
      draw(view);
      return;
    }
    view.animFrom = visualFromModeT(view, view.modeT);
    view.animStart = null;
    view.animating = true;
    view.animCam = cam;
    const step = (now) => {
      view.animRafId = null;
      if (view.destroyed || !view.root.isConnected) {
        if (view.destroy) view.destroy();
        return;
      }
      if (gen !== view.animGen || view.mode === "mask") return;
      if (view.animStart === null) view.animStart = now;
      const u = Math.min(1, (now - view.animStart) / ANIM_MS);
      const w = lerp(view.animFrom, view.targetT, easeInOutCubic(u));
      view.modeT = u >= 1 ? view.targetT : modeTFromVisual(view, w);
      applyCamera(view, view.animCam);
      draw(view);
      if (u < 1) {
        view.animRafId = view.window.requestAnimationFrame(step);
      } else {
        view.animStart = null;
        view.animating = false;
        view.animCam = null;
        updateInspector(view);
        refreshReadout(view);
      }
    };
    view.animRafId = view.window.requestAnimationFrame(step);
  }

  function devicePoint(view, event) {
    const box = view.canvas.getBoundingClientRect();
    return [
      (event.clientX - box.left) * view.ratio,
      (event.clientY - box.top) * view.ratio,
    ];
  }

  function attachShadow(host) {
    if (host.shadowRoot) return host.shadowRoot;
    const tpl = host.querySelector(":scope > template[shadowrootmode]");
    if (!tpl) return null;
    const sr = host.attachShadow({ mode: "open" });
    sr.appendChild(tpl.content);
    tpl.remove();
    return sr;
  }

  function mount(root) {
    const doc = root.ownerDocument;
    const win = doc.defaultView || globalThis;
    const sr = attachShadow(root) || root;
    const dataNode = root.querySelector(
      ':scope > script[type="application/json"]',
    );
    if (!dataNode) return;
    const data = decode(JSON.parse(dataNode.textContent || "{}"));
    const body = sr.querySelector(".body");
    const sidebar = sr.querySelector(".sidebar");
    let swatchTip = sr.querySelector(".swatch-tip");
    if (!swatchTip && body) {
      swatchTip = doc.createElement("div");
      swatchTip.className = "swatch-tip";
      swatchTip.setAttribute("role", "tooltip");
      swatchTip.setAttribute("aria-hidden", "true");
      body.append(swatchTip);
    }
    const canvas = sr.querySelector("canvas");
    const scroller = sr.querySelector(".scroller");
    const spacer = sr.querySelector(".spacer");
    const legend = sr.querySelector(".legend");
    const inspector = sr.querySelector(".inspector");
    const panel = sr.querySelector(".panel");
    const titleBadge = sr.querySelector(".title-badge");
    const readout = sr.querySelector(".readout");
    const btnLogical = sr.querySelector(".mode-logical");
    const btnProp = sr.querySelector(".mode-prop");
    const btnMask = sr.querySelector(".mode-mask");
    const zoomOut = sr.querySelector(".zoom-out");
    const fitBtn = sr.querySelector(".fit");
    const zoomIn = sr.querySelector(".zoom-in");

    if (titleBadge) {
      titleBadge.textContent = data.pdk
        ? `${data.title} · ${data.pdk}`
        : data.title;
      if (!titleBadge.textContent) titleBadge.style.display = "none";
    }
    const maskOnly = !data.hasLogical && !data.hasProp && Boolean(data.mask);
    if (maskOnly) {
      root.classList.add("mask-only");
      const hideEmptyTab = (tabName, empty) => {
        const btn = sr.querySelector(`.tabs>button[data-tab="${tabName}"]`);
        if (btn && empty) btn.classList.add("hidden");
      };
      hideEmptyTab("devices", data.devices.length === 0);
      hideEmptyTab("nets", data.nets.length === 0);
      hideEmptyTab("statements", data.statements.length === 0);
      if (
        data.devices.length === 0 &&
        data.nets.length === 0 &&
        data.statements.length === 0
      ) {
        root.classList.add("no-tabs", "no-inspector");
      }
    }
    if (btnLogical) {
      btnLogical.classList.toggle("active", data.initialMode === "logical");
      if (!data.hasLogical) {
        btnLogical.disabled = true;
        btnLogical.title = "No routing diagram supplied";
      }
    }
    if (btnProp) {
      btnProp.classList.toggle("active", data.initialMode === "prop");
      if (!data.hasProp) {
        btnProp.disabled = true;
        btnProp.title = "No lowered data supplied";
      }
    }
    if (btnMask) {
      btnMask.classList.toggle("active", data.initialMode === "mask");
      if (!data.mask) {
        btnMask.disabled = true;
        btnMask.title = "No GDS supplied";
      }
    }

    const startT = data.initialMode === "logical" ? 0 : 1;
    if (!root.hasAttribute("tabindex")) root.tabIndex = -1;
    const view = {
      root,
      sr,
      body,
      sidebar,
      swatchTip,
      tipTarget: null,
      tipLayer: null,
      window: win,
      data,
      canvas,
      context: canvas.getContext("2d"),
      scroller,
      spacer,
      legend,
      inspector,
      panel,
      readout,
      btnLogical,
      btnProp,
      btnMask,
      zoomOut,
      fitBtn,
      zoomIn,
      patterns: new Map(),
      maskPatterns: new Map(),
      scratch: null,
      ratio: win.devicePixelRatio || 1,
      mode: data.initialMode,
      modeT: startT,
      targetT: startT,
      animFrom: 0,
      animStart: null,
      animGen: 0,
      animating: false,
      animCam: null,
      animRafId: null,
      drawRafId: null,
      destroyed: false,
      destroy: null,
      panelCleanups: [],
      inspectorCleanups: [],
      scale: 1,
      fitScale: 1,
      x: 0,
      y: 0,
      stippleX: 0,
      stippleY: 0,
      fitted: true,
      carryBounds: null,
      dragging: false,
      dragStart: null,
      dragMoved: false,
      scrollMaxX: 0,
      scrollMaxY: 0,
      syncedLeft: 0,
      syncedTop: 0,
      lastPointer: null,
      activeTab: "layers",
      hover: null,
      focusedLayer: null,
      hoverHit: false,
      pinned: null,
      pending: false,
      hitTargets: [],
      railTagBoxes: [],
      lastOverlayTags: [],
    };

    const cleanups = [];
    let ro = null;
    let densityCleanup = null;

    root._layoutView = {
      view,
      setMode: (mode, instant) => setMode(view, mode, instant),
      pin: (focus) => {
        if (view.destroyed) return;
        view.pinned = focus;
        syncPinnedButtons(view);
        updateInspector(view);
        draw(view);
      },
      panBounds: () => panBounds(view),
      hitTest: (px, py) => hitTest(view, px, py),
      zoom: (factor, px, py) => {
        if (view.destroyed) return false;
        const ok = zoom(view, factor, px, py);
        if (ok) draw(view);
        return ok;
      },
      translate: (dx, dy) => {
        if (view.destroyed) return false;
        const ok = translate(view, dx, dy);
        if (ok) draw(view);
        return ok;
      },
      repelLabels,
      destroy: () => {
        if (view.destroy) view.destroy();
      },
    };

    if (btnLogical) {
      addListener(cleanups, btnLogical, "click", () =>
        setMode(view, "logical", false),
      );
    }
    if (btnProp) {
      addListener(cleanups, btnProp, "click", () =>
        setMode(view, "prop", false),
      );
    }
    if (btnMask) {
      addListener(cleanups, btnMask, "click", () =>
        setMode(view, "mask", false),
      );
    }

    const zoomAnchor = () =>
      view.fitted
        ? viewportAnchor(view)
        : [canvas.width / 2, canvas.height / 2];
    if (zoomIn) {
      addListener(cleanups, zoomIn, "click", () => {
        const [ax, ay] = zoomAnchor();
        if (zoom(view, 1.35, ax, ay)) {
          requestDraw(view);
        }
      });
    }
    if (zoomOut) {
      addListener(cleanups, zoomOut, "click", () => {
        const [ax, ay] = zoomAnchor();
        if (zoom(view, 1 / 1.35, ax, ay)) {
          requestDraw(view);
        }
      });
    }
    if (fitBtn) {
      addListener(cleanups, fitBtn, "click", () => {
        if (applyFit(view)) requestDraw(view);
      });
    }

    sr.querySelectorAll(".tabs>button").forEach((tabBtn) => {
      addListener(cleanups, tabBtn, "click", () => {
        const next = tabBtn.dataset.tab;
        if (!next) return;
        view.activeTab = next;
        sr.querySelectorAll(".tabs>button").forEach((b) => {
          b.classList.toggle("active", b.dataset.tab === next);
        });
        renderTab(view);
      });
    });

    if (panel) {
      addListener(cleanups, panel, "mouseleave", () => {
        hideSwatchTip(view);
        if (isSidebarHover(view.hover)) {
          view.hover = null;
          updateInspector(view);
          requestDraw(view);
        }
      });
      addListener(cleanups, panel, "scroll", () => hideSwatchTip(view), {
        passive: true,
      });
    }

    const surfaces = scroller ? [scroller, canvas] : [canvas];
    if (scroller) {
      addListener(cleanups, scroller, "scroll", () => {
        const left = scroller.scrollLeft;
        const top = scroller.scrollTop;
        const leftChanged = left !== view.syncedLeft;
        const topChanged = top !== view.syncedTop;
        if (!leftChanged && !topChanged) return;
        view.syncedLeft = left;
        view.syncedTop = top;
        const b = panBounds(view);
        let nx = view.x;
        let ny = view.y;
        if (leftChanged && view.scrollMaxX > 0 && b.rangeX > 0) {
          const clamped = Math.min(view.scrollMaxX, Math.max(0, left));
          nx = b.maxX - (clamped / view.scrollMaxX) * b.rangeX;
        }
        if (topChanged && view.scrollMaxY > 0 && b.rangeY > 0) {
          const clamped = Math.min(view.scrollMaxY, Math.max(0, top));
          ny = b.maxY - (clamped / view.scrollMaxY) * b.rangeY;
        }
        const actualX = nx - view.x;
        const actualY = ny - view.y;
        if (Math.abs(actualX) <= 1e-6 && Math.abs(actualY) <= 1e-6) return;
        view.stippleX += actualX;
        view.stippleY += actualY;
        view.x = nx;
        view.y = ny;
        view.fitted = false;
        relaxCarryBounds(view);
        syncAnimCam(view);
        refreshReadout(view);
        requestDraw(view);
      });
    }

    const onWheel = (event) => {
      if (!event.ctrlKey && !event.metaKey) return;
      event.preventDefault();
      const lines = event.deltaMode === 1 ? 16 : 1;
      const factor = Math.exp(-event.deltaY * lines * 0.005);
      const [px, py] = devicePoint(view, event);
      if (zoom(view, factor, px, py)) requestDraw(view);
    };

    // Prevent mobile browser pinch-to-zoom on surrounding chrome (toolbar,
    // sidebar, legend, inspector) while preserving pinch-zoom inside the stage.
    addListener(
      cleanups,
      sr,
      "touchmove",
      (event) => {
        if (
          event.touches.length > 1 &&
          !surfaces.some((s) => s.contains(event.target))
        ) {
          event.preventDefault();
        }
      },
      { passive: false },
    );
    addListener(
      cleanups,
      sr,
      "gesturestart",
      (event) => {
        event.preventDefault();
      },
      { passive: false },
    );
    addListener(
      cleanups,
      sr,
      "gesturechange",
      (event) => {
        event.preventDefault();
      },
      { passive: false },
    );

    const handleSurfaceTap = (clientX, clientY) => {
      if (view.mode === "mask") return;
      const box = view.canvas.getBoundingClientRect();
      const px = (clientX - box.left) * view.ratio;
      const py = (clientY - box.top) * view.ratio;
      const hit = hitTest(view, px, py);
      if (
        hit &&
        view.pinned &&
        view.pinned.kind === hit.kind &&
        view.pinned.index === hit.index
      ) {
        view.pinned = null;
      } else {
        view.pinned = hit;
      }
      syncPinnedButtons(view);
      updateInspector(view);
      requestDraw(view);
    };

    let pinch = null;
    const seedPinch = (touches) => {
      const [t0, t1] = touches;
      const [x0, y0] = devicePoint(view, t0);
      const [x1, y1] = devicePoint(view, t1);
      pinch = {
        dist: Math.max(1, Math.hypot(x1 - x0, y1 - y0)),
        midX: (x0 + x1) * 0.5,
        midY: (y0 + y1) * 0.5,
      };
    };
    // Leave 1-finger touches untouched so native scrolling (and the host chat
    // scroll view on mobile) behaves cleanly with zero jump; handle 2-finger
    // pinch-zoom and 2-finger 2D pan directly.
    const onTouchStart = (event) => {
      if (event.touches.length === 2) {
        seedPinch(event.touches);
      } else {
        pinch = null;
      }
    };
    const onTouchMove = (event) => {
      if (event.touches.length > 2) {
        if (event.cancelable) event.preventDefault();
        return;
      }
      if (event.touches.length !== 2 || !pinch) return;
      if (event.cancelable) event.preventDefault();
      const [t0, t1] = event.touches;
      const [x0, y0] = devicePoint(view, t0);
      const [x1, y1] = devicePoint(view, t1);
      const dist = Math.max(1, Math.hypot(x1 - x0, y1 - y0));
      const midX = (x0 + x1) * 0.5;
      const midY = (y0 + y1) * 0.5;
      const factor = dist / pinch.dist;
      if (pinchTransform(view, factor, pinch.midX, pinch.midY, midX, midY)) {
        requestDraw(view);
      }
      pinch = { dist, midX, midY };
    };
    const onTouchEnd = (event) => {
      if (event.touches.length === 2) {
        seedPinch(event.touches);
      } else {
        pinch = null;
      }
    };
    const onTouchCancel = () => {
      pinch = null;
    };

    const onMouseDown = (event) => {
      if (event.button !== 0) return;
      if (
        typeof root.focus === "function" &&
        (!doc.activeElement || !root.contains(doc.activeElement))
      ) {
        try {
          root.focus({ preventScroll: true });
        } catch {
          root.focus();
        }
      }
      view.dragging = true;
      view.dragMoved = false;
      view.dragStart = { x: event.clientX, y: event.clientY };
      if (canPan(view)) {
        for (const s of surfaces) s.style.cursor = "grabbing";
      }
    };
    // Pan once per event (surface sees it before window so readout reflects
    // the layout point now under the pointer).
    let panned = null;
    const pan = (event) => {
      if (!root.isConnected) {
        destroy();
        return;
      }
      if (!view.dragging || !view.dragStart || event === panned) return;
      panned = event;
      const dx = (event.clientX - view.dragStart.x) * view.ratio;
      const dy = (event.clientY - view.dragStart.y) * view.ratio;
      if (Math.hypot(dx, dy) > 2) view.dragMoved = true;
      view.dragStart = { x: event.clientX, y: event.clientY };
      if (translate(view, dx, dy)) requestDraw(view);
    };
    const onMouseUp = () => {
      if (!root.isConnected) {
        destroy();
        return;
      }
      if (!view.dragging) return;
      view.dragging = false;
      view.dragStart = null;
      syncControls(view);
    };
    addListener(cleanups, win, "mousemove", pan);
    addListener(cleanups, win, "mouseup", onMouseUp);
    const onMouseEnter = () => {
      if (view.hover && view.hover.kind === "layer") {
        view.hover = null;
        hideSwatchTip(view);
        updateInspector(view);
        requestDraw(view);
      }
    };
    const onMouseMove = (event) => {
      view.lastPointer = { clientX: event.clientX, clientY: event.clientY };
      pan(event);
      refreshReadout(view);
      if (view.dragging) return;
      if (view.mode === "mask") {
        view.hoverHit = false;
        if (view.hover && view.hover.kind === "entity") {
          view.hover = null;
          updateInspector(view);
          requestDraw(view);
        }
        syncControls(view);
        return;
      }
      const [px, py] = devicePoint(view, event);
      const hit = hitTest(view, px, py);
      view.hoverHit = hit !== null;
      syncControls(view);
      const same =
        (hit === null && view.hover === null) ||
        (hit !== null &&
          view.hover !== null &&
          hit.kind === view.hover.kind &&
          hit.index === view.hover.index);
      if (!same) {
        view.hover = hit;
        updateInspector(view);
        requestDraw(view);
      }
    };
    const onMouseLeave = () => {
      view.lastPointer = null;
      view.hoverHit = false;
      refreshReadout(view);
      syncControls(view);
      if (view.hover && view.hover.kind === "entity") {
        view.hover = null;
        updateInspector(view);
        requestDraw(view);
      }
    };
    const onClick = (event) => {
      if (view.dragMoved) {
        view.dragMoved = false;
        return;
      }
      handleSurfaceTap(event.clientX, event.clientY);
    };

    for (const surface of surfaces) {
      addListener(cleanups, surface, "wheel", onWheel, { passive: false });
      addListener(cleanups, surface, "touchstart", onTouchStart, {
        passive: true,
      });
      addListener(cleanups, surface, "touchmove", onTouchMove, {
        passive: false,
      });
      addListener(cleanups, surface, "touchend", onTouchEnd, { passive: true });
      addListener(cleanups, surface, "touchcancel", onTouchCancel, {
        passive: true,
      });
      addListener(cleanups, surface, "mousedown", onMouseDown);
      addListener(cleanups, surface, "mouseenter", onMouseEnter);
      addListener(cleanups, surface, "mousemove", onMouseMove);
      addListener(cleanups, surface, "mouseleave", onMouseLeave);
      addListener(cleanups, surface, "click", onClick);
    }

    const onKeyDown = (event) => {
      if (!root.isConnected) {
        destroy();
        return;
      }
      const target =
        (typeof event.composedPath === "function" && event.composedPath()[0]) ||
        event.target;
      if (
        target &&
        (target.tagName === "INPUT" || target.tagName === "TEXTAREA")
      ) {
        return;
      }
      const eventTarget = event.target;
      const targetViewer =
        eventTarget && typeof eventTarget.closest === "function"
          ? eventTarget.closest(".layout-view")
          : null;
      if (targetViewer && targetViewer !== root) return;
      const activeEl = doc.activeElement;
      const activeViewer =
        activeEl && typeof activeEl.closest === "function"
          ? activeEl.closest(".layout-view")
          : null;
      if (activeViewer && activeViewer !== root) return;
      if (!targetViewer && !activeViewer) {
        if (doc.querySelectorAll(".layout-view").length > 1) return;
      }
      if (event.key === "Escape" && view.pinned) {
        view.pinned = null;
        syncPinnedButtons(view);
        updateInspector(view);
        requestDraw(view);
      } else if (event.key === "1" && data.hasLogical) {
        setMode(view, "logical", false);
      } else if (event.key === "2" && data.hasProp) {
        setMode(view, "prop", false);
      } else if (event.key === "3" && data.mask) {
        setMode(view, "mask", false);
      } else if (event.key === "0") {
        if (applyFit(view)) requestDraw(view);
      }
    };
    addListener(cleanups, win, "keydown", onKeyDown);

    const onViewportChange = () => {
      if (!root.isConnected) {
        destroy();
        return;
      }
      resize(view);
      requestDraw(view);
    };
    if (typeof win.ResizeObserver === "function") {
      ro = new win.ResizeObserver(onViewportChange);
      ro.observe(root);
      ro.observe(canvas);
    } else {
      addListener(cleanups, win, "resize", onViewportChange);
    }
    const watchDensity = () => {
      if (view.destroyed || typeof win.matchMedia !== "function") return;
      const ratio = win.devicePixelRatio || 1;
      const query = win.matchMedia(`(resolution: ${ratio}dppx)`);
      const changed = () => {
        query.removeEventListener("change", changed);
        densityCleanup = null;
        if (!root.isConnected || view.destroyed) {
          destroy();
          return;
        }
        onViewportChange();
        watchDensity();
      };
      densityCleanup = () => {
        query.removeEventListener("change", changed);
      };
      query.addEventListener("change", changed);
    };
    watchDensity();

    function destroy() {
      if (view.destroyed) return;
      view.destroyed = true;
      view.animGen += 1;
      view.animating = false;
      view.animCam = null;
      view.pending = false;
      if (typeof win.cancelAnimationFrame === "function") {
        if (view.drawRafId !== null) win.cancelAnimationFrame(view.drawRafId);
        if (view.animRafId !== null) win.cancelAnimationFrame(view.animRafId);
      }
      view.drawRafId = null;
      view.animRafId = null;
      hideSwatchTip(view);
      clearListeners(cleanups);
      clearListeners(view.panelCleanups);
      clearListeners(view.inspectorCleanups);
      if (ro) {
        ro.disconnect();
        ro = null;
      }
      if (densityCleanup) {
        densityCleanup();
        densityCleanup = null;
      }
      view.patterns.clear();
      view.maskPatterns.clear();
      view.scratch = null;
      delete root._layoutView;
    }
    view.destroy = destroy;

    resize(view);
    renderTab(view);
    updateInspector(view);
    applyFit(view);
    draw(view);
  }

  const current = document.currentScript;
  const root = current && current.parentElement;
  if (root && root.classList.contains("layout-view")) {
    mount(root);
  }
});
