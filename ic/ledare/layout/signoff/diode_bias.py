"""The diode bias check: every diode of a block reverse-biased, its anode
not above its cathode, at every DC state and throughout every activity
that its spec declares, as the PDK's rules have a diode that protects a
gate (SkyWater's AntennaDiode, "a reverse biased diode", which its EGAR
condition credits; GF180MCU's ANT.16, "connected in a reverse bias
mode"), a rule, by the PDK's answer to the hazard (`Signoff.diode_bias`,
`DiodeBiasRules` in ic/ledare/pdk/signoff.proto), which its sign-off file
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
DC states and activities read, and every diode, "D1", a placed block's by
its instance's path, "X1:D1" (`items.device`), with its worst; and what the spec declares and
refuses, which the test holds the target's opt-out to. The test's verdict
is diode_bias_reading.py's, a library apart; the action's program is
diode_bias_main.py.
"""

from __future__ import annotations

import math
from collections.abc import Callable, Mapping, Sequence
from typing import Any

import numpy as np

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.electromigration.at import At
from ic.ledare.layout.electromigration.simulation import (
    VoltageReadings,
    Voltages,
    VoltageWaveforms,
    conditions_of,
    described,
)
from ic.ledare.layout.signoff import (
    diode_bias_report_pb2,
    holding,
    items,
    pool_measuring,
    voltages,
)
from ic.ledare.layout.signoff.holding import VOLTS, tolerance
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import check_estimates, pdk_pb2, signoff_pb2
from ic.ledare.pdk.figures import required
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.sim.tolerances import STATIC_RELTOL, TRANSIENT_RELTOL
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec, activities, dc_states

# The hazard, its field of `Signoff`, and the voltage check's, whose
# figures hold it.
HAZARD = "diode_bias"
FIGURES = voltages.HAZARD

# The field of the voltage check's figures that holds a junction's forward
# bias.
FORWARD_BIAS = voltages.FORWARD_BIAS


class DiodeBiasError(ValueError):
    """A circuit, an answer or a descriptor that the check can't hold a
    diode by."""


def count(package: circuit_pb2.Package) -> int:
    """How many diodes `package`'s top module has, at every level of its
    hierarchy."""
    modules = {module.name: module for module in package.modules}

    def of(name: str) -> int:
        netlist = modules[name].netlist
        own = sum(d.WhichOneof("kind") == "pdk_diode" for d in netlist.devices)
        return own + sum(of(inner.module) for inner in netlist.instances)

    return of(package.top)


def figure(
    limits: pdk_pb2.VoltageFigures, junction: tuple[str, str]
) -> pdk_pb2.VoltageFigure:
    """The forward bias that `limits`, the voltage check's figures, allow
    `junction`, a MOSFET class and polarity. Raises DiodeBiasError where
    they give that MOSFET none."""
    mosfet_class, polarity = junction
    for mosfets in limits.mosfets:
        if mosfets.device_class == mosfet_class and mosfets.HasField(polarity):
            return getattr(mosfets, polarity).forward_bias
    raise DiodeBiasError(
        f"the voltage check's figures give no {polarity} of class "
        f"{mosfet_class}, whose junction's forward bias holds a diode"
    )


def _worst(
    flat: str,
    named: str,
    states: Mapping[At, Voltages],
    periods: Mapping[At, VoltageWaveforms],
) -> tuple[float, At, float | None, float]:
    """The diode `flat`'s anode less its cathode where that is highest, at
    `states`, each DC state's terminals' voltages at a condition, then
    over `periods`, each activity's over its period at a condition, the
    earliest where several are as high: its value, where, how far into its
    period over an activity, and the most that its forward bias is beyond
    its tolerance at any time, at the analysis's reltol. `named` names it
    in an error. Raises DiodeBiasError for a reading without its
    terminals."""
    readings: list[tuple[At, np.ndarray, np.ndarray, np.ndarray | None, float]] = []
    for at, volts in states.items():
        terminals = volts.get(flat)
        if terminals is None:
            raise DiodeBiasError(f"{at.describe()} gives no voltages of {named}")
        readings.append(
            (
                at,
                np.array([terminals["a"]]),
                np.array([terminals["c"]]),
                None,
                STATIC_RELTOL,
            )
        )
    for at, period in periods.items():
        terminals = period.volts.get(flat)
        if terminals is None:
            raise DiodeBiasError(f"{at.describe()} gives no voltages of {named}")
        readings.append(
            (at, terminals["a"], terminals["c"], period.times, TRANSIENT_RELTOL)
        )
    worst: tuple[float, At, float | None] | None = None
    beyond = -math.inf
    for at, anode, cathode, times, reltol in readings:
        across = anode - cathode
        k = int(np.argmax(across))
        if worst is None or across[k] > worst[0]:
            into = None if times is None else float(times[k] - times[0])
            worst = (float(across[k]), at, into)
        within = tolerance(reltol, VOLTS, anode, cathode)
        beyond = max(beyond, float(np.max(np.maximum(0.0, across) - within)))
    if worst is None:
        raise DiodeBiasError(f"no DC state and no activity gives {named}")
    return (*worst, beyond)


def findings(
    pdk: Pdk,
    devices: Sequence[voltages.Placed],
    limits: pdk_pb2.VoltageFigures,
    states: Mapping[At, Voltages],
    periods: Mapping[At, VoltageWaveforms],
) -> list[diode_bias_report_pb2.DiodeFinding]:
    """Each diode of `devices` (`voltages.placed`), in their order, its
    anode less its cathode where highest, at `states` and over `periods`
    (`_worst`), its forward bias held to the forward bias that `limits`,
    the voltage check's figures, allow its junction, which `pdk`'s
    descriptor gives of its class (`voltages.junction`), over it where it
    is beyond the figure by more than its tolerance at any time
    (`holding.held`), or unchecked where they give none, with why. Raises
    VoltagesError for a diode of a class whose junction the descriptor
    doesn't say."""
    found: list[diode_bias_report_pb2.DiodeFinding] = []
    for device in devices:
        if device.device.WhichOneof("kind") != "pdk_diode":
            continue
        named = items.device(device.instances, device.device.name)
        device_class = device.device.pdk_diode.device_class
        junction = voltages.junction(pdk, device_class)
        volts, at, into, beyond = _worst(device.flat, named, states, periods)
        finding = diode_bias_report_pb2.DiodeFinding(
            item=named,
            device_class=device_class,
            junction=voltages.junction_key(junction),
            volts=volts,
            state=at.state,
            condition=at.condition,
            beyond_v=beyond,
        )
        if into is not None:
            finding.time_s = into
        held = figure(limits, junction)
        if held.HasField("unchecked"):
            finding.unchecked = held.unchecked.reason
        elif not held.HasField("at_most"):
            raise DiodeBiasError(
                f"the voltage check's figures give no forward bias of "
                f"{voltages.junction_key(junction)}, nor why"
            )
        else:
            holds = holding.held(max(0.0, volts), held.at_most.volts, beyond)
            finding.limit_v, finding.ratio, finding.over = (
                holds.limit,
                holds.ratio,
                holds.over,
            )
        found.append(finding)
    return found


# What the check reads of the pool at its conditions, as the voltage
# check reads it.
Read = Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings]


def measure_target(
    package: circuit_pb2.Package,
    pdk: Pdk,
    answer: signoff_pb2.DiodeBias,
    spec: Spec[Any, Any] | None,
    target: str,
    read: Read,
    filled: check_estimates.Filled[pdk_pb2.DescriptorSignoff] | None = None,
) -> diode_bias_report_pb2.DiodeBiasReport:
    """The report that `target`'s action writes of the circuit `package`,
    whose spec is `spec` (None for a block without one), on `pdk`, which
    answers the hazard by `answer` (`signoff.load`): each diode's worst at
    the DC states and over the activities' periods that the spec declares,
    which `read` gives at each condition of the pool (`conditions_of`),
    against the voltage check's figure of its junction, the descriptor's,
    with what it leaves out filled from Ledare's estimates where `filled`
    gives them (check_estimates.py), each estimate that held a diode named
    (`estimated`); without what the target lists, which its test reads.
    Reported as unchecked: a PDK that answers the hazard unchecked, and, of
    a block with a diode, a block without a spec or a spec that declares no
    DC state and no activity. A block without a diode measures nothing.
    What kept it from measuring (a use without a lifetime, or that the
    electromigration check's limits don't cover, which then simulates
    nothing; an answer or figures that don't hold a diode of the block) is
    the report's `error`."""
    report = diode_bias_report_pb2.DiodeBiasReport(cell=package.top, pdk=pdk.name)
    spec_class = type(spec) if spec is not None else None
    pool_measuring.declare(report, spec_class)
    if answer.WhichOneof("answer") == "unchecked":
        report.unchecked = f"{pdk.name} answers it unchecked: {answer.unchecked.reason}"
        return report
    report.source = answer.source
    report.guideline = answer.guideline
    report.rule = answer.limits.rule
    figures = (
        pdk.descriptor.signoff.voltages if filled is None else filled.answers.voltages
    )
    report.kind = figures.limits.kind
    report.figures_source = figures.source
    report.diodes = count(package)
    if not report.diodes:
        return report
    report.unchecked = pool_measuring.unchecked(report, spec, pdk.name, answer, target)
    if report.unchecked:
        return report
    assert spec is not None and spec_class is not None
    report.states.extend(state.name for state in dc_states(spec_class))
    report.activities.extend(found.name for found in activities(spec_class))
    try:
        required(answer, HAZARD, pdk=pdk.name, error=DiodeBiasError)
        required(figures, FIGURES, pdk=pdk.name, error=DiodeBiasError)
        conditions = conditions_of(spec, Tech(pdk), target)
        report.conditions = described(conditions)
        readings = read(spec, conditions)
        report.findings.extend(
            findings(
                pdk,
                voltages.placed(spec.dut),
                figures.limits,
                readings.states,
                readings.periods,
            )
        )
        for fill in filled.of(FIGURES) if filled is not None else []:
            if fill.field != FORWARD_BIAS:
                continue
            held = [f for f in report.findings if f.junction == fill.figure]
            if not held:
                continue
            words = fill.words(len(held))
            report.estimated.append(words)
            for finding in held:
                finding.estimate = words.estimate
    except (*pool_measuring.ERRORS, DiodeBiasError, voltages.VoltagesError) as error:
        # What the block's use, its circuit or the PDK's answers give the
        # check that it can't take (`pool_measuring.ERRORS`).
        del report.findings[:]
        del report.estimated[:]
        report.error = str(error)
    return report
