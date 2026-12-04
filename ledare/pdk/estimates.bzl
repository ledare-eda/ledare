# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rules for Ledare's PDK estimates:

- `estimates_listing_python`: `ESTIMATES` (ledare/listing.bzl) as generated
  Python constants, filtered by what each reader needs so an estimate of
  another kind reruns none of it;
- `split_estimates`: splits a compiled `ledare.Estimates` binary proto into
  one deterministic `ledare.PdkEstimate` binary per estimate (Rust
  `split_estimates.rs`);
- `estimate_part`: extracts the subset of a compiled `PdkEstimate` that a
  program reads (`estimate_part.py`).
"""

load("//ledare:internal.bzl", "INTERNAL")
load("//ledare:listing.bzl", "ESTIMATES", "ESTIMATE_READERS")

visibility(INTERNAL)

def estimate_fills(name):
    """What `name` fills in `ESTIMATES` (`signoff`, `mismatch`, `stress`, ...)."""
    return ESTIMATES[name].fills

def estimates_with_fills(names, fills):
    """Estimate names from `names` whose `ESTIMATES` entry fills `fills`."""
    return [name for name in names if ESTIMATES[name].fills == fills]

def _tuple(items):
    return "(" + "".join([repr(item) + ", " for item in items]).rstrip(" ") + ")"

def _estimates_listing_python_impl(ctx):
    fills = ctx.attr.fills
    reader = ctx.attr.reader
    plans = ctx.attr.plans
    if reader and reader not in ESTIMATE_READERS:
        fail("reader: %s is no reader of ESTIMATE_READERS in ledare/listing.bzl" % reader)
    entries = [
        "    %s: (%s, %s, %s, %s),\n" % (
            repr(name),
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
# Generated from ESTIMATES in ledare/listing.bzl; edit it there.

# %s: its name, what it fills, the field of the catalogue whose answer it
# fills, its figures and their unit.
ESTIMATES: dict[str, tuple[str, str, tuple[str, ...], str]] = {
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

def _split_estimates_impl(ctx):
    checked = ctx.actions.declare_file(ctx.label.name + ".checked")
    parts = {}
    for out in ctx.outputs.outs:
        key = out.basename.removeprefix(ctx.attr.prefix).removesuffix(".binpb")
        if ctx.attr.prefix + key + ".binpb" != out.basename:
            fail("%s: %s isn't %s<key>.binpb" % (ctx.label, out.basename, ctx.attr.prefix))
        parts[key] = out
    args = ctx.actions.args()
    args.add("--source=" + ctx.attr.source)
    args.add("--parts-from=" + ctx.attr.parts_from)
    for key, out in sorted(parts.items()):
        args.add("--part=%s=%s" % (key, out.path))
    args.add(ctx.file.src)
    args.add(checked)
    ctx.actions.run(
        executable = ctx.executable._tool,
        arguments = [args],
        inputs = [ctx.file.src],
        outputs = ctx.outputs.outs + [checked],
        mnemonic = "LedareSplitEstimates",
        progress_message = "Splitting %{input}",
    )
    return [
        DefaultInfo(
            files = depset(ctx.outputs.outs + [checked]),
            runfiles = ctx.runfiles(files = ctx.outputs.outs + [checked]),
        ),
        # Built with the target, so that a file whose keys aren't `outs`'
        # fails though it has none.
        OutputGroupInfo(_validation = depset([checked])),
    ]

# Splits `src`, a compiled `ledare.Estimates` binary proto, into one
# deterministic binary proto per estimate (`outs`, each `<prefix><key>.binpb`),
# so that an edit of one estimate reruns the readers of its binary alone, and a
# comment-only edit of the textproto reruns only its `binary_proto` compile.
# Fails, naming `source` and `parts_from`, where the file's estimate names
# aren't `outs`', each once; writes `<name>.checked` in the validation output
# group too, so that a file with no parts is still validated.
split_estimates = rule(
    implementation = _split_estimates_impl,
    attrs = {
        "outs": attr.output_list(),
        "parts_from": attr.string(mandatory = True),
        "prefix": attr.string(mandatory = True),
        "source": attr.string(mandatory = True),
        "src": attr.label(allow_single_file = [".binpb"], mandatory = True),
        "_tool": attr.label(
            default = "//ledare/pdk:split_estimates_tool",
            executable = True,
            cfg = "exec",
        ),
    },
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
        "_tool": attr.label(default = "//ledare/pdk:estimate_part_tool", executable = True, cfg = "exec"),
    },
)
