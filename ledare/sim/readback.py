# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What ngspice simulated of Ledare's estimate of each finger's stress, read
back from ngspice's own state, which is the estimate's guarantee: the
netlister writes the scale on each extracted finger and the copies of the
models write the estimate into the PDK's subcircuits (ledare/sim/stress.py),
and their checks of the text give early, clear errors, but what ngspice
simulated is what the read-back reads, after it has built the circuit.

A deck of a PDK whose MOSFET subcircuits take the scale
(`Simulation.stress_subcircuits`) reads back, after each seed's analyses,
every BSIM4 instance that ngspice built, by its flattened name, with its
model and its w, l, sa, sb, nf, delvto and mulu0 as ngspice has them, by the
lines and outputs that the deck compiler writes and declares of a source
(ledare/toolbox/ngspice/compile/readback.rs): ngspice's own listing of
them, `show m`, after `set show_exact`, which prints each name whole and
each value exactly (third_party/ngspice/show_exact.patch). Of a Monte Carlo
sample that deals mismatch, the deck then reads the circuit again with every
dealt value negated (`ledare_sign`, ledare/sim/mismatch.py) and reads it
back once more:
the PDK's subcircuits add each finger's mismatch to the same delvto and
mulu0 that carry the stress, so the mean of the two reads is the stress
alone, to rounding, whatever the PDK's coefficients of the mismatch are, and
no name is mapped to a finger.

The check is the runner's crate's alone (ledare/spec/runner/readback.rs,
`checked`), which a pool's rounds and sign-off's prepared sessions hold a
session by, and preparation.py, through its extension, the sessions
simulated in process. It holds each instance to the estimate's shift for its
own w, l, sa and sb at its session's scale (`stress.shift`), (0, 1) where sa
or sb isn't above 0 or nf isn't 1, as the subcircuits take it
(`ledare_stress_on`), and records the scale that ngspice's delvto shows. It
refuses an instance of a device that isn't BSIM4, or of a model that is no
MOSFET class's cell's, by the model's name without ngspice's bin suffix
(`nfet_03v3.9` is `nfet_03v3`'s), and a session whose netlist carries
several scales, which the check can't tell apart. ngspice reads the estimate
through numparam, which passes each `.param` on as 16 digits of text, and
the card's value through its own parser, so it agrees with the shift to
rounding, not to the bit: a value is held within 1e-14 of the size of the
terms that give it, so that a shift near 0 by cancellation is held to its
terms' rounding.

sky130A's models take BSIM4's own stress in their cards, and no scale: no
deck of theirs reads anything back.
"""

from __future__ import annotations

from ledare.sim.kernel import SimulationError


class ReadbackError(SimulationError):
    """A session's read-back shows that ngspice didn't simulate Ledare's
    estimate of each finger's stress as its netlist states it, or the
    session's result has no read-back that reads."""
