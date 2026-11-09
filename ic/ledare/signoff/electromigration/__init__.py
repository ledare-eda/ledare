"""The electromigration check: the current in each of a layout's wires and
cuts, at the DC states and over the periods of the activities that the
block's spec declares, against the PDK's limits at the junction temperature
that its use states (ic/ledare/docs/proposals/done/electromigration.md).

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
    worst.py       the worst of each cross-section and cut, by wire
    measure.py     a cell's currents measured, its report
    poly.py        the current in a cell's poly, meshed as metal, which
                   the poly checks hold (ic/ledare/signoff): a
                   library of its own (`:poly`), which the check's program
                   doesn't contain
    simulation.py  what the check simulates, and at which conditions,
                   which the voltage check reads too: a library of its
                   own (`:simulation`), on shapes.py, mesh.py, network.py
                   and entering.py, another (`:network`), which the
                   matching test's same wiring reads too
                   (ic/ledare/signoff/matching/matching_wiring.py)
    check.py       the check of a target, as its report action measures it
    report.py      the test's verdict on a report, and what it says, a
                   library apart, which no action's program contains
    main.py        its command line, the action and its pool's planner

The test's command line is ic/ledare/signoff/reading.py's, which reads the
report that the action wrote and judges it with report.py.
"""
