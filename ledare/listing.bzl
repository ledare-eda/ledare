# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks' metadata and BUILD-time attributes (`unsimulated`, `declined_estimates`,
`estimate_overrides`, `transient_figures`).

`CHECKS` names each check that a target's `exceptions` file may list
(decisions/verification.md, "A check's accepted shortfalls are entries of the
target's exceptions file, ..."), with whether it holds a PDK's figure, reads a
layout, allows an opt-out, runs in DRC's action, reads the spec's reports, or
marks the target unfinished. `GUIDELINE_CHECKS` and `GUIDELINE_MATCHING_RULES`
record which checks and matching rules have a guideline basis on each PDK.
Item validation and extraction per check live in `ledare/exceptions/`.

`unsimulated = {"<kind>": "why"}` names simulations that the target's spec
checks leave out, Monte Carlo's and the gradients' (`UNSIMULATED`), which
their actions don't run, so it reaches them, the kinds alone;
`unsimulated_problems` is what loading a BUILD file fails on
(`check_unsimulated`), and `unsimulated_arguments` the lines of the tables
and views that say why.

`ESTIMATES` names Ledare's estimates of what a PDK doesn't publish, with
the PDKs that have each, what it fills and its unit, from which
ledare/pdk/BUILD.bazel declares their binaries and ledare.bzl the
programs that read them. Two attributes state what a block takes of them:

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
(`sweep_estimate_arguments`), and the tests, tables and sign-off view's
manual data action (`name_<pdk>_signoff_data`) get the reasons
(`estimate_reason_arguments`).
"""

# ledare.bzl and the fixtures of Ledare's own tests load it.
visibility(["//ledare/..."])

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

# The checks that a target's exceptions file can list, by the key that names
# each in `known_violation`, `guideline_decline` and `unchecked`
# (proposals/done/signoff.md, "Exceptions and opt-outs"), each a struct of:
#
# - `figure`: whether the check holds a PDK's figure, so that an entry
#   states `at_most`, the worst ratio to it that the block accepts, a
#   number above 1, and else states none;
# - `layout`: whether the check reads a layout, so that a block without
#   one lists none of it;
# - `opt_out`: whether the check can have nothing to read in a block, so
#   that a target may name it in `unchecked`, which its test then
#   requires there and refuses elsewhere, but where it follows another
#   check's opt-out;
# - `opt_out_follows`: the key of the check whose `unchecked` entry is
#   this check's opt-out too, or "" for a check whose opt-out, if any, is
#   its own: each check that reads the electromigration check's pool
#   follows that check's, as both have nothing to read where nothing
#   declares a DC state or an activity: a target names `electromigration`
#   alone, an entry of the check's own is refused, and the extraction
#   gives the check's file that entry's reason (decisions/verification.md,
#   "The checks that read the electromigration check's pool, ...");
# - `deck`: whether DRC's action runs it, so that the DRC test reads it:
#   `drc`, and a hazard of the catalogue (`Signoff` in
#   ledare/pdk/signoff.proto) that a deck answers, by its field, whose
#   rules the test tells from DRC's own by the PDK's answer;
# - `spec`: whether the check reads the spec's reports, so that a block
#   without a spec lists none of it;
# - `unfinished`: whether a listed shortfall is one that a foundry or the
#   block's use rejects, which marks the target unfinished, so that its
#   `name` and its `name_<pdk>_gds` on the process fail to build, where a
#   listed shortfall of another check is a trade-off that a finished block
#   accepts.
CHECKS = {
    # A hazard that a deck answers on every PDK (proposals/done/signoff.md, "A
    # catalogue of hazards"): the own Table Ig outputs on sky130A and
    # the `ANT` rules of
    # gf180mcuD's KLayout deck.
    "antenna": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = True,
        spec = False,
        unfinished = True,
    ),
    # A device at a row's outer end, its source on its body's net, which no
    # tap butts there, a hazard of the catalogue that Ledare's check
    # answers by the PDK's rule, which states no figure (ledare/signoff/butted_taps/
    # butted_taps.rs, GF180MCU's LU.8): an item is a device of the
    # block's own cell, "M3". A cell without such a device has nothing to
    # butt, which no opt-out needs to say. A guideline, so a listed
    # shortfall is a trade-off.
    "butted_taps": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # How far a source or drain, and a conductor that the PDK names, run
    # without a contact, a hazard of the catalogue that Ledare's check
    # answers with the PDK's figures (ledare/signoff/
    # contact_coverage/contact_coverage.rs, SKY130's licon.12 and li.2), or with Ledare's
    # estimate (gf180mcuD's, in DMF.4's form): an item is a net and
    # the layer, "vdd: diff", "vss: li". A cell without diffusion or the
    # conductor has nothing at risk, which no opt-out needs to say. A
    # guideline, so a listed shortfall is a trade-off.
    "contact_coverage": struct(
        figure = True,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Each device's sizes against what its class allows, a hazard of the
    # catalogue that Ledare's check answers by the classes' sizes, which
    # state no figure that a ratio could hold (ledare/signoff/
    # device_sizes/device_sizes.rs): a transistor's fingers within its models' bins,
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
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = True,
    ),
    # Every diode reverse-biased, its forward bias within the voltage
    # check's figure of its junction (SkyWater's AntennaDiode, GF180MCU's
    # ANT.16), at the DC states and over the activities that the
    # electromigration check's pool simulates (ledare/signoff/
    # diode_bias/diode_bias.rs): a hazard of the catalogue that Ledare's check
    # answers, whose opt-out is the electromigration check's. A circuit
    # without a diode has none, which no opt-out needs to say. A rule whose
    # shortfall no block accepts, so that every item is refused: the
    # credit that the antenna decks give a diode rests on it.
    "diode_bias": struct(
        figure = False,
        layout = True,
        opt_out = True,
        opt_out_follows = "electromigration",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The PDK's DRC decks' rules, but those of a hazard that a deck answers.
    "drc": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = True,
        spec = False,
        unfinished = True,
    ),
    # The matched groups' drops at the block's typical DC state, which the
    # symmetry test takes (decisions/verification.md, "The symmetry test
    # compares the members of matched groups, ..."): a check of its own,
    # as they alone read a DC state, which a spec may refuse, with an opt-out
    # of its own, as a spec that declares activities alone needs it.
    "drops": struct(
        figure = False,
        layout = True,
        opt_out = True,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The current in the layout's wires and cuts against the PDK's limits,
    # at the DC states and over the activities that its pool simulates
    # (ledare/signoff/electromigration): an item is a net and a layer, "vdd:
    # m3". Its opt-out, where nothing declares a DC state or an activity,
    # is every check's that reads its pool.
    "electromigration": struct(
        figure = True,
        layout = True,
        opt_out = True,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # A guard ring that the block states whose side holds fewer contacts
    # than fit, whose metal isn't closed, or beside whose side the finished
    # cell leaves room for another row of contacts, a hazard of the
    # catalogue that Ledare's check answers by the PDK's rules, which state
    # no figure (the crate ledare/signoff/guard_rings, GF180MCU's 14.3.4
    # items 4 and 5): an item is a ring and what of it falls short,
    # "pair_ring: left contacts". A cell without a ring has nothing to hold,
    # which no opt-out needs to say. A guideline, so a listed shortfall is a
    # trade-off.
    "guard_rings": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Every well on a net above a voltage covered by a marker, SKY130's hvi
    # (ledare/signoff/high_voltage_wells/high_voltage_wells.rs): a hazard of the
    # catalogue that Ledare's check answers, a rule, which reads the drawn
    # cell and the DC states that the electromigration check's pool
    # simulates, whose opt-out is the electromigration check's.
    "high_voltage_wells": struct(
        figure = False,
        layout = True,
        opt_out = True,
        opt_out_follows = "electromigration",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # A MOSFET at its class's least length that conducts at a high V_DS,
    # an NMOS at it whose current reverses, and one that the block states
    # aging-critical (GF180MCU's 14.1.4.1 a, e and b), at the DC states and
    # over the activities that the electromigration check's pool simulates
    # (ledare/signoff/hot_carriers/hot_carriers.rs): a hazard of the catalogue
    # that Ledare's check answers by its estimates, an item a device and a
    # finding, "M3: V_DS", by the worst ratio, whose opt-out is the
    # electromigration check's. A guideline, so a listed shortfall is a
    # trade-off.
    "hot_carriers": struct(
        figure = True,
        layout = True,
        opt_out = True,
        opt_out_follows = "electromigration",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The metal around a matched device's cuts on every side against the
    # PDK's figure, a hazard of the catalogue that Ledare's check answers
    # (the crate ledare/signoff/matched_cuts, GF180MCU's CO.6iii and
    # SKY130's TCONOVLP): an item is a device and a cut's layer, "M1:
    # contact", with the worst ratio of the figure to the least enclosure. A cell
    # without matched devices has none, which no opt-out needs to say. A
    # guideline, so a listed shortfall is a trade-off.
    "matched_cuts": struct(
        figure = True,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The matched groups' geometric rules, which the matching test measures
    # in the drawn cell.
    "matching": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The gate area of a block's MOSFETs wired as capacitors, together, a
    # hazard of the catalogue that Ledare's check answers with a figure, on
    # both PDKs Ledare's estimate (ledare/signoff/
    # mos_capacitors/mos_capacitors.rs, GF180MCU's 5.3 item 5): its one item, "MOS
    # capacitors", by the ratio of their area to the figure. It reads the
    # circuit alone, but in a layout's sign-off action, as the well bias
    # does. A circuit without one has nothing at risk, which no opt-out
    # needs to say. A guideline, which no foundry rejects, so a listed
    # shortfall is a trade-off.
    "mos_capacitor_area": struct(
        figure = True,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # A run of poly narrower than a width whose DC drop is critical, a
    # guideline beside `poly_currents`' figure (GF180MCU's 5.3 item 4),
    # which the same code holds in an action and a test of their own: a
    # hazard of the catalogue, an item a net, by the worst ratio of the
    # width to its narrowest such run, whose opt-out is the electromigration
    # check's. A guideline, so a listed shortfall is a trade-off.
    "narrow_poly": struct(
        figure = True,
        layout = True,
        opt_out = True,
        opt_out_follows = "electromigration",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Each run of poly's current per um of its width against the PDK's
    # figure, at the DC states that the electromigration check's pool
    # simulates, poly meshed in each net's network
    # (ledare/signoff/poly_currents/poly_currents.py, GF180MCU's PL.10): a
    # hazard of the catalogue that Ledare's check answers, an item a net,
    # by its worst run's ratio, whose opt-out is the electromigration
    # check's.
    "poly_currents": struct(
        figure = True,
        layout = True,
        opt_out = True,
        opt_out_follows = "electromigration",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The spec after layout, on the extracted netlist, which its
    # post-layout test judges: an item is an expectation, which falls
    # short at any of its conditions.
    "postlayout": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = True,
        unfinished = True,
    ),
    # Each resistor's current per um of its width against the current that
    # the PDK prefers, a guideline beside `resistor_currents`' figure
    # (SKY130's "preferred use" of res_high_po), which the same code holds
    # in an action and a test of their own: a hazard of the catalogue, an
    # item a resistor, whose opt-out is the electromigration check's. A
    # guideline, so a listed shortfall is a trade-off.
    "preferred_resistor_currents": struct(
        figure = True,
        layout = True,
        opt_out = True,
        opt_out_follows = "electromigration",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # A connection by one cut where two fit, a hazard of the catalogue that
    # Ledare's check answers by the PDK's rule, which states no figure
    # (ledare/signoff/redundant_cuts/redundant_cuts.rs, SKY130's x.18, GF180MCU's
    # notes on single cuts): an item is a net and the cut's layer, "vdd:
    # mcon". A cell without cuts has none, which no opt-out needs to say. A
    # guideline, so a listed shortfall is a trade-off.
    "redundant_cuts": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Each resistor's current per um of its width against the PDK's figure,
    # at the DC states that the electromigration check's pool simulates
    # (ledare/signoff/resistor_currents/resistor_currents.rs): a hazard of the
    # catalogue that Ledare's check answers, whose opt-out is the
    # electromigration check's.
    "resistor_currents": struct(
        figure = True,
        layout = True,
        opt_out = True,
        opt_out_follows = "electromigration",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Another net's conductor over or under a resistor's body, of the
    # classes whose every resistor the PDK asks it of, a hazard of the
    # catalogue that Ledare's check answers by the PDK's classes, which
    # state no figure (ledare/signoff/resistor_routing/resistor_routing.rs,
    # SKY130's rcx.rst): an item is a resistor. A cell without one of them
    # has nothing at risk, which no opt-out needs to say. A guideline, so a
    # listed shortfall is a trade-off.
    "routing_over_resistors": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # A source off its body, which no tap can butt, further from the
    # nearest tap of its region than the rows stack a tap row beside its
    # row, a hazard of the catalogue that Ledare's check answers by the
    # PDK's rule, which states no figure (the crate ledare/signoff/
    # source_taps, GF180MCU's 14.3.4 item 3): an item is a device of the
    # block's own cell, "M3". A cell without such a device has nothing to
    # hold, which no opt-out needs to say. A guideline, so a listed
    # shortfall is a trade-off.
    "source_tap_distance": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The devices whose gates each net that a block states speed-critical
    # drives, each device once (`SpeedCritical` in ledare/schematic/
    # intents.py), its own and its placed blocks', a hazard of the
    # catalogue that Ledare's check answers with a figure, on gf180mcuD
    # GF180MCU's 14.1.4.1 c's and on sky130A Ledare's estimate of it
    # (ledare/signoff/speed_critical_fanout/speed_critical_fanout.rs): an item is a
    # stated net, a placed block's by its path, by the ratio of its
    # fanout to the figure. It reads the circuit alone, but in a layout's
    # sign-off action, as the well bias does. A block that states no net
    # has no stated net to check, which no opt-out needs to say. A
    # guideline, which no foundry rejects, so a listed shortfall is a
    # trade-off.
    "speed_critical_fanout": struct(
        figure = True,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The parasitics that the symmetry test compares with their mirror
    # images, and the matched groups' parasitic rules but the drops.
    "symmetry": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # Each region's tap contacts against its channels, a hazard of the
    # catalogue that Ledare's check answers with the PDK's figure, a least
    # (ledare/signoff/tap_contacts/tap_contacts.rs, GF180MCU's LU.7): an item is
    # a region, the substrate or an n-well by the first of its devices, by
    # the figure's worst ratio to its value. A cell without a transistor has
    # no channel, which no opt-out needs to say. A guideline, which no
    # foundry rejects, so a listed shortfall is a trade-off, as the well
    # bias's is.
    "tap_contacts": struct(
        figure = True,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The latch-up tap distance, a hazard of the catalogue that Ledare's
    # check answers with the PDK's figures (ledare/layout/rows/taps/taps.py):
    # an item is a device whose diffusion is further from its taps than
    # they allow, by the worst ratio to them. A cell without a
    # transistor has nothing at risk, which no opt-out needs to say. A
    # foundry's rule, which a foundry rejects though GF180MCU's deck doesn't
    # code it, so a listed shortfall marks the target unfinished, as DRC's
    # does (decided by the user, commit 30a628178).
    "tap_distance": struct(
        figure = True,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = True,
    ),
    # A U of the block's own diffusion and taps, a hazard of the catalogue
    # that Ledare's check answers by the PDK's rule, which states no figure
    # (ledare/signoff/u_shaped_diffusion/u_shaped_diffusion.rs, GF180MCU's SH.6): an
    # item is the devices on the U's floor, "M7/MD7", its entry with the
    # exact count of its Us as `at_most`. A cell without a U has nothing
    # to hold, which no opt-out needs to say. A guideline, so a listed
    # shortfall is a trade-off.
    "u_shaped_diffusion": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The voltages across each device's terminals against the PDK's
    # figures, at the use's supplies (ledare/signoff/voltages/voltages.rs):
    # a hazard of the catalogue that Ledare's check answers, whose opt-out,
    # where nothing declares a DC state or an activity, as its use then
    # states no lifetime, is the electromigration check's. An item is the
    # node that puts what falls short over its figure and the cause, or,
    # where no node does, a device and a quantity, or a class and its
    # supply.
    "voltages": struct(
        figure = True,
        layout = True,
        opt_out = True,
        opt_out_follows = "electromigration",
        deck = False,
        spec = False,
        unfinished = False,
    ),
    # The well bias, a hazard of the catalogue that Ledare's check answers
    # by the PDK's rules, which state no figure (ledare/signoff/
    # well_bias/well_bias.rs): an item is a device whose body, an n-well or the
    # substrate, isn't on a net of a port of the role that they ask for,
    # SUPPLY or GROUND. It reads the circuit alone, but in a layout's
    # sign-off action, so a block without a layout has no test that would
    # read its entries. A circuit without a transistor or a resistor has no
    # body, which no opt-out needs to say.
    "well_bias": struct(
        figure = False,
        layout = True,
        opt_out = False,
        opt_out_follows = "",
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

# The simulations that a target's spec checks may leave out, by the key of
# `unsimulated` on `ledare_block` and `ledare_variant`, each the bench that
# a test of the spec declares to ask for them (docs/bench_format.md): a
# population of Monte Carlo samples, `monte_carlo(...)`, and the gradients'
# cases, `gradients(...)`. The runner, which plans the checks' simulations and
# writes their reports, runs none of the tests that declare one of those
# that the target names (`UNSIMULATED` in ledare/spec/runner/plan.rs, and
# the tables' words in ledare/spec/reading.py's, which have the same keys,
# as //ledare/spec:unsimulated_kinds_test checks of the tables'). Each is given with its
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
# `ledare/pdk/<pdk>_estimates.txtpb` of every PDK that has it
# (decisions/pdks_and_tools.md, "Estimates"):
# - `pdks`: the PDKs whose file has it, and only they, which the compile of
#   each file holds it to (ledare/pdk/BUILD.bazel), declaring a binary
#   of each, `<pdk>_<name>.binpb`, in a library of its own,
#   `//ledare/pdk:<pdk>_<name>`, which a program that reads it depends
#   on;
# - `fills`: what it fills, the field of `PdkEstimate.fills` that it sets:
#   `mismatch`, a mismatch that the PDK's models don't draw, which the copy
#   of the models takes from each instance and the spec checks' planning
#   deals, so that it and the sweep depend on it; `stress`, each finger's
#   stress from the length of its diffusion, which the PDK's models leave
#   out, which the spec checks give each finger of an extracted netlist
#   (ledare/sim/stress.py), so that they and the sweep depend on it; or
#   `signoff`, a check's figures, which the check's program reads, filling
#   the catalogue (ledare/pdk/check_estimates.py);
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
#   the answers files of every program that plans or reads the pool hold
#   it (ledare/pdk/answers.bzl), and a block's decline or override of it
#   reaches them, through the block's own (`planned_estimate_arguments`),
#   as a mismatch's reaches the spec checks' planning. Its one figure, the
#   share of the hottest column that it takes, a block's own of which
#   replaces Ledare's, is at most 1: a block may loosen Ledare's estimate,
#   but not past the PDK's own figures at a cooler temperature, as a limit
#   falls with temperature.
# The estimates' test (ledare/pdk/estimates_test.py) holds each file to
# them, and the loaders read them through listings that a build step
# extracts, of every estimate, of each kind and of each reader of a check's
# figures (ledare/pdk/estimates.bzl), so that a program carries the
# listing of what it reads alone; the checks' actions read a check's
# figures from the answers files that ledare/pdk/answers.bzl writes of
# them.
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
# answers one reaches its answers file (ledare/pdk/answers.bzl), and its
# test and the sign-off table: the sign-off
# checks' action (ledare/signoff/program), the voltage check's,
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
        return "is no estimate of Ledare's; those are %s (ESTIMATES in ledare/listing.bzl)" % (", ".join(sorted(estimates)) or "none")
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
    spec test refuses either (ledare/spec/reading.py, `problems`).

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
    reasons, which reach the tests, tables and sign-off view's manual data
    action (`name_<pdk>_signoff_data`) alone
    (`estimate_reason_arguments`), so that an edit of a reason reruns no
    check's action; and only where the block takes one, so that no other
    block's command line changes.

    Args:
      declined_estimates: A LedareBlockInfo's `declined_estimates`.
      estimate_overrides: A LedareBlockInfo's `estimate_overrides`.
      pdk: The process.
      fills: What the estimates fill that the action reads,
        `PdkEstimate.fills`: `mismatch` for the spec checks'.
      estimates: `ESTIMATES`, which a test of this replaces with its own.

    Returns:
      A list of arguments, which the spec test reads
      (ledare/spec/reading.py).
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
    gives its own figure for, without their reasons, which the actions of the
    block's own answers files of the pool's programs and of the
    electromigration check's report take (`_planned_answers` in
    ledare/ledare.bzl), whose files the planning and the actions of the
    checks that read the pool read, as they change which temperatures the
    limits cover and what the electromigration check holds a layout to; and
    only where the block takes one, so that every other block's actions read
    the PDK's own files.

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
      A list of arguments, which ledare/sweep/sweep.py reads.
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
      A list of arguments, which ledare/listing.rs's `declined` and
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
    the tests, the tables and the sign-off view's manual data action alone,
    never the check's action, which measured against the estimate
    (decisions/verification.md, "A check's action measures, and its test
    judges by what the block lists"); a mismatch's value reaches its
    planning (`estimate_arguments`), whose reports give it.

    Args:
      estimate_overrides: A LedareBlockInfo's `estimate_overrides`.
      pdks: The processes whose reports the test or the table reads.
      reads: What the test reads, as `estimate_reason_arguments` takes it.
      estimates: `ESTIMATES`, which a test of this replaces with its own.

    Returns:
      A list of arguments, which ledare/listing.rs's `figures` reads.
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
    (signoff/voltages/voltages_reading.rs's `hold`); that a figure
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
    the classes' names, which ledare/listing.rs's `transient_figures`
    reads. They reach the voltage test, the block's sweep, the sign-off
    table and the sign-off view's manual data action alone, never the
    check's action, which measures each finding's peak and time past the
    figure that holds it at DC whatever the block gives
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

def unsimulated_problems(name, unsimulated, spec = True):
    """What is wrong with `name`'s `unsimulated`, what its checks leave out.

    It is a dict from a key of `UNSIMULATED` to why the target leaves them
    out, which mustn't be blank or break a line, as it is a line of the
    arguments of the tables that say so; only of a target with a spec,
    whose checks would leave them out. That the spec has a test of each
    kind that it names, so that a kind can't outlive its tests, only the
    spec checks' runner can tell: it fails to plan where one has none
    (ledare/spec/runner/plan.rs).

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
    """A table's or view's `--unsimulated` arguments: what the spec checks leave out.

    Each is `--unsimulated=<kind>|<why>`, by kind, for the sign-off and
    qualification tables, the sign-off view's manual data action
    (`name_<pdk>_signoff_data`), and the bench and spec views
    (`name_<pdk>_bench_view`, `name_<pdk>_prelayout_spec_view`,
    `name_<pdk>_spec_view`), which say what the target leaves out and
    why; the spec checks' actions get the kinds alone (the runner's
    `--unsimulated`, ledare/spec/simulation.bzl and report.bzl), so that an
    edit of a reason reruns no check's action.

    Args:
      unsimulated: A LedareBlockInfo's `unsimulated`, or a dict like it.

    Returns:
      A list of arguments.
    """
    return ["--unsimulated=%s|%s" % (kind, why) for kind, why in sorted(unsimulated.items())]
