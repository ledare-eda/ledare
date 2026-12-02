# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The inverter's cases of the sign-off checks' tests that read its pools'
readings (inverters.py's inverter, 2 um wide), each its spec on a PDK, of
which the package's generator writes what its pools are planned of
(pool_inputs.py); their pools are the pool rules' targets in each test's
package, at the conditions and by the target that its BUILD file names
(fixture_pools.bzl's `signoff_fixture_pools`):

- `biased`, `logic`: its DC state and its activity, at 125 °C and each
  supply of its use (simulated_test.py);
- `nominal`: its DC state at its nominal supply (readings_test.py);
- `nominal_90`: the same at 90 °C (poly_currents_test.py);
- `logic_nominal_90`: its activity at its nominal supply at 90 °C
  (channel_readings_test.py);
- `diode_both`: of the spec diode_both, which declares both, at 125 °C and
  its nominal supply, and `logic_200`, its activity at 200 °C, which no
  column of the PDK's limits covers (fixture_pools_test.py).

An action's program carries it, so it holds no test's judging code."""

from __future__ import annotations

from collections.abc import Mapping
from typing import Any

from ledare import units
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.electromigration.inverters import (
    LogicSpec,
    inverter,
    inverter_spec,
    lifetime,
)
from ledare.signoff.electromigration.testing_pb2 import Use
from ledare.signoff.fixture_specs import fixture_specs
from ledare.signoff.pool_inputs import Pool
from ledare.spec.spec import Spec


def _biased(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    return inverter_spec(pdk=pdk)


def _logic(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    return inverter_spec(cls=LogicSpec, pdk=pdk)


def _nominal(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    return inverter_spec(pdk=pdk, scales=(1.0,))


def _nominal_90(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    return inverter_spec(celsius=90, pdk=pdk, scales=(1.0,))


def _logic_nominal_90(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    return inverter_spec(cls=LogicSpec, pdk=pdk, scales=(1.0,), celsius=90)


def _diode_both(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    return fixture_specs.spec_class("diode_both")(
        inverter(units.um(2), pdk),
        pdk,
        units.um(2),
        requirements=Use(lifetime=lifetime(125, (1.0,))),
    )


def _logic_200(pdk: pdk_lib.Pdk) -> Spec[Any, Any]:
    return inverter_spec(celsius=200, cls=LogicSpec, pdk=pdk, scales=(1.0,))


POOLS: Mapping[str, Pool] = {
    "biased": Pool(_biased),
    "logic": Pool(_logic),
    "nominal": Pool(_nominal),
    "nominal_90": Pool(_nominal_90),
    "logic_nominal_90": Pool(_logic_nominal_90),
    "diode_both": Pool(_diode_both),
    "logic_200": Pool(_logic_200),
}
