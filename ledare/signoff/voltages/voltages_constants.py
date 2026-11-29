# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes what Python holds that the voltage check's crate copies
(python_constants.proto), to the file that its command line names, as a
build's action: the simulator's tolerances, the figures that the supply
bounds, the PDK's devices, and the fields of the voltage figures that the
check's quantities hold, which voltages_fixtures_test.rs holds the crate's
constants to (proposals/done/layout_in_rust.md, step 16j). It holds no judging
code."""

from __future__ import annotations

import sys
from pathlib import Path

from ledare.circuit import devices as circuit_devices
from ledare.pdk import pdk_pb2
from ledare.signoff.voltages.python_constants_pb2 import PythonConstants
from ledare.sim import tolerances
from ledare.spec import conditions


def constants() -> PythonConstants:
    """Python's, as the crate copies them."""
    terminals = pdk_pb2.TerminalVoltages.DESCRIPTOR
    passives = pdk_pb2.PassiveVoltages.DESCRIPTOR
    assert terminals is not None and passives is not None
    return PythonConstants(
        static_reltol=tolerances.STATIC_RELTOL,
        transient_reltol=tolerances.TRANSIENT_RELTOL,
        vntol=tolerances.VNTOL,
        supply_bounded=conditions.SUPPLY_BOUNDED,
        devices=[k for k, facts in circuit_devices.KINDS.items() if not facts.ideal],
        terminal_fields=[f.name for f in terminals.fields],
        passive_fields=[f.name for f in passives.fields if f.name != "device_class"],
    )


if __name__ == "__main__":
    Path(sys.argv[1]).write_bytes(constants().SerializeToString())
