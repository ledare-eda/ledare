"""Check first-party SPDX notices in the repository's lint output group."""

def _spdx_headers_impl(ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".out")
    args = ctx.actions.args()
    args.add("check")
    args.add("--report", report)
    args.add("--source-root", ctx.files.srcs[0].owner.workspace_root)
    args.add_all(ctx.files.srcs)
    args.use_param_file("@%s", use_always = True)
    args.set_param_file_format("multiline")
    ctx.actions.run(
        executable = ctx.attr._checker[DefaultInfo].files_to_run,
        arguments = [args],
        inputs = ctx.files.srcs,
        outputs = [report],
        mnemonic = "SpdxHeaders",
        progress_message = "Checking first-party SPDX headers",
    )
    return [
        DefaultInfo(files = depset([report])),
        OutputGroupInfo(rules_lint_human = depset([report])),
    ]

spdx_headers = rule(
    implementation = _spdx_headers_impl,
    attrs = {
        "srcs": attr.label_list(allow_files = True, mandatory = True),
        "_checker": attr.label(
            default = ":spdx_headers_tool",
            executable = True,
            cfg = "exec",
        ),
    },
)
