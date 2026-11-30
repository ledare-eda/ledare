# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Bazel rules that wrap the pinned ngspice and run SPICE decks through it."""

def _runfile_path(ctx, file):
    """Returns the path of `file` below a runfiles root."""
    if file.short_path.startswith("../"):
        return file.short_path[3:]
    return ctx.workspace_name + "/" + file.short_path

def _dirname(path):
    return path.rpartition("/")[0]

def _ngspice_binary_impl(ctx):
    code_model_directories = {
        _dirname(_runfile_path(ctx, code_model)): None
        for code_model in ctx.files.code_models
    }
    if len(code_model_directories) != 1:
        fail("the code models must share one directory, got: {}".format(
            ", ".join(code_model_directories.keys()),
        ))

    executable = ctx.actions.declare_file(ctx.label.name)
    ctx.actions.expand_template(
        template = ctx.file._launcher,
        output = executable,
        is_executable = True,
        substitutions = {
            "%{code_models}": code_model_directories.keys()[0],
            "%{ngspice}": _runfile_path(ctx, ctx.executable.ngspice),
            "%{scripts}": _dirname(_runfile_path(ctx, ctx.file.spinit)),
        },
    )

    runfiles = ctx.runfiles(
        files = [ctx.executable.ngspice, ctx.file.spinit] + ctx.files.code_models,
    ).merge(ctx.attr.ngspice[DefaultInfo].default_runfiles)

    return [DefaultInfo(executable = executable, runfiles = runfiles)]

ngspice_binary = rule(
    implementation = _ngspice_binary_impl,
    doc = "An ngspice that finds its init file and XSPICE code models in its runfiles.",
    executable = True,
    attrs = {
        "code_models": attr.label_list(
            doc = "The XSPICE code model libraries `spinit` loads.",
            allow_files = True,
            mandatory = True,
        ),
        "ngspice": attr.label(
            doc = "The ngspice executable.",
            executable = True,
            cfg = "target",
            mandatory = True,
        ),
        "spinit": attr.label(
            doc = "The init file, which loads the code models from `$NGSPICE_CODEMODEL_DIR`.",
            allow_single_file = True,
            mandatory = True,
        ),
        "_launcher": attr.label(
            allow_single_file = True,
            default = Label("//third_party/ngspice:ngspice.sh.tpl"),
        ),
    },
)

def _ngspice_sim_impl(ctx):
    working_directory = ctx.attr.working_directory
    prefix = working_directory + "/" if working_directory else ""

    log = ctx.actions.declare_file(ctx.label.name + ".log")
    outs = [ctx.actions.declare_file(prefix + out) for out in ctx.attr.outs]

    # ngspice resolves the file names in a deck against its working directory,
    # so it is started in the directory the declared outputs are relative to
    # and writes them in place.
    run_directory = "/".join(
        [part for part in [ctx.bin_dir.path, ctx.label.package, working_directory] if part],
    )

    args = ctx.actions.args()
    args.add(ctx.executable._ngspice)
    args.add(ctx.file.netlist)
    args.add(log)
    args.add(run_directory)

    ctx.actions.run_shell(
        # -n keeps the developer's own ~/.spiceinit out of the result.
        command = """\
set -euo pipefail
ngspice="${PWD}/$1"
netlist="${PWD}/$2"
log="${PWD}/$3"
mkdir -p "$4"
cd "$4"
if ! "${ngspice}" -n -b "${netlist}" > "${log}" 2>&1; then
    cat "${log}" >&2
    exit 1
fi
""",
        arguments = [args],
        inputs = [ctx.file.netlist],
        outputs = [log] + outs,
        tools = [ctx.executable._ngspice],
        mnemonic = "NgspiceSim",
        progress_message = "Simulating %{label}",
    )

    return [DefaultInfo(files = depset(outs + [log]))]

ngspice_sim = rule(
    implementation = _ngspice_sim_impl,
    doc = """Runs `ngspice -b` on a deck and collects the files it writes.

ngspice exits successfully after most errors in a `.control` script, so a
passing run only shows that the deck parsed. Declare what the deck is meant to
write in `outs`: Bazel then fails the build when one of them is missing.""",
    attrs = {
        "netlist": attr.label(
            doc = "The SPICE deck to run, including its `.control` section.",
            allow_single_file = True,
            mandatory = True,
        ),
        "outs": attr.string_list(
            doc = "Files the deck writes, relative to `working_directory`.",
        ),
        "working_directory": attr.string(
            doc = "Directory, relative to this package, that ngspice runs in.",
        ),
        "_ngspice": attr.label(
            default = Label("//third_party/ngspice"),
            executable = True,
            cfg = "exec",
        ),
    },
)
