# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The bins of a PDK's MOSFET cells' models (model_bins.proto), which a
build step extracts from Ledare's copy of the PDK's models
(model_bins_extraction.py), for the device sizes' check and its tests:
`//ledare/pdk:<pdk>_model_bins` has them, which only they depend on, so
that no other program carries them."""

from __future__ import annotations

from pathlib import Path

from ledare.pdk import model_bins_pb2
from ledare.pdk import pdk as pdk_lib


def path(pdk: pdk_lib.Pdk) -> Path:
    """Path to `pdk`'s compiled `ModelBins` binary protobuf, resolved from
    `pdk`'s manifest."""
    manifest = pdk_lib.manifest_of(pdk)
    return pdk_lib.resolve(pdk, manifest.model_bins, "model_bins")


def load(pdk: pdk_lib.Pdk) -> model_bins_pb2.ModelBins:
    """The bins of `pdk`'s MOSFET cells' models."""
    return model_bins_pb2.ModelBins.FromString(path(pdk).read_bytes())


def holds(bins: model_bins_pb2.CellBins, width_nm: int, length_nm: int) -> bool:
    """Whether a bin of `bins` holds a finger `width_nm` wide and
    `length_nm` long, or the model is unbinned."""
    return bins.unbinned or any(
        b.min_width_nm <= width_nm <= b.max_width_nm
        and b.min_length_nm <= length_nm <= b.max_length_nm
        for b in bins.bins
    )
