# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Generates per-PDK parameter `.txtpb` files from compiled PDK descriptors.

Test fixtures written as `.schi.star` cannot read a PDK directly
(docs/schematic_scripts.md). Instead of hardcoding a PDK's minimum channel
length or passive dimensions into `.schi.star` files, a test package calls
`pdk_parameters_files` to generate the `parameters_files` dict for
`ledare_block`, optionally merging on top of existing per-PDK `.txtpb` files.
"""

load("//ledare:pdk.bzl", "PdkInfo")
load("//ledare/tests:pdks.bzl", "PDKS")

visibility("//ledare/tests/...")

def _pdk_parameters_file_impl(ctx):
    descriptor = ctx.attr.pdk_descriptor[PdkInfo].descriptor
    out = ctx.actions.declare_file(ctx.label.name + ".txtpb")
    args = ctx.actions.args()
    args.add("--pdk-descriptor", descriptor)
    if ctx.file.base:
        args.add("--base", ctx.file.base)
    for field_name in sorted(ctx.attr.fields):
        args.add("--field", "%s=%s" % (field_name, ctx.attr.fields[field_name]))
    args.add("--out", out)
    inputs = [descriptor]
    if ctx.file.base:
        inputs.append(ctx.file.base)
    ctx.actions.run(
        executable = ctx.executable._tool,
        arguments = [args],
        inputs = inputs,
        outputs = [out],
        mnemonic = "LedarePdkParameters",
        progress_message = "Generating PDK parameters %s" % out.short_path,
    )
    return [DefaultInfo(files = depset([out]))]

_pdk_parameters_file = rule(
    implementation = _pdk_parameters_file_impl,
    attrs = {
        "base": attr.label(allow_single_file = [".txtpb"]),
        "fields": attr.string_dict(mandatory = True),
        "pdk_descriptor": attr.label(
            mandatory = True,
            providers = [PdkInfo],
        ),
        "_tool": attr.label(
            default = "//ledare/tests:pdk_parameters_tool",
            executable = True,
            cfg = "exec",
        ),
    },
)

def pdk_parameters_files(name, fields, pdks = None, base = None):
    """Declares per-PDK parameter `.txtpb` files populated from PDK descriptors.

    Args:
      name: Prefix for the generated targets (`<name>_<pdk>`).
      fields: Dict from parameter field name (a `ledare.Length` field) to a PDK
        length spec accepted by `ledare/tests/pdk_parameters.py`, e.g.
        `{"l": "device.core.min_length"}`.
      pdks: List of PDK names to generate files for. May be omitted when `base`
        is given, in which case `sorted(base.keys())` is used.
      base: Optional dict from PDK name to an existing `.txtpb` file whose
        fields are kept alongside the generated PDK-derived fields.

    Returns:
      Dict from PDK name to target label, ready for
      `ledare_block(parameters_files = ...)`.
    """
    if not fields:
        fail("%s: fields must be non-empty" % name)
    base = base or {}
    if pdks == None:
        if not base:
            fail("%s: pass pdks or base" % name)
        pdk_targets = {pdk: PDKS[pdk] for pdk in sorted(base.keys())}
    elif type(pdks) == "dict":
        if not pdks:
            fail("%s: pdks must be non-empty" % name)
        pdk_targets = pdks
    else:
        if not pdks:
            fail("%s: pdks must be non-empty" % name)
        pdk_targets = {pdk: PDKS[pdk] for pdk in pdks}
    extra = [pdk for pdk in base if pdk not in pdk_targets]
    if extra:
        fail("%s: base names PDKs not in pdks: %s" % (name, ", ".join(sorted(extra))))

    files = {}
    for pdk in sorted(pdk_targets):
        target = "%s_%s" % (name, pdk)
        _pdk_parameters_file(
            name = target,
            base = base.get(pdk),
            fields = fields,
            pdk_descriptor = pdk_targets[pdk],
            visibility = ["//visibility:private"],
        )
        files[pdk] = ":" + target
    return files
