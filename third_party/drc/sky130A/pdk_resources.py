# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""SKY130 deck configuration and runfiles resources for package tests."""

from __future__ import annotations

from pathlib import Path

from third_party.drc import decks_pb2
from third_party.drc.resources import (
    Resources,
    load_configuration,
    locate,
    rule_decks,
)
from third_party.drc.sky130A.pdk_resources_paths import PATHS


def pdk_root() -> Path:
    return locate(PATHS["root"]).parent


def package_root() -> Path:
    return locate(PATHS["own"]).parent.parent


def configuration() -> decks_pb2.Decks:
    return load_configuration(locate(PATHS["config"]))


def rule_configuration() -> decks_pb2.Decks:
    """Select mandatory decks for tests of published and package rule checks."""
    return rule_decks(configuration())


def resources() -> Resources:
    return Resources.pinned(
        pdk_root(),
        package_root=package_root(),
        output_kinds=locate(PATHS["output_kinds"]),
    )
