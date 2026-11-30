# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""A binary DRC report as a build output, including when violations exist."""

def _drc_check_impl(ctx):
    report = ctx.actions.declare_file(ctx.label.name + ".binpb")
    files = ctx.actions.declare_directory(ctx.label.name + "_files")
    args = ctx.actions.args()
    args.add("--pdk", ctx.attr.pdk)
    args.add("--gds", ctx.file.gds)
    if ctx.attr.named:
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

_drc_check = rule(
    implementation = _drc_check_impl,
    doc = "Run every configured deck; violations are data, tool failures fail the action.",
    attrs = {
        "gds": attr.label(mandatory = True, allow_single_file = [".gds"]),
        # Whether the caller named a top, "" among them (`drc_check`).
        "named": attr.bool(),
        "pdk": attr.string(mandatory = True, values = ["sky130A", "gf180mcuD"]),
        "top": attr.string(),
        "_check": attr.label(default = "//third_party/drc:check", executable = True, cfg = "exec"),
    },
)

def drc_check(name, gds, pdk, top = None, **kwargs):
    """Run every configured deck on `gds` as a build action.

    Violations are data; tool failures fail the action.

    Args:
      name: The target, whose report is `<name>.binpb`.
      gds: The GDS to check.
      pdk: The PDK whose decks check it.
      top: The cell to check, passed as given, "" too, which the program
        refuses; by default None, the GDS's one top cell, as a GDS that a
        build action makes has a top that its action names.
      **kwargs: The rule's common attributes, as `testonly`.
    """
    _drc_check(
        name = name,
        gds = gds,
        pdk = pdk,
        # Only None stands for no top: any other value is the rule's to
        # check, as a top of no string, 0 or False, was refused before.
        top = "" if top == None else top,
        named = top != None,
        **kwargs
    )
