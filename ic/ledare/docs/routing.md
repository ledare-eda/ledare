# Explicit routing constructions

`ic.ledare.layout.routing` describes chosen routing on already placed native
terminals. A block or an agent chooses topology, metal layers, local spatial
orders and counterpart relationships in Python. Ledare then sizes and places
that construction using the PDK rules and checks the modeled clearances.
Depend on `//ic/ledare/layout/routing` in Bazel.

This is an additional routing interface. `Layout.rows` still supplies its usual
automatic placement and routing. `Layout.place_rows` supplies native transistor
placement for authored routing, alongside placed passive terminals and other
explicit metal windows. Device geometry, taps, wells and guard rings belong to
the surrounding layout construction.

## Authoring and lowering

Here is a dogleg between two placed M1 terminals. `pins` maps source identities to
net-labelled `Shape` windows; `objects` maps obstacle names to fixed `Rect` bounds.
These windows and obstacles come from the actual placed geometry, not estimated
coordinates. `layout` already contains the devices and their native metal.

```python
from ic.ledare.layout.routing import Design, Leg, lower

d = Design("signal")
a = d.pin("a", source="R0.a")
b = d.pin("b", source="R1.a")
left = d.obstacle("R0")
right = d.obstacle("R1")
spine = Leg("spine", "up")
route = d.path(
    "link", a, b, layer="m1",
    legs=[Leg("leave", "right"), spine, Leg("enter", "right")],
)
d.order("channel", "left_to_right", [left, route.segment(spine), right])
d.export("link_port", "link", route.segments[0])
routing = d.finish()
drawn = lower(layout, routing.graph(), pins, objects)
```

The terminals must be on the same schematic net (`link` here), which must be a
module port if exported. `layout.finish()` still checks the completed cell;
normal DRC, LVS, matching and the block's specification still apply. The
`segment_cases.py` fixtures and `authoring_test.py` exercise this construction on
both supported PDKs, including an exact comparison with the explicit graph.

The authoring objects are typed Python references. Every constructor has an
explicit name for inspection and errors. Passing a reference from another builder,
reusing a name for a different object, or supplying an incomplete transform
attachment map raises `LayoutError`. Names do not replace object references in
layout Python. Source names bind to placed geometry at the lowering boundary.

A `wire` is one directed straight segment on a selected layer. A `junction` is a
named point on one layer. A `via` explicitly chooses its bottom and top layers;
`at=` attaches it to a named terminal or junction. A `path` retains named legs and
expands to wires and junctions. Layer changes still require vias. Choosing a leg
by its Python object, as above, avoids an index edit when another leg is inserted.

`bundle` names an ordered set of native contacts. `access` chooses a vertical
escape side and landing layer. `collect` gathers a bundle onto a horizontal
track, optionally choosing a contact or adjacent-contact gap for a raised spine.
Their native-clearance bounds remove some repetitive order statements; their
layers and access sides remain explicit. Bundle sources are supplied left to
right. Native access expects a fixed-x landing window covered by real same-net
metal; `native_ports.vertical_window` can derive that window from a native strap
and its supporting shapes. It does not obtain or place rows.

## Native transistor rows

Use the existing named row declarations, with explicit source/drain orientation:

```python
from ic.ledare.layout.layout import row, tap

mirror = row("M2 M1 M2", name="mirror", sd="down")
ground = tap("vss", name="ground")
native = layout.place_rows(mirror, ground, gaps=[2000])
devices = native.row(mirror)
rail = native.row(ground).rail
assert rail is not None

d = Design("mirror")
drains = d.bundle(
    "drains", sources=devices.sources("iout", kind="sd"), layer="m1",
)
output = d.collect("output", drains, layer="m2", side="down")
ground_bound = d.obstacle(rail.obstacle)
device_bound = d.obstacle(devices.obstacle)
d.order("output_channel", "bottom_to_top", [ground_bound, output.spine, device_bound])
# Add the remaining connections and port exports before lowering:
# lower(layout, d.finish().graph(), native.pins, native.objects)
```

The [current-mirror block](../../blocks/current_mirror/current_mirror_layout.py)
uses native rows and authored M1/M2 routing as its default, without private Layout
access or automatic routing. Its [qualification](../../blocks/current_mirror/qualification/README.md)
compares it with the retained automatic implementation using the unchanged spec.
The [routing test adapter](../layout/routing/mirror_case.py) calls that same
block-owned construction: eight fixtures cover M2/M3 collectors and zero/one
dummy at each end of the nominal row, with DRC/LVS and geometry goldens on both
PDKs. These extra fixtures do not extend the block's electrical qualification.
The helper rejects dummy configurations whose gates need separate routing.

`place_rows` takes one flat picture, top to bottom. Each row and tap needs a
unique name (letters, digits and underscores); transistor rows must state `sd`.
The existing `|` mirror picture, diffusion sharing, finger splitting and
`dummies` work as in automatic rows. The returned result resolves a row through
its original Python declaration, not an equal copy. Contacts have stable names,
real M1 landing windows, supporting rectangles and escape directions; `.sources`
selects bundle bindings in physical left-to-right order. Tap rails are also named
contacts. These bindings in `native.pins` are **not exported module pins**.
The author must connect and export every required net.

`gaps` lists minimum distances in integer nanometres between adjacent native
row envelopes, in the same top-to-bottom order. Omit it for zero additional
space. The placer increases these minima for PDK device, implant and well
clearances and snaps upward to the grid; it also checks tap reach and maximum
body-contact distance. Tap rails span the native diffusion width. Native rows
keep their usual horizontal origin and the bottom row its primitive vertical
origin. No routing capacity is inferred: if a construction cannot fit, edit its
routing or the declared gap. Lowering cannot move the native rows.

`native.objects` contains `row.<name>` active-region bounds,
`native.<contact-name>` supporting rectangles (including rails), and
`metal.<row-name>.<net>` per-net M1 bounding boxes. `.obstacle` on a row or contact
returns the corresponding name. A bounding box can contain empty space; native
shapes in the Layout remain the physical clearance obstacles. The result also
exposes the native shapes, actual row envelopes and finger/dummy accounting.

The rows engine validates devices, body topology and mirrored pairs before any
shapes are added. Layout registers real and dummy fingers, retains the picture
for errors, and checks promised dummy placement, port exports, device counts and
connectivity in `finish`. As with automatic rows, one cell gets one row picture.
`Stack`, groups, crossings and completed plans are rejected by this placement
entry point: their routing directives would otherwise be silently discarded.
A native result has no automatic routing `Plan` and adds nothing to `Layout.plans`.

## Orders and counterpart construction

An order list means adjacent entries have the selected coordinate relationship:
`[a, b, c]` means `a` before `b`, and `b` before `c`. It does not demand physical
adjacency, set routing priority, or choose layers. Orders may refer to wires,
points or fixed objects. Overlapping lists combine. Unrelated routes need no
global order if their separation follows from the supplied constraints.

Directions are `left_to_right`, `bottom_to_top` and `top_to_bottom`. A missing
separation raises `UnspecifiedGeometry` with the relevant owners and layers.
Contradictory coordinate constraints raise `ConstraintError` with their reasons.
The caller can add an order or edit the chosen path; lowering does not choose a
detour. Failed modeled structure/separation checks emit no routing shapes.

`group` retains a local construction. `transform` derives a counterpart using
`mirror_x`, `mirror_y` or `half_turn`, an explicit native attachment map and an
explicit physical frame. For example, with existing terminals `a` and `b`:

```python
arm = d.path("arm", a, layer="m2", legs=[Leg("leave", "right")])
mate = d.half_turn("mate", arm, start=b)
mate_wire = mate.counterpart(arm.segments[0])
```

Here the terminal layers must be M2. The helper uses the midpoint of the two
native pin-window centers as its half-turn frame. The general `transform` takes
`about=(terminal_a, terminal_b)` explicitly. Reflection about x reverses the
x coordinate and preserves y; reflection about y does the converse. These are
construction constraints, not declarations of electrical matching. Only the
selected group is transformed; the rest of the circuit can remain asymmetric.

Ordinary Python helpers can return typed records of useful handles, without
becoming framework primitives. Paths, collectors and transformed groups retain
their structure in `Routing.definitions` until `graph()` expansion. `python()`
exports a constructor program for inspection/replay; it does not recover original
functions, loops or comments, and is not a promised persistent source format.

## Lowering boundary and limits

The input graph has explicit connectivity, layers, directions, orders and point
correspondence. Lowering binds named terminals and objects to placed geometry.
Coordinates are integer grid values. Difference constraints handle ordinary
orders; reflected correspondence can use a bounded integer metric solve. Metric
compaction and its tie-breaks may choose dimensions, but clearance proofs query
the original constraints rather than treating a chosen optimum as an author order.
The metric solver has a 30-second budget per solve object and checks its result
with exact integer arithmetic before accepting geometry.

Straight-run normalization permits collinear splits, branches and intermediate
vias without independently enforcing minimum area on every syntactic segment.
Named segments and intermediate points remain inspectable. Native and via-pad
joint fills address the demonstrated small notches while preserving the chosen
construction. `DrawnGraph` reports points, named emitted shapes, normalized run
membership and native-access bounds for inspection.

This is conservative modeled clearance, not a complete DRC engine. Arbitrary
polygon unions, every same-net notch case, general hierarchy, automatic layer
selection, topology search and placement of grouped or composed row stacks remain
outside this interface. Terminal windows and fixed-object bounds must describe the actual
placed geometry. Inspect the finished cell and run the normal verification flow.
A geometrically reflected route can still have unequal surroundings and parasitics.

Golden tests pin the transferred physical specimens. Review intentional geometry
changes using the existing [golden workflow](layout.md#changing-what-layout-code-draws),
including `//ic/ledare/layout/routing:geometry_golden_test -- --dump=...` and
`--update`. `//ic/ledare/layout/routing:mirror_golden_test` also pins all eight
native-row/current-mirror variants. They detect changes; they do not promise identical layouts across
all future PDK and framework changes.

## Implementation and migration

The supported package separates `authoring.py`, `graph.py`, `transforms.py`,
`orders.py`, `constraints.py`, `metric.py` and `lowering.py`. Production code has no
dependency on the research package or blocks. Tests use placed passive devices
and synthetic native metal. A separate test-only current-mirror fixture exercises
native rows; it does not add a block dependency to the production routing library.
The terminal-window utility lives in `layout/native_ports.py`, shared with rows;
`routing/native_ports.py` preserves its earlier import and LayoutError contract.

Thin compatibility imports in `experiments/layout_structure` retain the active
research entry points. The complete research history is checkpointed separately
at `b5873ab` (`t3/routing-research-checkpoint`); it is not part of this core MR.
Legacy sketch scheduling, pairing proposal generation, intent queries, geometric
inspection and whole-block experimental workflows are not promoted here.

Native placement is owned by `rows/native.py`, using the same device builders,
body validation and spacing calculation as automatic rows. It does not run the
automatic planner/router and discard its wires. The automatic rows goldens remain
unchanged. Adoption as a block default follows its own parameter and electrical
qualification.
