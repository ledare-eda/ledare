# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A field that has no reading, a `ledare.Ratio`, fails as one that the
message lacks, at its reading, in the crate's words."""

ports([inp("a")])
ratio = p().ratio
