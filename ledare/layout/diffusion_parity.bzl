"""The parity of the diffusions' figures in Rust with extraction.py's
`_diffusions` (proposals/layout_in_rust.md, step 11c-2): on each extraction,
each transistor's figures of the flat GDS at the points that its netlist
marks, by both (ledare/layout/diffusion_parity.py), which fails on a
difference.
Applied from the command line to extractions:

    bazel build \\
        --aspects=//ledare/layout:diffusion_parity.bzl%diffusion_parity \\
        --output_groups=diffusion_parity <extractions>
"""

load("//ledare/layout:layout.bzl", "LedareExtractionInfo")

def _diffusion_parity_impl(target, ctx):
    if LedareExtractionInfo not in target:
        return []
    info = target[LedareExtractionInfo]
    same = ctx.actions.declare_file(
        info.extracted.basename.removesuffix(".spice") + "_diffusion_parity.txt",
    )
    ctx.actions.run(
        executable = ctx.attr._parity[DefaultInfo].files_to_run,
        arguments = [
            "--extracted=" + info.extracted.path,
            "--gds=" + info.layout.gds.path,
            "--pdk=" + info.layout.pdk,
            "--out=" + same.path,
        ],
        inputs = [info.extracted, info.layout.gds],
        outputs = [same],
        mnemonic = "LedareDiffusionParity",
        progress_message = "Figuring the diffusions of %{label} by both",
    )
    return [OutputGroupInfo(diffusion_parity = depset([same]))]

diffusion_parity = aspect(
    implementation = _diffusion_parity_impl,
    attrs = {
        "_parity": attr.label(
            default = "//ledare/layout:diffusion_parity_program",
            executable = True,
            cfg = "exec",
        ),
    },
)
