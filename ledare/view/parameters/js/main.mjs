// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Entry point for Ledare's Parameters & Requirements view
// (`ledare/view/parameters`), bundled by esbuild into one inline zero-global
// browser IIFE.

import { mountAlpineTemplate } from "../../common/js/alpine.mjs";
import { clearListeners } from "../../common/js/listeners.mjs";
import { attachShadow, findMountHost } from "../../common/js/shadow.mjs";
import { parametersComponent } from "./component.mjs";

/* global __ledareHost, __ledareHostId */
const explicitHost = typeof __ledareHost !== "undefined" ? __ledareHost : null;
const hostId = typeof __ledareHostId === "string" ? __ledareHostId : null;

const host = findMountHost(
  document,
  "parameters-view",
  "_parametersView",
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
      el.ledareParametersView = () => parametersComponent(data, sr, root);
    },
  });

  root._parametersView = {
    destroy() {
      alpineCtrl.destroy();
      clearListeners(cleanups);
      delete root._parametersView;
    },
  };
}
