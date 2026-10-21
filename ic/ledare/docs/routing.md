# Explicit routing constructions

`ic.ledare.layout.routing` describes chosen routing on already placed native
terminals. A block or an agent chooses topology, metal layers, local spatial
orders and counterpart relationships in Python. Ledare then sizes and places
that construction using the PDK rules and checks the modeled clearances.
Depend on `//ic/ledare/layout/routing` in Bazel.

This is an additional routing interface. `Layout.rows` still supplies its usual
automatic placement and routing. This first integration does not expose native
row placement, replace existing block layouts, or choose a topology for you.
It can be used directly with placed passive terminals and other explicit metal
windows. Device geometry, taps, wells and guard rings belong to the surrounding
layout construction.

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
selection, topology search and native row placement are outside this first
integration. Terminal windows and fixed-object bounds must describe the actual
placed geometry. Inspect the finished cell and run the normal verification flow.
A geometrically reflected route can still have unequal surroundings and parasitics.

Golden tests pin the transferred physical specimens. Review intentional geometry
changes using the existing [golden workflow](layout.md#changing-what-layout-code-draws),
including `//ic/ledare/layout/routing:geometry_golden_test -- --dump=...` and
`--update`. They detect changes; they do not promise identical layouts across
all future PDK and framework changes.

## Implementation and migration

The supported package separates `authoring.py`, `graph.py`, `transforms.py`,
`orders.py`, `constraints.py`, `metric.py` and `lowering.py`. Production code has no
dependency on the research package or blocks. Tests use placed passive devices
and synthetic native metal. `native_ports.py` contains only a terminal-window
utility, not the experimental private rows adapter.

Thin compatibility imports in `experiments/layout_structure` retain the active
research entry points. The complete research history is checkpointed separately
at `b5873ab` (`t3/routing-research-checkpoint`); it is not part of this core MR.
Legacy sketch scheduling, pairing proposal generation, intent queries, geometric
inspection and whole-block experimental workflows are not promoted here.

The next integration is a rows-owned native-placement result with public terminal
and obstacle handles and correct device/body registration. It must avoid routing
with the old engine merely to discard those routes. Row-spacing policy is part
of that next design, not an implicit dependency of this routing core. Adoption
of a complete block follows its own parameter and electrical qualification.
