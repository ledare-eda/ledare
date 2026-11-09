"""The reasons with which the switching blocks list the nodes that their
activities' transients kick past the voltage figures that hold DC, and the
entries of `known_violations` that they make of each block's excursions
(decisions/verification.md, "A switching block lists each node that its
activities kick past a rail, ..."); and the logic blocks' own figures for
their devices' transients, in place of those that hold DC, each with its
reason (`LOGIC_TRANSIENT_FIGURES`; decisions/verification.md, "A block may
hold its devices' transients to a figure of its own, ...").

Each switching block's BUILD.bazel states its own `_EXCURSIONS`, by PDK,
each node that puts items over their figures, as the voltage test's
failure prints them, with an `at_most` for each cause of those items (a
bound for each cause, decided by the user on 2026-10-30), a junction's
forward bias by its device's polarity, "PMOS forward bias" or "NMOS
forward bias" (the polarity named at the user's request, !391), or
"overshoot" (signoff/voltages/voltages_reading.py's `CAUSES`, which
ledare.bzl gives as
`VOLTAGE_CAUSES`): the largest over the node's items of that cause, each
two of its tolerances above its worst ratio, rounded up to a hundredth
(signoff/voltages/voltages_reading.py's `at_most`). `excursions` makes
each node's cause an
entry, "fn: overshoot", with the reason of its PDK and cause and the
stimulus that it depends on. A cause gets its reason on a PDK from the
first block that lists it there, which measured it, and keeps it when no
block lists it any more, as voltages_test.bzl then holds it. It holds
data and simple composition, as a .bzl file of blocks' values does
(decisions/blocks.md, "A .bzl file of blocks' values holds data and
simple composition, never sizing logic").
"""

load("//ic/blocks:users.bzl", "USERS")
load("//ic/ledare:ledare.bzl", "VOLTAGE_CAUSES")

# Who may load it: the packages of //ic/blocks:users.
visibility(USERS)

# Where the voltage check's decisions are, which each reason cites.
_DECIDED = "decisions/verification.md, \"A switching block lists each node that its activities kick past a rail, ...\""

# What the node does, by PDK and cause: a PMOS's body junction's forward
# bias (`forward V_SB`, `forward V_DB`), on gf180mcuD past Ledare's
# estimate of it (estimated_forward_bias), or any other quantity past its
# figure, a node kicked past a rail (`overshoot`), a resistor's or a
# capacitor's across it among them (the test's `cause`), and |V_GB| on
# sky130A and a poly resistor's voltage on gf180mcuD, which Ledare's
# estimates hold (estimated_gate_body_voltage,
# estimated_poly_resistor_voltage), so that an entry names every shortfall
# that it accepts. Each is worst at the use's highest supply.
_WHY = {
    "gf180mcuD": {
        "PMOS forward bias": "the node, kicked above vdd as a PMOS's drain or source, forward-biases the junction with the PMOS's n-well at vdd past 0.1 V, Ledare's rough estimate of the forward bias that GF180MCU's design manual gives no figure of, from SKY130's range for its core PMOS (ic/ledare/pdk/gf180mcuD_estimates.txtpb), worst at the use's highest supply; listed, as a shortfall against Ledare's estimate is a shortfall, and held over the transient by the figure that holds DC (proposals/done/estimates.md, decision 4; sign-off decision 7; " + _DECIDED + ")",
        "overshoot": "the node, kicked past a rail through the overlap capacitance of the gates that switch it, puts the quantities of the devices on it past 3.63 V, GF180MCU's DC maximum, at 1.1 of the supply alone, where the supply is the figure itself, and within it at 3.3 V; the design manual allows an excursion beyond its DC maximum at a duty cycle that it doesn't quantify, so it is listed, as the user decided (sign-off decision 7; " + _DECIDED + "); or it puts a poly resistor's voltage past 5.0 V, Ledare's rough estimate of it, which GF180MCU's electrical specifications give none of, from res_high_po's figure on SKY130 (ic/ledare/pdk/gf180mcuD_estimates.txtpb), listed, as a shortfall against Ledare's estimate is (proposals/done/estimates.md, decision 4)",
    },
    "sky130A": {
        "PMOS forward bias": "the node, kicked above vdd as a PMOS's drain or source, forward-biases the junction with the PMOS's n-well at vdd past the 0.1 V that SKY130's models cover, worst at the use's highest supply; listed, as the user decided, rather than answered unchecked, since a result outside the models' range means nothing at a time as at DC (sign-off decisions 3 and 7; " + _DECIDED + ")",
        "overshoot": "the node, kicked past a rail through the overlap capacitance of the gates that switch it, puts the quantities of the devices on it past the 1.95 V where SKY130's models of its 1.8 V devices are valid, or, of their gate-to-body voltage, which SKY130's ranges give no figure of, past Ledare's rough estimate of it, SKY130's V_GS figure, 1.95 V, held to the body as GF180MCU holds a gate to any node (ic/ledare/pdk/sky130A_estimates.txtpb), worst at the use's highest supply; listed, as the user decided, rather than answered unchecked, since a result outside the models' range means nothing at a time as at DC (sign-off decisions 3, 7 and 11; " + _DECIDED + ")",
    },
}

# What the node does where a body diode clamps it past a rail, by PDK and
# cause: an inductor's current, which goes on flowing out of the node in
# each dead time, both switches off, commutating through an NMOS's
# junction with the substrate (the buck stage's lx, which its schematic
# states forward-biased). On gf180mcuD the statement makes the NMOS's
# forward bias the block's (decisions/verification.md, "A block's
# statements of its forward-biased junctions ..."), so only the PMOS's
# voltages across the node are listed there.
_CLAMPED_WHY = {
    "gf180mcuD": {
        "overshoot": "the node, pulled below vss by an NMOS's body diode in each dead time, both switches off, as an inductor's current commutates through it, and by the NMOS's drop while its channel carries the current, puts the PMOS's drain-source and gate-drain voltages across it past 3.63 V, GF180MCU's DC maximum: by the diode's drop while it conducts, about 5 % of each period, the buck stage's 4.31 V, 1.19 of the maximum, at 1.1 of the supply and 3.98 V, 1.10 of it, at 3.3 V; and at 1.1 of the supply alone, where the supply is the maximum itself, by the NMOS's drop, at most 0.05 V, for the rest of its on-time, 49 % of each period in all; the design manual gives no figure for a transient and allows an excursion beyond its DC maximum at a duty cycle that it doesn't quantify (14.1.4.2), so it is listed, as the user decided of an excursion (sign-off decision 7; " + _DECIDED + ")",
    },
    "sky130A": {
        "NMOS forward bias": "the node, pulled below vss by an NMOS's body diode in each dead time, as an inductor's current commutates through it, forward-biases the junction with the substrate past the 0.3 V that SKY130's models cover, worst at the use's highest supply; listed, as the user decided, rather than answered unchecked, since a result outside the models' range means nothing at a time as at DC, and a statement of the junction (ForwardBiased) doesn't lift the range (sign-off decisions 3 and 7; " + _DECIDED + ")",
        "overshoot": "the node, pulled below vss by an NMOS's body diode in each dead time, as an inductor's current commutates through it, and by the NMOS's drop while its channel carries the current, puts the PMOS's drain-source, gate-drain and drain junction's voltages across it past the 1.95 V where SKY130's models of its 1.8 V devices are valid, by the diode's drop in the dead times, worst at the use's highest supply; listed, as the user decided, rather than answered unchecked, since a result outside the models' range means nothing at a time as at DC (sign-off decisions 3 and 7; " + _DECIDED + ")",
    },
}

# The logic blocks' own figure for the transients of their core devices on
# each PDK, in place of the figures that hold them at DC, which the
# inverter, the buffer and inverter_x3 give (`transient_figures`), each the
# blocks' measured worst rounded up with a margin, as each reason says: on
# gf180mcuD 1.040 of the figure (inverter_x3's `MN: V_GS`) and 2.7 % of a
# 5 ns period past it (the inverter's and the buffer's `V_GD`), on sky130A
# 1.085 (the buffer's `X1:MN: V_GS`) and 3.5 % of a 2 ns period (the
# inverter's and the buffer's `V_GD`), with their inputs from copies of the
# gate that they drive. The forward bias isn't a quantity that it holds:
# each block lists the node that puts it past its figure, as before.
_LOGIC_DECIDED = "decisions/verification.md, \"A block may hold its devices' transients to a figure of its own, ...\""

LOGIC_TRANSIENT_FIGURES = {
    "gf180mcuD": {
        "core": {
            "duty": 0.05,
            "peak": 1.05,
            "why": "1.05 of GF180MCU's 3.63 V DC maximum for at most 5 % of each period is the logic blocks' measured worst rounded up with a margin: 1.04 of it, past it for at most 2.7 % of a period, at 1.1 of the supply alone, where the supply is the maximum itself, and at most 3.44 V at 3.3 V, with their inputs driven from copies of the gate that they drive; it is the block's judgment, not GF's figure, and no lifetime was computed: GF180MCU's design manual allows a gate past its DC maximum periodically, at a duty cycle that TDDB lifetime at that duty cycle sets and that it doesn't quantify (14.1.4.2), and asks that the voltage across a FET not exceed Vddmax \"for any significant amount of time\" (14.1.4.1), its words for V_DS, and the block takes these as within them (" + _LOGIC_DECIDED + ")",
        },
    },
    "sky130A": {
        "core": {
            "duty": 0.05,
            "peak": 1.1,
            "why": "1.10 of the 1.95 V where SKY130's models of its 1.8 V devices are valid, and of Ledare's rough estimate of their gate-to-body voltage at the same figure, for at most 5 % of each period is the logic blocks' measured worst rounded up with a margin: 1.085 of it, past it for at most 3.5 % of a period, at 1.083 of the supply, and at 1.8 V at most 1.009 of it for 0.41 % of a period, with their inputs driven from copies of the gate that they drive; it is the block's judgment, not SkyWater's figure, and no lifetime was computed: the models are used up to a tenth past their validated range, for at most a twentieth of each period, which the block takes as still giving results that mean something, where SkyWater gives no figure for a transient and no limit for these devices' life (" + _LOGIC_DECIDED + ")",
        },
    },
}

# What the entries depend on, by the stimulus of the block's activities.
_STIMULI = {
    # The buck stage's gates, driven apart with the use's dead times.
    "dead times": "with the activity's gates driven apart from ideal edges, a hundredth of a period, with the use's dead times between them, as no use states the controller's drivers",
    # The logic blocks' inputs from copies of the gate that they drive.
    "gates": "with the activity's input driven from copies of the gate that it drives (ic/blocks/drivers.py), in place of the driver that no use states",
    # The comparators' clocks.
    "ideal clocks": "with the activities' ideal clock edges, 2 % of a period, as no use states what drives the clocks: a gate's edge adds items (README.md, Electromigration), so these entries are no bound, and they change when a use states the driver and the bench drives the clocks from it",
}

# The reasons of each stimulus's nodes, by what puts them past a rail: the
# switching gates' overlap, or a body diode that clamps them.
_REASONS = {
    "dead times": _CLAMPED_WHY,
    "gates": _WHY,
    "ideal clocks": _WHY,
}

def _entries(pdk, node, bounds, stimulus):
    """The entries of `node` on `pdk`, one for each cause that it bounds.

    Each, "fn: overshoot", with its `at_most` of `bounds`, its reason and
    `stimulus`'s.
    """
    if ": " in node:
        fail("%s lists %s in its excursions, which isn't a node: they list the node that puts each item over its figure, with a bound for each cause, and an item that no node puts there is listed in known_violations with its own why" % (pdk, node))
    reasons = _REASONS[stimulus].get(pdk, {})
    if not bounds:
        fail("%s's %s states no cause, of %s" % (pdk, node, ", ".join(sorted(reasons))))
    for cause in bounds:
        if cause not in VOLTAGE_CAUSES:
            fail("%s's %s states %r, which isn't a cause that the voltage test names: the causes are %s" % (pdk, node, cause, ", ".join(VOLTAGE_CAUSES)))
        if cause not in reasons:
            fail("%s's %s states the cause %r, which has no reason on %s with %s: the causes with one are %s; a cause gets its reason from the first block that lists it on a PDK" % (pdk, node, cause, pdk, stimulus, ", ".join(sorted(reasons))))
    return {
        "%s: %s" % (node, cause): {
            "at_most": at_most,
            "why": reasons[cause] + "; " + _STIMULI[stimulus],
        }
        for cause, at_most in bounds.items()
    }

def excursions(listed, stimulus):
    """`known_violations`' entries for `voltages`, by PDK.

    Args:
      listed: A block's `_EXCURSIONS`: by PDK, each node and its `at_most`
        for each cause of its items.
      stimulus: What the entries depend on, a key of `_STIMULI`.

    Returns:
      By PDK, an entry for each cause of each node, "fn: overshoot", with its
      `at_most` and the reason of its PDK and cause, and the stimulus's.
    """
    found = {}
    for pdk, nodes in listed.items():
        found[pdk] = {}
        for node, bounds in nodes.items():
            found[pdk].update(_entries(pdk, node, bounds, stimulus))
    return found
