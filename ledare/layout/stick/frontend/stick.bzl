# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A proto_library's descriptor set, with its imports', which a stick
diagram's Schema reads (proposals/done/stick.md, "The functions"): the rule
of //tools/proto:descriptor_set.bzl, which the packages that the layout
library's order places above stick/ load from there, as they may load
nothing of stick/'s (proposals/done/layout_in_rust.md, "Its rules")."""

load("//ledare:internal.bzl", "INTERNAL")
load("//tools/proto:descriptor_set.bzl", _descriptor_set = "descriptor_set")

visibility(INTERNAL)

descriptor_set = _descriptor_set
