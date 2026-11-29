// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Shared Alpine.js Shadow DOM lifecycle helper for Ledare interactive views.
//
// Inside an open Shadow Root, Alpine's `document.body` MutationObserver does
// not discover newly inserted subtrees, and a fragment never bundles Alpine
// itself (the host page or standalone wrapper provides Alpine once). This
// helper mounts a `<template>` from the Shadow Root and calls
// `Alpine.initTree` exactly once regardless of whether Alpine started before
// the fragment mounted, was loaded but not yet started, loads afterwards, or
// is absent altogether.

import { addListener } from "./listeners.mjs";
import { closestAcrossShadows } from "./shadow.mjs";

export function mountAlpineTemplate({
  root,
  sr,
  doc,
  win,
  cleanups,
  selector,
  attach,
  onMounted,
}) {
  let mountedEl = null;
  let destroyed = false;

  // Honor Alpine's `x-ignore` consistently regardless of load order, including
  // when this viewer sits inside an outer host component's Shadow Root under
  // an `x-ignore` ancestor: leave the template unmounted so only the
  // plain-script viewport runs.
  const isIgnored = () => Boolean(closestAcrossShadows(root, "[x-ignore]"));

  const init = () => {
    if (destroyed || !mountedEl || !root.isConnected || isIgnored()) return;
    if (
      !mountedEl._x_dataStack &&
      win.Alpine &&
      typeof win.Alpine.initTree === "function"
    ) {
      win.Alpine.initTree(mountedEl);
    }
  };

  const mount = () => {
    if (destroyed || !root.isConnected || isIgnored()) return;
    if (!mountedEl) {
      const template = sr.querySelector(selector);
      if (!template) return;
      const content = doc.importNode(template.content, true);
      const el = content.firstElementChild;
      if (!el) return;
      attach(el);
      mountedEl = el;
      template.replaceWith(content);
      if (onMounted) onMounted(el);
    }
    init();
  };

  if (!isIgnored()) {
    if (win.Alpine) {
      mount();
      if (mountedEl && !mountedEl._x_dataStack) {
        addListener(cleanups, doc, "alpine:init", init, { once: true });
      }
    } else {
      addListener(cleanups, doc, "alpine:init", mount, { once: true });
    }
  }

  return {
    get el() {
      return mountedEl;
    },
    destroy() {
      destroyed = true;
      if (
        mountedEl &&
        win.Alpine &&
        typeof win.Alpine.destroyTree === "function"
      ) {
        win.Alpine.destroyTree(mountedEl);
      }
      mountedEl = null;
    },
  };
}
