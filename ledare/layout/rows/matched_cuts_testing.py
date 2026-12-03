# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A PDK that holds no figure for a matched device's cuts, for Ledare's tests.

`unheld` gives a copy of a PDK whose descriptor answers the matched cuts as
unchecked, so that the rows draw a matched device's cuts as any other's, and a
statement that declines them declines nothing. The conformance suite's
layouts (signoff/hazard_fixtures.py), the matched cuts' fixtures' generator
and the layout's tests draw by it, one transform for them all."""

from __future__ import annotations

import dataclasses

from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk

# Why the copy answers the matched cuts as unchecked.
REASON = "drawn as any other's"


def unheld(pdk: Pdk) -> Pdk:
    """A copy of `pdk` whose descriptor answers the matched cuts as
    unchecked (`REASON`), so that the rows draw a matched transistor's cuts
    as any other's: a PDK of the same name."""
    descriptor = pdk_pb2.Pdk()
    descriptor.CopyFrom(pdk.descriptor)
    descriptor.signoff.matched_cuts.Clear()
    descriptor.signoff.matched_cuts.unchecked.reason = REASON
    return dataclasses.replace(pdk, descriptor=descriptor)
