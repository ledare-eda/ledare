"""The parity of the extraction's program in Rust with extraction.py's
(proposals/layout_in_rust.md, steps 11c-1b and 11c-2): on each extraction,
the layout extracted again by the Rust, the same text as the action's
netlist, each transistor's diffusion and its marks included
(ledare/layout/extract_parity.py), which fails on a difference. Applied from
the command line to extractions:

    bazel build \\
        --aspects=//ledare/layout:extract_parity.bzl%extract_parity \\
        --output_groups=extract_parity <extractions>
"""

load("//ledare/layout:layout.bzl", "LedareExtractionInfo")

def _extract_parity_impl(target, ctx):
    if LedareExtractionInfo not in target:
        return []
    info = target[LedareExtractionInfo]
    layout = info.layout
    same = ctx.actions.declare_file(
        info.extracted.basename.removesuffix(".spice") + "_extract_parity.txt",
    )
    magic = ctx.attr._magic[DefaultInfo].files_to_run
    ctx.actions.run(
        executable = ctx.attr._parity[DefaultInfo].files_to_run,
        arguments = [
            "--extracted=" + info.extracted.path,
            "--gds=" + layout.gds.path,
            "--cells=" + layout.cells.path,
            "--circuit=" + layout.circuit.path,
            "--pdk=" + layout.pdk,
            "--magic=" + magic.executable.path,
            "--out=" + same.path,
        ],
        inputs = [info.extracted, layout.gds, layout.cells, layout.circuit],
        tools = [magic],
        outputs = [same],
        mnemonic = "LedareExtractParity",
        progress_message = "Extracting %{label} again in Rust",
    )
    return [OutputGroupInfo(extract_parity = depset([same]))]

extract_parity = aspect(
    implementation = _extract_parity_impl,
    attrs = {
        "_magic": attr.label(default = "//tools/magic", executable = True, cfg = "exec"),
        "_parity": attr.label(
            default = "//ledare/layout:extract_parity_program",
            executable = True,
            cfg = "exec",
        ),
    },
)
