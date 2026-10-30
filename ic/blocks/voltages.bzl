"""The reasons with which the switching blocks list what their activities'
transients put beyond the voltage figures that hold DC, and the entries of
`known_violations` that they make of each block's excursions
(decisions/verification.md, "A switching block lists each excursion of its
activities, ...").

Each switching block's BUILD.bazel states its own `_EXCURSIONS`, by PDK,
each item that the voltage test finds over its figure, a device and a
quantity, with its `at_most`, two of its tolerances above its worst ratio,
rounded up to a hundredth (voltages_reading.py's `at_most`), as the test's
failure prints them; `excursions` gives each the reason of its PDK, its
cause and the stimulus that it depends on. It holds data and simple
composition, as a .bzl file of blocks' values does (decisions/blocks.md,
"A .bzl file of blocks' values holds data and simple composition, never
sizing logic").
"""

load("//ic/blocks:users.bzl", "USERS")

# Who may load it: the packages of //ic/blocks:users.
visibility(USERS)

# Where the voltage check's decisions are, which each reason cites.
_DECIDED = "decisions/verification.md, \"A switching block lists each excursion of its activities, ...\""

# Why each excursion is listed, by PDK and cause: a body junction's forward
# bias (`forward V_SB`, `forward V_DB`), or any other quantity past its
# figure, a node kicked past the rail. Each is worst at the use's highest
# supply.
_WHY = {
    "gf180mcuD": {
        "overshoot": "a switching node kicked past the rail through the overlap capacitance of the gates that switch it, past 3.63 V, GF180MCU's DC maximum, at 1.1 of the supply alone, where the supply is the figure itself, and within it at 3.3 V; the design manual allows an excursion beyond its DC maximum at a duty cycle that it doesn't quantify, so it is listed, as the user decided (sign-off decision 7; " + _DECIDED + ")",
    },
    "sky130A": {
        "forward": "a PMOS's drain or source kicked above its n-well at vdd, forward-biasing the junction past the 0.1 V that SKY130's models cover, worst at the use's highest supply; listed, as the user decided, rather than answered unchecked, since a result outside the models' range means nothing at a time as at DC (sign-off decisions 3 and 7; " + _DECIDED + ")",
        "overshoot": "a switching node kicked past the rail through the overlap capacitance of the gates that switch it, past the 1.95 V where SKY130's models of its 1.8 V devices are valid, worst at the use's highest supply; listed, as the user decided, rather than answered unchecked, since a result outside the models' range means nothing at a time as at DC (sign-off decisions 3, 7 and 11; " + _DECIDED + ")",
    },
}

# What the entries depend on, by the stimulus of the block's activities.
_STIMULI = {
    # The logic blocks' inputs from copies of the gate that they drive.
    "gates": "with the activity's input driven from copies of the gate that it drives (ic/blocks/drivers.py), in place of the driver that no use states",
    # The comparators' clocks.
    "ideal clocks": "with the activities' ideal clock edges, 2 % of a period, as no use states what drives the clocks: a gate's edge adds items (README.md, Electromigration), so these entries are no bound, and they change when a use states the driver and the bench drives the clocks from it",
}

def _cause(item):
    """The cause of an item's excursion, by its quantity."""
    return "forward" if item.split(": ")[-1].startswith("forward") else "overshoot"

def excursions(listed, stimulus):
    """`known_violations`' entries for `voltages`, by PDK.

    Each item of `listed`, a block's `_EXCURSIONS`, with its `at_most` and
    the reason of its PDK and cause, with what it depends on, `stimulus`,
    a key of `_STIMULI`.
    """
    return {
        pdk: {
            item: {
                "at_most": at_most,
                "why": _WHY[pdk][_cause(item)] + "; " + _STIMULI[stimulus],
            }
            for item, at_most in items.items()
        }
        for pdk, items in listed.items()
    }
