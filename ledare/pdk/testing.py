# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only helper for loading a real PDK by name from its `ledare_pdk`
manifest (`//ledare/pdk:testing`).

Production code takes a PDK manifest from its Bazel rule (`pdk.from_manifest`).
Tests that exercise real PDKs load one by short name through this module, which
reads the test catalog (`//ledare/pdk:test_catalog`) generated from the PDK
packages' `PdkInfo`.
"""

from __future__ import annotations

import functools
from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.pdk import estimates as estimates_lib
from ledare.pdk import list_pb2, manifest_pb2
from ledare.pdk import pdk as pdk_lib

_CATALOG_RLOCATION = "ledare/pdk/test_catalog.binpb"
_LIST_CATALOG_RLOCATION = "ledare/pdk/test_catalog_lists.binpb"
_LVS_CONFIG_CATALOG_RLOCATION = "ledare/pdk/test_catalog_lvs_configs.binpb"


@functools.cache
def _catalog() -> manifest_pb2.PdkCatalog:
    files = runfiles.Create()
    path = ledare_runfiles.own_path(_CATALOG_RLOCATION)
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{path} is not in the runfiles; depend on //ledare/pdk:testing"
        )
    return manifest_pb2.PdkCatalog.FromString(Path(located).read_bytes())


@functools.cache
def _list_catalog() -> manifest_pb2.PdkCatalog:
    files = runfiles.Create()
    path = ledare_runfiles.own_path(_LIST_CATALOG_RLOCATION)
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{path} is not in the runfiles; depend on //ledare/pdk:testing"
        )
    return manifest_pb2.PdkCatalog.FromString(Path(located).read_bytes())


@functools.cache
def _lvs_config_catalog() -> manifest_pb2.PdkCatalog:
    files = runfiles.Create()
    path = ledare_runfiles.own_path(_LVS_CONFIG_CATALOG_RLOCATION)
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{path} is not in the runfiles; depend on //ledare/pdk:testing"
        )
    return manifest_pb2.PdkCatalog.FromString(Path(located).read_bytes())


@functools.cache
def manifest_path(name: str) -> Path:
    """Path to the `RLOCATION_PATH` manifest `.binpb` of PDK `name`."""
    catalog = _catalog()
    if name not in catalog.manifests:
        known = ", ".join(sorted(catalog.manifests))
        raise FileNotFoundError(f"unknown test PDK {name!r} (known: {known})")
    rloc = catalog.manifests[name]
    files = runfiles.Create()
    located = files.Rlocation(rloc) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{rloc} is not in the runfiles; depend on //ledare/pdk:testing"
        )
    return Path(located)


@functools.cache
def list_path(name: str) -> Path:
    """Path to the compiled `ledare.PdkList` `.binpb` of PDK `name`."""
    catalog = _list_catalog()
    if name not in catalog.manifests:
        known = ", ".join(sorted(catalog.manifests))
        raise FileNotFoundError(f"unknown test PDK {name!r} (known: {known})")
    rloc = catalog.manifests[name]
    files = runfiles.Create()
    located = files.Rlocation(rloc) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{rloc} is not in the runfiles; depend on //ledare/pdk:testing"
        )
    return Path(located)


@functools.cache
def lvs_config_path(name: str) -> Path:
    """Path to the compiled `ledare.toolbox.lvs.LvsConfig` `.binpb` of PDK `name`."""
    catalog = _lvs_config_catalog()
    if name not in catalog.manifests:
        known = ", ".join(sorted(catalog.manifests))
        raise FileNotFoundError(
            f"unknown test PDK LVS config {name!r} (known: {known})"
        )
    rloc = catalog.manifests[name]
    files = runfiles.Create()
    located = files.Rlocation(rloc) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{rloc} is not in the runfiles; depend on //ledare/pdk:testing"
        )
    return Path(located)


@functools.cache
def pdk_list(name: str) -> list_pb2.PdkList:
    """Loads the compiled `ledare.PdkList` of real PDK variant `name`."""
    return list_pb2.PdkList.FromString(list_path(name).read_bytes())


@functools.cache
def load(name: str) -> pdk_lib.Pdk:
    """Loads real PDK variant `name` (e.g. "sky130A", "gf180mcuD") from its
    `ledare_pdk` manifest."""
    pdk = pdk_lib.from_manifest(manifest_path(name))
    estimates_lib.register_list(pdk, pdk_list(name))
    return pdk
