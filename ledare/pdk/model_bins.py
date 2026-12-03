# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The bins of a PDK's MOSFET cells' models (model_bins.proto), which a
build step extracts from Ledare's copy of the PDK's models
(model_bins_extraction.py), for the device sizes' check and its tests:
`//ledare/pdk:<pdk>_model_bins` has them, which only they depend on, so
that no other program carries them."""

from __future__ import annotations

import functools
from pathlib import Path

from ledare.pdk import model_bins_pb2
from ledare.pdk import pdk as pdk_lib


def path(pdk: pdk_lib.Pdk) -> Path:
    """Path to `pdk`'s compiled `ModelBins` binary protobuf."""
    if pdk._manifest is not None:
        return pdk_lib.resolve(pdk, pdk._manifest.model_bins, "model_bins")
    try:
        return pdk_lib._runfile(f"ledare/pdk/{pdk.name}_model_bins.binpb", own=True)
    except FileNotFoundError as error:
        raise FileNotFoundError(
            f"{error} {pdk.name}'s model bins are //ledare/pdk:{pdk.name}_model_bins'"
        ) from error


def load(pdk: pdk_lib.Pdk | str) -> model_bins_pb2.ModelBins:
    """The bins of `pdk`'s MOSFET cells' models."""
    if isinstance(pdk, pdk_lib.Pdk):
        if pdk._manifest is not None:
            return model_bins_pb2.ModelBins.FromString(path(pdk).read_bytes())
        return _load_by_name(pdk.name)
    return _load_by_name(pdk)


@functools.cache
def _load_by_name(name: str) -> model_bins_pb2.ModelBins:
    try:
        path = pdk_lib._runfile(f"ledare/pdk/{name}_model_bins.binpb", own=True)
    except FileNotFoundError as error:
        raise FileNotFoundError(
            f"{error} {name}'s model bins are //ledare/pdk:{name}_model_bins'"
        ) from error
    return model_bins_pb2.ModelBins.FromString(path.read_bytes())


def holds(bins: model_bins_pb2.CellBins, width_nm: int, length_nm: int) -> bool:
    """Whether a bin of `bins` holds a finger `width_nm` wide and
    `length_nm` long, or the model is unbinned."""
    return bins.unbinned or any(
        b.min_width_nm <= width_nm <= b.max_width_nm
        and b.min_length_nm <= length_nm <= b.max_length_nm
        for b in bins.bins
    )
