# Proposal: the routing view

Status: proposed; nothing is built. Its layout view needs the lowering's
messages ([lowering.md](done/lowering.md), step 11), its stick view Stick's
front end, which is built ([done/stick.md](done/stick.md)), and the toggle
between them a stick diagram's lowering
([stick_blocks.md](done/stick_blocks.md)). It views; it doesn't edit. An editor
will be a proposal of its own.

## Why

- **A stick diagram can't be reviewed without a view.** Its geometry and its
  symmetry are hard to see in the text ([done/stick.md](done/stick.md), "Why"),
  so the view is what it takes to use Stick at all. An editor isn't: agents and
  people edit the text.
- **Any layout's routing is hard to look at today.** `name_<pdk>_render` draws
  the whole cell as a PNG with no names, a picture is ASCII, and authored
  routing is Python. A view of the lowering's result, with the graph's names,
  serves all of the lowering's clients.
- **Where each thing landed** is how an author learns what the solve made of
  what the diagram says.

## Two views

The routing view shows one layout, a block's target on one PDK, in two views
that the user toggles between.

### The stick view

The stick diagram, not to scale, with the relative order right, as !481's
sketches drew it (`routing_documents/mocks/` there):

- the bands and channels top to bottom in the order of `rows`; each row finger
  for finger, every finger one width, its contacts and gate straps labelled by
  net, the dummies and the middle `|`; passive units side by side, the turned
  ones marked;
- each track a line, and its wires runs on it from their first join to their
  last, coloured by layer;
- the columns in the order of `columns`; the joins as vias, with their stated
  cuts; landings in brackets, free ends, pins and runs to the edges;
- each symmetry's axis, its points held at mirror places marked, and the points
  that no statement gives an image listed.

It places by orders alone: each column, contact, gate strap and free end gets a
slot left to right, and each band and track one top to bottom, the fewest slots
that keep every order that the diagram writes (the rows' contacts, `columns`,
the joins' orders and brackets, `over`). No PDK rule enters.

It draws one variant, from what the front end gives without a `Variant`: the
`Document`, the variant's `Switches` and `Evaluated`, and the rows' plan, each
row's fingers in order with each contact's and gate strap's net, which the rows'
placement computes from the pattern and the schematic before any geometry. So a
variant that fails a check still draws, its diagnostics on the elements that
they name and listed by their place in the text. The text stands beside the
view, and selecting an element selects its entry, and the other way round.

### The layout view

The lowered layout, to scale, from the lowering's requests and results:

- the rows as placed: fingers, gates, contacts, taps and rails, passive units;
- each shape that the lowering drew, by its owner, each point by its node, the
  vias' cuts, the pins and the wires to the cell's edges;
- what was drawn before the lowering, from its request.

Layers can be shown and hidden. Hovering over a shape names its owner, its net
and its layer and, once the lowering reports them (lowering.md, step 6), the
values of the open choices it took part in: a via's cuts and their axis, an
order. A lowering that fails shows its request and its conflict: the objects
that the conflict names, and the room that it asks.

It reads only what the lowering reads and returns, so it draws a layout from any
of the lowering's clients: a stick diagram, a picture, authored routing in
Python. A layout that lowers more than once shows each lowering's drawing over
those before it. Without a stick diagram, the routing view is the layout view
alone, with the graph's names: a picture's expansion's, or authored routing's
own.

### The toggle

Switching between the two views animates, over about half a second: each element
moves and stretches from its place in one view to its place in the other, so
that the eye follows a column from where the diagram puts it to where it landed.

- Elements correspond by names. The stick diagram's lowering keeps the
  provenance of each name in the graph
  ([stick_blocks.md](done/stick_blocks.md)), the lowering's result names each
  shape's owner and each point's node (`Drawn.shapes` and `Drawn.points` today),
  and a row's fingers correspond one to one.
- One element of the diagram may be many shapes: a `contacts(row, net)` join is
  a via and a metal 1 piece at each contact, a column its run and its landings.
  The element splits into its shapes as it moves, and they join again on the way
  back.
- What has no counterpart fades: the realization's fills and pads in the layout
  view, the labels in the stick view.
- The selection stays across the toggle.

## How it is built

- **One binary,** in Rust, in `ledare/layout/routing/view/`, with the
  `stick_frontend` crate. For one layout it reads the stick diagram and its
  inputs where the block has one, the rows' plan, and the lowerings' requests
  and results. It writes one self-contained HTML page: an SVG of each view, the
  correspondence, and a short script that toggles, animates, pans, zooms, shows
  and hides layers, and shows names. No server, nothing to install: the page
  opens from `bazel-bin`.
- **`name_<pdk>_view`,** beside `name_<pdk>_render` and tagged manual like it:
  `bazel build //blocks/<block>:<block>_<pdk>_view`.
- **Images for agents.** The binary also writes each view as a PNG, which agents
  read as they read the render today, and which an MR description can show.
- **No front end in the browser.** The binary computes both views, so the page
  only draws and interpolates. An editor would need the front end in the
  browser, compiled to WebAssembly; that is its proposal's question.

## Steps

1. **The layout view,** after lowering.md's step 11. The binary and the page for
   the layout view alone, from the lowerings' requests and results;
   `name_<pdk>_view`. Done when the 55 block layouts that lower today render,
   each lowering of them, and Ledare's fixtures have golden SVGs, a failing
   lowering's among them.
2. **The stick view,** after done/stick.md's step 3. The rows' plan, which the
   build writes for each variant; the stick view's placement; the diagnostics on
   their elements, and the text beside the view. Done when the seven example
   diagrams of done/stick.md draw in every declared variant of their blocks, and
   Ledare's fixtures have golden SVGs. Until a block draws from its diagram, the
   seven draw from `framework_tests`.
3. **The toggle,** once stick_blocks.md lowers a diagram with its provenance:
   the correspondence, the animation, the selection kept. Done when the first
   block on Stick toggles, with a test that every element of its diagram that
   lowers to something corresponds to at least one shape.
4. **The guide:** "Looking at a layout" in writing_a_block.md, and CLAUDE.md's,
   name the view.

Steps 1 and 2 don't depend on each other.

## Open questions

- **Where the rows' plan comes from:** the rows' placement's planning in Python,
  which the build runs for each variant without drawing, or the planning ported
  to Rust into the front end. The first is enough for the view; the second is a
  port of its own.
- **A stick view without a stick diagram,** drawn from a lowering's result by
  the orders that it found, for pictures and authored routing. Not planned: the
  pictures go ([stick_blocks.md](done/stick_blocks.md)), and authored routing's
  form is its Python.
- **Several variants on one page,** to compare them, rather than a page for each
  layout as the targets are.
- **What the layout view shows besides the routing:** wells, implants and the
  cell's other shapes, from the finished cell (`name_<pdk>_cells.binpb`) rather
  than from the lowering's messages.

## Not chosen

- **A desktop program:** something to build and install on each platform, for
  what a browser draws.
- **KLayout for the layout view:** it draws the cell's GDS, without the graph's
  names, the stick view or the toggle.
- **A format of the view's own,** written by Python before lowering.md's step
  11: a second serialization of what the lowering's messages hold.
- **The front end in the browser now:** an editor needs it; a view doesn't.
