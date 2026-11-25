"""A PDK's answers that a set of checks' programs reads, filled from
Ledare's estimates as those programs filled them in their processes
before, with the fill's record: a file of each PDK and set of readers
(`ANSWERS`), which an action writes (answers.py) and each of the set reads
in place of filling them (decisions/pdks_and_tools.md, "A check's figure
that the PDK leaves out is filled from Ledare's estimate ...")."""

load("//ledare:listing.bzl", "estimates_planned", "estimates_read_by")
load("//ledare:single_cpu.bzl", "single_cpu_action")
load("//ledare:users.bzl", "USERS")

visibility(USERS)

# The sets of readers, each a file of each PDK, by its name, each a struct of:
#
# - `catalogue`: whether its readers read the whole catalogue (`Signoff`),
#   the descriptor's answers with the PDK's sign-off file's, as a
#   SignoffAnswers (signoff_answers.proto), or the descriptor's answers
#   alone (`DescriptorSignoff`), as a DescriptorAnswers
#   (descriptor_answers.proto), which imports nothing of signoff.proto, as
#   they load no sign-off file;
# - `reader`: the reader of `ESTIMATE_READERS` (ledare/listing.bzl) whose
#   estimates of a check's figures fill it, or "" for none;
# - `planned`: whether the estimates that the pool's planning reads fill it
#   first, as the block takes them, so that a block that takes one has a
#   file of its own (`planned_answers` in ledare/ledare.bzl), and the
#   reader's others after them.
ANSWERS = {
    # The electromigration check's report, which holds every figure of the
    # limits that Ledare estimates.
    "electromigration": struct(catalogue = False, reader = "electromigration", planned = True),
    # The hot carrier check's report.
    "hot_carriers": struct(catalogue = True, reader = "hot_carriers", planned = False),
    # The matching check's.
    "matching": struct(catalogue = True, reader = "matching", planned = False),
    # The poly checks', each of its own guideline or figure.
    "narrow_poly": struct(catalogue = True, reader = "narrow_poly", planned = False),
    "poly_currents": struct(catalogue = True, reader = "poly_currents", planned = False),
    # The pool's planning, the electromigration check's and the hot carrier
    # check's, and every check that reads the pool, which find a use's
    # temperature covered by the columns that it reads.
    "pool": struct(catalogue = False, reader = "", planned = True),
    # The sign-off checks' action's (ledare/signoff/main.py).
    "signoff": struct(catalogue = True, reader = "signoff", planned = False),
    # The voltage check's and the diode bias check's, which holds a diode to
    # the voltage check's figure of its junction, read alike.
    "voltages": struct(catalogue = False, reader = "voltages", planned = False),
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
    read = estimates_read_by(pdk, traits.reader) if traits.reader else []
    columns = {name: True for name in planned}

    def part(name):
        return "//ledare/pdk:%s_%s_read_binpb" % (pdk, name)

    return struct(
        descriptor = "//ledare/pdk:%s_descriptor_binpb" % pdk,
        signoff = "//ledare/pdk:%s_signoff_binpb" % pdk if traits.catalogue else None,
        estimates = [part(name) for name in read if name not in columns],
        planned = [part(name) for name in planned],
    )

def answers_action(ctx, out, arguments = []):
    """Writes `out`, the answers of `ctx`'s attributes (`ANSWERS_ATTRS`).

    Args:
      ctx: The rule's context.
      out: The output File.
      arguments: What the block takes of the estimates that the pool's
        planning reads (`planned_estimate_arguments` in ledare/listing.bzl),
        without why.
    """
    signoff = [ctx.file.signoff] if ctx.file.signoff else []
    single_cpu_action(
        ctx,
        runner = ctx.attr._answers_tool[DefaultInfo].files_to_run,
        args = ["--descriptor=" + ctx.file.descriptor.path] +
               ["--signoff=" + f.path for f in signoff] +
               ["--estimate=" + f.path for f in ctx.files.estimates] +
               ["--planned=" + f.path for f in ctx.files.planned] +
               arguments + ["--out=" + out.path],
        inputs = [ctx.file.descriptor] + signoff + ctx.files.estimates + ctx.files.planned,
        outputs = [out],
        mnemonic = "LedareAnswers",
        progress_message = "Filling the PDK's answers of %{label} from Ledare's estimates",
    )

# The attributes from which `answers_action` writes a file, as
# `answers_inputs` names them.
ANSWERS_ATTRS = {
    "descriptor": attr.label(allow_single_file = [".binpb"], mandatory = True),
    "estimates": attr.label_list(allow_files = [".binpb"]),
    "planned": attr.label_list(allow_files = [".binpb"]),
    "signoff": attr.label(allow_single_file = [".binpb"]),
    "_answers_tool": attr.label(default = "//ledare/pdk:answers_tool", executable = True, cfg = "exec"),
}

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
