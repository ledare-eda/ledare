# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK's answers that a set of checks' programs reads, filled from
Ledare's estimates as those programs filled them in their processes
before, with the fill's record: a file of each PDK and set of readers
(`ANSWERS`), which an action writes (answers.py) and each of the set reads
in place of filling them (decisions/pdks_and_tools.md, "A check's figure
that the PDK leaves out is filled from Ledare's estimate ...")."""

load("//ledare:internal.bzl", "INTERNAL")
load(
    "//ledare:listing.bzl",
    "ESTIMATE_READERS",
    "estimates_planned",
    "estimates_read_by",
    "pdk_estimates_planned",
    "pdk_estimates_read_by",
)
load("//ledare:single_cpu.bzl", "single_cpu_action")

visibility(INTERNAL)

# The sets of readers, each a file of each PDK, by its name, each a struct of:
#
# - `catalogue`: whether its readers read the whole catalogue (`Signoff`),
#   the descriptor's answers with the PDK's sign-off file's, as a
#   SignoffAnswers (signoff_answers.proto), or the descriptor's answers
#   alone (`DescriptorSignoff`), as a DescriptorAnswers
#   (descriptor_answers.proto), which imports nothing of signoff.proto, as
#   they load no sign-off file;
# - `readers`: the readers of `ESTIMATE_READERS` (ledare/listing.bzl) whose
#   estimates of a check's figures fill it, in their names' order, none for
#   none;
# - `planned`: whether the estimates that the pool's planning reads fill it
#   first, as the block takes them, so that every block has a file of its
#   own (`_planned_answers` in ledare/ledare.bzl), compiled from its
#   extraction's file of what it takes of them, and the reader's others
#   after them.
ANSWERS = {
    # The electromigration check's report, which holds every figure of the
    # limits that Ledare estimates.
    "electromigration": struct(catalogue = False, readers = ["electromigration"], planned = True),
    # The hot carrier check's report.
    "hot_carriers": struct(catalogue = True, readers = ["hot_carriers"], planned = False),
    # The matching check's.
    "matching": struct(catalogue = True, readers = ["matching"], planned = False),
    # The poly checks', each of its own guideline or figure.
    "narrow_poly": struct(catalogue = True, readers = ["narrow_poly"], planned = False),
    "poly_currents": struct(catalogue = True, readers = ["poly_currents"], planned = False),
    # The pool's planning, the electromigration check's and the hot carrier
    # check's, and every check that reads the pool, which find a use's
    # temperature covered by the columns that it reads.
    "pool": struct(catalogue = False, readers = [], planned = True),
    # The sign-off checks' action's (ledare/signoff/program).
    "signoff": struct(catalogue = True, readers = ["signoff"], planned = False),
    # The sign-off table's, which reads every hazard's answer as the checks'
    # programs fill them, so every estimate of a check's figures, as no block
    # takes one (proposals/done/signoff_table_in_rust.md, "The answers: a set of
    # the table's own").
    "table": struct(catalogue = True, readers = sorted(ESTIMATE_READERS), planned = False),
    # The voltage check's and the diode bias check's, which holds a diode to
    # the voltage check's figure of its junction, read alike.
    "voltages": struct(catalogue = False, readers = ["voltages"], planned = False),
}

def answers_inputs(pdk, answers):
    """The labels of what `answers`' file of `pdk` is filled from.

    Args:
      pdk: The process.
      answers: A key of `ANSWERS`.

    Returns:
      A struct of `descriptor`, the PDK's compiled descriptor; `signoff`,
      its compiled sign-off file, or None; `estimates`, the read parts of
      the estimates of a check's figures that fill it after those that the
      pool's planning reads; and `planned`, those of the latter, each list
      in the order of the estimates' names.
    """
    traits = ANSWERS[answers]
    planned = estimates_planned(pdk) if traits.planned else []
    read = sorted({
        name: True
        for reader in traits.readers
        for name in estimates_read_by(pdk, reader)
    })
    columns = {name: True for name in planned}

    def part(name):
        return Label("//ledare/pdk:%s_%s_read_binpb" % (pdk, name))

    return struct(
        descriptor = Label("//ledare/pdk:%s_descriptor_binpb" % pdk),
        signoff = Label("//ledare/pdk:%s_signoff_binpb" % pdk) if traits.catalogue else None,
        estimates = [part(name) for name in read if name not in columns],
        planned = [part(name) for name in planned],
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
    planned = pdk_estimates_planned(pdk_info) if traits.planned else []
    read = sorted({
        name: True
        for reader in traits.readers
        for name in pdk_estimates_read_by(pdk_info, reader)
    })
    columns = {name: True for name in planned}
    return struct(
        descriptor = pdk_info.descriptor,
        signoff = pdk_info.signoff if traits.catalogue else None,
        estimates = [pdk_info.estimate_read_files[name] for name in read if name not in columns],
        planned = [pdk_info.estimate_read_files[name] for name in planned],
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
        progress_message = "Filling the PDK's answers of %{label} from Ledare's estimates",
    )

def answers_action(ctx, out, taken = None):
    """Writes `out`, the answers of `ctx`'s attributes (`ANSWERS_ATTRS`).

    Args:
      ctx: The rule's context.
      out: The output File.
      taken: A block's extraction's file of what it takes of the estimates
        that the pool's planning reads (`TakenEstimates`, the names and the
        figures, without why), or None for the PDK's own.
    """
    answers_action_files(
        ctx,
        out,
        descriptor = ctx.file.descriptor,
        signoff = ctx.file.signoff,
        estimates = ctx.files.estimates,
        planned = ctx.files.planned,
        taken = taken,
    )

ANSWERS_TOOL_ATTR = {
    "_answers_tool": attr.label(default = "//ledare/pdk:answers_tool", executable = True, cfg = "exec"),
}

# The attributes from which `answers_action` writes a file, as
# `answers_inputs` names them.
ANSWERS_ATTRS = dict(
    {
        "descriptor": attr.label(allow_single_file = [".binpb"], mandatory = True),
        "estimates": attr.label_list(allow_files = [".binpb"]),
        "planned": attr.label_list(allow_files = [".binpb"]),
        "signoff": attr.label(allow_single_file = [".binpb"]),
    },
    **ANSWERS_TOOL_ATTR
)

def _pdk_answers_impl(ctx):
    out = ctx.actions.declare_file(ctx.label.name + ".binpb")
    answers_action(ctx, out)
    return [DefaultInfo(files = depset([out]), runfiles = ctx.runfiles(files = [out]))]

_pdk_answers = rule(
    implementation = _pdk_answers_impl,
    attrs = ANSWERS_ATTRS,
)

def pdk_answers(name, pdk, answers, **kwargs):
    """`answers`' file of `pdk`, `<name>.binpb`, as no block takes an estimate.

    Args:
      name: The target.
      pdk: The process.
      answers: A key of `ANSWERS`.
      **kwargs: The rule's common attributes.
    """
    inputs = answers_inputs(pdk, answers)
    _pdk_answers(
        name = name,
        descriptor = inputs.descriptor,
        signoff = inputs.signoff,
        estimates = inputs.estimates,
        planned = inputs.planned,
        **kwargs
    )
