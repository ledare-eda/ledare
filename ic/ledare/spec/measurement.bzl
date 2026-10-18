"""One-CPU simulation batches with declared outputs, suitable for RBE."""

def _resources(_os, _inputs):
    return {"cpu": 1, "memory": 512}

def _measurement_batch_impl(ctx):
    args = ctx.actions.args()
    args.add("--seconds=" + str(ctx.attr.timeout))
    args.add("--")
    args.add(ctx.executable.runner)
    args.add_all(ctx.attr.args)
    args.add("--input-paths")
    args.add("--params=" + ctx.file.params.path)
    if ctx.file.extracted:
        args.add("--extracted=" + ctx.file.extracted.path)
        args.add("--lvs=" + ctx.file.lvs.path)
    args.add("--measurement-batch-index=" + str(ctx.attr.index))
    args.add("--measurement-batch-count=" + str(ctx.attr.count))
    args.add("--measurement-output=" + ctx.outputs.out.path)
    ctx.actions.run(
        executable = ctx.attr._timeout[DefaultInfo].files_to_run,
        tools = [ctx.attr.runner[DefaultInfo].files_to_run],
        arguments = [args],
        inputs = ctx.files.params + ctx.files.extracted + ctx.files.lvs,
        outputs = [ctx.outputs.out],
        env = {
            "LEDARE_WORKERS": "1",
            "MKL_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
        },
        resource_set = _resources,
        mnemonic = "MonteCarlo",
        progress_message = "Measuring %{label}",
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
