// Viewer chrome: 2-column inspector, 4-tab sidebar (Layers / Devices /
// Nets / Statements), compact swatch tooltip, resize, and mode switching.

import * as G from "../gds/gds_render.mjs";
import { addListener, clearListeners } from "../../common/js/listeners.mjs";
import {
  ANIM_MS,
  BG,
  COMPACT_WIDTH,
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
  applyCamera,
  applyFit,
  captureCamera,
  clamp,
  fitMetrics,
  maxScaleFor,
  modeTFromVisual,
  panBounds,
  physicalExtent,
  refreshReadout,
  syncAnimCam,
  syncControls,
  syncScroller,
  visualFromModeT,
} from "./camera.mjs";
import { activeFocus } from "./labels.mjs";
import { OVERLAY_ICON_SPEC, overlayIconSvg } from "./draw_overlays.mjs";
import { draw, requestDraw } from "./draw_scene.mjs";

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

export function updateInspector(view) {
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

export function hideSwatchTip(view) {
  view.tipTarget = null;
  view.tipLayer = null;
  if (!view.swatchTip) return;
  view.swatchTip.classList.remove("visible", "hidden");
  view.swatchTip.setAttribute("aria-hidden", "true");
}

export function showSwatchTip(view, target, layer) {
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

export function isSidebarHover(hover) {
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
export function syncPinnedButtons(view) {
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

export function renderTab(view) {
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

export function resize(view) {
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

export function setMode(view, mode, instant) {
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

export function devicePoint(view, event) {
  const box = view.canvas.getBoundingClientRect();
  return [
    (event.clientX - box.left) * view.ratio,
    (event.clientY - box.top) * view.ratio,
  ];
}
