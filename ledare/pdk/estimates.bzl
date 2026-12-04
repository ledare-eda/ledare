# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Rules for a PDK package's estimates:

- `split_estimates`: splits a compiled `ledare.Estimates` binary proto into
  one deterministic `ledare.PdkEstimate` binary per estimate (Rust
  `split_estimates.rs`);
- `estimate_part`: extracts the subset of a compiled `PdkEstimate` that a
  program reads (`estimate_part.py`).
"""

load("//ledare:internal.bzl", "INTERNAL")

visibility(INTERNAL)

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
