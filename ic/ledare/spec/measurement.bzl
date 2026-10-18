"""One-CPU simulation batches with declared outputs, suitable for RBE."""

load("//ic/ledare:single_cpu.bzl", "single_cpu_action")

def _measurement_batch_impl(ctx):
    args = list(ctx.attr.args)
    args.append("--input-paths")
    args.append("--params=" + ctx.file.params.path)
    if ctx.file.extracted:
        args.append("--extracted=" + ctx.file.extracted.path)
        args.append("--lvs=" + ctx.file.lvs.path)
    args.append("--measurement-batch-index=" + str(ctx.attr.index))
    args.append("--measurement-batch-count=" + str(ctx.attr.count))
    args.append("--measurement-output=" + ctx.outputs.out.path)
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = args,
        inputs = ctx.files.params + ctx.files.extracted + ctx.files.lvs,
        outputs = [ctx.outputs.out],
        timeout = ctx.attr.timeout,
        mnemonic = "SpecMeasurement",
    )
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

measurement_batch = rule(
    implementation = _measurement_batch_impl,
    attrs = {
        "args": attr.string_list(),
        "count": attr.int(mandatory = True),
        "extracted": attr.label(allow_single_file = True),
        "index": attr.int(mandatory = True),
        "lvs": attr.label(allow_single_file = True),
        "params": attr.label(allow_single_file = True, mandatory = True),
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
        "timeout": attr.int(mandatory = True),
        "_timeout": attr.label(
            default = "//tools/python:timeout",
            executable = True,
            cfg = "exec",
        ),
    },
    outputs = {"out": "%{name}.binpb"},
)
