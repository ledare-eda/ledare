"""The device sizes' check of a block's circuit: each device whose sizes its
class doesn't allow, in the sign-off report's findings
(decisions/verification.md, "A device's sizes are held to what its class
allows, from the circuit, ...").

A transistor's finger width and length must lie within a bin of its cell's
models (ledare/pdk/model_bins.proto), where ngspice finds a model for
it, where the PDK answers its class by them (`ClassSizes.model_bins`); a
resistor's or a capacitor's width, length and area, each strip's or
unit's, within the sizes that its class's source states (`SizeLimits`). A
class that the PDK answers unchecked holds nothing.

It reads the circuit alone, flat, as the well bias does
(signoff/well_bias/well_bias.py):
the block's own module and the modules that it places, at every level. The
layout draws each device at the circuit's sizes, which LVS holds the
extracted devices to, so the circuit's sizes are the drawn ones. A module
of SPICE text, whose devices it can't see, a device of a class that the
answer doesn't name, and a transistor whose cell has no bins are its
errors. Its item is the device, by its path as every item that names a
device names it (`items.device`: "M3", "X1:M3"). The rule states sizes,
not a figure that a ratio could hold, so a finding has value, limit and
ratio 0, and every one falls short; its `context` says which of the
device's sizes its class doesn't allow, and what the class allows. The
answer says whether it runs: by the classes' sizes (`limits`); a hazard
that a deck answers is DRC's, and one that is unchecked the report lists
without a finding.

The check is the crate `device_sizes`' (device_sizes.rs), which this module
calls through the sign-off report's extension, `ledare.signoff._report`,
the circuit, the answer and the bins crossing as their bytes
(proposals/layout_in_rust.md, step 15a)."""

from __future__ import annotations

from ledare.circuit import circuit_pb2
from ledare.pdk import model_bins_pb2, signoff_pb2
from ledare.signoff import _report, report_pb2
from ledare.signoff.messages import serialized

HAZARD = "device_sizes"


class DeviceSizesError(ValueError):
    """The check can't see a device of the circuit, or what its class
    allows."""


def findings(
    package: circuit_pb2.Package,
    hazard: signoff_pb2.DeviceSizes,
    bins: model_bins_pb2.ModelBins,
) -> list[report_pb2.SignoffFinding]:
    """The device sizes' findings of the circuit `package`, its top module
    the block's: each device whose sizes its class doesn't allow, by the
    PDK's answer, `hazard`, and its cells' models' bins, `bins`, by its
    item; none where the PDK doesn't answer the hazard by its classes'
    sizes. Raises a DeviceSizesError where a module is SPICE text, or a
    device's class or a transistor's bins aren't there."""
    if hazard.WhichOneof("answer") != "limits":
        return []
    # Read as the Python read them before the crate: the answer, the bins,
    # then the circuit.
    answer = serialized(hazard, signoff_pb2.DeviceSizes, "limits")
    binned = serialized(bins, model_bins_pb2.ModelBins, "cells")
    circuit = serialized(package, circuit_pb2.Package, "modules")
    found = _report.device_size_findings(circuit, answer, binned, DeviceSizesError)
    return [report_pb2.SignoffFinding.FromString(f) for f in found]
