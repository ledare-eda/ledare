"""Single-CPU actions for operating-point planning and mismatch calibration."""

load("//ic/ledare:single_cpu.bzl", "single_cpu_action")

def _plan_impl(ctx):
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = ctx.attr.args + [
            "--params=" + ctx.file.params.path,
            "--circuit=" + ctx.file.circuit.path,
            "--extracted=" + ctx.file.extracted.path,
            "--out=" + ctx.outputs.out.path,
        ],
        inputs = ctx.files.params + ctx.files.circuit + ctx.files.extracted,
        outputs = [ctx.outputs.out],
        timeout = ctx.attr.timeout,
        mnemonic = "SymmetryPlan",
    )
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

calibration_plan = rule(
    implementation = _plan_impl,
    attrs = {
        "args": attr.string_list(),
        "circuit": attr.label(allow_single_file = True, mandatory = True),
        "extracted": attr.label(allow_single_file = True, mandatory = True),
        "params": attr.label(allow_single_file = True, mandatory = True),
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
        "timeout": attr.int(mandatory = True),
        "_timeout": attr.label(default = "//tools/python:timeout", executable = True, cfg = "exec"),
    },
    outputs = {"out": "%{name}.binpb"},
)

def _batch_impl(ctx):
    single_cpu_action(
        ctx,
        runner = ctx.attr.runner[DefaultInfo].files_to_run,
        args = [
            "--pdk=" + ctx.attr.pdk,
            "--plan=" + ctx.file.plan.path,
            "--index=" + str(ctx.attr.index),
            "--count=" + str(ctx.attr.count),
            "--out=" + ctx.outputs.out.path,
        ],
        inputs = [ctx.file.plan],
        outputs = [ctx.outputs.out],
        timeout = ctx.attr.timeout,
        mnemonic = "SymmetryCalibration",
    )
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

calibration_batch = rule(
    implementation = _batch_impl,
    attrs = {
        "count": attr.int(mandatory = True),
        "index": attr.int(mandatory = True),
        "pdk": attr.string(mandatory = True),
        "plan": attr.label(allow_single_file = True, mandatory = True),
        "runner": attr.label(executable = True, cfg = "exec", mandatory = True),
        "timeout": attr.int(mandatory = True),
        "_timeout": attr.label(default = "//tools/python:timeout", executable = True, cfg = "exec"),
    },
    outputs = {"out": "%{name}.binpb"},
)
