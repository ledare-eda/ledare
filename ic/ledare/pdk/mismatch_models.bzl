"""A copy of a PDK's models in which the cells that vary take their mismatch
from each instance (see mismatch_models.py), for Monte Carlo samples."""

def _mismatch_models_impl(ctx):
    output = ctx.actions.declare_directory(ctx.label.name)
    root = ctx.file.root.dirname
    ctx.actions.run(
        executable = ctx.executable._tool,
        arguments = [
            "--descriptor=" + ctx.file.descriptor.path,
            "--root=" + root,
            "--variant=" + ctx.attr.variant,
            "--output=" + output.path,
        ],
        inputs = depset([ctx.file.descriptor, ctx.file.root], transitive = [ctx.attr.models[DefaultInfo].files]),
        outputs = [output],
        mnemonic = "LedareMismatchModels",
        progress_message = "Dealing the mismatch of %{label}",
    )
    return [DefaultInfo(files = depset([output]), runfiles = ctx.runfiles(files = [output]))]

# The models of `variant`, from `models` under the directory of `root` (its
# PDK_ROOT), with the cells that `descriptor` lists taking their mismatch
# from each instance: a directory laid out as the PDK's root, whose files
# Monte Carlo samples simulate with.
mismatch_models = rule(
    implementation = _mismatch_models_impl,
    attrs = {
        "descriptor": attr.label(allow_single_file = True, mandatory = True),
        "models": attr.label(mandatory = True),
        "root": attr.label(allow_single_file = True, mandatory = True),
        "variant": attr.string(mandatory = True),
        "_tool": attr.label(default = "//ic/ledare/pdk:mismatch_models_tool", executable = True, cfg = "exec"),
    },
)
