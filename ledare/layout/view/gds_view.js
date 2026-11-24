// The GDS view's script (docs/proposals/layout_in_rust.md, "The GDS view"): a
// plain browser script, with no build step, that the view's program puts
// inline in a page or a fragment, inside the view's root element after its
// canvas and its data.
//
// It defines no global name, so that it stands beside a host page's own
// script. It finds its root element from where it stands, as the element that
// holds it, so that two views in one page each draw their own.
(function () {
  "use strict";

  // Draws the page's data on a canvas's 2D context: each box, in the layout's
  // units as [left, bottom, right, top], as a filled rectangle, a unit to a
  // pixel, with the layout's y upward from the canvas's bottom edge.
  function draw(data, context) {
    const height = context.canvas.height;
    for (const [left, bottom, right, top] of data.boxes) {
      context.fillRect(left, height - top, right - left, top - bottom);
    }
  }

  // Draws the view whose root element holds the script element given: its
  // data, from the root's JSON script element, on the root's canvas.
  function show(script) {
    const root = script.parentElement;
    const data = JSON.parse(
      root.querySelector('script[type="application/json"]').textContent,
    );
    draw(data, root.querySelector("canvas").getContext("2d"));
  }

  if (typeof document !== "undefined" && document.currentScript) {
    show(document.currentScript);
  }
})();
