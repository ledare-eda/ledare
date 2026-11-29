// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Entry point for the bench and spec views' script (ledare/view/spec),
// bundled by esbuild into one inline zero-global browser IIFE: one view with
// results or without, a table of the spec's lines, each test's facts on its
// heading row, each line on its own scale where the view has results, and a
// line's detail, with the fixtures' views, the schematic view's, and their
// annotations. Inline in each view, it finds its host from where it stands
// (context.mjs), works in the host's shadow root, defines no global name,
// and sets nothing outside its host but, in a page of its own, the page's
// hash. It mounts the Alpine component (component.mjs)
// once the host page's Alpine is there.

import { component } from "./component.mjs";
import { root, sr, win } from "./context.mjs";
import { listenHash, listenSelect } from "./selectors.mjs";
import { listenSize } from "./whole_pixels.mjs";
import { listenWidth } from "./fit.mjs";
import { listenFit } from "./table.mjs";

// The component mounted where the host provides Alpine: the view's
// markup taken from its template, its server-written lines let go, and
// Alpine started on it once, whether Alpine started before the view or
// starts after it.
let mounted = null;
function mount() {
  if (mounted || !root.isConnected) return;
  const template = sr.querySelector(".shell > template.live");
  if (!template) return;
  const content = document.importNode(template.content, true);
  const live = content.firstElementChild;
  live.ledareSpecView = component;
  mounted = live;
  template.replaceWith(content);
  const fallback = sr.querySelector(".shell > .static");
  if (fallback) fallback.remove();
  if (
    !live._x_dataStack &&
    win.Alpine &&
    typeof win.Alpine.initTree === "function"
  )
    win.Alpine.initTree(live);
}

// Where the view finds its root: its listeners, in the order that the
// script set them, and its component mounted, once Alpine is there.
if (root && sr) {
  // Taken, so that a script of another copy that finds this host by its id
  // (`findMountHost`) mounts it no second time.
  root._benchView = true;
  listenSelect();
  listenHash();
  listenSize();
  listenWidth();
  listenFit();
  if (win.Alpine) mount();
  else document.addEventListener("alpine:initialized", mount, { once: true });
}
