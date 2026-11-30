# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each kind of field as `p()` reads it, set and unset, which `fail` shows a
line each."""

params = p()
counts = params.counts
counts.append(9)

fail("\n".join([
    "count %r, count_defaulted %r, count_unset %r" % (params.count, params.count_defaulted, params.count_unset),
    "big %r, big_unset %r, unsigned %r, unsigned_unset %r" % (params.big, params.big_unset, params.unsigned, params.unsigned_unset),
    "flag %r, flag_defaulted %r, flag_unset %r" % (params.flag, params.flag_defaulted, params.flag_unset),
    "label %r, label_defaulted %r, label_unset %r" % (params.label, params.label_defaulted, params.label_unset),
    "style %r, style_defaulted %r, style_unset %r" % (params.style, params.style_defaulted, params.style_unset),
    "scale %r, scale_defaulted %r, scale_unset %r" % (params.scale, params.scale_defaulted, params.scale_unset),
    "unit_width %r, unit_length %r, pitch %r, gap %r" % (params.unit_width, params.unit_length, params.pitch, params.gap),
    "reference_current %r, supply %r, bias_current %r" % (params.reference_current, params.supply, params.bias_current),
    "header %r: w %r, l %r, fingers %r, multiplier %r" % (params.header, params.header.w, params.header.l, params.header.fingers, params.header.multiplier),
    "inner %r: units %r, width %r, name %r" % (params.inner, params.inner.units, params.inner.width, params.inner.name),
    "absent %r, always %r: units %r, width %r" % (params.absent, params.always, params.always.units, params.always.width),
    "counts %r, a new list at each reading: %r" % (p().counts, counts),
    "widths %r, styles %r, names %r" % (params.widths, params.styles, params.names),
    "inners %r: units %r, names %r" % (params.inners, [i.units for i in params.inners], [i.name for i in params.inners]),
    "currents %r" % params.currents,
    "left %r: bits %r; right: bits %r" % (params.left, params.left.bits, params.right.bits),
    "types %r" % [type(params), type(params.reference_current), type(child("left")), type(inp("a")), type(no_connect())],
    "dir(p()) %r" % dir(params),
    "dir(p().header) %r" % dir(params.header),
    "the same reading at each call: %r" % (p().inner.units == params.inner.units),
]))
