"""`ESTIMATES` (ic/ledare/listing.bzl) as generated Python constants: each
estimate's name, the PDKs that have it, what it fills, the field of the
catalogue whose answer it fills, its figures and their unit, of every
estimate, or of those that fill one field of `PdkEstimate.fills`, or of
those of a check's figures that a reader of them reads
(`ESTIMATE_READERS`), or of those that the pool's planning reads
(`plans`), so that a program that reads estimates of one kind carries a
listing of that kind alone, and an estimate of another kind reruns none
of it."""

load("//ic/ledare:listing.bzl", "ESTIMATES", "ESTIMATE_READERS")
load("//ic/ledare:users.bzl", "USERS")

visibility(USERS)

def _tuple(items):
    return "(" + "".join([repr(item) + ", " for item in items]).rstrip(" ") + ")"

def _estimates_listing_python_impl(ctx):
    fills = ctx.attr.fills
    reader = ctx.attr.reader
    plans = ctx.attr.plans
    if reader and reader not in ESTIMATE_READERS:
        fail("reader: %s is no reader of ESTIMATE_READERS in ic/ledare/listing.bzl" % reader)
    entries = [
        "    %s: (%s, %s, %s, %s, %s),\n" % (
            repr(name),
            _tuple(estimate.pdks),
            repr(estimate.fills),
            repr(estimate.answers),
            _tuple(estimate.figures),
            repr(estimate.unit),
        )
        for name, estimate in sorted(ESTIMATES.items())
        if (not fills or estimate.fills == fills) and
           (not reader or (estimate.fills == "signoff" and estimate.answers in ESTIMATE_READERS[reader])) and
           (not plans or estimate.plans)
    ]
    if plans:
        which = "Each estimate that the pool's planning reads"
    elif reader:
        which = "Each estimate of a check's figures that %s reads" % reader
    elif fills:
        which = "Each estimate that fills `%s`" % fills
    else:
        which = "Each estimate"
    ctx.actions.write(ctx.outputs.out, """\
# Generated from ESTIMATES in ic/ledare/listing.bzl; edit it there.

# %s: its name, the PDKs that have it, what it
# fills, the field of the catalogue whose answer it fills, its figures and
# their unit.
ESTIMATES: dict[str, tuple[tuple[str, ...], str, str, tuple[str, ...], str]] = {
""" % which + "".join(entries) + "}\n")
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

# `ESTIMATES` as `<name>.py`, whose `ESTIMATES` holds every estimate, or
# with `fills` those that fill it alone, or with `reader` those of a
# check's figures that the reader of `ESTIMATE_READERS` reads, or with
# `plans` those that the pool's planning reads.
estimates_listing_python = rule(
    implementation = _estimates_listing_python_impl,
    attrs = {
        "fills": attr.string(),
        "plans": attr.bool(),
        "reader": attr.string(),
    },
    outputs = {"out": "%{name}.py"},
)

def _estimate_part_impl(ctx):
    ctx.actions.run(
        executable = ctx.executable._tool,
        arguments = ["--keep=" + field for field in ctx.attr.keep] + [
            "--clear=" + field
            for field in ctx.attr.clear
        ] + [ctx.file.src.path, ctx.outputs.out.path],
        inputs = [ctx.file.src],
        outputs = [ctx.outputs.out],
        mnemonic = "LedareEstimatePart",
        progress_message = "Extracting %{output}",
    )
    return [DefaultInfo(files = depset([ctx.outputs.out]), runfiles = ctx.runfiles(files = [ctx.outputs.out]))]

# The part of `src`, a compiled estimate, that a program reads, as `out`:
# the fields of `keep` without those of `clear` (estimate_part.py), so that
# an edit of the rest of the estimate reruns this action alone, whose
# output stays the same.
estimate_part = rule(
    implementation = _estimate_part_impl,
    attrs = {
        "clear": attr.string_list(),
        "keep": attr.string_list(mandatory = True),
        "out": attr.output(mandatory = True),
        "src": attr.label(allow_single_file = [".binpb"], mandatory = True),
        "_tool": attr.label(default = "//ic/ledare/pdk:estimate_part_tool", executable = True, cfg = "exec"),
    },
)
