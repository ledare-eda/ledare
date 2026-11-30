# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Pinned tools, PDK files and deck configurations from Bazel runfiles."""

from __future__ import annotations

import os
import re
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from third_party.drc import decks_pb2
from third_party.drc.resources_paths import PATHS


def locate(path: str) -> Path:
    """Resolve an already qualified runfiles path."""
    return _located(runfiles.Create(), path)


def locate_package(path: str) -> Path:
    """Resolve a file relative to the DRC package's directory."""
    files = runfiles.Create()
    repository = files.CurrentRepository() if files is not None else ""
    return _located(files, f"{repository or '_main'}/third_party/drc/{path}")


def _located(files: runfiles.Runfiles | None, path: str) -> Path:
    found = files.Rlocation(path) if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"runfile not found: {path}")
    return Path(found).absolute()


def validate(config: decks_pb2.Decks) -> None:
    if config.pdk not in ("sky130A", "gf180mcuD") or not config.decks:
        raise ValueError("configuration needs a supported PDK and at least one deck")
    seen: set[str] = set()
    for deck in config.decks:
        if not re.fullmatch(r"[a-z][a-z0-9_]*", deck.id) or deck.id in seen:
            raise ValueError(f"invalid or duplicate deck id: {deck.id!r}")
        seen.add(deck.id)
        kind = deck.WhichOneof("runner")
        if kind is None:
            raise ValueError(f"{deck.id} has no runner")
        if kind == "klayout_drc":
            source = deck.klayout_drc.WhichOneof("source")
            if source is None:
                raise ValueError(f"{deck.id} has no deck source")
            paths = [getattr(deck.klayout_drc, source)]
            variables: set[str] = set()
            for variable in deck.klayout_drc.variables:
                if (
                    not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", variable.name)
                    or variable.name in variables
                    or variable.name in ("input", "report", "topcell", "threads")
                ):
                    raise ValueError(f"reserved or duplicate variable: {variable.name}")
                variables.add(variable.name)
        else:
            magic = deck.magic_drc if kind == "magic_drc" else deck.magic_antenna
            paths = [magic.setup.magicrc, magic.setup.tech]
            if not magic.style:
                raise ValueError(f"{deck.id} has no style")
        for path in paths:
            if (
                not path.startswith(config.pdk + "/")
                or ".." in Path(path).parts
                or Path(path).is_absolute()
            ):
                raise ValueError(f"invalid PDK path: {path!r}")


def configuration(pdk: str) -> decks_pb2.Decks:
    if pdk not in ("sky130A", "gf180mcuD"):
        raise ValueError(f"unsupported PDK: {pdk}")
    config = decks_pb2.Decks.FromString(locate(PATHS[pdk + "_config"]).read_bytes())
    validate(config)
    if config.pdk != pdk:
        raise ValueError(f"configuration is for {config.pdk}, not {pdk}")
    return config


def rule_configuration(pdk: str) -> decks_pb2.Decks:
    """Select mandatory decks for tests of published and package rule checks."""
    config = configuration(pdk)
    return decks_pb2.Decks(
        pdk=config.pdk,
        decks=[deck for deck in config.decks if deck.id != "guidelines"],
    )


@dataclass(frozen=True)
class Resources:
    """Paths supplied by Bazel; tool launchers keep their runfiles siblings."""

    pdk_root: Path
    magic: Path
    klayout: Path
    package_root: Path | None = None

    @classmethod
    def for_pdk(cls, pdk: str) -> Resources:
        configuration(pdk)
        return cls(
            locate(PATHS[pdk + "_root"]).parent,
            locate(PATHS["magic"]),
            locate(PATHS["klayout"]),
            locate(PATHS["sky130A_own"]).parent.parent,
        )

    def deck_path(self, config: decks_pb2.KlayoutDrc) -> Path:
        if config.WhichOneof("source") == "package_deck":
            if self.package_root is None:
                raise ValueError("package deck needs a package root")
            return self.package_root / config.package_deck
        return self.pdk_root / config.deck

    def environment(self, work: Path) -> dict[str, str]:
        # The launchers need bash, and supply their own Tcl and Ruby paths.
        # A caller's startup files, tool options and library paths are not
        # inputs to a check.
        env = {
            "PATH": os.environ.get("PATH", os.defpath),
            "HOME": str(work.absolute()),
            "PDK_ROOT": str(self.pdk_root),
            "TZ": "UTC",
            "LC_ALL": "C.UTF-8",
            "OMP_NUM_THREADS": "1",
        }
        files = runfiles.Create()
        if files is not None:
            env.update(files.EnvVars())
        return env
