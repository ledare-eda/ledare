# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""SPDX notices for golden files, with metadata supplied by their callers."""

visibility("public")

def _golden_spdx_header_impl(ctx):
    holder = ctx.attr.copyright_holder
    license = ctx.attr.license_identifier
    for name, value in [("copyright_holder", holder), ("license_identifier", license)]:
        if not value.strip() or "\n" in value or "\r" in value:
            fail("%s: %s must be a nonempty single line" % (ctx.label, name))
    header = ctx.actions.declare_file(ctx.label.name + ".header")
    ctx.actions.write(header, "# SPDX-FileCopyrightText: %s\n# SPDX-License-Identifier: %s\n\n" % (holder, license))
    return [DefaultInfo(files = depset([header]))]

golden_spdx_header = rule(
    doc = "Writes a comment header that golden writers can prepend to text snapshots.",
    implementation = _golden_spdx_header_impl,
    attrs = {
        "copyright_holder": attr.string(mandatory = True),
        "license_identifier": attr.string(mandatory = True),
    },
)
