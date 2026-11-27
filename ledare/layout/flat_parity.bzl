"""The parity of the extraction's flattening in Rust with extraction.py's
`_flat` (proposals/layout_in_rust.md, step 11c-1a): on each extraction, the
filled GDS that it reads flattened by both, both ways
(ledare/layout/flat_parity.py), which fails on a difference.
Applied from the command line to extractions:

    bazel build \\
        --aspects=//ledare/layout:flat_parity.bzl%flat_parity \\
        --output_groups=flat_parity <extractions>
"""

load("//ledare/layout:layout.bzl", "LedareExtractionInfo")

def _flat_parity_impl(target, ctx):
    if LedareExtractionInfo not in target:
        return []
    info = target[LedareExtractionInfo]
    same = ctx.actions.declare_file(
        info.extracted.basename.removesuffix(".spice") + "_flat_parity.txt",
    )
    ctx.actions.run(
        executable = ctx.attr._parity[DefaultInfo].files_to_run,
        arguments = [
            "--gds=" + info.layout.gds.path,
            "--pdk=" + info.layout.pdk,
            "--out=" + same.path,
        ],
        inputs = [info.layout.gds],
        outputs = [same],
        mnemonic = "LedareFlatParity",
        progress_message = "Flattening the filled GDS of %{label} by both",
    )
    return [OutputGroupInfo(flat_parity = depset([same]))]

flat_parity = aspect(
    implementation = _flat_parity_impl,
    attrs = {
        "_parity": attr.label(
            default = "//ledare/layout:flat_parity_program",
            executable = True,
            cfg = "exec",
        ),
    },
)
