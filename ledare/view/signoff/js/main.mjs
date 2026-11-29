// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Entry point for Ledare's sign-off view (ledare/view/signoff), bundled by
// esbuild into one inline zero-global browser IIFE.
//
// Upgrades Declarative Shadow DOM when needed, parses the inline page JSON,
// and mounts the Alpine.js live template via view_common's
// `mountAlpineTemplate`, removing the server-rendered `.static` fallback once
// Alpine mounts. If Alpine is absent or the JSON cannot be parsed, the static
// fallback remains intact and readable.

import { mountAlpineTemplate } from "../../common/js/alpine.mjs";
import { clearListeners } from "../../common/js/listeners.mjs";
import {
  activateEmbeddedViews,
  attachShadow,
  findMountHost,
} from "../../common/js/shadow.mjs";
import { signoffComponent } from "./component.mjs";

/* global __ledareHost, __ledareHostId */
const explicitHost = typeof __ledareHost !== "undefined" ? __ledareHost : null;
const hostId = typeof __ledareHostId === "string" ? __ledareHostId : null;

const host = findMountHost(
  document,
  "signoff-view",
  "_signoffView",
  explicitHost,
  hostId,
);
if (host) mount(host);

function mount(root) {
  const sr = attachShadow(root);
  if (!sr) return;
  const dataEl = root.querySelector(':scope > script[type="application/json"]');
  if (!dataEl) return;
  let data;
  try {
    data = JSON.parse(dataEl.textContent || "");
  } catch {
    return;
  }
  // Upgrade any embedded layout view fragment in the light DOM when inserted
  // dynamically (static page loads are a no-op because its script already ran).
  activateEmbeddedViews(root);
  const layoutView = root.querySelector(":scope > .layout-embed .layout-view");
  const doc = root.ownerDocument || document;
  const win = doc.defaultView || {};
  const cleanups = [];
  const alpineCtrl = mountAlpineTemplate({
    root,
    sr,
    doc,
    win,
    cleanups,
    selector: ".shell > template.live",
    attach: (el) => {
      el.ledareSignoffView = () => signoffComponent(data, sr, layoutView);
    },
    onMounted: () => {
      const fallback = sr.querySelector(".shell > .static");
      if (fallback) fallback.remove();
    },
  });

  root._signoffView = {
    destroy() {
      alpineCtrl.destroy();
      if (
        layoutView &&
        layoutView._layoutView &&
        typeof layoutView._layoutView.destroy === "function"
      ) {
        layoutView._layoutView.destroy();
      }
      clearListeners(cleanups);
      delete root._signoffView;
    },
  };
}
