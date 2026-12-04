# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Checks' metadata, estimate kinds, and a BUILD-time attribute (`unsimulated`).

`CHECKS` names each check that a target's `exceptions` file may list
(decisions/signoff.md, "A check's accepted shortfalls are entries of the
target's exceptions file, ..."), with whether it holds a PDK's figure, reads a
layout, allows an opt-out, runs in DRC's action, reads the spec's reports, or
marks the target unfinished. Which checks, matching rules, and estimates a PDK
declares lives on each PDK's `ledare_pdk` target (`PdkInfo`, compiled into
`ledare.PdkList`). Item validation and extraction per check live in
`ledare/exceptions/`.

`unsimulated = {"<kind>": "why"}` names simulations that the target's spec
checks leave out, Monte Carlo's and the gradients' (`UNSIMULATED`), which
their actions don't run, so it reaches them, the kinds alone;
`unsimulated_problems` is what loading a BUILD file fails on
(`check_unsimulated`), and `unsimulated_arguments` the lines of the tables
and views that say why.

`ESTIMATE_KINDS` names the kinds of what a target takes of a PDK package's
estimates (`estimate_decline`, `estimate_override` in ledare/exceptions.proto)
that simulations or answers compiles read without reasons (`mismatch`,
`planned`, `stress`); exceptions extraction validates those entries against
each PDK's compiled `ledare.PdkList`.
"""

# ledare.bzl, the PDK packages, and the fixtures of Ledare's own tests load it.
visibility("//ledare/...")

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
#   gives the check's file that entry's reason (decisions/signoff.md,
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
    # the user (decisions/signoff.md, "A device's sizes are held to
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
    # symmetry test takes (decisions/signoff.md, "The symmetry test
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

# The kinds of what a target takes of a PDK package's estimates that an action
# reads, each a file of its extraction per process, `<pdk>/<kind>_estimates.binpb`
# (`TakenEstimates` in ledare/exceptions.proto), which holds the names that it
# declines and its figures, without reasons, and is empty for a target that
# takes none or has no exceptions file, so that a path or a byte of what a
# simulation reads changes only with what it reads: `mismatch`, which the
# spec checks' planning, the symmetry check's and the sweep deal; `stress`,
# which the spec checks' extracted fingers take; and `planned`, what the
# pool's planning reads (`plans`), which the target's answers files are
# compiled from (`_planned_answers` in ledare/ledare.bzl).
ESTIMATE_KINDS = ["mismatch", "planned", "stress"]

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
    (`name_<pdk>_signoff_data`), and the bench and verification views
    (`name_<pdk>_bench_view`, `name_<pdk>_prelayout_verification_view`,
    `name_<pdk>_verification_view`), which say what the target leaves out and
    why; the spec checks' actions get the kinds alone (the runner's
    `--unsimulated`, ledare/spec/simulation.bzl and report.bzl), so that an
    edit of a reason reruns no check's action.

    Args:
      unsimulated: A LedareBlockInfo's `unsimulated`, or a dict like it.

    Returns:
      A list of arguments.
    """
    return ["--unsimulated=%s|%s" % (kind, why) for kind, why in sorted(unsimulated.items())]
