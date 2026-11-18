"""Unit tests of listing.bzl: what loading a BUILD file fails on, of what a
block lists, and the lines that a check's test reads."""

load("@bazel_skylib//lib:unittest.bzl", "asserts", "unittest")
load(":listing.bzl", "CHECKS", "ESTIMATES", "estimate_arguments", "estimate_figure_arguments", "estimate_problems", "estimate_reason_arguments", "is_guideline_item", "known_arguments", "known_child_arguments", "listing_problems", "planned_estimate_arguments", "sweep_estimate_arguments", "transient_figure_arguments", "transient_figure_problems", "unchecked_arguments", "unfinished", "unsimulated_arguments", "unsimulated_problems")
load(":users.bzl", "USERS")

visibility(USERS)

_WHY = "a test of the listing"

def _problems(known_violations = {}, unchecked = {}, layout = True, checks = CHECKS, spec = True):
    return listing_problems("t", ["gf180mcuD", "sky130A"], layout, known_violations, unchecked, checks, spec = spec)

def _one(env, problems, *parts):
    """Asserts that `problems` is one, holding each of `parts`."""
    asserts.equals(env, 1, len(problems), "%r is one problem" % (problems,))
    for part in parts:
        asserts.true(env, part in problems[0], "%r says %r" % (problems, part))

def _well_formed_impl(ctx):
    env = unittest.begin(ctx)
    asserts.equals(env, [], _problems())
    asserts.equals(env, [], _problems(
        known_violations = {"gf180mcuD": {"electromigration": {
            "X1/mid: via1": {"at_most": 2, "why": _WHY},
            "vdd: m3": {"at_most": 1.3, "why": _WHY},
        }}},
    ))
    asserts.equals(env, [], _problems(unchecked = {"electromigration": _WHY}))

    # The matched groups' checks: a group by its members in any order, a
    # placed block's after its instance's path, and a parasitic as the
    # symmetry test's report names it.
    asserts.equals(env, [], _problems(
        known_violations = {"sky130A": {
            "drops": {"M10/M9": {"why": _WHY}},
            "matching": {
                "M2/M1: same diffusion lengths": {"why": _WHY},
                "X1/X3:M1/M2: no unrelated conductors": {"why": _WHY},
            },
            "symmetry": {
                "M1/M2: same coupling": {"why": _WHY},
                "capacitance between M1.d and vss": {"why": _WHY},
                "resistance on vss between M1.s and the pin (2 paths)": {"why": _WHY},
            },
        }},
        unchecked = {"electromigration": _WHY},
    ))
    asserts.equals(env, [], _problems(unchecked = {"drops": _WHY}))

    # The checks that mark a block unfinished: DRC's rules and a hazard's
    # that a deck answers, by name or by Magic's description, and the
    # spec's expectations after layout.
    asserts.equals(env, [], _problems(known_violations = {
        "gf180mcuD": {
            "antenna": {"ANT.16_i_ANT.2": {"why": _WHY}},
            "drc": {"M1.1": {"why": _WHY}},
            "postlayout": {"delay: energy": {"why": _WHY}},
        },
        "sky130A": {
            "antenna": {"Antenna violation detected at plane metal1": {"why": _WHY}},
            "drc": {"Metal1 width < 0.14um (met1.1)": {"why": _WHY}},
            "postlayout": {"offset: offset_3sigma": {"why": _WHY}, "slewing: slew rate: rising": {"why": _WHY}},
        },
    }))
    return unittest.end(env)

_well_formed_test = unittest.make(_well_formed_impl)

def _checks_impl(ctx):
    """A check that blocks don't list fails, naming those that they do."""
    env = unittest.begin(ctx)
    _one(env, _problems(known_violations = {"sky130A": {"mismatches": {"M1/M2: dummies": {"why": _WHY}}}}), "known_violations: t on sky130A: mismatches is no check", "those are antenna, butted_taps, contact_coverage, device_sizes, diode_bias, drc, drops, electromigration, guard_rings, high_voltage_wells, hot_carriers, matched_cuts, matching, mos_capacitor_area, narrow_poly, poly_currents, postlayout, preferred_resistor_currents, redundant_cuts, resistor_currents, routing_over_resistors, source_tap_distance, speed_critical_fanout, symmetry, tap_contacts, tap_distance, u_shaped_diffusion, voltages, well_bias")
    _one(env, _problems(unchecked = {"lvs": _WHY}), "unchecked: t's lvs is no check")
    _one(env, _problems(unchecked = {"sky130A": {"electromigration": _WHY}}), "unchecked: t's sky130A is no check")

    # The checks that always have something to read in a block.
    _one(env, _problems(unchecked = {"matching": _WHY}), "unchecked: t's matching can't be unchecked")
    _one(env, _problems(unchecked = {"symmetry": _WHY}), "unchecked: t's symmetry can't be unchecked")
    for check in ("antenna", "drc", "postlayout"):
        _one(env, _problems(unchecked = {check: _WHY}), "unchecked: t's %s can't be unchecked" % check)

    # A hazard that no deck answers, whose check isn't built, isn't one.
    _one(env, _problems(known_violations = {"sky130A": {"aging": {"vdd: via1": {"why": _WHY}}}}), "aging is no check")

    # The tap contacts' item is a region, the contact coverage's a net and a
    # layer, each with the worst ratio to the figure that it accepts.
    _one(env, _problems(known_violations = {"gf180mcuD": {"tap_contacts": {"M1": {"at_most": 1.2, "why": _WHY}}}}), "the tap_contacts item \"M1\" isn't a region as the check names it")
    _one(env, _problems(known_violations = {"gf180mcuD": {"tap_contacts": {"n-well of X1.M1": {"at_most": 1.2, "why": _WHY}}}}), "isn't a region as the check names it")
    _one(env, _problems(known_violations = {"sky130A": {"contact_coverage": {"vdd": {"at_most": 1.2, "why": _WHY}}}}), "isn't a net and a layer")
    for check, item in (("tap_contacts", "substrate"), ("tap_contacts", "n-well of X1:M7"), ("contact_coverage", "vdd: diff")):
        asserts.equals(env, [], _problems(known_violations = {"sky130A": {check: {item: {"at_most": 1.2, "why": _WHY}}}}))

    # The MOS capacitors' one item, with the worst ratio to the figure that
    # it accepts.
    _one(env, _problems(known_violations = {"gf180mcuD": {"mos_capacitor_area": {"M1": {"at_most": 1.2, "why": _WHY}}}}), "the mos_capacitor_area item \"M1\" isn't the item as the check names it")
    _one(env, _problems(known_violations = {"gf180mcuD": {"mos_capacitor_area": {"MOS capacitors": {"why": _WHY}}}}), "has no at_most")
    asserts.equals(env, [], _problems(known_violations = {"gf180mcuD": {"mos_capacitor_area": {"MOS capacitors": {"at_most": 1.2, "why": _WHY}}}}))

    # The speed-critical fanout's item is a stated net, a placed block's by
    # its path, with the worst ratio to the figure that it accepts.
    _one(env, _problems(known_violations = {"gf180mcuD": {"speed_critical_fanout": {"X1:clk": {"at_most": 1.2, "why": _WHY}}}}), "the speed_critical_fanout item \"X1:clk\" isn't a net as the check names it")
    _one(env, _problems(known_violations = {"gf180mcuD": {"speed_critical_fanout": {"clk": {"why": _WHY}}}}), "has no at_most")
    for item in ("clk", "X1/clk"):
        asserts.equals(env, [], _problems(known_violations = {"gf180mcuD": {"speed_critical_fanout": {item: {"at_most": 1.2, "why": _WHY}}}}))

    # The routing over resistors' item is a resistor, by its path.
    _one(env, _problems(known_violations = {"sky130A": {"routing_over_resistors": {"XX1.R1": {"why": _WHY}}}}), "isn't a device as the check names it")
    asserts.equals(env, [], _problems(known_violations = {"sky130A": {"routing_over_resistors": {"X1:R1": {"why": _WHY}}}}))

    # The redundant cuts' item is a net and a cut layer, pinned by count.
    _one(env, _problems(known_violations = {"sky130A": {"redundant_cuts": {"vdd": {"why": _WHY}}}}), "isn't a net and a layer")
    _one(env, _problems(known_violations = {"sky130A": {"redundant_cuts": {"vdd: mcon": {"why": _WHY}}}}), "needs at_most")
    asserts.equals(env, [], _problems(known_violations = {"sky130A": {"redundant_cuts": {"vdd: mcon": {"at_most": 2, "why": _WHY}}}}))

    # The U-shaped diffusion's item is the devices on a U's floor, in order
    # of their names, pinned by the count of its Us.
    _one(env, _problems(known_violations = {"gf180mcuD": {"u_shaped_diffusion": {"M7/MD7": {"why": _WHY}}}}), "needs at_most as the positive exact count of its Us")
    _one(env, _problems(known_violations = {"gf180mcuD": {"u_shaped_diffusion": {"MD7/M7": {"at_most": 1, "why": _WHY}}}}), "in order of their names")
    asserts.equals(env, [], _problems(known_violations = {"gf180mcuD": {"u_shaped_diffusion": {"M7/MD7": {"at_most": 2, "why": _WHY}}}}))

    # The matched cuts' item is a device and a cut layer, with at_most.
    _one(env, _problems(known_violations = {"sky130A": {"matched_cuts": {"M1": {"at_most": 2.0, "why": _WHY}}}}), "isn't a device and a cut's layer")
    _one(env, _problems(known_violations = {"sky130A": {"matched_cuts": {"X1/M3: contact": {"at_most": 2.0, "why": _WHY}}}}), "isn't a device as the check names it")
    _one(env, _problems(known_violations = {"sky130A": {"matched_cuts": {"M1: contact": {"why": _WHY}}}}), "at_most")
    for item in ("M1: contact", "X1:M3: via1", "X1/X3:R2: contact"):
        asserts.equals(env, [], _problems(known_violations = {"sky130A": {"matched_cuts": {item: {"at_most": 6.0, "why": _WHY}}}}))
    return unittest.end(env)

_checks_test = unittest.make(_checks_impl)

def _entry_problems(entry):
    """The problems of `entry`, of a wire over its limit."""
    return _problems(known_violations = {"gf180mcuD": {"electromigration": {"vdd: m3": entry}}})

def _item_problems(item):
    """The problems of `item`, with a well-formed entry."""
    return _problems(known_violations = {"gf180mcuD": {"electromigration": {item: {"at_most": 1.3, "why": _WHY}}}})

def _entries_impl(ctx):
    """An entry has why, and at_most above 1 where its check holds a figure."""
    env = unittest.begin(ctx)
    _one(env, _entry_problems({"at_most": 1.3}), "the electromigration item \"vdd: m3\" has no why")
    _one(env, _entry_problems({"at_most": 1.3, "why": " "}), "has a why that is blank")
    _one(env, _entry_problems({"at_most": 1.3, "why": 3}), "has a why that isn't a string")
    _one(env, _entry_problems({"why": _WHY}), "has no at_most", "which electromigration holds")
    _one(env, _entry_problems({"at_most": 1, "why": _WHY}), "has at_most 1, not a number above 1")
    _one(env, _entry_problems({"at_most": "1.3", "why": _WHY}), "not a number above 1")
    _one(env, _entry_problems({"at_most": True, "why": _WHY}), "not a number above 1")
    _one(env, _entry_problems({"at_most": 1.3, "until": "step 7", "why": _WHY}), "has until, which no entry takes")
    _one(env, _entry_problems(_WHY), "is a string, not a dict of why, and at_most")
    return unittest.end(env)

_entries_test = unittest.make(_entries_impl)

# Two checks of a fixture's own, in the form that a check adds to
# `CHECKS`: one that holds no figure, as the matching test's rules do,
# and one that reads no layout, as a check of the circuit may.
_RULES = {
    "circuit": struct(
        figure = False,
        item = lambda item: None,
        layout = False,
        opt_out = True,
        deck = False,
        spec = False,
        unfinished = False,
    ),
    "rules": struct(
        figure = False,
        item = lambda item: None if ": " in item else "isn't a group and a rule",
        layout = True,
        opt_out = False,
        deck = False,
        spec = False,
        unfinished = False,
    ),
}

def _figures_impl(ctx):
    """`at_most` only where a check holds a figure; an opt-out where it can."""
    env = unittest.begin(ctx)
    asserts.equals(env, [], _problems(known_violations = {"gf180mcuD": {"rules": {"M1/M2: dummies": {"why": _WHY}}}}, checks = _RULES))
    _one(env, _problems(known_violations = {"gf180mcuD": {"rules": {"M1/M2: dummies": {"at_most": 1.3, "why": _WHY}}}}, checks = _RULES), "has at_most, but rules holds no PDK's figure")
    _one(env, _problems(known_violations = {"gf180mcuD": {"rules": {"M1/M2": {"why": _WHY}}}}, checks = _RULES), "\"M1/M2\" isn't a group and a rule")
    _one(env, _problems(unchecked = {"rules": _WHY}, checks = _RULES), "unchecked: t's rules can't be unchecked: the check always has something to read")
    return unittest.end(env)

_figures_test = unittest.make(_figures_impl)

def _items_impl(ctx):
    """Items in their check's form, without `|` or line breaks, never none."""
    env = unittest.begin(ctx)
    for item in ("vdd", "vdd m3", "vdd:m3", ": m3", "vdd: ", "vdd : m3", "vdd:  m3", "vdd: m 3"):
        _one(env, _item_problems(item), "isn't a net and a layer", "\"vdd: m3\"")
    _one(env, _item_problems("v|dd: m3"), "has a |")
    _one(env, _item_problems("vdd: m3\n"), "has a line feed, which would end its line")
    _one(env, _item_problems("vdd\342\200\250: m3"), "has a line separator (U+2028)")
    _one(env, _problems(known_violations = {"gf180mcuD": {"electromigration": {}}}), "not a dict from each item that falls short")
    _one(env, _problems(known_violations = {"gf180mcuD": {}}), "known_violations: t on gf180mcuD is {}, not a dict from each check that falls short")
    return unittest.end(env)

_items_test = unittest.make(_items_impl)

def _voltages_impl(ctx):
    """The voltage check's items, each with at_most, and its opt-out.

    An item is a node and the cause that puts a shortfall over its figure
    there, or, where no node does, a device and a quantity, or a class and
    its supply.
    """
    env = unittest.begin(ctx)
    for item in ("fn: overshoot", "M1.d: PMOS forward bias", "X1:mid: overshoot", "X1/X3:mid: NMOS forward bias", "M3: V_GS", "X1:M3: reverse V_DB", "X1/X3:M3: V_DS", "R1: V_AB", "core: supply"):
        asserts.equals(env, [], _problems(known_violations = {"sky130A": {"voltages": {item: {"at_most": 1.02, "why": _WHY}}}}))
    for item in ("M3: V_BS", "M3: v_gs", "M 3: V_GS", ": V_GS", "M3: reverse", "fn: forward"):
        _one(env, _problems(known_violations = {"sky130A": {"voltages": {item: {"at_most": 1.02, "why": _WHY}}}}), "isn't a device and a quantity", "\"M3: V_GS\"", "\"core: supply\"", "\"fn: overshoot\"")

    # A forward bias names its device's polarity, and the failure names the
    # causes.
    for item in ("fn: forward bias", "fn: pmos forward bias"):
        _one(env, _problems(known_violations = {"sky130A": {"voltages": {item: {"at_most": 1.02, "why": _WHY}}}}), "isn't a device and a quantity", "the causes NMOS forward bias, PMOS forward bias, overshoot")
    for item in ("XX1.M3: V_GS", "X1/M3: V_GS", "X1:: V_GS", "/X1:M3: V_GS", "X1//X3:M3: V_GS", "X1:X3:M3: V_GS"):
        _one(env, _problems(known_violations = {"sky130A": {"voltages": {item: {"at_most": 1.02, "why": _WHY}}}}), "which isn't a device as the check names it", "\"X1:M3\"")
    for item in ("X1/mid: overshoot", "X1:: overshoot", "/X1:mid: overshoot", "X1//X3:mid: overshoot", "X1:X3:mid: overshoot", "XX1.X3:mid: PMOS forward bias", "f n: overshoot"):
        _one(env, _problems(known_violations = {"sky130A": {"voltages": {item: {"at_most": 1.02, "why": _WHY}}}}), "isn't a node as the check names it", "\"X1:mid\"")
    for item in ("fn", "M3", "X1:mid"):
        _one(env, _problems(known_violations = {"sky130A": {"voltages": {item: {"at_most": 1.02, "why": _WHY}}}}), "isn't a node and a cause", "\"fn: overshoot\"", "NMOS forward bias, PMOS forward bias, overshoot")
    _one(env, _problems(known_violations = {"sky130A": {"voltages": {"M3: V_GS": {"why": _WHY}}}}), "has no at_most", "which voltages holds")
    asserts.equals(env, [], _problems(unchecked = {"voltages": _WHY}))
    _one(env, _problems(unchecked = {"voltages": _WHY}, layout = False), "unchecked: t's voltages can't be unchecked: t has no layout")
    return unittest.end(env)

_voltages_test = unittest.make(_voltages_impl)

def _resistor_currents_impl(ctx):
    """The resistor current check's items, devices with at_most; its opt-out.

    Its guideline's beside it, the current that the PDK prefers, alike.
    """
    env = unittest.begin(ctx)
    for check in ("resistor_currents", "preferred_resistor_currents"):
        for item in ("R1", "X1:R1", "X1/X3:R1"):
            asserts.equals(env, [], _problems(known_violations = {"sky130A": {check: {item: {"at_most": 1.2, "why": _WHY}}}}))
        for item in ("R1: V_AB", "R 1", "XX1.R1", "X1/R1", "X1:", "/X1:R1", "X1//X3:R1", "X1:X3:R1"):
            _one(env, _problems(known_violations = {"sky130A": {check: {item: {"at_most": 1.2, "why": _WHY}}}}), "isn't a device as the check names it", "\"X1:M3\"")
        _one(env, _problems(known_violations = {"sky130A": {check: {"R1": {"why": _WHY}}}}), "has no at_most", "which %s holds" % check)
        asserts.equals(env, [], _problems(unchecked = {check: _WHY}))
        _one(env, _problems(unchecked = {check: _WHY}, layout = False), "unchecked: t's %s can't be unchecked: t has no layout" % check)
    return unittest.end(env)

_resistor_currents_test = unittest.make(_resistor_currents_impl)

def _poly_currents_impl(ctx):
    """The poly current check's items, nets with at_most; its opt-out.

    Its guideline's beside it, narrow poly, alike.
    """
    env = unittest.begin(ctx)
    for check in ("poly_currents", "narrow_poly"):
        for item in ("vdd", "X1/mid", "X1/X3/mid"):
            asserts.equals(env, [], _problems(known_violations = {"gf180mcuD": {check: {item: {"at_most": 1.2, "why": _WHY}}}}))
        for item in ("vdd: poly", "X1:mid", "v dd", "/vdd"):
            _one(env, _problems(known_violations = {"gf180mcuD": {check: {item: {"at_most": 1.2, "why": _WHY}}}}), "isn't a net as the check names it", "\"X1/mid\"")
        _one(env, _problems(known_violations = {"gf180mcuD": {check: {"vdd": {"why": _WHY}}}}), "has no at_most", "which %s holds" % check)
        asserts.equals(env, [], _problems(unchecked = {check: _WHY}))
        _one(env, _problems(unchecked = {check: _WHY}, layout = False), "unchecked: t's %s can't be unchecked: t has no layout" % check)
    return unittest.end(env)

_poly_currents_test = unittest.make(_poly_currents_impl)

def _high_voltage_wells_impl(ctx):
    """The high-voltage wells' check's items, nets without at_most; its opt-out."""
    env = unittest.begin(ctx)
    for item in ("vdd", "X1/mid", "X1/X3/mid"):
        asserts.equals(env, [], _problems(known_violations = {"sky130A": {"high_voltage_wells": {item: {"why": _WHY}}}}))
    for item in ("vdd: nwell", "X1:mid", "v dd", "/vdd", "X1//mid"):
        _one(env, _problems(known_violations = {"sky130A": {"high_voltage_wells": {item: {"why": _WHY}}}}), "isn't a net as the check names it", "\"X1/mid\"")
    _one(env, _problems(known_violations = {"sky130A": {"high_voltage_wells": {"vdd": {"at_most": 1.2, "why": _WHY}}}}), "has at_most, but high_voltage_wells holds no PDK's figure")
    asserts.equals(env, [], _problems(unchecked = {"high_voltage_wells": _WHY}))
    _one(env, _problems(unchecked = {"high_voltage_wells": _WHY}, layout = False), "unchecked: t's high_voltage_wells can't be unchecked: t has no layout")
    return unittest.end(env)

_high_voltage_wells_test = unittest.make(_high_voltage_wells_impl)

def _hot_carriers_impl(ctx):
    """The hot carrier check's items, a device and a finding with at_most; its opt-out."""
    env = unittest.begin(ctx)
    for item in ("M3: V_DS", "X1:M3: bidirectional", "X1/X3:M3: V_DS", "M3: aging-critical"):
        asserts.equals(env, [], _problems(known_violations = {"gf180mcuD": {"hot_carriers": {item: {"at_most": 2.1, "why": _WHY}}}}))
    for item in ("M3", "M3: V_GS", "M3: forward"):
        _one(env, _problems(known_violations = {"gf180mcuD": {"hot_carriers": {item: {"at_most": 2.1, "why": _WHY}}}}), "isn't a device and a finding", "the findings are V_DS, bidirectional, aging-critical")
    _one(env, _problems(known_violations = {"gf180mcuD": {"hot_carriers": {"XX1.M3: V_DS": {"at_most": 2.1, "why": _WHY}}}}), "names XX1.M3, which isn't a device as the check names it")
    _one(env, _problems(known_violations = {"gf180mcuD": {"hot_carriers": {"M3: V_DS": {"why": _WHY}}}}), "has no at_most", "which hot_carriers holds")
    asserts.equals(env, [], _problems(unchecked = {"hot_carriers": _WHY}))
    _one(env, _problems(unchecked = {"hot_carriers": _WHY}, layout = False), "unchecked: t's hot_carriers can't be unchecked: t has no layout")
    return unittest.end(env)

_hot_carriers_test = unittest.make(_hot_carriers_impl)

def _diode_bias_impl(ctx):
    """The diode bias check, a rule: no diode may be listed; its opt-out."""
    env = unittest.begin(ctx)
    for item in ("D1", "X1:D1"):
        _one(env, _problems(known_violations = {"gf180mcuD": {"diode_bias": {item: {"why": _WHY}}}}), "is a diode that its rule", "which no block accepts", "estimate_overrides")
    asserts.false(env, is_guideline_item("gf180mcuD", "diode_bias", "D1"))
    asserts.false(env, is_guideline_item("sky130A", "diode_bias", "D1"))
    asserts.equals(env, [], _problems(unchecked = {"diode_bias": _WHY}))
    _one(env, _problems(unchecked = {"diode_bias": _WHY}, layout = False), "unchecked: t's diode_bias can't be unchecked: t has no layout")
    return unittest.end(env)

_diode_bias_test = unittest.make(_diode_bias_impl)

def _listed(check, item):
    """The problems of `item` of `check`, which holds no figure."""
    return _problems(known_violations = {"gf180mcuD": {check: {item: {"why": _WHY}}}})

def _groups_impl(ctx):
    """The matched groups' checks' items, each in its check's own form.

    A rule is listed under the check that measures it.
    """
    env = unittest.begin(ctx)
    for item in ("M1/M2", "M1/M2 dummies", "M1/M2:dummies", "M1: dummies", "M1/M2: ", "M1 /M2: dummies", "M1//M2: dummies", "X1:: dummies"):
        _one(env, _listed("matching", item), "the matching item %r isn't a matched group and a rule" % item, "\"M1/M2: dummies\"")
    _one(env, _listed("matching", "M1/M2: same coupling"), "lists the same coupling, which the symmetry check compares: list it under symmetry")
    _one(env, _listed("matching", "M1/M2: same drops"), "lists the same drops, a check of their own: list the group, M1/M2, under drops")
    _one(env, _listed("symmetry", "M1/M2: same drops"), "list the group, M1/M2, under drops")
    for item in ("M1/M2", "coupling between M1.d and vss", "M1/M2 same coupling"):
        _one(env, _listed("symmetry", item), "the symmetry item %r isn't a parasitic as the report names it" % item, "nor a matched group and a rule, \"M1/M2: same coupling\"")
    for item in ("M1/M2: same drops", "M1", "M1 / M2", "M1/M2/"):
        _one(env, _listed("drops", item), "the drops item %r isn't a matched group, as the check names them: \"M1/M2\"" % item)
    for check, item in [("drops", "X1:M1/M2"), ("symmetry", "X1/X3:M1/M2: same coupling")]:
        _one(env, _listed(check, item), "the %s item %r is a placed block's group, which the symmetry test compares in its own block" % (check, item))
    _one(env, _problems(known_violations = {"gf180mcuD": {"drops": {"M1/M2": {"at_most": 1.5, "why": _WHY}}}}), "has at_most, but drops holds no PDK's figure, only rules")
    _one(env, _problems(known_violations = {"gf180mcuD": {"drops": {"M1/M2": {"why": _WHY}}}}, unchecked = {"drops": _WHY}), "unchecked says that drops has nothing to read")
    return unittest.end(env)

_groups_test = unittest.make(_groups_impl)

def _devices_impl(ctx):
    """The tap distance's and the well bias's items: a device, by its placed block's path.

    A placed block's device is its instance's path and the device, as the
    matching test names a placed block's group; a cell's path and a flat
    netlist's name are refused with that form. Each of the tap distance
    states the worst ratio to the PDK's figure that the block accepts, and
    marks the block unfinished, as a foundry's rule does; the well bias's
    states none, and is a trade-off that a finished block accepts; a cell
    without a transistor has nothing at risk, so neither can be opted out
    of.
    """
    env = unittest.begin(ctx)
    asserts.equals(env, [], _problems(known_violations = {"sky130A": {"tap_distance": {
        "M3": {"at_most": 1.4, "why": _WHY},
        "X1/X3:M3": {"at_most": 1.4, "why": _WHY},
        "XC:M3": {"at_most": 1.4, "why": _WHY},
        "dummy1": {"at_most": 1.1, "why": _WHY},
    }}}))

    def listed(item):
        return _problems(known_violations = {"sky130A": {"tap_distance": {item: {"at_most": 1.4, "why": _WHY}}}})

    for item in ("XC/M3", "X1/X3/M3", "XXC.M3", "XC:M3.d", "M3 M4", ":M3", "XC:", "XC//X1:M3", "XC:X1/M3", "A:B:M3", "M3: diffusion"):
        _one(env, listed(item), "the tap_distance item %r isn't a device as the check names it" % item, "\"X1:M3\" or \"X1/X3:M3\"", "(\"XX1.M3\")", "(\"X1/M3\")")
    _one(env, _listed("tap_distance", "M3"), "has no at_most, the worst ratio to the PDK's figure that it accepts, which tap_distance holds")
    _one(env, _problems(unchecked = {"tap_distance": _WHY}), "unchecked: t's tap_distance can't be unchecked")
    _one(env, _problems(known_violations = {"sky130A": {"tap_distance": {"M3": {"at_most": 1.4, "why": _WHY}}}}, layout = False), "t has no layout, which tap_distance would read")
    asserts.equals(env, {"sky130A": ["tap_distance's M3 (%s)" % _WHY]}, unfinished({"sky130A": {"tap_distance": {"M3": {"at_most": 1.4, "why": _WHY}}}}))

    # The well bias's items: a device, in the same form, without at_most,
    # as its rules state no figure; a trade-off that a finished block
    # accepts; a check of a layout's action, which none can opt out of.
    asserts.equals(env, [], _problems(known_violations = {"gf180mcuD": {"well_bias": {
        "M1": {"why": _WHY},
        "X1/X3:M1": {"why": _WHY},
    }}}))
    for item in ("X1/M1", "XX1.M1", "M1: body"):
        _one(env, _listed("well_bias", item), "the well_bias item %r isn't a device as the check names it" % item)
    _one(env, _problems(known_violations = {"gf180mcuD": {"well_bias": {"M1": {"at_most": 1.4, "why": _WHY}}}}), "has at_most, but well_bias holds no PDK's figure, only rules")
    _one(env, _problems(unchecked = {"well_bias": _WHY}), "unchecked: t's well_bias can't be unchecked")
    _one(env, _problems(known_violations = {"gf180mcuD": {"well_bias": {"M1": {"why": _WHY}}}}, layout = False), "t has no layout, which well_bias would read")
    asserts.equals(env, {}, unfinished({"gf180mcuD": {"well_bias": {"M1": {"why": _WHY}}}}))

    # The device sizes' items: a device, in the same form, without at_most,
    # as its classes' sizes are no figure; a check of a layout's action,
    # which none can opt out of; a foundry's, so a listed shortfall marks
    # the block unfinished.
    asserts.equals(env, [], _problems(known_violations = {"sky130A": {"device_sizes": {
        "C1": {"why": _WHY},
        "X1/X3:M1": {"why": _WHY},
    }}}))
    for item in ("X1/M1", "C1: width"):
        _one(env, _listed("device_sizes", item), "the device_sizes item %r isn't a device as the check names it" % item)
    _one(env, _problems(known_violations = {"sky130A": {"device_sizes": {"C1": {"at_most": 1.4, "why": _WHY}}}}), "has at_most, but device_sizes holds no PDK's figure, only rules")
    _one(env, _problems(unchecked = {"device_sizes": _WHY}), "unchecked: t's device_sizes can't be unchecked")
    _one(env, _problems(known_violations = {"sky130A": {"device_sizes": {"C1": {"why": _WHY}}}}, layout = False), "t has no layout, which device_sizes would read")
    asserts.equals(env, {"sky130A": ["device_sizes's C1 (%s)" % _WHY]}, unfinished({"sky130A": {"device_sizes": {"C1": {"why": _WHY}}}}))
    return unittest.end(env)

_devices_test = unittest.make(_devices_impl)

def _unfinished_impl(ctx):
    """The checks that mark a block unfinished, and what they print.

    Their items, where a block lists them, and the entries that `name` and
    its GDS fail with.
    """
    env = unittest.begin(ctx)
    for item in ("", " M1.1", "M1.1 "):
        _one(env, _listed("drc", item), "the drc item %r isn't a rule as the DRC test prints it" % item)
        _one(env, _listed("antenna", item), "the antenna item %r isn't a rule as the DRC test prints it" % item)
    for item in ("delay", "delay:energy", "test delay: energy", ": energy", "delay: ", "delay:  energy", "delay: energy "):
        _one(env, _listed("postlayout", item), "the postlayout item %r isn't a test of the spec and an expectation" % item, "\"delay: energy\"")
    _one(env, _problems(known_violations = {"gf180mcuD": {"drc": {"M1.1": {"at_most": 1.5, "why": _WHY}}}}), "has at_most, but drc holds no PDK's figure, only rules")

    # Of a layout, and the spec's reports after it.
    _one(env, _problems(known_violations = {"gf180mcuD": {"drc": {"M1.1": {"why": _WHY}}}}, layout = False), "t has no layout, which drc would read")
    _one(env, _problems(known_violations = {"gf180mcuD": {"postlayout": {"delay: energy": {"why": _WHY}}}}, spec = False), "known_violations: t on gf180mcuD: t has no spec, whose reports postlayout would read")
    asserts.equals(env, [], _problems(known_violations = {"gf180mcuD": {"drc": {"M1.1": {"why": _WHY}}}}, spec = False))

    # What marks a target unfinished, by process, each entry by check, then
    # item, whatever order the dicts have, and nothing of a check that a
    # finished block may list.
    gf180 = {"postlayout": {"delay: energy": {"why": "d"}}}
    gf180["drc"] = {"M2.1": {"why": "b"}}
    gf180["drc"]["M1.1"] = {"why": "a"}
    gf180["antenna"] = {"ANT.1": {"why": "c, with | in it"}}
    gf180["electromigration"] = {"vdd: m3": {"at_most": 1.3, "why": "a trade-off"}}
    gf180["tap_distance"] = {"XC:M3": {"at_most": 1.2, "why": "e"}}
    listed = {
        "gf180mcuD": gf180,
        "sky130A": {"matching": {"M1/M2: dummies": {"why": "a trade-off"}}},
    }
    asserts.equals(env, {"gf180mcuD": [
        "antenna's ANT.1 (c, with | in it)",
        "drc's M1.1 (a)",
        "drc's M2.1 (b)",
        "postlayout's delay: energy (d)",
        "tap_distance's XC:M3 (e)",
    ]}, unfinished(listed))
    asserts.equals(env, {}, unfinished({"sky130A": listed["sky130A"]}))
    asserts.equals(env, ["antenna", "device_sizes", "drc", "postlayout", "tap_distance"], [check for check, rules in CHECKS.items() if rules.unfinished])
    asserts.equals(env, ["antenna", "drc"], [check for check, rules in CHECKS.items() if rules.deck])
    return unittest.end(env)

_unfinished_test = unittest.make(_unfinished_impl)

def _where_impl(ctx):
    """Where a block lists: its processes, its layout, and not a check twice."""
    env = unittest.begin(ctx)
    listed = {"electromigration": {"vdd: m3": {"at_most": 1.3, "why": _WHY}}}
    _one(env, _problems(known_violations = {"ihp-sg13g2": listed}), "it has no parameters on ihp-sg13g2, only on gf180mcuD, sky130A")
    _one(env, _problems(known_violations = {"gf180mcuD": listed}, layout = False), "t has no layout, which electromigration would read")
    _one(env, _problems(unchecked = {"electromigration": _WHY}, layout = False), "unchecked: t's electromigration can't be unchecked: t has no layout")
    _one(env, _problems(known_violations = {"gf180mcuD": listed}, unchecked = {"electromigration": _WHY}), "unchecked says that electromigration has nothing to read")
    _one(env, _problems(known_violations = ["gf180mcuD"]), "known_violations: t's is a list")
    _one(env, _problems(unchecked = "why"), "unchecked: t's is a string")

    # A check that reads no layout is listed by a block without one.
    circuit = {"gf180mcuD": {"circuit": {"M1: V_GS": {"why": _WHY}}}}
    asserts.equals(env, [], _problems(known_violations = circuit, layout = False, checks = _RULES))
    asserts.equals(env, [], _problems(unchecked = {"circuit": _WHY}, layout = False, checks = _RULES))
    return unittest.end(env)

_where_test = unittest.make(_where_impl)

def _reasons_impl(ctx):
    """An opt-out's reason isn't blank, and has no line break."""
    env = unittest.begin(ctx)
    _one(env, _problems(unchecked = {"electromigration": ""}), "unchecked: t's electromigration has a why that is blank")
    _one(env, _problems(unchecked = {"electromigration": "a\rb"}), "has a why that has a carriage return")
    _one(env, _entry_problems({"at_most": 1.3, "why": "a\nb"}), "has a why that has a line feed")
    return unittest.end(env)

_reasons_test = unittest.make(_reasons_impl)

def _lines_impl(ctx):
    """The test's lines, each naming its check, in the test's order, as written."""
    env = unittest.begin(ctx)
    listed = {"gf180mcuD": {
        "electromigration": {
            "s: m1": {"at_most": 2, "why": "an int"},
            "vss: via1": {"at_most": 1.25, "why": "with $ and | and ' in it"},
        },
        "rules": {"M1/M2: dummies": {"why": _WHY}},
    }}
    asserts.equals(env, [
        "--known=electromigration|s: m1|2|an int",
        "--known=electromigration|vss: via1|1.25|with $ and | and ' in it",
    ], known_arguments(listed, "gf180mcuD", ["electromigration"]))
    asserts.equals(env, [
        "--known=rules|M1/M2: dummies||" + _WHY,
        "--known=electromigration|s: m1|2|an int",
        "--known=electromigration|vss: via1|1.25|with $ and | and ' in it",
    ], known_arguments(listed, "gf180mcuD", ["rules", "electromigration"]))
    asserts.equals(env, [], known_arguments(listed, "sky130A", ["electromigration"]))

    # A parent's children's, by field, a child that two fields place once.
    children = {
        "a": struct(block = "//t:b", known_violations = listed),
        "b": struct(block = "//t:a", known_violations = {}),
        "c": struct(block = "//t:b", known_violations = listed),
    }
    asserts.equals(env, [
        "--known-child=//t:b|rules|M1/M2: dummies||" + _WHY,
    ], known_child_arguments(children, "gf180mcuD", ["rules"]))

    # The opt-outs that the test reads, in its order.
    unchecked = {"circuit": "why, with | in it", "electromigration": "another"}
    asserts.equals(env, [
        "--unchecked=electromigration|another",
        "--unchecked=circuit|why, with | in it",
    ], unchecked_arguments(unchecked, ["electromigration", "drops", "circuit"]))
    asserts.equals(env, [], unchecked_arguments(unchecked, ["drops"]))

    # The symmetry test's: its own check's entries and the drops', and the
    # drops' opt-out, not the matching test's entries.
    groups = {"gf180mcuD": {
        "drops": {"M2/M1": {"why": "off at the typical state"}},
        "matching": {"M1/M2: dummies": {"why": _WHY}},
        "symmetry": {"capacitance between M1.d and vss": {"why": "a test, with | in it"}},
    }}
    asserts.equals(env, [
        "--known=symmetry|capacitance between M1.d and vss||a test, with | in it",
        "--known=drops|M2/M1||off at the typical state",
    ], known_arguments(groups, "gf180mcuD", ["symmetry", "drops"]))
    asserts.equals(env, [
        "--unchecked=drops|clocked",
    ], unchecked_arguments({"drops": "clocked", "electromigration": "another"}, ["symmetry", "drops"]))
    return unittest.end(env)

_lines_test = unittest.make(_lines_impl)

def _unsimulated_impl(ctx):
    """What a target's spec checks leave out, and the tables' lines of it.

    A dict of the kinds that the runner knows, each with why, only of a
    target with a spec; the lines by kind.
    """
    env = unittest.begin(ctx)
    asserts.equals(env, [], unsimulated_problems("t", {}))
    asserts.equals(env, [], unsimulated_problems("t", {"gradients": _WHY, "monte_carlo": _WHY}))
    _one(env, unsimulated_problems("t", ["monte_carlo"]), "unsimulated: t's is a list, not a dict")
    _one(env, unsimulated_problems("t", {"statistics": _WHY}), "unsimulated: t's statistics is no simulation that a spec check leaves out; those are gradients, monte_carlo")
    _one(env, unsimulated_problems("t", {"monte_carlo": " "}), "unsimulated: t's monte_carlo has a why that is blank")
    _one(env, unsimulated_problems("t", {"gradients": "a\nb"}), "has a why that has a line feed")
    _one(env, unsimulated_problems("t", {"gradients": _WHY}, spec = False), "unsimulated: t has no spec, whose checks would leave out gradients")
    asserts.equals(env, [], unsimulated_problems("t", {}, spec = False))
    asserts.equals(env, [
        "--unsimulated=gradients|why, with | in it",
        "--unsimulated=monte_carlo|another",
    ], unsimulated_arguments({"gradients": "why, with | in it", "monte_carlo": "another"}))
    asserts.equals(env, [], unsimulated_arguments({}))
    return unittest.end(env)

_unsimulated_test = unittest.make(_unsimulated_impl)

# Estimates of the tests' own: a mismatch of gf180mcuD's, one of both
# PDKs', a finger's stress of gf180mcuD's, and of sky130A's check figures,
# which no spec check reads, one of several figures, one of one and a rule,
# which states none.
_ESTIMATES = {
    "estimated_both": struct(pdks = ["gf180mcuD", "sky130A"], fills = "mismatch", answers = "", figures = [], unit = "% um"),
    "estimated_column": struct(pdks = ["sky130A"], fills = "signoff", answers = "electromigration", figures = [], unit = "times", plans = True),
    "estimated_fraction": struct(pdks = ["sky130A"], fills = "signoff", answers = "tap_contacts", figures = [], unit = "%"),
    "estimated_mismatch": struct(pdks = ["gf180mcuD"], fills = "mismatch", answers = "", figures = [], unit = "% um"),
    "estimated_rule": struct(pdks = ["sky130A"], fills = "signoff", answers = "voltages", figures = ["core: nmos", "core: pmos"], unit = "V"),
    "estimated_stress": struct(pdks = ["gf180mcuD"], fills = "stress", answers = "", figures = [], unit = "times the coefficients"),
    "estimated_well": struct(pdks = ["sky130A"], fills = "signoff", answers = "well_bias", figures = [], unit = ""),
}

def _taken(declined = {}, overrides = {}, processes = ["gf180mcuD", "sky130A"], spec = True, layout = True):
    return estimate_problems("t", processes, declined, overrides, spec = spec, layout = layout, estimates = _ESTIMATES)

def _override(value = 2.5, why = _WHY):
    return {"value": value, "why": why}

def _estimates_impl(ctx):
    """What a block declines and overrides of Ledare's estimates, and its lines.

    An estimate that one of its PDKs has, each with why, an override's
    value a number above 0 of the estimate's one figure, by a PDK that has
    it, and none both declined and overridden; the actions' lines without
    the reasons, of the PDK and what it reads, and the tests' and tables'
    with them.
    """
    env = unittest.begin(ctx)
    asserts.equals(env, [], _taken())
    asserts.equals(env, [], _taken(
        declined = {"estimated_mismatch": _WHY, "estimated_rule": _WHY},
        overrides = {"sky130A": {"estimated_both": _override(3)}},
    ))
    _one(env, _taken(declined = ["estimated_mismatch"]), "declined_estimates: t's is a list, not a dict")
    _one(env, _taken(overrides = []), "estimate_overrides: t's is a list, not a dict")
    _one(env, _taken(declined = {"estimated_none": _WHY}), "declined_estimates: t's estimated_none is no estimate of Ledare's; those are estimated_both, estimated_column, estimated_fraction, estimated_mismatch, estimated_rule, estimated_stress, estimated_well")
    _one(env, _taken(declined = {"estimated_rule": _WHY}, processes = ["gf180mcuD"]), "declined_estimates: t's estimated_rule is no estimate of gf180mcuD: it is sky130A's")
    _one(env, _taken(declined = {"estimated_mismatch": _WHY}, spec = False), "is a mismatch, which only a spec's Monte Carlo samples deal, but the block has no spec")
    _one(env, _taken(declined = {"estimated_well": _WHY}, layout = False), "declined_estimates: t's estimated_well is a check's figure, which only a layout's checks hold, but the block has no layout")

    # A finger's stress, which only an extracted netlist's fingers take:
    # declined or scaled where the block has a spec and a layout alone.
    asserts.equals(env, [], _taken(
        declined = {"estimated_stress": _WHY},
    ))
    asserts.equals(env, [], _taken(
        overrides = {"gf180mcuD": {"estimated_stress": _override(0.5)}},
    ))
    _one(env, _taken(declined = {"estimated_stress": _WHY}, spec = False), "declined_estimates: t's estimated_stress is a finger's stress, which only a spec's simulations after layout give, but the block has no spec")
    _one(env, _taken(declined = {"estimated_stress": _WHY}, layout = False), "declined_estimates: t's estimated_stress is a finger's stress, which only a spec's simulations after layout give, but the block has no layout")
    _one(env, _taken(overrides = {"gf180mcuD": {"estimated_stress": _override(0.5)}}, layout = False), "estimate_overrides: t on gf180mcuD: estimated_stress is a finger's stress, which only a spec's simulations after layout give, but the block has no layout")
    asserts.equals(env, [], _taken(declined = {"estimated_well": _WHY}))
    _one(env, _taken(overrides = {"sky130A": {"estimated_well": _override()}}), "estimate_overrides: t on sky130A: estimated_well is a rule, which states no figure to give in its place")
    asserts.equals(env, [], _taken(overrides = {"sky130A": {
        "estimated_fraction": _override(2),
        "estimated_rule": _override(value = {"core: pmos": 2.0}),
    }}))
    for value, part in [
        (2.0, "has value 2.0, but estimated_rule has several figures, core: nmos, core: pmos: give value as a dict"),
        ({}, "has value {}, but estimated_rule has several figures"),
        ({"thick_oxide: pmos": 5.0}, "names \"thick_oxide: pmos\", which is no figure of estimated_rule; its figures are core: nmos, core: pmos"),
        ({"core: pmos": 0}, "gives core: pmos 0, not a number above 0 in V"),
    ]:
        _one(env, _taken(overrides = {"sky130A": {"estimated_rule": _override(value = value)}}), "estimate_overrides: t on sky130A: estimated_rule " + part)
    _one(env, _taken(declined = {"estimated_mismatch": " "}), "declined_estimates: t's estimated_mismatch has a why that is blank")
    _one(env, _taken(declined = {"estimated_mismatch": "a\nb"}), "has a why that has a line feed")
    _one(env, _taken(overrides = {"tt": {"estimated_mismatch": _override()}}), "estimate_overrides: t on tt: it has no parameters on tt, only on gf180mcuD, sky130A")
    _one(env, _taken(overrides = {"gf180mcuD": {}}), "estimate_overrides: t on gf180mcuD is {}, not a dict")
    _one(env, _taken(overrides = {"sky130A": {"estimated_mismatch": _override()}}), "estimate_overrides: t on sky130A: estimated_mismatch is no estimate of sky130A: it is gf180mcuD's")
    _one(env, _taken(
        declined = {"estimated_both": _WHY},
        overrides = {"sky130A": {"estimated_both": _override()}},
    ), "estimated_both is declined too: a block declines an estimate or gives its own figure in its place, not both")
    for entry, part in [
        (2.5, "is a float, not a dict of value and why"),
        ({"at_most": 2, "value": 2.5, "why": _WHY}, "has at_most, which no override takes"),
        ({"why": _WHY}, "has no value"),
        ({"value": 2.5}, "has no why"),
        (_override(why = ""), "has a why that is blank"),
        (_override(why = "a\rb"), "has a why that has a carriage return"),
        (_override(value = {"core: pmos": 0.3}), "names core: pmos, but estimated_mismatch has one figure, named by the estimate alone: give value as a number in % um"),
        (_override(value = 0), "has value 0, not a number above 0 in % um"),
        (_override(value = -1.0), "has value -1.0, not a number above 0"),
        (_override(value = "2.5"), "has value \"2.5\", not a number"),
    ]:
        _one(env, _taken(overrides = {"gf180mcuD": {"estimated_mismatch": entry}}), "estimate_overrides: t on gf180mcuD: estimated_mismatch " + part)

    # The actions get the names and values of what they read alone, of
    # their PDK; the tests and tables the reasons of their PDKs.
    declined = {"estimated_both": "why | this", "estimated_mismatch": _WHY, "estimated_rule": "another"}
    overrides = {"sky130A": {"estimated_both": _override(3, "its own")}}
    asserts.equals(env, [
        "--declined-estimate=estimated_both",
        "--declined-estimate=estimated_mismatch",
    ], estimate_arguments(declined, overrides, "gf180mcuD", "mismatch", estimates = _ESTIMATES))
    asserts.equals(env, ["--estimate-override=estimated_both|3"], estimate_arguments({"estimated_mismatch": _WHY, "estimated_rule": "another"}, overrides, "sky130A", "mismatch", estimates = _ESTIMATES))
    asserts.equals(env, ["--estimate-override=estimated_mismatch|2.5"], estimate_arguments({}, {"gf180mcuD": {"estimated_mismatch": _override()}}, "gf180mcuD", "mismatch", estimates = _ESTIMATES))
    asserts.equals(env, ["--declined-estimate=estimated_rule"], estimate_arguments(declined, overrides, "sky130A", "signoff", estimates = _ESTIMATES))
    asserts.equals(env, [], estimate_arguments({}, {}, "gf180mcuD", "mismatch", estimates = _ESTIMATES))
    asserts.equals(env, [
        "--declined-estimate=estimated_both|why | this",
        "--declined-estimate=estimated_mismatch|" + _WHY,
    ], estimate_reason_arguments(declined, overrides, ["gf180mcuD"], estimates = _ESTIMATES))
    asserts.equals(env, [
        "--declined-estimate=estimated_both|why | this",
        "--declined-estimate=estimated_rule|another",
        "--estimate-override=sky130A|estimated_both|its own",
    ], estimate_reason_arguments(declined, overrides, ["sky130A"], estimates = _ESTIMATES))

    # A test gets those of what its check reads alone: a spec's, the
    # mismatches; a check's, those of the fields of the catalogue that it
    # reads, and their figures, which reach no action.
    asserts.equals(env, [
        "--declined-estimate=estimated_both|why | this",
        "--estimate-override=sky130A|estimated_both|its own",
    ], estimate_reason_arguments(declined, overrides, ["sky130A"], reads = ["mismatch"], estimates = _ESTIMATES))
    checked = {"sky130A": {
        "estimated_both": _override(3, "its own"),
        "estimated_fraction": _override(2, "a fraction"),
        "estimated_rule": _override({"core: nmos": 1.9, "core: pmos": 2.0}, "a figure"),
    }}
    asserts.equals(env, [
        "--declined-estimate=estimated_rule|another",
        "--estimate-override=sky130A|estimated_rule|a figure",
    ], estimate_reason_arguments(declined, checked, ["sky130A"], reads = ["voltages"], estimates = _ESTIMATES))
    asserts.equals(env, [
        "--estimate-figure=sky130A|estimated_rule|core: nmos|1.9",
        "--estimate-figure=sky130A|estimated_rule|core: pmos|2.0",
    ], estimate_figure_arguments(checked, ["sky130A"], reads = ["voltages"], estimates = _ESTIMATES))
    asserts.equals(env, [
        "--estimate-figure=sky130A|estimated_fraction||2",
        "--estimate-figure=sky130A|estimated_rule|core: nmos|1.9",
        "--estimate-figure=sky130A|estimated_rule|core: pmos|2.0",
    ], estimate_figure_arguments(checked, ["sky130A", "gf180mcuD"], estimates = _ESTIMATES))

    # The pool's actions get the names and values of what its planning
    # reads alone, of their PDK, without reasons; the electromigration
    # test gets its reason and its figure, as of a check's.
    asserts.equals(env, ["--declined-estimate=estimated_column"], planned_estimate_arguments(
        {"estimated_column": _WHY, "estimated_mismatch": _WHY, "estimated_rule": "another"},
        {},
        "sky130A",
        estimates = _ESTIMATES,
    ))
    planned = {"sky130A": {"estimated_column": _override(0.5, "its derating"), "estimated_fraction": _override(2)}}
    asserts.equals(env, [], _taken(overrides = {"sky130A": {"estimated_column": _override(1)}}))
    _one(env, _taken(overrides = {"sky130A": {"estimated_column": _override(1.5)}}), "estimate_overrides: t on sky130A: estimated_column has value 1.5, above 1 in times: a column above the PDK's hottest holds no wire or cut more loosely than the hottest")
    asserts.equals(env, ["--estimate-override=estimated_column|0.5"], planned_estimate_arguments({}, planned, "sky130A", estimates = _ESTIMATES))
    asserts.equals(env, [], planned_estimate_arguments({"estimated_column": _WHY}, planned, "gf180mcuD", estimates = _ESTIMATES))
    asserts.equals(env, ["--estimate-figure=sky130A|estimated_column||0.5"], estimate_figure_arguments(planned, ["sky130A"], reads = ["electromigration"], estimates = _ESTIMATES))
    asserts.equals(env, ["--estimate-override=sky130A|estimated_column|its derating"], estimate_reason_arguments({}, planned, ["sky130A"], reads = ["electromigration"], estimates = _ESTIMATES))

    # Ledare's own: the column above 90 °C alone is read by the pool's
    # planning, not licon's figure, which only the check holds.
    asserts.equals(env, ["--declined-estimate=estimated_electromigration_at_125c"], planned_estimate_arguments(
        {"estimated_electromigration_at_125c": _WHY, "estimated_licon_electromigration": _WHY},
        {},
        "sky130A",
    ))
    asserts.true(env, ESTIMATES["estimated_electromigration_at_125c"].plans)
    asserts.false(env, ESTIMATES["estimated_licon_electromigration"].plans)

    # A sweep gets what each process's spec checks and pool get, after the
    # process: no estimate of a check's figure that no planning reads,
    # though it be a figure of several, nor one of another process.
    asserts.equals(env, [
        "--declined-estimate=gf180mcuD|estimated_mismatch",
        "--estimate-override=sky130A|estimated_both|3",
        "--estimate-override=sky130A|estimated_column|0.5",
    ], sweep_estimate_arguments(
        {"estimated_mismatch": _WHY, "estimated_rule": "another"},
        {"sky130A": {
            "estimated_both": _override(3),
            "estimated_column": _override(0.5),
            "estimated_rule": _override(value = {"core: pmos": 0.3}),
        }},
        ["gf180mcuD", "sky130A"],
        estimates = _ESTIMATES,
    ))
    return unittest.end(env)

_estimates_test = unittest.make(_estimates_impl)

def _transient(transient_figures, layout = True):
    return transient_figure_problems("t", ["gf180mcuD", "sky130A"], transient_figures, layout = layout)

def _figure(peak = 1.05, duty = 0.05, why = _WHY):
    return {"duty": duty, "peak": peak, "why": why}

def _transient_figures_impl(ctx):
    """A block's own figures for its devices' transients, and their lines.

    By a PDK of the block's and a device class, a peak above 1, a duty
    above 0 and below 1 and why, in a block with a layout; their lines,
    with the reasons, for the voltage test and the table alone.
    """
    env = unittest.begin(ctx)
    asserts.equals(env, [], _transient({}))
    asserts.equals(env, [], _transient({"gf180mcuD": {"core": _figure()}, "sky130A": {"core": _figure(peak = 1.1)}}))
    _one(env, _transient({"gf180mcuD": {"core": _figure()}}, layout = False), "has no layout")
    _one(env, _transient({"ihp": {"core": _figure()}}), "on ihp", "only on gf180mcuD, sky130A")
    _one(env, _transient({"sky130A": {}}), "not a dict from each device class")
    _one(env, _transient({"sky130A": {"co|re": _figure()}}), "isn't a device class's name")
    _one(env, _transient({"sky130A": {"core": _figure(peak = 1)}}), "has peak 1, not a number above 1")
    _one(env, _transient({"sky130A": {"core": _figure(duty = 0)}}), "has duty 0, not a fraction above 0 and below 1")
    _one(env, _transient({"sky130A": {"core": _figure(duty = 1.0)}}), "has duty 1.0, not a fraction")
    _one(env, _transient({"sky130A": {"core": _figure(why = " ")}}), "has a why that is blank")
    _one(env, _transient({"sky130A": {"core": _figure(why = "a\nb")}}), "has a why that has a line feed")
    _one(env, _transient({"sky130A": {"core": {"peak": 1.1, "why": _WHY}}}), "has no duty")
    _one(env, _transient({"sky130A": {"core": dict(_figure(), at_most = 1.1)}}), "has at_most, which no figure takes")

    asserts.equals(env, [
        "--transient-figure=sky130A|core|1.1|0.05|" + _WHY,
        "--transient-figure=sky130A|thick_oxide|1.05|0.1|" + _WHY,
    ], transient_figure_arguments({
        "gf180mcuD": {"core": _figure()},
        "sky130A": {"core": _figure(peak = 1.1), "thick_oxide": _figure(duty = 0.1)},
    }, ["sky130A"]))
    asserts.equals(env, [], transient_figure_arguments({}, ["sky130A"]))
    return unittest.end(env)

_transient_figures_test = unittest.make(_transient_figures_impl)

def listing_bzl_test_suite(name):
    """The tests of listing.bzl, `<name>_<case>` each, and `name`, a suite.

    Each target is named for its case, so that a failure says which.

    Args:
      name: The suite's name, which each test's starts with.
    """
    tests = {
        "checks": _checks_test,
        "devices": _devices_test,
        "diode_bias": _diode_bias_test,
        "entries": _entries_test,
        "estimates": _estimates_test,
        "figures": _figures_test,
        "groups": _groups_test,
        "high_voltage_wells": _high_voltage_wells_test,
        "hot_carriers": _hot_carriers_test,
        "items": _items_test,
        "lines": _lines_test,
        "poly_currents": _poly_currents_test,
        "reasons": _reasons_test,
        "resistor_currents": _resistor_currents_test,
        "transient_figures": _transient_figures_test,
        "unfinished": _unfinished_test,
        "unsimulated": _unsimulated_test,
        "voltages": _voltages_test,
        "well_formed": _well_formed_test,
        "where": _where_test,
    }
    for case, test in tests.items():
        test(name = "%s_%s" % (name, case))
    native.test_suite(
        name = name,
        tests = [":%s_%s" % (name, case) for case in tests],
    )
