# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A block without a layout that places the transistor, which has one
(`transistor_parent` in BUILD.bazel): a schematic-only parent of a child with a
layout, as a block may be, which a sweep of it may make a variant of, with its
layout. Its spec, transistor_parent.spec, reads no layout."""

ports([ground("b"), inp("g")])

instance("X1", child("transistor"), b = net("b"), g = net("g"))
