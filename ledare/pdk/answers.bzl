# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK's answers that a set of checks' programs reads, filled from the PDK
package's estimates as those programs filled them in their processes before,
with the fill's record: a file of each PDK and set of readers (`ANSWERS`),
which an action writes (answers.py) and each of the set reads in place of
filling them (decisions/pdks_and_tools.md, "What a PDK doesn't publish, the
PDK package may estimate ...")."""

load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:pdk_checks.bzl", "PdkEstimateInfo")
load("//ledare:single_cpu.bzl", "single_cpu_action")

visibility(INTERNAL)

# The catalogue (`Signoff`) hazards whose estimates fill the `"signoff"`
# answers set, which the sign-off program read until it took its own
# configuration (`signoff_tool` of ledare/toolbox/signoff/tools.bzl,
# proposals/pdk_packages.md, "Step 2's toolbox split", 2.17), and which the
# sign-off tool's agreement test holds that configuration to until 2.18. The
# sign-off tool's configuration is filled from the estimates of these hazards
# alone too, so that the move fills nothing that the set left unfilled.
SIGNOFF_ANSWERS = (
    "contact_coverage",
    "mos_capacitor_area",
    "redundant_cuts",
    "speed_critical_fanout",
    "tap_contacts",
    "well_bias",
)

# The sets of readers, each a file of each PDK, by its name, each a struct of:
#
# - `catalogue`: whether its readers read the whole catalogue (`Signoff`),
#   the descriptor's answers with the PDK's sign-off file's, as a
#   SignoffAnswers (signoff_answers.proto), or the descriptor's answers
#   alone (`DescriptorSignoff`), as a DescriptorAnswers
#   (descriptor_answers.proto), which imports nothing of signoff.proto, as
#   they load no sign-off file;
# - `answers_fields`: catalogue (`Signoff`) fields whose sign-off estimates
#   fill this answers set, or None when `all_signoff` is True;
# - `all_signoff`: whether every `fills == "signoff"` estimate of the PDK
#   fills this answers set (the sign-off table's);
# - `planned`: whether the estimates that a simulation pool's planning reads
#   (`plans = True`) fill it first, as the block takes them, so that every
#   block has a file of its own (`_planned_answers` in ledare/ledare.bzl),
#   compiled from its extraction's file of what it takes of them, and the
#   reader's others after them.
ANSWERS = {
    # The electromigration check's report, which holds every figure of the
    # limits that the PDK package estimates.
    "electromigration": struct(catalogue = False, answers_fields = ("electromigration",), all_signoff = False, planned = True),
    # The hot carrier check's report.
    "hot_carriers": struct(catalogue = True, answers_fields = ("hot_carriers",), all_signoff = False, planned = False),
    # The matching check's.
    "matching": struct(catalogue = True, answers_fields = ("matching",), all_signoff = False, planned = False),
    # Kept only for `signoff_table_rust_test` (`whole_table_tests.rs`, which
    # reads a minimal answers set) until 2.18 drops `ANSWERS`; the poly
    # checks read their own `PolyCurrentsConfig` since step 2.15b.
    "poly_currents": struct(catalogue = True, answers_fields = ("poly_currents",), all_signoff = False, planned = False),
    # The pool's planning, the electromigration check's and the hot carrier
    # check's, and every check that reads the pool, which find a use's
    # temperature covered by the columns that it reads.
    "pool": struct(catalogue = False, answers_fields = (), all_signoff = False, planned = True),
    # The catalogue filled as the sign-off checks' action read it until 2.17,
    # which reads the sign-off tool's own configuration now: the tests that
    # read the catalogue so, and the tool's agreement test, which holds the
    # tool's configuration to it (ledare/toolbox/signoff/program).
    "signoff": struct(catalogue = True, answers_fields = SIGNOFF_ANSWERS, all_signoff = False, planned = False),
    # The sign-off table's, which reads every hazard's answer as the checks'
    # programs fill them, so every estimate of a check's figures, as no block
    # takes one (proposals/done/signoff_table_in_rust.md, "The answers: a set of
    # the table's own").
    "table": struct(catalogue = True, answers_fields = (), all_signoff = True, planned = False),
}

def _select_estimates(estimates, answers):
    """Selects estimate read-part Files for `answers` from `PdkEstimateInfo`s."""
    traits = ANSWERS[answers]
    planned = sorted(
        [est for est in estimates if est.plans],
        key = lambda est: est.name,
    ) if traits.planned else []
    read = sorted(
        [
            est
            for est in estimates
            if est.fills == "signoff" and (traits.all_signoff or est.answers in traits.answers_fields)
        ],
        key = lambda est: est.name,
    )
    columns = {est.name: True for est in planned}
    return struct(
        estimates = [est.file for est in read if est.name not in columns],
        planned = [est.file for est in planned],
    )

def answers_inputs_from_pdk(pdk_info, answers):
    """The Files of what `answers`' file of `pdk_info` is filled from.

    Args:
      pdk_info: A `PdkInfo` provider.
      answers: A key of `ANSWERS`.

    Returns:
      A struct of `descriptor`, `signoff` (or None), `estimates` (list of Files),
      and `planned` (list of Files), in the order of the estimates' names.
    """
    traits = ANSWERS[answers]
    selected = _select_estimates(pdk_info.estimates, answers)
    return struct(
        descriptor = pdk_info.descriptor,
        signoff = pdk_info.signoff if traits.catalogue else None,
        estimates = selected.estimates,
        planned = selected.planned,
    )

def pool_answers_inputs(pdk_info):
    """The Files of what a block's answers file of the pools' programs is filled from.

    The `pool` set's, of the PDK's layout pools' entries (`PdkInfo.pools`) in
    place of the set's choice of `PdkInfo.estimates`: the PDK's descriptor and
    the estimates that the pools' planning reads, their entries' `estimates`,
    in their names' order, which `ledare_pdk` holds every pool to list alike
    (proposals/pdk_packages.md, "Step 2's toolbox split", 2.13).

    Args:
      pdk_info: A `PdkInfo` provider that lists a layout pool.

    Returns:
      A struct as `answers_inputs_from_pdk`'s: `descriptor`, `signoff`
      (None), `estimates` (empty) and `planned`.
    """
    names = {name: True for pool in pdk_info.pools for name in pool.estimates}
    return struct(
        descriptor = pdk_info.descriptor,
        signoff = None,
        estimates = [],
        planned = [
            est.file
            for est in sorted(pdk_info.estimates, key = lambda est: est.name)
            if est.name in names
        ],
    )

def answers_action_files(ctx, out, descriptor, signoff, estimates, planned, taken = None):
    """Writes `out` from explicit File inputs (`answers_inputs_from_pdk`)."""
    signoff_files = [signoff] if signoff else []
    taken_files = [taken] if taken else []
    single_cpu_action(
        ctx,
        runner = ctx.attr._answers_tool[DefaultInfo].files_to_run,
        args = ["--descriptor=" + descriptor.path] +
               ["--signoff=" + f.path for f in signoff_files] +
               ["--estimate=" + f.path for f in estimates] +
               ["--planned=" + f.path for f in planned] +
               ["--taken-estimates=" + f.path for f in taken_files] + ["--out=" + out.path],
        inputs = [descriptor] + signoff_files + estimates + planned + taken_files,
        outputs = [out],
        mnemonic = "LedareAnswers",
        progress_message = "Filling the PDK's answers of %{label} from the PDK package's estimates",
    )

def signoff_tool_answers_action(ctx, out, descriptor, config, estimates):
    """Writes `out`, a sign-off tool's configuration filled from `estimates`.

    The `SignoffToolConfig` `config`, a PDK's own file, with each figure of
    its hazards that it leaves out filled from `estimates` (Files of the
    estimates' read parts, in their names' order) and the fill's records, as
    answers.py fills the catalogue (`--signoff-tool`); `descriptor` names the
    PDK whose estimates they are. Of a rule with `ANSWERS_TOOL_ATTR`.
    """
    single_cpu_action(
        ctx,
        runner = ctx.attr._answers_tool[DefaultInfo].files_to_run,
        args = ["--descriptor=" + descriptor.path, "--signoff-tool=" + config.path] +
               ["--estimate=" + f.path for f in estimates] + ["--out=" + out.path],
        inputs = [descriptor, config] + estimates,
        outputs = [out],
        mnemonic = "LedareAnswers",
        progress_message = "Filling the sign-off tool's configuration of %{label} from the PDK package's estimates",
    )

ANSWERS_TOOL_ATTR = {
    "_answers_tool": attr.label(default = "//ledare/pdk:answers_tool", executable = True, cfg = "exec"),
}

def _pdk_answers_impl(ctx):
    traits = ANSWERS[ctx.attr.answers]
    if traits.catalogue and ctx.file.signoff == None:
        fail("%s: answers set %r reads the catalogue and requires `signoff`" % (ctx.label, ctx.attr.answers))
    estimates = [target[PdkEstimateInfo] for target in ctx.attr.estimates]
    selected = _select_estimates(estimates, ctx.attr.answers)
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    answers_action_files(
        ctx,
        out,
        descriptor = ctx.file.descriptor,
        signoff = ctx.file.signoff if traits.catalogue else None,
        estimates = selected.estimates,
        planned = selected.planned,
    )
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

pdk_answers = rule(
    implementation = _pdk_answers_impl,
    doc = """Compiles a PDK's answers file `<name>.binpb` for one `ANSWERS` set from `ledare_estimate` providers.""",
    attrs = dict(
        {
            "answers": attr.string(
                mandatory = True,
                values = sorted(ANSWERS),
                doc = "Key of `ANSWERS` naming the reader set.",
            ),
            "descriptor": attr.label(
                allow_single_file = [".binpb"],
                mandatory = True,
                doc = "Compiled PDK descriptor `.binpb`.",
            ),
            "estimates": attr.label_list(
                providers = [PdkEstimateInfo],
                doc = "The PDK package's `ledare_estimate` targets.",
            ),
            "signoff": attr.label(
                allow_single_file = [".binpb"],
                doc = "Compiled PDK sign-off catalogue `.binpb` (required when `ANSWERS[answers].catalogue` is True).",
            ),
        },
        **ANSWERS_TOOL_ATTR
    ),
)
