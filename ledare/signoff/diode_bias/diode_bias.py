"""The diode bias check: every diode of a block reverse-biased, its anode
not above its cathode, at every DC state and throughout every activity
that its spec declares, as the PDK's rules have a diode that protects a
gate (SkyWater's AntennaDiode, "a reverse biased diode", which its EGAR
condition credits; GF180MCU's ANT.16, "connected in a reverse bias
mode"), a rule, by the PDK's answer to the hazard (`Signoff.diode_bias`,
`DiodeBiasRules` in ledare/pdk/signoff.proto), which its sign-off file
gives (`signoff.load`). Its margin is the voltage check's: a diode is a
MOSFET's junction with its body, an N+ diffusion in the substrate an
NMOS's, a P+ diffusion in an n-well a PMOS's, of the class that the
descriptor names (`DiodeClass.junction` and `junction_class`,
`voltages.junction`), so the forward bias that the voltage check allows
that junction (`TerminalVoltages.forward_bias`) holds the diode:
SkyWater's own figure on sky130A, its models' range, and Ledare's
estimate on gf180mcuD, whose manual gives none (estimated_forward_bias),
each filled as the voltage check fills its figures (check_estimates.py).

It reads the electromigration check's pool, as the voltage check does:
each diode's terminals at each DC state, at every condition, from the
pool's last stage, and at every time of the period that each activity's
transient ends with, so that the check simulates nothing of its own. A
diode's forward bias is its anode's voltage less its cathode's, 0 where
it is reverse-biased, held within the tolerance of the analysis that gave
it (`holding.tolerance`, in volts), as the voltage check holds a body's
junction. The schematic's voltages, not the layout's, as the voltage
check's.

A block without a diode has nothing at risk, and measures nothing. The
report (`DiodeBiasReport`, diode_bias_report.proto) says what ran: the
rule and its source, the figures' kind and source, the conditions, the
DC states and activities read, how many diodes the block has, and every
diode, "D1", a placed block's by its instance's path, "X1:D1"
(`items.device`), with its worst; and what the spec declares and refuses,
which the test holds the target's opt-out to. The test's verdict is
diode_bias_reading.py's, a library apart; the action's program is
diode_bias_report.rs, the crate's, which a sweep runs as a process
(diode_bias_program.py); this module calls the crate in process.

The measuring is Rust's, the crate `signoff_diode_bias` (diode_bias.rs;
proposals/layout_in_rust.md, step 16d), which reads the readings and each
diode's junction as the voltage check's crate does, and which this module
calls through the check's extension, `ledare.signoff.diode_bias._diode_bias`:
the same report's bytes as this module's Python gave, and what it raised,
of its class and words, under NumPy's default error policy, which warned
of an invalid operation and went on: the crate neither warns nor raises
where a caller's policy would have made one raise (`np.errstate`, or
warnings as errors), as no test sets one around the checks.
"""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.pdk import check_estimates, pdk_pb2, signoff_pb2
from ledare.pdk.pdk import Pdk
from ledare.signoff.diode_bias import _diode_bias, diode_bias_report_pb2
from ledare.signoff.readings import Readings
from ledare.signoff.voltages.voltages import (
    dut_of,
    fills_of,
    from_file,
    head_of,
    pool_of,
)

# The voltage check's hazard, whose figures hold a diode.
FIGURES = "voltages"


def measure_target(
    package: circuit_pb2.Package,
    pdk: Pdk,
    answer: signoff_pb2.DiodeBias,
    readings: Readings,
    target: str,
    filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff] | None = None,
) -> diode_bias_report_pb2.DiodeBiasReport:
    """The report that `target`'s action writes of the circuit `package`,
    whose spec and pool it reads in `readings` (signoff/readings.py), on
    `pdk`, which answers the hazard by `answer` (`signoff.load`): each
    diode's worst at the DC states and over the activities' periods that
    the spec declares, which `readings` give at each condition of the pool
    (`conditions`), against the voltage check's figure of its junction, the
    descriptor's, with what it leaves out filled from Ledare's estimates
    where `filled` gives them (check_estimates.py), each estimate that held
    a diode named (`estimated`); without what the target lists, which its
    test reads. Reported as unchecked: a PDK that answers the hazard
    unchecked, and, of a block with a diode, a block without a spec or a
    spec that declares no DC state and no activity. A block without a diode
    measures nothing. What kept it from measuring (a use without a
    lifetime, or that the electromigration check's limits don't cover,
    which then simulates nothing; an answer or figures that don't hold a
    diode of the block) is the report's `error`. The pool's part of
    `readings` is read only where the check reads it, and each device's
    waveforms of it where the check reads that device's (voltages.py's
    `pool_of`)."""
    answers, record = fills_of(filled, FIGURES)
    return diode_bias_report_pb2.DiodeBiasReport.FromString(
        _diode_bias.measure(
            package.SerializeToString(),
            pdk.descriptor.SerializeToString(),
            answer.SerializeToString(),
            head_of(readings),
            lambda: pool_of(readings),
            from_file(readings),
            target,
            answers,
            None if from_file(readings) else lambda: dut_of(readings),
            record,
        )
    )
