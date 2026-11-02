"""A binary DRC report as a build output, including when violations exist."""

def _drc_check_impl(ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".binpb")
    files = ctx.actions.declare_directory(ctx.label.name + "_files")
    args = ctx.actions.args()
    args.add("--pdk", ctx.attr.pdk)
    args.add("--gds", ctx.file.gds)
    args.add("--top", ctx.attr.top)
    args.add("--report", report)
    args.add("--files", files.path)
    ctx.actions.run(
        executable = ctx.attr._check[DefaultInfo].files_to_run,
        arguments = [args],
        inputs = [ctx.file.gds],
        outputs = [report, files],
        # Tool launchers find bash through the same PATH as genrules.
        use_default_shell_env = True,
        env = {"OMP_NUM_THREADS": "1"},
        mnemonic = "DrcCheck",
        progress_message = "Checking %{label} with the PDK's decks",
    )
    return [DefaultInfo(files = depset([report]), data_runfiles = ctx.runfiles(files = [report, files])), OutputGroupInfo(native_reports = depset([files]))]

drc_check = rule(
    implementation = _drc_check_impl,
    doc = "Run every configured deck; violations are data, tool failures fail the action.",
    attrs = {
        "gds": attr.label(mandatory = True, allow_single_file = [".gds"]),
        "pdk": attr.string(mandatory = True, values = ["sky130A", "gf180mcuD"]),
        "top": attr.string(mandatory = True),
        "_check": attr.label(default = "//ic/drc:check", executable = True, cfg = "exec"),
    },
)
