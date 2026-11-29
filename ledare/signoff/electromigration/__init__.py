# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The electromigration check: the current in each of a layout's wires and
cuts, at the DC states and over the periods of the activities that the
block's spec declares, against the PDK's limits at the junction temperature
that its use states (docs/proposals/done/electromigration.md).

Each module documents its calculation; report.py documents the test's
verdict.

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
    measure.py     a cell's currents measured, its report
    poly.py        the current in a cell's poly, meshed as metal, which
                   the poly checks hold (ledare/signoff), of a crate of
                   its own (poly.rs): a library of its own (`:poly`),
                   which the check's program doesn't contain
    limits.py      the PDK's limits filled from Ledare's estimates, and
                   an uncovered use's error: a library of its own
                   (`:limits`), apart from the benches, which the reports'
                   programs read (ledare/signoff/readings.py)
    simulation.py  what the check simulates, and at which conditions,
                   which the voltage check reads too: a library of its
                   own (`:simulation`), on shapes.py, mesh.py, network.py
                   and entering.py, another (`:network`), which the
                   matching test's same wiring reads too
                   (ledare/signoff/matching/matching_wiring.py)
    check.py       the check of a target, as its report action measures it:
                   its Rust program (electromigration_report.rs, of the
                   crate's check.rs), run as a process
    report.py      the test's verdict on a report, and what it says, a
                   library apart, which no action's program contains
    plan.py        its pool's planner, a program of its own

The test's command line is ledare/signoff/reading.py's, which reads the
report that the action wrote and judges it with report.py.
"""
