"""What a block lists for its checks: `known_violations` and `unchecked`.

Two attributes of `ledare_block` and `ledare_variant` tell every check what
the block accepts and where the check has nothing to read, in one form
(decisions/verification.md, "A check's accepted shortfalls are entries of
`known_violations`, and its opt-out a key of `unchecked`; ..."):

    known_violations = {
        "<pdk>": {"<check>": {"<item>": {"at_most": 1.3, "why": "..."}}},
    }
    unchecked = {"<check>": "why"}

`CHECKS` names each check that takes them, with the form of its items,
whether it holds a PDK's figure, whether a target may opt out of it, and
whether a listed shortfall marks the target unfinished; `listing_problems`
is what loading a BUILD file fails on (`check_listing`), and `unfinished`
what makes `name` and `name_<pdk>_gds` fail to build.
A test reads what the block lists as lines of its file of arguments, each
naming its check, whichever checks the test reads, which
ic/ledare/listing.py parses: `known_arguments` writes the block's entries,
`--known=<check>|<item>|<at_most>|<why>`; `unchecked_arguments` its
opt-outs, `--unchecked=<check>|<why>`; and `known_child_arguments` its
children's entries, `--known-child=<target>|<check>|<item>|<at_most>|<why>`.
So a check that its block can list adds its key to `CHECKS`, with the
function that checks its items, and its test reads those three flags for
the keys that it reads; it adds no attribute, no flag and no form of its
own.

A third attribute is no check's listing: `unsimulated = {"<kind>": "why"}`
names simulations that the target's spec checks leave out, Monte Carlo's
and the gradients' (`UNSIMULATED`), which their actions don't run, so it
reaches them, the kinds alone; `unsimulated_problems` is what loading a
BUILD file fails on (`check_unsimulated`), and `unsimulated_arguments` the
lines of the tables that say why.

`ESTIMATES` names Ledare's estimates of what a PDK doesn't publish, with
the PDKs that have each, what it fills and its unit, from which
ic/ledare/pdk/BUILD.bazel declares their binaries and ledare.bzl the
programs that read them. Two more attributes are what a block takes of
them, no check's listing either (decisions/verification.md, "A check's
accepted shortfalls are entries of `known_violations`, ..."):

    declined_estimates = {"<estimate>": "why"}
    estimate_overrides = {
        "<pdk>": {"<estimate>": {"value": 2.5, "why": "..."}},
    }

the estimates that the block declines, the same on every PDK that has
each, and its own figures in place of others', by PDK, in each one's unit;
`estimate_problems` is what loading a BUILD file fails on
(`check_estimates`). An estimate of a model's data reaches the spec
checks' planning and reports, its name where the block declines it and
its value where it overrides it, never its reason
(`estimate_arguments`), as it reaches the sweep
(`sweep_estimate_arguments`), and the tests and tables get the reasons
(`estimate_reason_arguments`).
"""

# ledare.bzl and the fixtures of Ledare's own tests load it.
visibility(["//ic/ledare/..."])

# What Python's `str.splitlines()`, with which argparse reads a file of
# arguments, breaks a line at, by name. A Starlark string is bytes, so the
# last three are their UTF-8 encodings.
LINE_BREAKS = {
    "\n": "a line feed",
    "\013": "a line tabulation",
    "\014": "a form feed",
    "\r": "a carriage return",
    "\034": "a file separator",
    "\035": "a group separator",
    "\036": "a record separator",
    "\302\205": "a next line (U+0085)",
    "\342\200\250": "a line separator (U+2028)",
    "\342\200\251": "a paragraph separator (U+2029)",
}

def _line_break(text):
    """The name of the first character in `text` that breaks a line, or None."""
    for character, name in LINE_BREAKS.items():
        if character in text:
            return name
    return None

def _net_and_layer(item):
    """What is wrong with `item` as a net's layer, "vdd: m3", or None."""
    net, separator, layer = item.rpartition(": ")
    if not separator or not net or net != net.strip() or not layer or " " in layer:
        return "isn't a net and a layer, as the check names them: \"vdd: m3\""
    return None

def _group_problem(group):
    """What is wrong with `group` as a matched group's name, or None.

    A group is named by its members joined by "/", in any order, after the
    path of a placed block's instance and ":" ("X1:M1/M2").
    """
    members = group.rpartition(":")[2]
    if not members or " " in group or "/" not in members or "" in members.split("/"):
        return "isn't a matched group, its members joined by \"/\""
    return None

# The rules of matched groups that the symmetry test checks, which the
# matching test doesn't: the drops, a check of their own, and the coupling,
# the symmetry check's (ic/ledare/signoff/symmetry/mirror.py's `RULES`).
_DROPS = "same drops"
_COUPLING = "same coupling"

def _group_and_rule(item, check, example):
    """What is wrong with `item` as a group and a rule of `check`, or None.

    The item is a group, as `_group_problem` takes it, and a rule, as
    `example` shows; the drops are a check of their own, and the coupling
    the symmetry check's.
    """
    group, separator, rule = item.rpartition(": ")
    if not separator or _group_problem(group) or not rule or rule != rule.strip():
        return "isn't a matched group and a rule, as the check names them: \"%s\"" % example
    if rule == _DROPS:
        return "lists the same drops, a check of their own: list the group, %s, under drops" % group
    if rule == _COUPLING and check == "matching":
        return "lists the same coupling, which the symmetry check compares: list it under symmetry"
    return None

def _matching_item(item):
    """What is wrong with `item` as a matching test's shortfall, or None.

    An item is a matched group and a geometric rule, "M1/M2: dummies".
    """
    return _group_and_rule(item, "matching", "M1/M2: dummies")

# How the symmetry test names a parasitic that it compares with its mirror
# image's (`compare` in ic/ledare/signoff/symmetry/mirror.py).
_PARASITICS = ("capacitance between ", "resistance on ")

# Why a placed block's group can't be listed under `symmetry` or `drops`.
_PLACED = "is a placed block's group, which the symmetry test compares in its own block, whose own test lists it"

def _symmetry_item(item):
    """What is wrong with `item` as a symmetry test's shortfall, or None.

    An item is a parasitic that differs from its mirror image's, as the
    report names it, "capacitance between M1.d and vss" or "resistance on
    vss between M1.s and M2.s"; or a matched group of the block's own
    module and its parasitic rule, "M1/M2: same coupling".
    """
    if item.startswith(_PARASITICS):
        return None
    problem = _group_and_rule(item, "symmetry", "M1/M2: same coupling")
    if problem and problem.startswith("isn't"):
        return "isn't a parasitic as the report names it, \"capacitance between M1.d and vss\", nor a matched group and a rule, \"M1/M2: same coupling\""
    if not problem and ":" in item.rpartition(": ")[0]:
        return _PLACED
    return problem

def _rule_item(item):
    """What is wrong with `item` as a rule of DRC's decks, or None.

    An item is a rule as the DRC test prints it: its name in its deck's
    report, a KLayout deck's category ("M1.1", "ANT.16_i_ANT.2"), or, of a
    deck that names its rules by description alone, Magic's, the
    description ("Antenna violation detected at plane metal1").
    """
    if not item or item != item.strip():
        return "isn't a rule as the DRC test prints it, its name (\"M1.1\") or Magic's description, without spaces at its ends"
    return None

def _expectation_item(item):
    """What is wrong with `item` as an expectation of the spec, or None.

    An item is a test of the spec and an expectation, "delay: energy", as
    the qualification table names its rows: the test by its method's name
    without `test_`.
    """
    test, separator, label = item.partition(": ")
    if not separator or not test or " " in test or ":" in test or not label or label != label.strip():
        return "isn't a test of the spec and an expectation, as the qualification table names its rows: \"delay: energy\""
    return None

def _drops_item(item):
    """What is wrong with `item` as a group whose drops fall short, or None.

    An item is a matched group of the block's own module, "M1/M2", as the
    symmetry test names it.
    """
    if _group_problem(item):
        return "isn't a matched group, as the check names them: \"M1/M2\""
    if ":" in item:
        return _PLACED
    return None

# The quantities that the voltage check holds a device or a class to
# (`QUANTITIES` in ic/ledare/signoff/voltages/voltages.py): a MOSFET's gate
# to each other terminal, its drain to its source, its body junctions'
# forward and reverse bias; a resistor's or a capacitor's across it; and a
# class's figures against the use's highest supply.
_VOLTAGE_QUANTITIES = [
    "V_GS",
    "V_GD",
    "V_GB",
    "V_DS",
    "forward V_SB",
    "forward V_DB",
    "reverse V_SB",
    "reverse V_DB",
    "V_AB",
    "supply",
]

def _device_problem(device):
    """What is wrong with `device` as a check names a device, or None.

    A device of the target's own cell is its name, "M3", or a dummy that a
    cell reports, "dummy1"; a placed block's device is the path of its
    instances, joined by "/" alone, and ":", "X1:M3" or "X1/X3:M3", as the
    matching test names a placed block's group. A flat netlist's name
    ("XX1.M3") or a cell's path ("X1/M3") is no device's name here. Every
    check whose items name a device calls this, the voltages', the tap
    distance's, the well bias's and the resistor currents', so that they
    name devices one way and refuse the others with one hint.
    """
    path, colon, name = device.rpartition(":")
    if " " in device or "." in device or not name or "/" in name or (colon and ("" in path.split("/") or ":" in path)):
        return "isn't a device as the check names it: a placed block's device by the path of its instances and \":\", \"X1:M3\" or \"X1/X3:M3\", as the matching test names a placed block's group, not by the flat netlist's name (\"XX1.M3\") or a cell's path (\"X1/M3\")"
    return None

def _device_and_quantity(item):
    """What is wrong with `item` as a voltage check's shortfall, or None.

    An item is a device and a quantity, "M3: V_GS", a placed block's device
    as `_device_problem` names it, "X1:M3: V_GS" or "X1/X3:M3: V_GS"; or a
    device class and its supply, "core: supply".
    """
    device, separator, quantity = item.rpartition(": ")
    if not separator or not device or device != device.strip() or " " in device or quantity not in _VOLTAGE_QUANTITIES:
        return "isn't a device and a quantity, as the check names them, \"M3: V_GS\", nor a class and its supply, \"core: supply\", nor a node and a cause, \"fn: overshoot\"; the quantities are %s, and the causes %s" % (", ".join(_VOLTAGE_QUANTITIES), ", ".join(VOLTAGE_CAUSES))
    problem = _device_problem(device)
    if problem:
        return "names %s, which %s" % (device, problem)
    return None

def _node_problem(node):
    """What is wrong with `node` as the voltage check names a node, or None.

    A node is a net of the target's own module, a port's among them, by its
    name, "fn", "M1.d", and one inside a placed block that no port of it
    carries out by the path of its instances, joined by "/" alone, and ":",
    "X1:mid", "X1/X3:mid", as a device is named; not by a cell's path
    ("X1/mid").
    """
    path, colon, name = node.rpartition(":")
    if " " in node or not name or "/" in name or (colon and ("" in path.split("/") or ":" in path or "." in path)):
        return "isn't a node as the check names it: a net of the block's own module by its name, \"fn\", and one inside a placed block by the path of its instances and \":\", \"X1:mid\" or \"X1/X3:mid\", not by a cell's path (\"X1/mid\")"
    return None

# What puts a voltage check's item over its figure at a node, by which a
# node's entry bounds it (`CAUSES` in ic/ledare/signoff/
# voltages/voltages_reading.py): a junction's forward bias, by its device's
# polarity, or an overshoot, any other quantity. ledare.bzl passes it on to
# the blocks' file of reasons, ic/blocks/voltages.bzl, which refuses a
# cause that isn't one before it looks for its reason.
VOLTAGE_CAUSES = ["NMOS forward bias", "PMOS forward bias", "overshoot"]

def _voltage_item(item):
    """What is wrong with `item` as the voltage check lists a shortfall, or None.

    A shortfall is listed by the node that puts it over its figure and the
    cause, "fn: overshoot", "X1:mid: PMOS forward bias", each cause of a
    node with a bound of its own (decided by the user on 2026-10-30), a
    forward bias by its device's polarity, or, where no node does, by its
    item, a device and a quantity, "M3: V_GS", or a class and its supply,
    "core: supply" (`_device_and_quantity`).
    """
    node, separator, cause = item.rpartition(": ")
    if separator and cause in VOLTAGE_CAUSES:
        problem = _node_problem(node)
        return "names %s, which %s" % (node, problem) if problem else None
    if not separator:
        return "isn't a node and a cause, \"fn: overshoot\", as the check lists what a node puts over its figure; the causes are %s" % ", ".join(VOLTAGE_CAUSES)
    return _device_and_quantity(item)

def _device_item(item):
    """What is wrong with `item` as a device, or None.

    An item is a device as `_device_problem` names it: "M3", "X1:M3".
    """
    return _device_problem(item)

def _undeclinable(_item):
    """Why no block lists an item, a diode that the diode bias check finds.

    The check holds a rule that no block accepts a shortfall of: ANT.16's
    and SkyWater's AntennaDiode's reverse bias, the condition of the credit
    that the antenna decks give the diode.
    """
    return "is a diode that its rule, the PDK's antenna diode's reverse bias, has forward-biased, which no block accepts: keep it reverse-biased, or give Ledare's estimate of the junction's forward bias a figure of the block's own in estimate_overrides, with why"

# What the guard rings' check finds short of a ring's side, as its items
# name them after the ring and the side: GF180MCU's 14.3.4 items 4 and 5.
_RING_SIDES = ("top", "bottom", "left", "right")
_RING_FINDINGS = ("contacts", "room", "width")

def _ring_item(item):
    """What is wrong with `item` as the guard rings' check's shortfall, or None.

    An item is a ring, by its name, and what of it falls short: its metal,
    "pair_ring: metal", or a side's contacts, metal's width or room,
    "pair_ring: left contacts", "pair_ring: top width", "pair_ring: top
    room".
    """
    ring, separator, what = item.partition(": ")
    wrong = "isn't a ring and what falls short, as the check names them, \"pair_ring: metal\", \"pair_ring: left contacts\", \"pair_ring: top width\" or \"pair_ring: top room\""
    if not separator or not ring or " " in ring or ":" in ring:
        return wrong
    if what == "metal":
        return None
    side, space, finding = what.partition(" ")
    if not space or side not in _RING_SIDES or finding not in _RING_FINDINGS:
        return wrong
    return None

def _u_item(item):
    """What is wrong with `item` as a U of the U-shaped diffusion's, or None.

    An item is the devices whose gates stand on the U's floor, each as
    `_device_problem` names a device of the block's own cell, joined by "/"
    in order of their names, "MD1", "M7/MD7"; or, where no gate stands
    there, the nets of the diffusion on the floor, "vss".
    """
    names = item.split("/")
    if not item or "" in names or sorted(names) != names or len(set(names)) != len(names):
        return "isn't a U as the check names it: the devices on its floor, joined by \"/\" in order of their names, \"M7/MD7\", or its diffusion's nets, \"vss\""
    for name in names:
        if ":" in name or _device_problem(name):
            return "names %s, which isn't a device of the block's own cell, \"M3\", nor a net" % name
    return None

# The hot carrier check's findings of a device, as its items name them
# after it: GF180MCU's 14.1.4.1 a's, e's and b's.
_HOT_CARRIER_FINDINGS = ("V_DS", "bidirectional", "aging-critical")

def _hot_carrier_item(item):
    """What is wrong with `item` as the hot carrier check's shortfall, or None.

    An item is a device, as `_device_problem` names it, and a finding of
    it, "M3: V_DS", "X1:M3: bidirectional", "M3: aging-critical".
    """
    device, separator, finding = item.rpartition(": ")
    if not separator or finding not in _HOT_CARRIER_FINDINGS:
        return "isn't a device and a finding, as the check names them, \"M3: V_DS\"; the findings are %s" % ", ".join(_HOT_CARRIER_FINDINGS)
    problem = _device_problem(device)
    if problem:
        return "names %s, which %s" % (device, problem)
    return None

def _device_and_cut(item):
    """What is wrong with `item` as a matched device's cut layer, or None.

    An item is a device, as `_device_problem` names it, and a cut's layer,
    "M1: contact", "X1:M3: via1".
    """
    device, separator, cut = item.rpartition(": ")
    if not separator or not device or device != device.strip() or not cut or " " in cut:
        return "isn't a device and a cut's layer, as the check names them, \"M1: contact\""
    problem = _device_problem(device)
    if problem:
        return "names %s, which %s" % (device, problem)
    return None

def _region_item(item):
    """What is wrong with `item` as a tap contacts' region, or None.

    An item is the substrate, "substrate", or an n-well by the first of the
    devices in it, as `_device_problem` names a device, "n-well of M7",
    "n-well of XC:M3".
    """
    if item == "substrate":
        return None
    if not item.startswith("n-well of ") or _device_problem(item[len("n-well of "):]):
        return "isn't a region as the check names it, \"substrate\" or an n-well by the first of its devices, \"n-well of M7\", a placed block's device by the path of its instances and \":\", \"n-well of X1:M3\""
    return None

def _mos_capacitors_item(item):
    """What is wrong with `item` as the MOS capacitors' item, or None.

    The check has one item, a block's MOSFETs wired as capacitors together,
    "MOS capacitors".
    """
    if item != "MOS capacitors":
        return "isn't the item as the check names it, \"MOS capacitors\", a block's MOSFETs wired as capacitors together"
    return None

def _net(item):
    """What is wrong with `item` as a net, or None.

    An item is a net that a well is on, or that a run of poly is of, as the
    cell names it, "vdd", a placed block's other nets by its path, "X1/mid".
    """
    if not item or " " in item or ":" in item or "" in item.split("/"):
        return "isn't a net as the check names it, \"vdd\", a placed block's other nets by its path, \"X1/mid\""
    return None

# The checks that a block's BUILD.bazel can list, by the key that names
# each in `known_violations` and `unchecked` (proposals/done/signoff.md,
# "Exceptions and opt-outs"), each a struct of:
#
# - `figure`: whether the check holds a PDK's figure, so that an entry
#   states `at_most`, the worst ratio to it that the block accepts, a
#   number above 1, and else states none;
# - `item`: the function that says what is wrong with an item, as the
#   check's failure names a shortfall, or returns None;
# - `layout`: whether the check reads a layout, so that a block without
#   one lists none of it;
# - `opt_out`: whether the check can have nothing to read in a block, so
#   that a target may name it in `unchecked`, which its test then
#   requires there and refuses elsewhere, and, of a check of what a block
#   may not have, where the block has none of it;
# - `deck`: whether DRC's action runs it, so that the DRC test reads it:
#   `drc`, and a hazard of the catalogue (`Signoff` in
#   ic/ledare/pdk/signoff.proto) that a deck answers, by its field, whose
#   rules the test tells from DRC's own by the PDK's answer;
# - `spec`: whether the check reads the spec's reports, so that a block
#   without a spec lists none of it;
# - `unfinished`: whether a listed shortfall is one that a foundry or the
#   block's use rejects, which marks the target unfinished, so that its
#   `name` and its `name_<pdk>_gds` on the process fail to build, naming
#   the entries (`unfinished`), where a listed shortfall of another check
#   is a trade-off that a finished block accepts.
CHECKS = {
    # A hazard that a deck answers on every PDK (proposals/done/signoff.md, "A
    # catalogue of hazards"): the own Table Ig outputs on sky130A and
    # the `ANT` rules of
    # gf180mcuD's KLayout deck.
    "antenna": struct(
        figure = False,
        item = _rule_item,
        layout = True,
        opt_out = False,
        deck = True,
        spec = False,
        unfinished = True,
    ),
    # A device at a row's outer end, its source on its body's net, which no
    # tap butts there, a hazard of the catalogue that Ledare's check
    # answers by the PDK's rule, which states no figure (ic/ledare/signoff/butted_taps/
    # butted_taps.py, GF180MCU's LU.8): an item is a device of the
    # block's own cell, "M3". A cell without such a device has nothing to
    # butt, which no opt-out needs to say. A guideline, so a listed
    # shortfall is a trade-off.
    "butted_taps": struct(
        figure = False,
        item = _device_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # How far a source or drain, and a conductor that the PDK names, run
    # without a contact, a hazard of the catalogue that Ledare's check
    # answers with the PDK's figures (ic/ledare/signoff/
    # contact_coverage/contact_coverage.py, SKY130's licon.12 and li.2), or with Ledare's
    # estimate (gf180mcuD's, in DMF.4's form): an item is a net and
    # the layer, "vdd: diff", "vss: li". A cell without diffusion or the
    # conductor has nothing at risk, which no opt-out needs to say. A
    # guideline, so a listed shortfall is a trade-off.
    "contact_coverage": struct(
        figure = True,
        item = _net_and_layer,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Each device's sizes against what its class allows, a hazard of the
    # catalogue that Ledare's check answers by the classes' sizes, which
    # state no figure that a ratio could hold (ic/ledare/signoff/
    # device_sizes/device_sizes.py): a transistor's fingers within its models' bins,
    # SKY130's poly.X.1, a resistor's or a capacitor's within what its
    # source allows. An item is a device. It reads the circuit alone, but in
    # a layout's sign-off action, as the well bias does. A circuit without
    # devices has nothing at risk, which no opt-out needs to say. A
    # transistor that its class doesn't allow is one for which ngspice
    # selects no model, and a passive one that the PDK's device details or
    # its generator refuse, so a listed shortfall marks the target
    # unfinished; where only a generator states the size, that is open for
    # the user (decisions/verification.md, "A device's sizes are held to
    # what its class allows, ...").
    "device_sizes": struct(
        figure = False,
        item = _device_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = True,
    ),
    # Every diode reverse-biased, its forward bias within the voltage
    # check's figure of its junction (SkyWater's AntennaDiode, GF180MCU's
    # ANT.16), at the DC states and over the activities that the
    # electromigration check's pool simulates (ic/ledare/signoff/
    # diode_bias/diode_bias.py): a hazard of the catalogue that Ledare's check
    # answers, which a target opts out of as of `voltages`. A circuit
    # without a diode has none, which no opt-out needs to say. A rule whose
    # shortfall no block accepts, so that every item is refused: the
    # credit that the antenna decks give a diode rests on it.
    "diode_bias": struct(
        figure = False,
        item = _undeclinable,
        layout = True,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The PDK's DRC decks' rules, but those of a hazard that a deck answers.
    "drc": struct(
        figure = False,
        item = _rule_item,
        layout = True,
        opt_out = False,
        deck = True,
        spec = False,
        unfinished = True,
    ),
    # The matched groups' drops at the block's typical DC state, which the
    # symmetry test takes (decisions/verification.md, "The symmetry test
    # compares the members of matched groups, ..."): a check of its own,
    # as they alone read a DC state, which a spec may refuse.
    "drops": struct(
        figure = False,
        item = _drops_item,
        layout = True,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    "electromigration": struct(
        figure = True,
        item = _net_and_layer,
        layout = True,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # A guard ring that the block states whose side holds fewer contacts
    # than fit, whose metal isn't closed, or beside whose side the finished
    # cell leaves room for another row of contacts, a hazard of the
    # catalogue that Ledare's check answers by the PDK's rules, which state
    # no figure (ic/ledare/signoff/guard_rings/guard_rings.py, GF180MCU's 14.3.4
    # items 4 and 5): an item is a ring and what of it falls short,
    # "pair_ring: left contacts". A cell without a ring has nothing to hold,
    # which no opt-out needs to say. A guideline, so a listed shortfall is a
    # trade-off.
    "guard_rings": struct(
        figure = False,
        item = _ring_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Every well on a net above a voltage covered by a marker, SKY130's hvi
    # (ic/ledare/signoff/high_voltage_wells/high_voltage_wells.py): a hazard of the
    # catalogue that Ledare's check answers, a rule, which reads the drawn
    # cell and the DC states that the electromigration check's pool
    # simulates, so a target opts out of it as of `voltages`.
    "high_voltage_wells": struct(
        figure = False,
        item = _net,
        layout = True,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # A MOSFET at its class's least length that conducts at a high V_DS,
    # an NMOS at it whose current reverses, and one that the block states
    # aging-critical (GF180MCU's 14.1.4.1 a, e and b), at the DC states and
    # over the activities that the electromigration check's pool simulates
    # (ic/ledare/signoff/hot_carriers/hot_carriers.py): a hazard of the catalogue
    # that Ledare's check answers by its estimates, an item a device and a
    # finding, "M3: V_DS", by the worst ratio, which a target opts out of as
    # of `voltages`. A guideline, so a listed shortfall is a trade-off.
    "hot_carriers": struct(
        figure = True,
        item = _hot_carrier_item,
        layout = True,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The metal around a matched device's cuts on every side against the
    # PDK's figure, a hazard of the catalogue that Ledare's check answers
    # (ic/ledare/signoff/matched_cuts/matched_cuts.py, GF180MCU's CO.6iii and
    # SKY130's TCONOVLP): an item is a device and a cut's layer, "M1:
    # contact", with the worst ratio of the figure to the least enclosure. A cell
    # without matched devices has none, which no opt-out needs to say. A
    # guideline, so a listed shortfall is a trade-off.
    "matched_cuts": struct(
        figure = True,
        item = _device_and_cut,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The matched groups' geometric rules, which the matching test measures
    # in the drawn cell.
    "matching": struct(
        figure = False,
        item = _matching_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The gate area of a block's MOSFETs wired as capacitors, together, a
    # hazard of the catalogue that Ledare's check answers with a figure, on
    # both PDKs Ledare's estimate (ic/ledare/signoff/
    # mos_capacitors/mos_capacitors.py, GF180MCU's 5.3 item 5): its one item, "MOS
    # capacitors", by the ratio of their area to the figure. It reads the
    # circuit alone, but in a layout's sign-off action, as the well bias
    # does. A circuit without one has nothing at risk, which no opt-out
    # needs to say. A guideline, which no foundry rejects, so a listed
    # shortfall is a trade-off.
    "mos_capacitor_area": struct(
        figure = True,
        item = _mos_capacitors_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # A run of poly narrower than a width whose DC drop is critical, a
    # guideline beside `poly_currents`' figure (GF180MCU's 5.3 item 4),
    # which the same code holds in an action and a test of their own: a
    # hazard of the catalogue, an item a net, as `_net` names it, by the
    # worst ratio of the width to its narrowest such run, which a target
    # opts out of as of `poly_currents`. A guideline, so a listed shortfall
    # is a trade-off.
    "narrow_poly": struct(
        figure = True,
        item = _net,
        layout = True,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Each run of poly's current per um of its width against the PDK's
    # figure, at the DC states that the electromigration check's pool
    # simulates, poly meshed in each net's network
    # (ic/ledare/signoff/poly_currents/poly_currents.py, GF180MCU's PL.10): a
    # hazard of the catalogue that Ledare's check answers, an item a net, as
    # `_net` names it, by its worst run's ratio, which a target opts out of
    # as of `resistor_currents`.
    "poly_currents": struct(
        figure = True,
        item = _net,
        layout = True,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The spec after layout, on the extracted netlist, which its
    # post-layout test judges: an item is an expectation, which falls
    # short at any of its conditions.
    "postlayout": struct(
        figure = False,
        item = _expectation_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = True,
        unfinished = True,
    ),
    # Each resistor's current per um of its width against the current that
    # the PDK prefers, a guideline beside `resistor_currents`' figure
    # (SKY130's "preferred use" of res_high_po), which the same code holds
    # in an action and a test of their own: a hazard of the catalogue, an
    # item a resistor, which a target opts out of as of
    # `resistor_currents`. A guideline, so a listed shortfall is a
    # trade-off.
    "preferred_resistor_currents": struct(
        figure = True,
        item = _device_item,
        layout = True,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # A connection by one cut where two fit, a hazard of the catalogue that
    # Ledare's check answers by the PDK's rule, which states no figure
    # (ic/ledare/signoff/redundant_cuts/redundant_cuts.py, SKY130's x.18, GF180MCU's
    # notes on single cuts): an item is a net and the cut's layer, "vdd:
    # mcon". A cell without cuts has none, which no opt-out needs to say. A
    # guideline, so a listed shortfall is a trade-off.
    "redundant_cuts": struct(
        figure = False,
        item = _net_and_layer,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Each resistor's current per um of its width against the PDK's figure,
    # at the DC states that the electromigration check's pool simulates
    # (ic/ledare/signoff/resistor_currents/resistor_currents.py): a hazard of the
    # catalogue that Ledare's check answers, which a target opts out of as
    # of `voltages`.
    "resistor_currents": struct(
        figure = True,
        item = _device_item,
        layout = True,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Another net's conductor over or under a resistor's body, of the
    # classes whose every resistor the PDK asks it of, a hazard of the
    # catalogue that Ledare's check answers by the PDK's classes, which
    # state no figure (ic/ledare/signoff/resistor_routing/resistor_routing.py,
    # SKY130's rcx.rst): an item is a resistor. A cell without one of them
    # has nothing at risk, which no opt-out needs to say. A guideline, so a
    # listed shortfall is a trade-off.
    "routing_over_resistors": struct(
        figure = False,
        item = _device_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The devices whose gates each net that a block states speed-critical
    # drives, each device once (`SpeedCritical` in ic/ledare/schematic/
    # intents.py), its own and its placed blocks', a hazard of the
    # catalogue that Ledare's check answers with a figure, on gf180mcuD
    # GF180MCU's 14.1.4.1 c's and on sky130A Ledare's estimate of it
    # (ic/ledare/signoff/speed_critical_fanout/speed_critical_fanout.py): an item is a
    # stated net, a placed block's by its path (`_net`), by the ratio of its
    # fanout to the figure. It reads the circuit alone, but in a layout's
    # sign-off action, as the well bias does. A block that states no net
    # has no stated net to check, which no opt-out needs to say. A
    # guideline, which no foundry rejects, so a listed shortfall is a
    # trade-off.
    # A source off its body, which no tap can butt, further from the
    # nearest tap of its region than the rows stack a tap row beside its
    # row, a hazard of the catalogue that Ledare's check answers by the
    # PDK's rule, which states no figure (ic/ledare/signoff/
    # source_taps/source_taps.py, GF180MCU's 14.3.4 item 3): an item is a device of the
    # block's own cell, "M3". A cell without such a device has nothing to
    # hold, which no opt-out needs to say. A guideline, so a listed
    # shortfall is a trade-off.
    "source_tap_distance": struct(
        figure = False,
        item = _device_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    "speed_critical_fanout": struct(
        figure = True,
        item = _net,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The parasitics that the symmetry test compares with their mirror
    # images, and the matched groups' parasitic rules but the drops.
    "symmetry": struct(
        figure = False,
        item = _symmetry_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Each region's tap contacts against its channels, a hazard of the
    # catalogue that Ledare's check answers with the PDK's figure, a least
    # (ic/ledare/signoff/tap_contacts/tap_contacts.py, GF180MCU's LU.7): an item is
    # a region, the substrate or an n-well by the first of its devices, by
    # the figure's worst ratio to its value. A cell without a transistor has
    # no channel, which no opt-out needs to say. A guideline, which no
    # foundry rejects, so a listed shortfall is a trade-off, as the well
    # bias's is.
    "tap_contacts": struct(
        figure = True,
        item = _region_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The latch-up tap distance, a hazard of the catalogue that Ledare's
    # check answers with the PDK's figures (ic/ledare/layout/taps/taps.py):
    # an item is a device whose diffusion is further from its taps than
    # they allow, by the worst ratio to them. A cell without a
    # transistor has nothing at risk, which no opt-out needs to say. A
    # foundry's rule, which a foundry rejects though GF180MCU's deck doesn't
    # code it, so a listed shortfall marks the target unfinished, as DRC's
    # does (decided by the user, !283).
    "tap_distance": struct(
        figure = True,
        item = _device_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = True,
    ),
    # A U of the block's own diffusion and taps, a hazard of the catalogue
    # that Ledare's check answers by the PDK's rule, which states no figure
    # (ic/ledare/signoff/u_shaped_diffusion/u_shaped_diffusion.py, GF180MCU's SH.6): an
    # item is the devices on the U's floor, "M7/MD7" (`_u_item`), its entry
    # with the exact count of its Us as `at_most`. A cell without a U has
    # nothing to hold, which no opt-out needs to say. A guideline, so a
    # listed shortfall is a trade-off.
    "u_shaped_diffusion": struct(
        figure = False,
        item = _u_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The voltages across each device's terminals against the PDK's
    # figures, at the use's supplies (ic/ledare/signoff/voltages/voltages.py):
    # a hazard of the catalogue that Ledare's check answers, which a target
    # with nothing that declares a DC state or an activity opts out of, as
    # its use states no lifetime. An item is the node that puts what falls
    # short over its figure and the cause, or, where no node does, a device
    # and a quantity, or a class and its supply (`_voltage_item`).
    "voltages": struct(
        figure = True,
        item = _voltage_item,
        layout = True,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The well bias, a hazard of the catalogue that Ledare's check answers
    # by the PDK's rules, which state no figure (ic/ledare/signoff/
    # well_bias/well_bias.py): an item is a device whose body, an n-well or the
    # substrate, isn't on a net of a port of the role that they ask for,
    # SUPPLY or GROUND. It reads the circuit alone, but in a layout's
    # sign-off action, so a block without a layout has no test that would
    # read its entries. A circuit without a transistor or a resistor has no
    # body, which no opt-out needs to say.
    "well_bias": struct(
        figure = False,
        item = _device_item,
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
}

# The check items whose published basis is a guideline. The descriptor and
# estimate files are the authority; the PDK conformance test checks this
# small BUILD-time map against their flags. Matching has both kinds of item.
GUIDELINE_CHECKS = {
    "gf180mcuD": ["well_bias", "tap_contacts", "contact_coverage", "redundant_cuts", "matched_cuts", "mos_capacitor_area", "speed_critical_fanout", "hot_carriers", "butted_taps", "guard_rings", "source_tap_distance", "u_shaped_diffusion"],
    "sky130A": ["well_bias", "tap_contacts", "preferred_resistor_currents", "contact_coverage", "redundant_cuts", "matched_cuts", "mos_capacitor_area", "speed_critical_fanout", "hot_carriers", "routing_over_resistors"],
}

# The matching rules whose basis is a guideline of the PDK's own, beside
# "non-minimum size", MP.9's, on every PDK: the names of its sign-off file's
# `matching.guideline_rules`, which guideline_basis_test holds this to.
GUIDELINE_MATCHING_RULES = {
    "gf180mcuD": ["no MIM above", "same well", "same contact positions"],
    "sky130A": [],
}

def is_guideline_item(pdk, check, item):
    """Whether a listed check item belongs in `guideline_declines`.

    Args:
      pdk: The process name.
      check: The check key.
      item: The check's item name.

    Returns:
      True when its published basis is a guideline.
    """
    if check == "matching":
        rule = item.rpartition(": ")[2]
        return rule == "non-minimum size" or rule in GUIDELINE_MATCHING_RULES.get(pdk, [])
    return check in GUIDELINE_CHECKS.get(pdk, [])

def check_guideline_listings(name, processes, layout, known_violations, guideline_declines, spec = True):
    """Keep rule and guideline acceptances apart, and validate both forms.

    Args:
      name: The target's name.
      processes: The target's supported processes.
      layout: Whether it draws a layout.
      known_violations: Accepted rule shortfalls by process and check.
      guideline_declines: Accepted guideline findings by process.
      spec: Whether the target has a spec.
    """
    problems = []
    if type(guideline_declines) != "dict":
        fail("guideline_declines: %s's must be a dict from PDK to entries" % name)
    for pdk, checks in known_violations.items():
        for check, items in checks.items():
            for item in items:
                if is_guideline_item(pdk, check, item):
                    problems.append("known_violations: %s on %s lists guideline %s's %s; use guideline_declines" % (name, pdk, check, item))
    own = {}
    for pdk, checks in guideline_declines.items():
        if pdk not in processes or type(checks) != "dict" or not checks:
            problems.append("guideline_declines: %s on %s needs a supported PDK and nonempty entries" % (name, pdk))
            continue
        for check, entry in checks.items():
            if check in CHECKS:
                own.setdefault(pdk, {})[check] = entry
                if type(entry) != "dict":
                    continue
                for item in entry:
                    if not is_guideline_item(pdk, check, item):
                        problems.append("guideline_declines: %s on %s lists rule %s's %s; use known_violations" % (name, pdk, check, item))
                continue
            if type(entry) != "dict" or sorted(entry.keys()) != ["outputs", "why"] or type(entry["outputs"]) != "dict" or not entry["outputs"] or type(entry["why"]) != "string" or not entry["why"].strip():
                problems.append("guideline_declines: %s on %s: %s needs outputs and why" % (name, pdk, check))
                continue
            for output, count in entry["outputs"].items():
                if type(output) != "string" or not output.startswith(check + "_") or type(count) != "int" or count < 1:
                    problems.append("guideline_declines: %s on %s: %s output %r needs a positive count under its ID" % (name, pdk, check, output))
    if own:
        problems += listing_problems(name, processes, layout, own, {}, spec = spec)
    if problems:
        fail("\n".join(problems))

# The simulations that a target's spec checks may leave out, by the key of
# `unsimulated` on `ledare_block` and `ledare_variant`, each the bench that
# a test of the spec declares to ask for them (ic/ledare/spec/spec.py): a
# population of Monte Carlo samples, `MonteCarlo`, and the gradients'
# cases, `Gradients`. The runner, which plans the checks' simulations and
# writes their reports, runs none of the tests that declare one of those
# that the target names (`UNSIMULATED` in ic/ledare/spec/runner.py, and the
# tables' words in signoff/reading.py's, which have the same keys, as
# //ic/ledare/spec:unsimulated_kinds_test checks). Each is given with its
# name in the messages that refuse an unfinished target's use, in the
# order that they name them (`unsimulated_words`).
_UNSIMULATED_WORDS = [
    ("monte_carlo", "Monte Carlo"),
    ("gradients", "gradients"),
]

UNSIMULATED = [kind for kind, _ in _UNSIMULATED_WORDS]

def unsimulated_words(unsimulated):
    """The kinds of `unsimulated`, in words: "Monte Carlo and gradients"."""
    return " and ".join([words for kind, words in _UNSIMULATED_WORDS if kind in unsimulated])

# Ledare's estimates of what a PDK doesn't publish, by their names, each in
# `ic/ledare/pdk/<pdk>_estimates.txtpb` of every PDK that has it
# (decisions/pdks_and_tools.md, "Estimates"):
# - `pdks`: the PDKs whose file has it, and only they, which the compile of
#   each file holds it to (ic/ledare/pdk/BUILD.bazel), declaring a binary
#   of each, `<pdk>_<name>.binpb`, in a library of its own,
#   `//ic/ledare/pdk:<pdk>_<name>`, which a program that reads it depends
#   on;
# - `fills`: what it fills, the field of `PdkEstimate.fills` that it sets:
#   `mismatch`, a mismatch that the PDK's models don't draw, which the copy
#   of the models takes from each instance and the spec checks' planning
#   deals, so that it and the sweep depend on it; `stress`, each finger's
#   stress from the length of its diffusion, which the PDK's models leave
#   out, which the spec checks give each finger of an extracted netlist
#   (ic/ledare/sim/stress.py), so that they and the sweep depend on it; or
#   `signoff`, a check's figures, which the check's program reads, filling
#   the catalogue (ic/ledare/pdk/check_estimates.py);
# - `answers`: of a check's figures, the field of the catalogue (`Signoff`)
#   whose answer it fills, by which `ESTIMATE_READERS` gives it to the
#   programs that read that field; "" of a model's data;
# - `figures`: the names of its figures, where it has several, each by its
#   key in its hazard's message, "core: pmos", by which a block's override
#   gives each; none where it has one, named by the estimate alone, or is a
#   rule, which states none;
# - `unit`: the unit of its figures, `% um` of a mismatch's coefficient,
#   "times the coefficients" of a stress's, a block's own scale of them, ""
#   of a rule's, which a block declines or lists what falls short of but
#   gives no figure in place of;
# - `plans`: whether the pool's planning reads it, a column of the
#   electromigration limits above the PDK's hottest, by which the planning
#   finds that a use's temperature is covered (`conditions_of`), so that
#   every program that plans or reads the pool loads it, and a block's
#   decline or override of it reaches them (`planned_estimate_arguments`),
#   as a mismatch's reaches the spec checks' planning. Its one figure, the
#   share of the hottest column that it takes, a block's own of which
#   replaces Ledare's, is at most 1: a block may loosen Ledare's estimate,
#   but not past the PDK's own figures at a cooler temperature, as a limit
#   falls with temperature.
# The estimates' test (ic/ledare/pdk/estimates_test.py) holds each file to
# them, and the loaders read them through listings that a build step
# extracts, of every estimate, of each kind and of each reader of a check's
# figures (ic/ledare/pdk/estimates.bzl), so that a program carries the
# listing of what it reads alone.
ESTIMATES = {
    # GF180MCU's contact coverage, which its DMF.4 ranks and its DFM.10
    # warns of without a figure: each source or drain's widest stretch along
    # its gate that no contact reaches, at most what a centred column of
    # contacts at CO.2a's space leaves past its end, 0.305 um
    # (proposals/done/pdk_rules.md, decision 7).
    "estimated_contact_coverage": struct(
        pdks = ["gf180mcuD"],
        fills = "signoff",
        answers = "contact_coverage",
        figures = [],
        unit = "µm",
        plans = False,
    ),
    # SKY130's electromigration limits above 90 °C, the one temperature of
    # its source: a column at 125 °C, 0.374 of the 90 °C one, by GF180MCU's
    # derating formula (proposals/done/estimates.md, decision 9), which the
    # pool's planning reads. Its one figure is that derating, which a
    # block's own figure replaces, its column then that times the 90 °C
    # one.
    # GF180MCU's stress from the length of a finger's diffusion, which its
    # models set to 0: BSIM4's form with SKY130's coefficients of the class
    # of the same role, against GF's own reference length, as each
    # extracted finger's gate source and multiplier (proposals/done/
    # diffusion_stress.md, "gf180mcuD's stress, by Ledare's estimate"). A
    # block's own figure scales the coefficients.
    "estimated_diffusion_stress": struct(
        pdks = ["gf180mcuD"],
        fills = "stress",
        answers = "",
        figures = [],
        unit = "times the coefficients",
        plans = False,
    ),
    "estimated_electromigration_at_125c": struct(
        pdks = ["sky130A"],
        fills = "signoff",
        answers = "electromigration",
        figures = [],
        unit = "times the 90 °C limits",
        plans = True,
    ),
    # GF180MCU's junctions' forward bias, which its design manual doesn't
    # give: SKY130's V_BS ranges, class for class
    # (proposals/done/estimates.md, decision 9).
    "estimated_forward_bias": struct(
        pdks = ["gf180mcuD"],
        fills = "signoff",
        answers = "voltages",
        figures = ["core: nmos", "core: pmos", "thick_oxide: nmos", "thick_oxide: pmos"],
        unit = "V",
        plans = False,
    ),
    # SKY130's |V_GB|, which its ranges don't give: each class's V_GS
    # figure, as GF180MCU's design manual holds the gate's DC maximum "to
    # any other node of the FET" and IHP's models hold VGB_MAX as VGS_MAX
    # (proposals/done/estimates.md, decision 9).
    "estimated_gate_body_voltage": struct(
        pdks = ["sky130A"],
        fills = "signoff",
        answers = "voltages",
        figures = ["core: nmos", "core: pmos", "thick_oxide: nmos", "thick_oxide: pmos"],
        unit = "V",
        plans = False,
    ),
    # The fraction of a class's most |V_DS| above which a MOSFET at its
    # least length that conducts is at a high V_DS, which GF180MCU's
    # 14.1.4.1 a names no figure of, and SKY130's, which states no such
    # guideline, the same, by GF180MCU's rule, whose source and mark of a
    # guideline it gives with the figure (proposals/done/pdk_rules.md, G21).
    "estimated_hot_carriers": struct(
        pdks = ["gf180mcuD", "sky130A"],
        fills = "signoff",
        answers = "hot_carriers",
        figures = [],
        unit = "of the most V_DS",
        plans = False,
    ),
    # The current through a channel at or above which it conducts, the
    # constant-current threshold's 100 nA a square, on both PDKs.
    "estimated_hot_carriers_current": struct(
        pdks = ["gf180mcuD", "sky130A"],
        fills = "signoff",
        answers = "hot_carriers",
        figures = [],
        unit = "nA a square",
        plans = False,
    ),
    # SKY130's licon, which its source doesn't limit: GF180MCU's COMP
    # contact, per contact, at its coolest column at or above each of
    # sky130A's, 0.28 mA at 90 °C and 0.18 mA at 125 °C
    # (proposals/done/estimates.md, decision 9). Its figure is the one at
    # the use's temperature, which a block's own figure replaces.
    "estimated_licon_electromigration": struct(
        pdks = ["sky130A"],
        fills = "signoff",
        answers = "electromigration",
        figures = [],
        unit = "mA a contact",
        plans = False,
    ),
    # SKY130's matched sizes, which it publishes no guideline of: GF180MCU's
    # MP.9, twice each class's least L and W.
    "estimated_matched_sizes": struct(
        pdks = ["sky130A"],
        fills = "signoff",
        answers = "matching",
        figures = [],
        unit = "times the least",
        plans = False,
    ),
    # The gate area of a block's MOSFETs wired as capacitors, together,
    # which GF180MCU's 5.3 item 5 asks to keep from being large, with no
    # figure: 10000 um^2 on both PDKs, from a gate oxide's defect density of
    # 0.1 a cm^2 and a yield loss of 1e-5, Ledare's
    # (proposals/done/pdk_rules.md, G19).
    "estimated_mos_capacitor_area": struct(
        pdks = ["gf180mcuD", "sky130A"],
        fills = "signoff",
        answers = "mos_capacitor_area",
        figures = [],
        unit = "um^2",
        plans = False,
    ),
    # GF180MCU's narrow poly, which its 5.3 item 4 gives no width of: twice
    # poly's least width, after its MP.9's "2 or 3X"; and SKY130's, which
    # states no such guideline, the same, of its own least, by GF180MCU's
    # rule, whose source and mark of a guideline it gives with the figure.
    "estimated_narrow_poly": struct(
        pdks = ["gf180mcuD", "sky130A"],
        fills = "signoff",
        answers = "narrow_poly",
        figures = [],
        unit = "times the least",
        plans = False,
    ),
    # The DC drop between a run's ends at or above which narrow poly's is
    # critical, which 5.3 item 4 names no figure of: 1 mV, a rule of thumb,
    # on both PDKs.
    "estimated_narrow_poly_drop": struct(
        pdks = ["gf180mcuD", "sky130A"],
        fills = "signoff",
        answers = "narrow_poly",
        figures = [],
        unit = "mV",
        plans = False,
    ),
    # SKY130's poly current limit, which SkyWater publishes none of:
    # GF180MCU's PL.10, 1 mA per um, as licon's takes GF180MCU's contact's.
    "estimated_poly_currents": struct(
        pdks = ["sky130A"],
        fills = "signoff",
        answers = "poly_currents",
        figures = [],
        unit = "mA per um",
        plans = False,
    ),
    # GF180MCU's poly resistors' voltage, which its electrical
    # specifications don't give: SKY130's res_high_po's, 5.0 V across its
    # terminals, for both of its poly resistor classes.
    "estimated_poly_resistor_voltage": struct(
        pdks = ["gf180mcuD"],
        fills = "signoff",
        answers = "voltages",
        figures = ["poly_high", "poly_p"],
        unit = "V",
        plans = False,
    ),
    "estimated_resistor_mismatch": struct(
        pdks = ["gf180mcuD"],
        fills = "mismatch",
        answers = "",
        figures = [],
        unit = "% um",
        plans = False,
    ),
    # The devices whose gates a speed-critical net drives, which SKY130
    # gives no guideline on: GF180MCU's 14.1.4.1 c's 10 (proposals/done/
    # pdk_rules.md, G12).
    "estimated_speed_critical_fanout": struct(
        pdks = ["sky130A"],
        fills = "signoff",
        answers = "speed_critical_fanout",
        figures = [],
        unit = "devices",
        plans = False,
    ),
    # SKY130's tap contacts, under NDA: GF180MCU's LU.7, more than 3 % of
    # the channels' area in each region.
    "estimated_tap_contacts": struct(
        pdks = ["sky130A"],
        fills = "signoff",
        answers = "tap_contacts",
        figures = [],
        unit = "%",
        plans = False,
    ),
    # SKY130's well bias, under NDA: GF180MCU's LU.9 and LU.10, a rule.
    "estimated_well_bias": struct(
        pdks = ["sky130A"],
        fills = "signoff",
        answers = "well_bias",
        figures = [],
        unit = "",
        plans = False,
    ),
}

# The programs that read a check's figures, each by the fields of the
# catalogue (`Signoff`) whose answers it reads, of which an estimate that
# answers one reaches it, and its test and the sign-off table: the sign-off
# checks' action (ic/ledare/signoff/main.py), the voltage check's,
# the matching check's, the poly checks', the hot carrier check's and the
# electromigration check's, which holds a layout's wires and cuts to the electromigration
# limits, those that the pool's planning reads among them (`plans`); and the
# diode bias check's, which holds a diode to the voltage check's figure of
# its junction, so that a block's decline or override of it reaches both.
ESTIMATE_READERS = {
    "diode_bias": ["voltages"],
    "electromigration": ["electromigration"],
    "hot_carriers": ["hot_carriers"],
    "matching": ["matching"],
    "narrow_poly": ["narrow_poly"],
    "poly_currents": ["poly_currents"],
    "signoff": ["well_bias", "tap_contacts", "contact_coverage", "redundant_cuts", "mos_capacitor_area", "speed_critical_fanout"],
    "voltages": ["voltages"],
}

def estimates_of(pdk, fills):
    """The names of the estimates of `pdk` that fill `fills`, in order."""
    return sorted([
        name
        for name, estimate in ESTIMATES.items()
        if pdk in estimate.pdks and estimate.fills == fills
    ])

def estimates_read_by(pdk, reader):
    """The names of `pdk`'s estimates of a check's figures that `reader` reads.

    `reader` is a key of `ESTIMATE_READERS`; the names are in order.
    """
    return sorted([
        name
        for name, estimate in ESTIMATES.items()
        if pdk in estimate.pdks and estimate.fills == "signoff" and estimate.answers in ESTIMATE_READERS[reader]
    ])

def estimates_planned(pdk):
    """The names of `pdk`'s estimates that the pool's planning reads, in order.

    Those of `ESTIMATES` whose `plans` is set: every program that plans or
    reads the electromigration check's pool loads them, as it finds by them
    whether a use's temperature is covered.
    """
    return sorted([
        name
        for name, estimate in ESTIMATES.items()
        if pdk in estimate.pdks and estimate.plans
    ])

def _reads(listed, reads):
    """Whether a reader of `reads` reads `listed`, an entry of `ESTIMATES`.

    `reads` is the kinds of a model's data, "mismatch" and "stress", or
    the fields of the catalogue that the reader reads, or None for every
    estimate.
    """
    if reads == None:
        return True
    if listed.fills in ("mismatch", "stress"):
        return listed.fills in reads
    return listed.answers in reads

def _taken_problem(estimate, processes, estimates, spec, layout):
    """What is wrong with a block's decline or override of `estimate`, or None.

    An estimate that `estimates` doesn't name, or that none of `processes`
    has, or of a model's data in a block without a spec, whose Monte Carlo
    samples would rest on it, or of a finger's stress in a block without a
    spec or a layout, as only an extracted netlist's fingers take it, or of
    a check's figures in a block without a layout, as only a layout's
    checks hold them.
    """
    listed = estimates.get(estimate)
    if not listed:
        return "is no estimate of Ledare's; those are %s (ESTIMATES in ic/ledare/listing.bzl)" % (", ".join(sorted(estimates)) or "none")
    if not [pdk for pdk in processes if pdk in listed.pdks]:
        return "is no estimate of %s: it is %s's" % (" or ".join(processes), ", ".join(listed.pdks))
    if listed.fills == "mismatch" and not spec:
        return "is a mismatch, which only a spec's Monte Carlo samples deal, but the block has no spec"
    if listed.fills == "stress" and not (spec and layout):
        return "is a finger's stress, which only a spec's simulations after layout give, but the block has no %s" % ("spec" if not spec else "layout")
    if listed.fills == "signoff" and not layout:
        return "is a check's figure, which only a layout's checks hold, but the block has no layout"
    return None

def _value_problem(estimate, listed, value):
    """What is wrong with `value`, a block's figure for `estimate`, or None.

    `listed` is the estimate's entry in `ESTIMATES`. An estimate of one
    figure takes a number in its unit, one of several a dict from the names
    of those that the block gives its own figure for to a number each, and
    a rule, which states no figure, none; a figure is of a magnitude, as a
    mismatch's coefficient or a voltage, so it is above 0, and a block that
    wants none declines the estimate. A column's that the pool's planning
    reads (`plans`), the share of the PDK's hottest column that it takes,
    is at most 1, as a hotter column holds nothing more loosely than a
    cooler one.
    """
    if not listed.unit:
        return "is a rule, which states no figure to give in its place: a block declines it, or lists what falls short of it"
    if listed.figures:
        if type(value) != "dict" or not value:
            return "has value %r, but %s has several figures, %s: give value as a dict from each that the block gives its own figure for to a number in %s" % (value, estimate, ", ".join(listed.figures), listed.unit)
        for figure, number in sorted(value.items()):
            if figure not in listed.figures:
                return "names %r, which is no figure of %s; its figures are %s" % (figure, estimate, ", ".join(listed.figures))
            if type(number) not in ("int", "float") or number <= 0:
                return "gives %s %r, not a number above 0 in %s, the estimate's unit" % (figure, number, listed.unit)
        return None
    if type(value) == "dict":
        return "names %s, but %s has one figure, named by the estimate alone: give value as a number in %s" % (", ".join(sorted(value)) or "no figure", estimate, listed.unit)
    if type(value) not in ("int", "float") or value <= 0:
        return "has value %r, not a number above 0 in %s, the estimate's unit; a block that wants none declines the estimate" % (value, listed.unit)
    if getattr(listed, "plans", False) and value > 1:
        return "has value %r, above 1 in %s: a column above the PDK's hottest holds no wire or cut more loosely than the hottest, as a limit falls with temperature" % (value, listed.unit)
    return None

def estimate_problems(name, processes, declined_estimates, estimate_overrides, spec = True, layout = True, estimates = ESTIMATES):
    """What is wrong with what `name` takes of Ledare's estimates.

    `declined_estimates` is a dict from an estimate that the block declines
    to why, the same on every PDK that has it, and `estimate_overrides` a
    dict from each of its PDKs to a dict from an estimate to the block's
    figure in its place, `value` in the estimate's unit, and `why`. Each
    names an estimate of `estimates` that one of the block's PDKs has, an
    override the PDK's own, and one of a model's data only in a block with
    a spec; each has a reason, which mustn't be blank or break a line, as
    it is a line of its tests' arguments; an override's value is a number
    above 0, as the estimate's one figure is; and no estimate is both
    declined and overridden. That something in the block rests on what it
    declines or overrides, and that an override isn't the estimate's own
    figure, which `estimates` doesn't hold, only the reports can tell: the
    spec test refuses either (ic/ledare/spec/reading.py, `problems`).

    Args:
      name: The block's or the variant's name.
      processes: Its processes.
      declined_estimates: Its `declined_estimates`.
      estimate_overrides: Its `estimate_overrides`.
      spec: Whether it has a spec.
      layout: Whether it has a layout.
      estimates: The estimates that it may take, `ESTIMATES`, which a test
        of this replaces with its own.

    Returns:
      A list of problems, each naming the attribute, the target and where;
      empty for none.
    """
    if type(declined_estimates) != "dict":
        return ["declined_estimates: %s's is a %s, not a dict from an estimate of Ledare's to why the block declines it" % (name, type(declined_estimates))]
    if type(estimate_overrides) != "dict":
        return ["estimate_overrides: %s's is a %s, not a dict from a PDK to its estimates' figures" % (name, type(estimate_overrides))]
    problems = []
    for estimate, why in sorted(declined_estimates.items()):
        problem = _taken_problem(estimate, processes, estimates, spec, layout)
        if not problem:
            problem = _reason_problem(why)
            problem = "has a why that " + problem if problem else None
        if problem:
            problems.append("declined_estimates: %s's %s %s" % (name, estimate, problem))
    for pdk, overrides in sorted(estimate_overrides.items()):
        where = "estimate_overrides: %s on %s" % (name, pdk)
        if pdk not in processes:
            problems.append("%s: it has no parameters on %s, only on %s" % (where, pdk, ", ".join(processes)))
            continue
        if type(overrides) != "dict" or not overrides:
            problems.append("%s is %r, not a dict from each estimate that the block gives its own figure for to the figure and why" % (where, overrides))
            continue
        for estimate, entry in sorted(overrides.items()):
            problem = _taken_problem(estimate, [pdk], estimates, spec, layout)
            if problem:
                pass
            elif estimate in declined_estimates:
                problem = "is declined too: a block declines an estimate or gives its own figure in its place, not both"
            elif not estimates[estimate].unit:
                problem = "is a rule, which states no figure to give in its place: a block declines it, or lists what falls short of it"
            elif type(entry) != "dict":
                problem = "is a %s, not a dict of value and why" % type(entry)
            else:
                stray = sorted([key for key in entry if key not in ("value", "why")])
                if stray:
                    problem = "has %s, which no override takes: an override is value and why" % ", ".join(stray)
                elif "value" not in entry:
                    problem = "has no value, the block's figure in place of the estimate's"
                elif "why" not in entry:
                    problem = "has no why"
                else:
                    problem = _reason_problem(entry["why"])
                    problem = "has a why that " + problem if problem else _value_problem(estimate, estimates[estimate], entry["value"])
            if problem:
                problems.append("%s: %s %s" % (where, estimate, problem))
    return problems

def check_estimates(name, processes, declined_estimates, estimate_overrides, spec = True, layout = True):
    """Fails, naming each problem, unless `name`'s estimates are well formed.

    What it takes of Ledare's estimates: `ledare_block` and
    `ledare_variant` call it when their BUILD file loads
    (`estimate_problems`).
    """
    problems = estimate_problems(name, processes, declined_estimates, estimate_overrides, spec = spec, layout = layout)
    if problems:
        fail("\n".join(problems))

def _value(value):
    """`value`, a number, as an argument writes it: "2.5", "3"."""
    return "%s" % value

def estimate_arguments(declined_estimates, estimate_overrides, pdk, fills, estimates = ESTIMATES):
    """An action's arguments of what the block takes of `pdk`'s estimates.

    Of the estimates that fill `fills`: `--declined-estimate=<estimate>`
    for each that it declines and `--estimate-override=<estimate>|<value>`
    for each that it gives its own figure for there, in the order of their
    names. They change what the action computes, as the spec checks'
    planning deals a mismatch by them, so they reach it without their
    reasons, which reach the tests and tables alone
    (`estimate_reason_arguments`), so that an edit of a reason reruns no
    action; and only where the block takes one, so that no other block's
    command line changes.

    Args:
      declined_estimates: A LedareBlockInfo's `declined_estimates`.
      estimate_overrides: A LedareBlockInfo's `estimate_overrides`.
      pdk: The process.
      fills: What the estimates fill that the action reads,
        `PdkEstimate.fills`: `mismatch` for the spec checks'.
      estimates: `ESTIMATES`, which a test of this replaces with its own.

    Returns:
      A list of arguments, which ic/ledare/spec/runner.py reads.
    """
    read = [
        estimate
        for estimate, listed in estimates.items()
        if pdk in listed.pdks and listed.fills == fills
    ]
    overrides = estimate_overrides.get(pdk, {})
    return ["--declined-estimate=" + estimate for estimate in sorted(declined_estimates) if estimate in read] + [
        "--estimate-override=%s|%s" % (estimate, _value(entry["value"]))
        for estimate, entry in sorted(overrides.items())
        if estimate in read
    ]

def planned_estimate_arguments(declined_estimates, estimate_overrides, pdk, estimates = ESTIMATES):
    """An action's arguments of what the block takes of `pdk`'s planned estimates.

    Of the estimates that the pool's planning reads (`plans`), as
    `estimate_arguments` writes those of a kind: `--declined-estimate` for
    each that the block declines and `--estimate-override` for each that it
    gives its own figure for, without their reasons, which the planning and
    the actions of the checks that read the pool take, as they change which
    temperatures the limits cover and what the electromigration check holds
    a layout to; and only where the block takes one, so that no other
    block's command line changes.

    Args:
      declined_estimates: A LedareBlockInfo's `declined_estimates`.
      estimate_overrides: A LedareBlockInfo's `estimate_overrides`.
      pdk: The process.
      estimates: `ESTIMATES`, which a test of this replaces with its own.

    Returns:
      A list of arguments, which the pool's programs read.
    """
    read = [
        estimate
        for estimate, listed in estimates.items()
        if pdk in listed.pdks and getattr(listed, "plans", False)
    ]
    overrides = estimate_overrides.get(pdk, {})
    return ["--declined-estimate=" + estimate for estimate in sorted(declined_estimates) if estimate in read] + [
        "--estimate-override=%s|%s" % (estimate, _value(entry["value"]))
        for estimate, entry in sorted(overrides.items())
        if estimate in read
    ]

def sweep_estimate_arguments(declined_estimates, estimate_overrides, pdks, estimates = ESTIMATES):
    """A sweep's arguments of what the block takes of Ledare's estimates.

    What each of `pdks`' spec checks get (`estimate_arguments`, of a
    mismatch, which a sweep's variants deal), and its pool's actions
    (`planned_estimate_arguments`, of what the pool's planning reads), each
    after its process: `--declined-estimate=<pdk>|<estimate>` and
    `--estimate-override=<pdk>|<estimate>|<value>`, so that a sweep on a
    process takes what the block's actions there take, and nothing that
    none of them reads, as an estimate of a check's figure alone.

    Args:
      declined_estimates: A LedareBlockInfo's `declined_estimates`.
      estimate_overrides: A LedareBlockInfo's `estimate_overrides`.
      pdks: The block's processes.
      estimates: `ESTIMATES`, which a test of this replaces with its own.

    Returns:
      A list of arguments, which ic/ledare/sweep/sweep.py reads.
    """
    return [
        argument.replace("=", "=%s|" % pdk, 1)
        for pdk in pdks
        for argument in estimate_arguments(declined_estimates, estimate_overrides, pdk, "mismatch", estimates = estimates) +
                        estimate_arguments(declined_estimates, estimate_overrides, pdk, "stress", estimates = estimates) +
                        planned_estimate_arguments(declined_estimates, estimate_overrides, pdk, estimates = estimates)
    ]

def estimate_reason_arguments(declined_estimates, estimate_overrides, pdks, reads = None, estimates = ESTIMATES):
    """A test's or a table's arguments of what the block takes, with why.

    Of Ledare's estimates on `pdks` that the test or the table reads:
    `--declined-estimate=<estimate>|<why>` for each that it declines that
    one of `pdks` has, and `--estimate-override=<pdk>|<estimate>|<why>` for
    each that it gives its own figure for on one of them, whose value the
    reports give of a mismatch, and `estimate_figure_arguments` of a check's
    figures.

    Args:
      declined_estimates: A LedareBlockInfo's `declined_estimates`.
      estimate_overrides: A LedareBlockInfo's `estimate_overrides`.
      pdks: The processes whose reports the test or the table reads.
      reads: What the test reads: "mismatch" and "stress", of a spec's, or
        the fields of the catalogue whose answers its check reads
        (`ESTIMATE_READERS`);
        None, of the sign-off table, every estimate.
      estimates: `ESTIMATES`, which a test of this replaces with its own.

    Returns:
      A list of arguments, which ic/ledare/listing.py's `declined` and
      `overridden` read.
    """
    return [
        "--declined-estimate=%s|%s" % (estimate, why)
        for estimate, why in sorted(declined_estimates.items())
        if [pdk for pdk in pdks if pdk in estimates[estimate].pdks] and _reads(estimates[estimate], reads)
    ] + [
        "--estimate-override=%s|%s|%s" % (pdk, estimate, entry["why"])
        for pdk in pdks
        for estimate, entry in sorted(estimate_overrides.get(pdk, {}).items())
        if _reads(estimates[estimate], reads)
    ]

def estimate_figure_arguments(estimate_overrides, pdks, reads = None, estimates = ESTIMATES):
    """A test's or a table's arguments of the block's own figures of a check.

    Of Ledare's estimates of a check's figures on `pdks` that the test or
    the table reads (`reads`, as `estimate_reason_arguments` takes it):
    `--estimate-figure=<pdk>|<estimate>|<figure>|<value>` for each figure
    that the block gives in place of the estimate's, `<figure>` its name,
    "core: pmos", or empty where the estimate has one figure. They reach
    the tests and tables alone, never the check's action, which measured
    against the estimate (decisions/verification.md, "A check's action
    measures, and its test judges by what the block lists"); a mismatch's
    value reaches its planning (`estimate_arguments`), whose reports give
    it.

    Args:
      estimate_overrides: A LedareBlockInfo's `estimate_overrides`.
      pdks: The processes whose reports the test or the table reads.
      reads: What the test reads, as `estimate_reason_arguments` takes it.
      estimates: `ESTIMATES`, which a test of this replaces with its own.

    Returns:
      A list of arguments, which ic/ledare/listing.py's `figures` reads.
    """
    found = []
    for pdk in pdks:
        for estimate, entry in sorted(estimate_overrides.get(pdk, {}).items()):
            listed = estimates[estimate]
            if listed.fills != "signoff" or not _reads(listed, reads):
                continue
            value = entry["value"]
            given = sorted(value.items()) if type(value) == "dict" else [("", value)]
            found += [
                "--estimate-figure=%s|%s|%s|%s" % (pdk, estimate, figure, _value(number))
                for figure, number in given
            ]
    return found

def _transient_figure_problem(entry):
    """What is wrong with `entry`, a block's own figure for a class's transients, or None."""
    if type(entry) != "dict":
        return "is a %s, not a dict of peak, duty and why" % type(entry)
    stray = sorted([key for key in entry if key not in ("peak", "duty", "why")])
    if stray:
        return "has %s, which no figure takes: a figure is peak, duty and why" % ", ".join(stray)
    for key in ("peak", "duty", "why"):
        if key not in entry:
            return "has no %s" % key
    peak = entry["peak"]
    if type(peak) not in ("int", "float") or peak <= 1:
        return "has peak %r, not a number above 1, the most that a value may be as a ratio to the figure that holds it at DC" % (peak,)
    duty = entry["duty"]
    if type(duty) not in ("int", "float") or duty <= 0 or duty >= 1:
        return "has duty %r, not a fraction above 0 and below 1, the most of a period that a value may stay past the figure that holds it at DC" % (duty,)
    problem = _reason_problem(entry["why"])
    return "has a why that " + problem if problem else None

def transient_figure_problems(name, processes, transient_figures, layout = True):
    """What is wrong with `name`'s own figures for its devices' transients.

    `transient_figures` is a dict from each of the block's PDKs to a dict
    from a device class to the block's own figure for its transients, in
    place of the voltage figures that hold them at DC: `peak`, a ratio to
    that figure above 1, `duty`, a fraction of a period above 0 and below 1,
    and `why`, which mustn't be blank or break a line, as each is a line of
    the voltage test's arguments (decisions/verification.md, "A block may
    hold its devices' transients to a figure of its own, ..."). It is no
    check's listing: it states the figure that holds the items, and accepts
    no shortfall. Only of a block with a layout, as only its layout's
    voltage check holds a figure; and a class's name has no `|`. An item
    whose figure the block gives its own in place of Ledare's estimate of
    (`estimate_overrides`) the figure doesn't hold, which the voltage test
    tells, as the action measured its time past the estimate's figure
    (signoff/voltages/voltages_reading.py's `own_figures`); that a figure
    holds an item,
    which the test refuses where none meets it, only the report can tell.

    Args:
      name: The block's or the variant's name.
      processes: Its processes.
      transient_figures: Its `transient_figures`.
      layout: Whether it has a layout.

    Returns:
      A list of problems, each naming the attribute, the target and where;
      empty for none.
    """
    if type(transient_figures) != "dict":
        return ["transient_figures: %s's is a %s, not a dict from a PDK to its device classes' figures" % (name, type(transient_figures))]
    if transient_figures and not layout:
        return ["transient_figures: %s has no layout, whose voltage check alone holds a transient's figure" % name]
    problems = []
    for pdk, figures in sorted(transient_figures.items()):
        where = "transient_figures: %s on %s" % (name, pdk)
        if pdk not in processes:
            problems.append("%s: it has no parameters on %s, only on %s" % (where, pdk, ", ".join(processes)))
            continue
        if type(figures) != "dict" or not figures:
            problems.append("%s is %r, not a dict from each device class that the block gives its own figure for to the figure" % (where, figures))
            continue
        for device_class, entry in sorted(figures.items()):
            if type(device_class) != "string" or not device_class or "|" in device_class or _line_break(device_class):
                problem = "isn't a device class's name, without a | or a line break"
            else:
                problem = _transient_figure_problem(entry)
            if problem:
                problems.append("%s: %r %s" % (where, device_class, problem))
    return problems

def check_transient_figures(name, processes, transient_figures, layout = True):
    """Fails, naming each problem, unless `name`'s transient figures are well formed.

    `ledare_block` and `ledare_variant` call it when their BUILD file loads
    (`transient_figure_problems`).
    """
    problems = transient_figure_problems(name, processes, transient_figures, layout = layout)
    if problems:
        fail("\n".join(problems))

def transient_figure_arguments(transient_figures, pdks):
    """A test's or a table's arguments of the block's own figures for its transients.

    `--transient-figure=<pdk>|<class>|<peak>|<duty>|<why>` for each class on
    each of `pdks` that the block gives its own figure for, in the order of
    the classes' names, which ic/ledare/listing.py's `transient_figures`
    reads. They reach the voltage test and the sign-off table alone, never
    the check's action, which measures each finding's peak and time past
    the figure that holds it at DC whatever the block gives
    (decisions/verification.md, "A check's action measures, and its test
    judges by what the block lists").

    Args:
      transient_figures: A LedareBlockInfo's `transient_figures`.
      pdks: The processes whose reports the test or the table reads.

    Returns:
      A list of arguments.
    """
    return [
        "--transient-figure=%s|%s|%s|%s|%s" % (pdk, device_class, _value(entry["peak"]), _value(entry["duty"]), entry["why"])
        for pdk in pdks
        for device_class, entry in sorted(transient_figures.get(pdk, {}).items())
    ]

def _reason_problem(why):
    """What is wrong with `why`, a reason, or None."""
    if type(why) != "string":
        return "isn't a string"
    if not why.strip():
        return "is blank"
    line_break = _line_break(why)
    if line_break:
        return "has %s, which would end its line of its test's arguments" % line_break
    return None

# The checks of a rule whose entries pin as `at_most` the exact count of
# what their item names, by what that is: the redundant cuts' stated single
# cuts, and the U-shaped diffusion's Us, so that one more fails the entry.
_COUNTED = {
    "redundant_cuts": "stated single cuts",
    "u_shaped_diffusion": "Us",
}

def _entry_problem(check, rules, entry):
    """What is wrong with `entry`, an item's entry of `check`, or None."""
    if type(entry) != "dict":
        return "is a %s, not a dict of why%s" % (type(entry), ", and at_most" if rules.figure else "")
    stray = sorted([key for key in entry if key not in ("at_most", "why")])
    if stray:
        return "has %s, which no entry takes: an entry is why, and at_most where its check holds a PDK's figure" % ", ".join(stray)
    if "why" not in entry:
        return "has no why"
    problem = _reason_problem(entry["why"])
    if problem:
        return "has a why that %s" % problem
    if rules.figure:
        if "at_most" not in entry:
            return "has no at_most, the worst ratio to the PDK's figure that it accepts, which %s holds" % check
        at_most = entry["at_most"]
        if type(at_most) not in ("int", "float") or at_most <= 1:
            return "has at_most %r, not a number above 1, the worst ratio to the PDK's figure that it accepts" % (at_most,)
    elif check in _COUNTED:
        if type(entry.get("at_most")) != "int" or entry["at_most"] < 1:
            return "needs at_most as the positive exact count of its %s" % _COUNTED[check]
    elif "at_most" in entry:
        return "has at_most, but %s holds no PDK's figure, only rules" % check
    return None

def _item_problem(rules, item):
    """What is wrong with `item`, a shortfall of a check of `rules`, or None."""
    if type(item) != "string":
        return "isn't a string"
    if "|" in item:
        return "has a |, which separates an entry's fields in its test's arguments"
    line_break = _line_break(item)
    if line_break:
        return "has %s, which would end its line of its test's arguments" % line_break
    return rules.item(item)

def listing_problems(name, processes, layout, known_violations, unchecked, checks = CHECKS, spec = True):
    """What is wrong with what a block or a variant, `name`, lists.

    Each check in either attribute is one of `CHECKS`; a check of a layout
    only of a block with one, and of the spec's reports only of a block
    with a spec; `known_violations` by the block's processes,
    each listing a check with items, each item in its check's form, without
    a `|` (which separates an entry's fields in its test's arguments) or a
    line break, and each entry with why, and with `at_most` exactly where
    its check holds a PDK's figure; `unchecked` only of a check that a
    target may opt out of, with why; no reason with a line break, as each
    is a line of its test's arguments; and no check in both, as one that
    has nothing to read measures no shortfall.

    Args:
      name: The block's or the variant's name.
      processes: Its processes.
      layout: Whether it has a layout.
      known_violations: Its `known_violations`.
      unchecked: Its `unchecked`.
      checks: The checks that it may list, `CHECKS`, which a test of this
        replaces with its own.
      spec: Whether it has a spec. A variant's block has one, or the
        variant fails to build.

    Returns:
      A list of problems, each naming the attribute, the target and where;
      empty for none.
    """
    names = ", ".join(sorted(checks))
    if type(known_violations) != "dict":
        return ["known_violations: %s's is a %s, not a dict from a PDK to its checks" % (name, type(known_violations))]
    if type(unchecked) != "dict":
        return ["unchecked: %s's is a %s, not a dict from a check to why it has nothing to read" % (name, type(unchecked))]
    problems = []
    for check, why in unchecked.items():
        where = "unchecked: %s's %s" % (name, check)
        rules = checks.get(check)
        problem = None
        if not rules:
            problem = "is no check that Ledare's blocks list; those are %s" % names
        elif not rules.opt_out:
            problem = "can't be unchecked: the check always has something to read in a block"
        elif rules.layout and not layout:
            problem = "can't be unchecked: %s has no layout, which the check would read" % name
        else:
            problem = _reason_problem(why)
            if problem:
                problem = "has a why that " + problem
        if problem:
            problems.append("%s %s" % (where, problem))
    for pdk, listed in known_violations.items():
        where = "known_violations: %s on %s" % (name, pdk)
        if pdk not in processes:
            problems.append("%s: it has no parameters on %s, only on %s" % (where, pdk, ", ".join(processes)))
            continue
        if type(listed) != "dict" or not listed:
            problems.append("%s is %r, not a dict from each check that falls short to its items" % (where, listed))
            continue
        for check, items in listed.items():
            rules = checks.get(check)
            if not rules:
                problems.append("%s: %s is no check that Ledare's blocks list; those are %s" % (where, check, names))
                continue
            if rules.layout and not layout:
                problems.append("%s: %s has no layout, which %s would read" % (where, name, check))
                continue
            if rules.spec and not spec:
                problems.append("%s: %s has no spec, whose reports %s would read" % (where, name, check))
                continue
            if check in unchecked:
                problems.append("%s: unchecked says that %s has nothing to read, so it finds no shortfall" % (where, check))
                continue
            if type(items) != "dict" or not items:
                problems.append("%s: the %s items are %r, not a dict from each item that falls short to its entry" % (where, check, items))
                continue
            for item, entry in items.items():
                problem = _item_problem(rules, item) or _entry_problem(check, rules, entry)
                if problem:
                    problems.append("%s: the %s item %r %s" % (where, check, item, problem))
    return problems

def check_listing(name, processes, layout, known_violations, unchecked, spec = True):
    """Fails, naming each problem, unless what `name` lists is well formed.

    `ledare_block` and `ledare_variant` call it when their BUILD file
    loads (`listing_problems`).
    """
    problems = listing_problems(name, processes, layout, known_violations, unchecked, spec = spec)
    if problems:
        fail("\n".join(problems))

def unsimulated_problems(name, unsimulated, spec = True):
    """What is wrong with `name`'s `unsimulated`, what its checks leave out.

    It is a dict from a key of `UNSIMULATED` to why the target leaves them
    out, which mustn't be blank or break a line, as it is a line of the
    arguments of the tables that say so; only of a target with a spec,
    whose checks would leave them out. That the spec has a test of each
    kind that it names, so that a kind can't outlive its tests, only the
    spec checks' program can tell: it fails to plan where one has none
    (ic/ledare/spec/runner.py).

    Args:
      name: The block's or the variant's name.
      unsimulated: Its `unsimulated`.
      spec: Whether it has a spec. A variant's block has one, or the
        variant fails to build.

    Returns:
      A list of problems, each naming the attribute, the target and where;
      empty for none.
    """
    if type(unsimulated) != "dict":
        return ["unsimulated: %s's is a %s, not a dict from a kind of simulation to why its spec checks leave it out" % (name, type(unsimulated))]
    if unsimulated and not spec:
        return ["unsimulated: %s has no spec, whose checks would leave out %s" % (name, ", ".join(sorted(unsimulated)))]
    problems = []
    for kind, why in sorted(unsimulated.items()):
        where = "unsimulated: %s's %s" % (name, kind)
        if kind not in UNSIMULATED:
            problems.append("%s is no simulation that a spec check leaves out; those are %s" % (where, ", ".join(sorted(UNSIMULATED))))
            continue
        problem = _reason_problem(why)
        if problem:
            problems.append("%s has a why that %s" % (where, problem))
    return problems

def check_unsimulated(name, unsimulated, spec = True):
    """Fails, naming each problem, unless `name`'s `unsimulated` is well formed.

    `ledare_block` and `ledare_variant` call it when their BUILD file
    loads (`unsimulated_problems`).
    """
    problems = unsimulated_problems(name, unsimulated, spec = spec)
    if problems:
        fail("\n".join(problems))

def unsimulated_arguments(unsimulated):
    """A table's `--unsimulated` arguments: what the spec checks leave out.

    Each is `--unsimulated=<kind>|<why>`, by kind, for the sign-off and
    qualification tables, which say what the target leaves out and why;
    the spec checks' actions get the kinds alone (`block_arguments` in
    ic/ledare/spec/simulation.bzl), so that an edit of a reason reruns no
    action.

    Args:
      unsimulated: A LedareBlockInfo's `unsimulated`, or a dict like it.

    Returns:
      A list of arguments.
    """
    return ["--unsimulated=%s|%s" % (kind, why) for kind, why in sorted(unsimulated.items())]

def unfinished(known_violations, checks = CHECKS):
    """What a target lists that marks it unfinished, by process.

    A listed shortfall of a check whose `unfinished` is set, of `drc`, of a
    hazard that a deck answers, of `tap_distance`, or of `postlayout`, is
    one that a foundry or the block's use rejects (proposals/done/signoff.md,
    "A listing either accepts a trade-off or marks the block unfinished"): so
    that no parent and no chip uses the block, its `name` and its
    `name_<pdk>_gds` there fail to build, printing these.

    Args:
      known_violations: The target's `known_violations`, well formed
        (`check_listing`).
      checks: As `listing_problems`'.

    Returns:
      A dict from each process where the target lists such a shortfall to
      its entries, each "<check>'s <item> (<why>)", by check, then item.
    """
    found = {}
    for pdk, listed in known_violations.items():
        entries = [
            "%s's %s (%s)" % (check, item, entry["why"])
            for check, items in sorted(listed.items())
            if checks[check].unfinished
            for item, entry in sorted(items.items())
        ]
        if entries:
            found[pdk] = entries
    return found

def _entries(known_violations, pdk, checks):
    """`checks`' entries on `pdk`, each `<check>|<item>|<at_most>|<why>`."""
    lines = []
    for check in checks:
        listed = known_violations.get(pdk, {}).get(check, {})
        lines += ["%s|%s|%s|%s" % (check, item, entry.get("at_most", ""), entry["why"]) for item, entry in sorted(listed.items())]
    return lines

def known_arguments(known_violations, pdk, checks):
    """A test's `--known` arguments: the entries of `checks` on `pdk`.

    Each is `--known=<check>|<item>|<at_most>|<why>`, `at_most` empty
    where the check holds no figure, by check in the order of `checks`,
    then by item.

    Args:
      known_violations: A LedareBlockInfo's `known_violations`.
      pdk: The process.
      checks: The keys of the checks whose entries the test reads.

    Returns:
      A list of arguments, which ic/ledare/listing.py's `known` reads.
    """
    return ["--known=" + line for line in _entries(known_violations, pdk, checks)]

def known_child_arguments(children, pdk, checks):
    """A parent's test's `--known-child` arguments: its children's entries.

    Each is `--known-child=<target>|<check>|<item>|<at_most>|<why>`, the
    child's own entry of `checks` on `pdk`, by the child's field, then as
    `known_arguments` orders them; a child that two fields place gives
    its entries once.

    Args:
      children: A LedareBlockInfo's `children`.
      pdk: The process.
      checks: The keys of the checks whose entries the test reads.

    Returns:
      A list of arguments, which ic/ledare/listing.py's `known_children`
      reads.
    """
    lines = {
        "--known-child=%s|%s" % (child.block, line): None
        for _, child in sorted(children.items())
        for line in _entries(child.known_violations, pdk, checks)
    }
    return list(lines)

def unchecked_arguments(unchecked, checks):
    """A test's `--unchecked` arguments: why `checks` have nothing to read.

    Each is `--unchecked=<check>|<why>`, for each of `checks` that
    `unchecked` names, in the order of `checks`.

    Args:
      unchecked: A LedareBlockInfo's `unchecked`, or a dict like it.
      checks: The keys of the checks whose opt-outs the test reads.

    Returns:
      A list of arguments, which ic/ledare/listing.py's `unchecked` reads.
    """
    return ["--unchecked=%s|%s" % (check, unchecked[check]) for check in checks if check in unchecked]
