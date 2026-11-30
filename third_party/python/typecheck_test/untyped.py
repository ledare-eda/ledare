# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Ill-typed on purpose: its target is tagged "no-typecheck", so the build
fails if the tag stops working."""


def length(text):  # noqa: ANN001, ANN201
    return len(text) + "1"
