# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only check holding a gradients Python module's constants equal to its
compiled `ledare.spec.ProcessGradients` binary proto, so that the two cannot
drift during steps 1 to 3 of docs/proposals/block_under_test_in_rust.md."""

from __future__ import annotations

import math
from pathlib import Path
from types import ModuleType

from ledare.quantity import quantity
from ledare.spec import process_pb2


def read_process_gradients(path: Path) -> process_pb2.ProcessGradients:
    """Decode and validate a compiled `ProcessGradients` binary proto."""
    message = process_pb2.ProcessGradients()
    message.ParseFromString(path.read_bytes())
    quantity.check(message, str(path))
    return message


def assert_matches_module(
    message: process_pb2.ProcessGradients,
    module: ModuleType,
    *,
    source: str,
) -> None:
    """Assert that `message`'s per-PDK quantities match `module`'s constants.

    Checks both `THRESHOLD_GRADIENT_V_PER_M` (in `V/m`) and
    `CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM` (in `%/mm`). Either constant may
    be absent from `module` (as in minimal test fixtures), in which case no
    entry in `message` may set the corresponding field.
    """
    quantity.check(message, source)

    threshold_by_pdk: dict[str, float] = dict(
        getattr(module, "THRESHOLD_GRADIENT_V_PER_M", {})
    )
    current_factor_by_pdk: dict[str, float] = dict(
        getattr(module, "CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM", {})
    )

    expected_pdks = set(threshold_by_pdk) | set(current_factor_by_pdk)
    actual_pdks = set(message.pdks)
    if actual_pdks != expected_pdks:
        raise AssertionError(
            f"{source}: PDK keys {sorted(actual_pdks)} do not match "
            f"{module.__name__}'s {sorted(expected_pdks)}"
        )

    for pdk in sorted(expected_pdks):
        entry = message.pdks[pdk]
        _check_field(
            entry=entry,
            field="threshold_gradient",
            unit="V/m",
            expected=threshold_by_pdk.get(pdk),
            pdk=pdk,
            module_name=module.__name__,
            source=source,
        )
        _check_field(
            entry=entry,
            field="current_factor_gradient",
            unit="%/mm",
            expected=current_factor_by_pdk.get(pdk),
            pdk=pdk,
            module_name=module.__name__,
            source=source,
        )


def _check_field(
    *,
    entry: process_pb2.PdkGradients,
    field: str,
    unit: str,
    expected: float | None,
    pdk: str,
    module_name: str,
    source: str,
) -> None:
    has_field = entry.HasField(field)
    if expected is None:
        if has_field:
            raise AssertionError(
                f"{source}: {pdk}.{field} is set, but {module_name} does not "
                f"define it for {pdk}"
            )
        return
    if not has_field:
        raise AssertionError(
            f"{source}: {pdk}.{field} is unset, but {module_name} defines "
            f"{expected} {unit} for {pdk}"
        )
    actual = quantity.value_in(getattr(entry, field), unit)
    if not (actual == expected or (math.isnan(actual) and math.isnan(expected))):
        raise AssertionError(
            f"{source}: {pdk}.{field} is {actual} {unit}, but {module_name} "
            f"has {expected} {unit}"
        )
