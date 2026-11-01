"""The electromigration check: the current in each of a layout's wires and
cuts, at the DC states and over the periods of the activities that the
block's spec declares, against the PDK's limits at the junction temperature
that its use states (ic/ledare/docs/proposals/done/electromigration.md).

The currents are each device's at each DC state (`@operating_point`) and
over each activity's period (`@activity`), simulated with the block's
schematic under test at the use's temperature, at every combination of a
MOSFET corner (`corners()`) and a corner of the resistors and capacitors
(`passive_corners()`), and each supply that the use states
(`simulation.conditions_of`): at a DC state, as
`operating_point.device_currents` gives them, the current into each terminal
of a copy of the device held at its terminals' voltages; over an activity,
the period that its transient ends with, through a 0 V source at each
terminal of the device placed in a copy of the activity's testbench
(`operating_point.metered`), as ngspice reports currents only of sources. A
MOSFET's is shared equally by its fingers, which `fingers.fingers` finds in
the drawn cell with their source and drain, at those, at the poly over their
channels, their gates, and at the tap of its bulk's net nearest each; a
resistor's by its strips, at their heads, and its body's at the tap nearest
each; a MIM capacitor's by its plates, by their areas, where they face each
other, over that area of each (`shapes.plates`, `entering.Inlets`); a
resistor or a capacitor that draws less than 1 pA at every time, as a
capacitor at a DC state, draws none. The check takes, wire by wire, the
worst of every state and activity at every condition: of a DC state's
current, its size, held to the PDK's unidirectional limit, of a steady
current; of an activity's, as the network is linear, from one solution per
region where current enters, each of the `figures.FIGURES` over the period,
exactly for currents linear between the transient's times
(`figures.over_period`): its time average to the unidirectional limit, and,
where the PDK gives a bidirectional limit (GF180MCU), its average over the
direction with the higher peak to it, else each direction's average to the
unidirectional limit (SKY130), and its RMS to the RMS limit where the PDK
gives one (SKY130's metals).

A cell that places others, a block of blocks, is measured flat
(`shapes.Flat`): every shape of the cells placed in it, at every level,
where it is in the cell, on its net as the cell names it, its own pins where
a parent joins it, and its devices at every level, named as its flat netlist
names them, "XX1.M1", whose currents the cell's own states and activities
give, so that its wires carry its children's currents, and theirs its. A
wire or cut over its limit counts against the cell wherever it lies, in a
child's cell too, as the check has no figure of the child's own to compare
it with; the report names the instance one level down that holds it whole,
and the child whose cell holds it (`check.mark_children`), which the test
marks where that child's own target lists it too (`report.mark_inner`).

Each net's current is split over its drawn metal by a resistor network built
from the cell's shapes (`network.networks`). Each piece of the net's metal
on each layer, the shapes that overlap or share a stretch of edge, is
meshed into cells on the grid of the lines through every edge of its
shapes and of the cuts that join it to another layer, its own and no other
piece's, so that no cell straddles an edge, each piece of metal counts once
however the shapes were drawn, each cut covers whole cells and metal placed
level with it adds no line, refined within bounds of size and aspect
(`mesh.MESH_SIZE`, `mesh.MESH_ASPECT`); neighbouring cells are joined by
their layer's resistance per square times the distance between their
centres over the length of their shared edge, a finite-volume network
(`mesh.meshed`). Two shapes that overlap only at a corner, narrowly, are
refused (`mesh.narrow_corners`): the metal narrows there along a diagonal,
which no cross-section crosses. A cut or a contact joins the cells under
it, as one node. Each compact array of cuts (no longer than the widest
conductor that it joins is wide) is one resistor, of its cut's resistance
over its cuts, whose current they share, and each other cut, as a finger's
row of contacts, its own. Diffusion, taps and poly (`tech.NODE_LAYERS`) join
nothing, as no DC current flows through a gate: a contact on one is a node
of its own, where its share of the current that enters the shape enters, by
its cuts. A sparse LU factorization of each net's network gives every face's
and cut's current, at the descriptor's typical, high and low resistances,
with the current leaving at each pin alone, at either end of its shape or
its middle, and at every pin joined at its middle, as a parent may join a
strap anywhere, and needn't join every pin of a net: each a point, the cells
that hold it joined, rather than every cell under the pin, which would short
a strap that a pin covers. A net without a pin draws what it is fed.

What the check holds to a metal's limit, an average current per um of drawn
width, linear in the width, is a cross-section's current over its length
(`network.Section`): a maximal span of the union along a grid line, from
edge to edge, through which the current across the line flows, which for a
straight wire is its current over its width. A wire's own cross-sections are
the spans across it, on the lines of either axis. The density at a point
isn't checked: at a wire's inside corner it peaks higher the finer the mesh,
which the limits don't mean. Cuts are held to their limit per cut.

The check reports, for each net that carries current (1 pA or more), the
worst cross-section of each layer of its metal, with the drawn shapes that
it crosses, and the worst cut of each cut layer, against the limit at the
use's temperature, each with the state or activity, the condition, the set
of resistances, the exit and the figure at which it is worst, and every wire
(a straight run of cross-sections, `worst._wires`) and cut over its limit,
which fails the test unless the target's `known_violations` lists its net
and layer for the check, `vdd: m3`, with the worst ratio it accepts. The
target of a block whose spec declares no DC state and no activity (or which
has no spec) names the check in its `unchecked`,
`unchecked = {"electromigration": "why"}`, in its BUILD.bazel, and no other
may: the check reports it as unchecked. A PDK whose descriptor gives no limits
fails the check, naming the PDK, rather than leaving its blocks unchecked.

Its parts are this package's modules, each importing only those before it:

    shapes.py      the cell as the check reads it, flat, its regions and
                   its capacitors' plates; and the check's error
    mesh.py        the mesh of a net's metal on a layer, and its
                   cross-sections
    network.py     a net's resistor network, built from its shapes
    entering.py    the block's currents, and where they enter its nets
    solving.py     the currents in a net's network
    figures.py     the figures of a current that its limits hold, over a
                   period
    worst.py       the worst of each cross-section and cut, by wire
    measure.py     a cell's currents measured, its report
    simulation.py  what the check simulates, and at which conditions,
                   which the voltage check reads too: with entering.py
                   and shapes.py, a library of its own (`:simulation`)
    check.py       the check of a target, as its report action measures it
    report.py      the test's verdict on a report, and what it says, a
                   library apart, which no action's program contains
    main.py        its command line, the action and its pool's planner

The test's command line is ic/ledare/layout/reading.py's, which reads the
report that the action wrote and judges it with report.py.
"""
