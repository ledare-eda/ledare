// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Level switching for hierarchical schematic views: lazy instantiation of
// embedded child modules (`<template class="level-tpl">`), descending into
// instances (`open`), ascending by depth (`goTo`, `up`), leaving a level,
// saving and restoring the camera, updating the breadcrumb and badge, and
// tracking the active level's probe group.
//
// Plain script, without Alpine, as `select.mjs` is: the Alpine panel
// (`panel.mjs`) uses it, and so does a view without a panel (`plain`).
//
// The level shown is the view's: its drawing, the index of its elements and
// what the script knows of its module are `view.svg`, `view.index` and
// `view.data`, and all of it `view.level`, which every code that marks,
// tells, follows or annotates reads, so that none of it reads the root's
// while a child is shown.
//
// A view's levels are its own templates, or, where its host holds levels
// once for several views (`view.shared`, html.rs `shared_levels`), copies of
// the host's: `shared.modules` what the script knows of each, the `i`th the
// level `i + 1`, and `shared.template(index)` its template, which stays for
// the next view to copy.

import { addListener, clearListeners } from "../../common/js/listeners.mjs";
import { probeGroupOf } from "../../common/js/probe.mjs";
import { focusHostWithoutScroll } from "../../common/js/viewport.mjs";
import { indexDrawing, own, painter } from "./select.mjs";

const moduleOf = (mod) => ({
  title: mod.title || "",
  probeGroup: mod.probeGroup || "",
  parts: mod.parts || [],
  nets: mod.nets || [],
  intents: mod.intents || [],
  portGroups: mod.portGroups || {},
  instances: mod.instances || {},
  anchors: mod.anchors || {},
});

export function createLevels(view, hooks = {}) {
  const { root, sr, doc, scroller, data } = view;
  const shared = view.shared || null;
  const modules = [
    {
      title: data.title || "",
      probeGroup: null,
      parts: data.parts || [],
      nets: data.nets || [],
      intents: data.intents || [],
      portGroups: data.portGroups || {},
      instances: data.instances || {},
    },
    ...((shared ? shared.modules : data.modules) || []).map(moduleOf),
  ];
  const pdk = data.pdk || "";
  const badgeText = (title) => (pdk ? `${title} \u{00b7} ${pdk}` : title);
  const badgeEl = sr.querySelector(".bar > .meta > .badge");
  // The breadcrumb, in the bar, or in the frame of a view without one.
  const crumbsEl = hooks.crumbsEl ?? sr.querySelector(".bar > .crumbs");

  const cleanups = [];
  const levelMap = new Map();
  let activeModule = 0;
  let path = [];

  const initLevel = (moduleIndex, content, fragment) => {
    const svg = content.querySelector("svg.schematic");
    const marks = content.querySelector("svg.marks");
    const notes = content.querySelector("svg.notes");
    const index = moduleIndex === 0 ? view.index : indexDrawing(svg);
    const paint = painter({ svg, marks, data: modules[moduleIndex], index });
    // What the script knows of the level's module: the root's is the view's
    // own data, with what its host gave it (`outside`, `notes`).
    const levelData = moduleIndex === 0 ? data : modules[moduleIndex];
    const level = {
      moduleIndex,
      content,
      svg,
      marks,
      notes,
      index,
      paint,
      data: levelData,
    };
    levelMap.set(moduleIndex, level);
    if (typeof hooks.onInitLevel === "function") {
      hooks.onInitLevel(level, fragment);
    }
    return level;
  };

  const rootContent =
    scroller.querySelector('.content[data-module="0"]') ||
    scroller.querySelector(".content");
  // The level shown made the view's.
  const show = (level) => {
    view.level = level;
    view.svg = level.svg;
    view.index = level.index;
    view.data = level.data;
  };
  if (rootContent) {
    show(initLevel(0, rootContent, null));
  }

  const ensureLevel = (moduleIndex) => {
    if (levelMap.has(moduleIndex)) return levelMap.get(moduleIndex);
    const tpl = shared
      ? shared.template(moduleIndex)
      : sr.querySelector(`template.level-tpl[data-module="${moduleIndex}"]`);
    if (!tpl) return null;
    const frag = doc.importNode(tpl.content, true);
    const content = frag.querySelector(".content");
    if (!content) return null;
    content.hidden = true;
    scroller.appendChild(content);
    const level = initLevel(moduleIndex, content, frag);
    // A host's template stays for its other views to copy.
    if (!shared) tpl.remove();
    return level;
  };

  const syncChrome = () => {
    const currentMod = modules[activeModule];
    if (badgeEl && currentMod.title) {
      badgeEl.textContent = badgeText(currentMod.title);
    }
    if (!crumbsEl) return;
    if (path.length === 0) {
      crumbsEl.hidden = true;
      crumbsEl.replaceChildren();
      return;
    }
    crumbsEl.hidden = false;
    const items = [];
    const makeCrumb = (label, depth, current) => {
      const btn = doc.createElement("button");
      btn.type = "button";
      btn.className = current ? "crumb current" : "crumb";
      btn.dataset.depth = String(depth);
      btn.textContent = label;
      // Whole on hover, where its button shortens it; its length, by which
      // its least width keeps it told apart (schematic_view.css).
      btn.title = label;
      btn.style.setProperty("--crumb-chars", String(label.length));
      if (current) btn.setAttribute("aria-current", "page");
      return btn;
    };
    const makeSep = () => {
      const sep = doc.createElement("span");
      sep.className = "sep";
      sep.setAttribute("aria-hidden", "true");
      sep.textContent = "\u{203a}";
      return sep;
    };
    items.push(makeCrumb(modules[0].title || "root", 0, false));
    path.forEach((frame, idx) => {
      items.push(makeSep());
      const label = frame.title
        ? `${frame.instance} \u{00b7} ${frame.title}`
        : frame.instance;
      items.push(makeCrumb(label, idx + 1, idx === path.length - 1));
    });
    crumbsEl.replaceChildren(...items);
  };

  const hasViewFocus = () => !!(sr.activeElement || doc.activeElement === root);

  const childOf = (instanceName) => {
    const mod = modules[activeModule];
    return (mod && own(mod.instances, instanceName)) || null;
  };

  const probeGroup = () => {
    if (activeModule === 0) return probeGroupOf(root);
    return modules[activeModule].probeGroup || "";
  };

  const leave = (prevLevel) => {
    if (typeof hooks.onLeave === "function") {
      hooks.onLeave(prevLevel);
    }
    if (prevLevel) prevLevel.paint(null, null, null);
  };

  const open = (instanceName) => {
    const child = childOf(instanceName);
    if (!child || !modules[child.module]) return false;
    const nextLevel = ensureLevel(child.module);
    if (!nextLevel) return false;
    const hadFocus = hasViewFocus();
    const prevModule = activeModule;
    const prevLevel = levelMap.get(prevModule);
    const savedZoom = view.zoom.snapshot();
    leave(prevLevel);
    if (prevLevel) prevLevel.content.hidden = true;
    nextLevel.content.hidden = false;
    const frame = {
      instance: instanceName,
      parentModule: prevModule,
      title: child.title || modules[child.module].title,
      parentTitle: modules[prevModule].title,
      pinNets: child.pins || {},
      savedZoom,
    };
    path = [...path, frame];
    activeModule = child.module;
    show(nextLevel);
    // The breadcrumb before the camera: a path that wraps takes height
    // from the frame, which the fit is measured in; and so does whatever
    // the view changes of its frame for the level (`beforeCamera`).
    syncChrome();
    if (typeof hooks.beforeCamera === "function") hooks.beforeCamera(nextLevel);
    view.zoom.setTarget(nextLevel.content, nextLevel.svg);
    if (typeof hooks.onChange === "function") {
      hooks.onChange({
        action: "open",
        moduleIndex: activeModule,
        path,
        prevLevel,
        level: nextLevel,
        instance: instanceName,
      });
    }
    if (hadFocus) focusHostWithoutScroll(root, doc);
    return true;
  };

  const goTo = (depth) => {
    if (depth < 0 || depth >= path.length) return false;
    const popped = path[depth];
    const targetModule = popped.parentModule;
    const targetLevel = levelMap.get(targetModule);
    if (!targetLevel) return false;
    const hadFocus = hasViewFocus();
    const prevLevel = levelMap.get(activeModule);
    leave(prevLevel);
    if (prevLevel) prevLevel.content.hidden = true;
    targetLevel.content.hidden = false;
    path = path.slice(0, depth);
    activeModule = targetModule;
    show(targetLevel);
    // The breadcrumb before the camera: the saved zoom and scroll are
    // restored as they were only in the frame that they were saved in,
    // which a path that wraps over more lines makes shorter.
    syncChrome();
    if (typeof hooks.beforeCamera === "function")
      hooks.beforeCamera(targetLevel);
    view.zoom.setTarget(targetLevel.content, targetLevel.svg, popped.savedZoom);
    if (typeof hooks.onChange === "function") {
      hooks.onChange({
        action: "goTo",
        moduleIndex: activeModule,
        path,
        prevLevel,
        level: targetLevel,
        restoredInstance: popped.instance,
      });
    }
    if (hadFocus) focusHostWithoutScroll(root, doc);
    return true;
  };

  const up = () => (path.length > 0 ? goTo(path.length - 1) : false);

  // The instances entered from the root to the level shown, by name.
  const names = () => path.map((frame) => frame.instance);

  // Descends through `instances`, by name from the root's, as far as they
  // open: a host that places a view anew shows the level that its last one
  // showed. Returns how many it opened.
  const openPath = (instances) => {
    let opened = 0;
    for (const name of instances || []) {
      if (!open(name)) break;
      opened += 1;
    }
    return opened;
  };

  if (crumbsEl) {
    addListener(cleanups, crumbsEl, "click", (event) => {
      const btn =
        event.target && event.target.closest
          ? event.target.closest("button.crumb")
          : null;
      if (!btn) return;
      const depth = Number(btn.dataset.depth);
      if (Number.isInteger(depth)) goTo(depth);
    });
  }

  return {
    currentModule: () => modules[activeModule],
    currentLevel: () => levelMap.get(activeModule) || null,
    levelAt: (index) => levelMap.get(index) || null,
    childOf,
    probeGroup,
    open,
    goTo,
    up,
    path: names,
    openPath,
    destroy() {
      clearListeners(cleanups);
    },
  };
}
