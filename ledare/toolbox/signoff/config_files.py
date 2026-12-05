# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Where a test finds a PDK's compiled toolbox check configuration file,
as the PDK package builds it, to pass to a check's `--config` flag."""

from __future__ import annotations

from pathlib import Path

from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles


def _path(pdk: str, suffix: str) -> Path:
    files = runfiles.Create()
    name = ledare_runfiles.own_path(f"pdks/{pdk}/{pdk}_{suffix}.binpb")
    located = files.Rlocation(name) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(
            f"{name} is not in the runfiles; a test depends on "
            "//ledare/toolbox/signoff:config_files for it"
        )
    return Path(located)


def voltages(pdk: str) -> Path:
    """`pdk`'s compiled `VoltagesConfig` (`<pdk>_voltages_config.binpb`)."""
    return _path(pdk, "voltages_config")


def diode_bias(pdk: str) -> Path:
    """`pdk`'s compiled `DiodeBias` (`<pdk>_diode_bias.binpb`)."""
    return _path(pdk, "diode_bias")


def high_voltage_wells(pdk: str) -> Path:
    """`pdk`'s compiled `HighVoltageWells` (`<pdk>_high_voltage_wells.binpb`)."""
    return _path(pdk, "high_voltage_wells")


def resistor_currents(pdk: str) -> Path:
    """`pdk`'s compiled `ResistorCurrents` (`<pdk>_resistor_currents_config.binpb`)."""
    return _path(pdk, "resistor_currents_config")


def preferred_resistor_currents(pdk: str) -> Path:
    """`pdk`'s compiled preferred `ResistorCurrents`
    (`<pdk>_preferred_resistor_currents_config.binpb`)."""
    return _path(pdk, "preferred_resistor_currents_config")


def poly_currents(pdk: str) -> Path:
    """`pdk`'s compiled `PolyCurrentsConfig` for `poly_currents`
    (`<pdk>_poly_currents_config.binpb`)."""
    return _path(pdk, "poly_currents_config")


def narrow_poly(pdk: str) -> Path:
    """`pdk`'s compiled `PolyCurrentsConfig` for `narrow_poly`
    (`<pdk>_narrow_poly_config.binpb`)."""
    return _path(pdk, "narrow_poly_config")


def hot_carriers(pdk: str) -> Path:
    """`pdk`'s compiled `HotCarriersConfig` (`<pdk>_hot_carriers_config.binpb`)."""
    return _path(pdk, "hot_carriers_config")


def electromigration(pdk: str) -> Path:
    """`pdk`'s compiled `Electromigration`, the limits that the tool fills for
    each block (`<pdk>_electromigration_config.binpb`)."""
    return _path(pdk, "electromigration_config")
