# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Parameters whose enum holds a number that the enum names no value of:
`p()` fails, though the script reads another field."""

count = p().count
