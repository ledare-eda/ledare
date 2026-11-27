// The views that the page holds: the layout's under its tab, the fixtures'
// annotations, their wheel and their fit.
// Of js/embedded.mjs, in jsdom (testing.mjs).
import assert from "node:assert/strict";
import test from "node:test";
import {
  button,
  cells,
  chosen,
  click,
  layoutPage,
  load,
  opView,
  pane,
  row,
  settle,
  specView,
  tags,
  tick,
  view,
  viewOf,
  withLayout,
} from "./testing.mjs";

test("a line of the layout shows the layout's view under its Layout tab", async () => {
  const dom = await load(withLayout("a", "area/area"));
  const root = viewOf(dom.window.document, "a");
  // In the view's shadow root, where its line shows it; where it waits,
  // in the host's light DOM.
  const layout = root.getElementById("lv");
  const host = root.host.querySelector(":scope > .layout-embed");
  assert.deepEqual(
    Array.from(pane(root).querySelectorAll('[data-set="tab"]')).map(
      (b) => b.textContent,
    ),
    ["Layout"],
  );
  assert.equal(layout.parentElement.className, "layout-slot");
  assert.ok(pane(root).querySelector(".rdetail").contains(layout));
  // Its own tabs are its own: a click on one leaves the page where it is.
  await click(dom, layout.querySelector('button[data-tab="nets"]'));
  assert.ok(!!pane(root) && !root.querySelector(".shell > .static"));
  assert.equal(chosen(root), "area/area");
  // Another line: it waits in its slot, hidden, and comes back the same.
  await click(dom, cells(row(root, "response/gain"))[1]);
  assert.ok(layout.isConnected);
  assert.equal(layout.parentElement.style.display, "none");
  assert.ok(host.isConnected);
  await click(dom, cells(row(root, "area/area"))[1]);
  assert.equal(layout.parentElement.className, "layout-slot");
  // A line that reads no layout has no such tab.
  await click(dom, cells(row(root, "response/gain"))[1]);
  assert.ok(
    !Array.from(pane(root).querySelectorAll('[data-set="tab"]')).some(
      (b) => b.textContent === "Layout",
    ),
  );
});

test("the page keeps no wheel from its host but a zoom's", async () => {
  const dom = await load(specView("a", "response/gain", false));
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "tab", "how"));
  for (const style of root.querySelectorAll("style")) {
    assert.ok(
      !/overscroll-behavior:\s*contain/.test(style.textContent),
      "no element keeps a scroll's end from its host",
    );
  }
  const scroller = root.querySelector(".slot > .schematic-view .scroller");
  const wheel = (target, init) =>
    target.dispatchEvent(
      new dom.window.WheelEvent("wheel", {
        bubbles: true,
        cancelable: true,
        ...init,
      }),
    );
  for (const target of [root, pane(root), scroller]) {
    assert.equal(wheel(target, { deltaY: 120 }), true, "the host scrolls");
  }
  assert.equal(wheel(scroller, { ctrlKey: true, deltaY: -40 }), false);
});

test("How it is measured: the fixture's voltages and the read source's current", async () => {
  const dom = await load(opView(), "#result:response/gain@0");
  const root = viewOf(dom.window.document, "a");
  await click(dom, button(root, "tab", "how"));
  const fixture = pane(root).querySelector(".slot[data-pic] > .schematic-view");
  const found = tags(fixture);
  // One tag of each: the read net's role and voltage, and VIN's role,
  // values and the current that it delivers.
  assert.ok(
    found.some(([t, c]) => t === "output · 900 mV" && /strong/.test(c)),
    found,
  );
  assert.ok(
    found.some(
      ([t, c]) => t === "source · 0.9 V, ac 1 V · 1 µA" && /strong/.test(c),
    ),
    found,
  );
  // It follows the stage.
  await click(dom, button(root, "stage", "s"));
  const before = tags(
    pane(root).querySelector(".slot[data-pic] > .schematic-view"),
  );
  assert.ok(
    before.some(([t]) => t === "output · 990 mV"),
    before,
  );
});

test("each tab's views fit, with nothing to scroll, and only a Ctrl or ⌘ wheel is theirs", async () => {
  const dom = await load(opView(), "#result:sweep/level@0");
  const root = viewOf(dom.window.document, "a");
  const wheel = (target, init) =>
    target.dispatchEvent(
      new dom.window.WheelEvent("wheel", {
        bubbles: true,
        cancelable: true,
        deltaY: 120,
        ...init,
      }),
    );
  for (const tab of ["schem", "how"]) {
    await click(dom, button(root, "tab", tab));
    const views = pane(root).querySelectorAll(".slot > .schematic-view");
    assert.ok(views.length, tab);
    for (const view of views) {
      const scroller = view.querySelector(".scroller");
      const state = view._schematicView.zoom.state;
      // At its fit: not pannable, so its frame scrolls nothing (its CSS
      // hides its overflow), its content the frame's size.
      assert.ok(state.fitted, tab);
      assert.ok(!scroller.classList.contains("pannable"), tab);
      assert.equal(scroller.scrollTop, 0);
      const content = scroller.querySelector(".content");
      assert.equal(content.style.width, "100%");
      assert.equal(content.style.height, "100%");
      // A wheel without Ctrl or ⌘ passes and changes nothing.
      const scale = state.scale;
      assert.equal(wheel(scroller, {}), true, tab);
      assert.equal(state.scale, scale);
      assert.ok(state.fitted);
    }
  }
});

test("the Layout tab's view mounts its panel where the page provides Alpine, and draws without it", async () => {
  for (const alpine of [true, false]) {
    const dom = layoutPage(alpine);
    const { window } = dom;
    await settle(window);
    const root = viewOf(window.document, "a");
    const layout =
      root.getElementById("lv") || window.document.getElementById("lv");
    assert.ok(layout, "the layout's view");
    // With Alpine, under the Layout tab; without it, where it waits, as
    // the page shows its lines alone.
    assert.equal(
      layout.parentElement.className,
      alpine ? "layout-slot" : "layout-embed",
    );
    assert.ok(layout._layoutView, "the layout's view mounted");
    const sr = layout.shadowRoot;
    assert.ok(sr.querySelector("canvas"), "its drawing");
    const chrome = sr.querySelector(".body > div.chrome");
    if (alpine) {
      // Its sidebar and inspector, Alpine's.
      assert.ok(chrome && chrome._x_dataStack, "its panel mounted");
      assert.equal(sr.querySelector("template.chrome"), null);
    } else {
      // A host without Alpine: its panel waits, its drawing stands.
      assert.equal(chrome, null);
      assert.ok(sr.querySelector("template.chrome"));
    }
    // The page's own component where Alpine is, else its lines as the
    // server wrote them and a sentence of why.
    if (alpine) {
      assert.ok(pane(root) && !root.querySelector(".shell > .static"));
    } else {
      assert.equal(pane(root), null);
      assert.ok(root.querySelector(".shell > .static .needs"));
    }
    window.close();
  }
});

test("How it is measured: one tag per element of the fixture, with its role, its value and its description", async () => {
  const dom = await load(view("a", "how:response/gain", false));
  const root = viewOf(dom.window.document, "a");
  const detail = pane(root).querySelector(".rdetail");
  // The fixture's description under its picture, behind its name.
  const fdoc = detail.querySelector(".howright details.fdoc");
  assert.ok(!fdoc.open);
  assert.equal(fdoc.querySelector("summary").textContent, "Fixture follower");
  assert.equal(
    fdoc.querySelector("p").textContent,
    "The amplifier as a follower of its input.",
  );
  const fixture = detail.querySelector(".slot[data-pic] > .schematic-view");
  const tags = Array.from(fixture.querySelectorAll("svg.notes g.note")).map(
    (g) => [g.textContent, g.getAttribute("class")],
  );
  // VIN: its role and its values, one tag; CL its value; the read net.
  assert.deepEqual(tags.sort(), [
    ["1 pF", "note value"],
    ["output", "note value strong"],
    ["source · 0.9 V, ac 1 V", "note value strong"],
  ]);
  // Its expressions on hover.
  fixture
    .querySelector('svg.schematic [data-part="CL"] .outline')
    .dispatchEvent(new dom.window.Event("pointerover", { bubbles: true }));
  await tick(dom);
  assert.equal(
    fixture.getAttribute("data-tip"),
    "CL: 1 pF (value = r().load).",
  );
});

test(
  "a fixture's view whose own data is malformed leaves the page working, and says so",
  { timeout: 10000 },
  async () => {
    // The fixture view's data in the shared template, cut short.
    const whole = specView("a", "response/gain", false);
    const at = whole.indexOf(
      '<script type="application/json">',
      whole.indexOf('class="schematic-views"'),
    );
    const end = whole.indexOf("</script>", at);
    const broken =
      whole.slice(0, at) +
      '<script type="application/json">{"notes": ' +
      whole.slice(end);
    const dom = await load(broken);
    const root = viewOf(dom.window.document, "a");
    assert.equal(chosen(root), "response/gain");
    const how = pane(root).querySelector(
      '.rdetail [data-set="tab"][data-v="how"]',
    );
    if (how) await click(dom, how);
    assert.ok(pane(root).querySelector(".rdetail"));
  },
);

test(
  "beside a view whose fixture's data is malformed, another view of the page works",
  { timeout: 10000 },
  async () => {
    const broken = specView("a", "", false).replace(
      /<script type="application\/json">[^<]*<\/script>/,
      '<script type="application/json">{"fixtures": </script>',
    );
    const dom = await load(broken + specView("b", "response/gain", false));
    const b = viewOf(dom.window.document, "b");
    assert.equal(chosen(b), "response/gain");
  },
);
