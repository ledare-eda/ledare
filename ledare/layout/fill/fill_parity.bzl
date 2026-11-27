"""The Rust fill's parity with fill.py's (proposals/layout_in_rust.md, step
10a): on each layout, the fill program (`:fill_program`) run on its drawn
GDS, its cells and its circuit, as its fill action runs fill_layout.py, the
generators run once, and its GDS held to the layout's, byte for byte.
Applied from the command line to layouts, each of which it fills again:

    bazel build --aspects=//ledare/layout/fill:fill_parity.bzl%fill_parity \\
        --output_groups=fill_parity <layouts>
"""

load("//ledare/layout:layout.bzl", "LedareLayoutInfo")

def _fill_parity_impl(target, ctx):
    if LedareLayoutInfo not in target or OutputGroupInfo not in target:
        return []
    info = target[LedareLayoutInfo]
    drawn = [f for f in target[OutputGroupInfo].gds.to_list() if f.basename.endswith("_drawn.gds")]
    if len(drawn) != 1:
        return []
    stem = info.gds.basename.removesuffix(".gds")
    filled = ctx.actions.declare_file(stem + "_rust_filled.gds")
    klayout = ctx.attr._klayout[DefaultInfo].files_to_run
    magic = ctx.attr._magic[DefaultInfo].files_to_run
    ctx.actions.run(
        executable = ctx.attr._fill[DefaultInfo].files_to_run,
        tools = [klayout, magic],
        arguments = [
            "--drawn=" + drawn[0].path,
            "--cells=" + info.cells.path,
            "--circuit=" + info.circuit.path,
            "--pdk=" + info.pdk,
            "--klayout=" + klayout.executable.path,
            "--magic=" + magic.executable.path,
            "--gds=" + filled.path,
        ],
        inputs = [drawn[0], info.cells, info.circuit],
        outputs = [filled],
        use_default_shell_env = True,
        mnemonic = "LedareFillParity",
        progress_message = "Filling the layout of %{label} by the Rust fill",
    )
    same = ctx.actions.declare_file(stem + "_fill_parity.txt")
    ctx.actions.run_shell(
        inputs = [info.gds, filled],
        outputs = [same],
        arguments = [info.gds.path, filled.path, same.path],
        command = 'if cmp -s "$1" "$2"; then echo same > "$3"; else ' +
                  'echo "the Rust fill differs from fill.py\'s: $2 against $1" >&2; exit 1; fi',
        mnemonic = "LedareFillParityCompare",
        progress_message = "Comparing the Rust fill of %{label} with fill.py's",
    )
    return [OutputGroupInfo(fill_parity = depset([same]))]

fill_parity = aspect(
    implementation = _fill_parity_impl,
    attrs = {
        "_fill": attr.label(default = "//ledare/layout/fill:fill_program", executable = True, cfg = "exec"),
        "_klayout": attr.label(default = "//tools/klayout:strmrun", executable = True, cfg = "exec"),
        "_magic": attr.label(default = "//tools/magic", executable = True, cfg = "exec"),
    },
)
