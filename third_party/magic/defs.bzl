# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Bazel rules for the Magic build in //third_party/magic."""

def _runfile_path(ctx, file):
    """Returns the path of `file` below a runfiles root."""
    if file.short_path.startswith("../"):
        return file.short_path[3:]
    return ctx.workspace_name + "/" + file.short_path

def _substituted_impl(ctx):
    ctx.actions.expand_template(
        template = ctx.file.src,
        output = ctx.outputs.out,
        substitutions = ctx.attr.substitutions,
    )
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

substituted = rule(
    implementation = _substituted_impl,
    doc = "`src` with each key of `substitutions` replaced by its value, as Magic's makefiles do with sed.",
    attrs = {
        "out": attr.output(mandatory = True),
        "src": attr.label(allow_single_file = True, mandatory = True),
        "substitutions": attr.string_dict(),
    },
)

def _renamed_impl(ctx):
    ctx.actions.symlink(output = ctx.outputs.out, target_file = ctx.file.src)
    return [DefaultInfo(files = depset([ctx.outputs.out]))]

renamed = rule(
    implementation = _renamed_impl,
    doc = "`src` under another name, e.g. a Python script without the .py that py_binary needs.",
    attrs = {
        "out": attr.output(mandatory = True),
        "src": attr.label(allow_single_file = True, mandatory = True),
    },
)

def _magic_binary_impl(ctx):
    # Magic finds its Tcl scripts and runtime files in $CAD_ROOT/magic/tcl
    # and $CAD_ROOT/magic/sys; these place them there in the runfiles.
    cad_root = "/".join([
        part
        for part in [ctx.label.package, ctx.label.name + ".cad"]
        if part
    ])
    symlinks = {}
    for file in ctx.files.tcl + [ctx.file.tclmagic, ctx.executable.magicdnull]:
        symlinks[cad_root + "/magic/tcl/" + file.basename] = file
    for file in ctx.files.sys:
        symlinks[cad_root + "/magic/sys/" + file.basename] = file

    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.expand_template(
        template = ctx.file._launcher,
        output = executable,
        is_executable = True,
        substitutions = {
            "%{cad_root}": ctx.workspace_name + "/" + cad_root,
            "%{tcl_library}": _runfile_path(ctx, ctx.file.tcl_init).rpartition("/")[0],
            "%{workspace}": ctx.workspace_name,
        },
    )
    runfiles = ctx.runfiles(
        files = ctx.files.tcl_library,
        symlinks = symlinks,
    ).merge(ctx.attr.magicdnull[DefaultInfo].default_runfiles)
    return [DefaultInfo(executable = executable, runfiles = runfiles)]

magic_binary = rule(
    implementation = _magic_binary_impl,
    doc = """Magic in batch mode (`magic -dnull`), with its runtime files and
Tcl's script library in its runfiles.""",
    executable = True,
    attrs = {
        "magicdnull": attr.label(
            doc = "Magic's Tcl interpreter for batch mode, without Tk.",
            executable = True,
            cfg = "target",
            mandatory = True,
        ),
        "sys": attr.label_list(
            doc = "Files for $CAD_ROOT/magic/sys: tech, display style, colour map, glyph and font files.",
            allow_files = True,
        ),
        "tcl": attr.label_list(
            doc = "Tcl scripts for $CAD_ROOT/magic/tcl, magic.tcl among them.",
            allow_files = True,
        ),
        "tcl_init": attr.label(
            doc = "Tcl's init.tcl, in the directory TCL_LIBRARY names.",
            allow_single_file = True,
            mandatory = True,
        ),
        "tcl_library": attr.label_list(
            doc = "Tcl's script library.",
            allow_files = True,
        ),
        "tclmagic": attr.label(
            doc = "Magic as a Tcl extension, which magic.tcl loads.",
            allow_single_file = True,
            mandatory = True,
        ),
        "_launcher": attr.label(
            allow_single_file = True,
            default = Label("//third_party/magic:magic.sh.tpl"),
        ),
    },
)
