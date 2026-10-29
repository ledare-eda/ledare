"""The switched-capacitor stage in front of the SAR ADC stepping without
pause, the activity that its amplifiers' specs, the folded cascode's and
the Miller OTA's, declare for their electromigration tests: the stage's
output across its range in one phase and back in the next, every phase
(`stepping`), and the transient that simulates it (`stepping_transient`).
Each amplifier's bench gives it its own testbench, the amplifier with its
supply, bias, inputs' level, load and DC feedback, as its settling test's
step has them."""

from __future__ import annotations

from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ic.ledare.sim.simulator import Tran

# Time steps of `stepping_transient`, as a fraction of a phase, whose every
# time of a period the electromigration test solves. At a 200th of a
# phase, the folded cascode's figures on gf180mcuD, at its 15 conditions,
# were within 0.01 of their limits of a 1000th's, where its test ran past
# its 60 s and its check alone took 7 min; at a 200th the test takes 54 s.
# A slew lasts tens of steps, and each step's 1 %-of-a-phase edge two. The
# Miller OTA wasn't measured at a 1000th, as its tests ran past their 60 s
# too: on sky130A, which holds a current by its RMS as well as its
# averages, the slewing's worst is 0.25 of its limit, an average one way
# (`out`'s `m2`), which a finer step moves as little as it moved the
# folded cascode's averages, and no figure that the RMS names is above
# 0.01 of its limit, its metals' RMS limits being 2.2 times their
# averages': a fourfold margin over what the step could misstate.
STEPPING_FRACTION = 1 / 200


def stepping(
    netlist: Netlist,
    low: float,
    high: float,
    sampling_farads: float,
    feedback_farads: float,
    phase_s: float,
    edge_s: float,
) -> Block:
    """The testbench of the stage stepping without pause, as its use steps
    it at most: `netlist`, an amplifier whose output is held at `low` at DC
    through `fb` into its inverting input `inn`, with the stage's sampling
    capacitor from a stepped source into `inn` and its feedback capacitor
    from `inn` to `out`, so that its output steps from `low` to about
    `high` in one phase, of `phase_s`, and back in the next, as the
    settling test steps it, every phase, the first half a phase in, each
    step's edge `edge_s` long. The period, two phases, is periodic once the
    stage settles within a phase, which its spec requires, as it then ends
    each where the last ended; that isn't measured."""
    swing = (high - low) * feedback_farads / sampling_farads
    netlist.add(
        "VSTEP",
        parts.vsource(
            swing,
            transient=parts.pulse(
                swing,
                0.0,
                delay_s=phase_s / 2,
                rise_s=edge_s,
                fall_s=edge_s,
                width_s=phase_s - edge_s,
                period_s=2 * phase_s,
            ),
        ),
        p="step",
        n=GROUND,
    )
    netlist.add("CS", parts.capacitor(sampling_farads), a="step", b="inn")
    netlist.add("CF", parts.capacitor(feedback_farads), a="inn", b="out")
    return netlist.build("testbench", [ground(GROUND)])


def stepping_transient(phase_s: float, periods: int) -> Tran:
    """`stepping`'s transient: half a phase, then `periods` periods of two
    phases, in steps of `STEPPING_FRACTION` of a phase."""
    step = phase_s * STEPPING_FRACTION
    return Tran(step, phase_s / 2 + periods * 2 * phase_s, max_step_s=step)
