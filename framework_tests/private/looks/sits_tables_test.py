# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Leg 2 of the looks proposal's worked exploration, "Ask where it sits"
(proposals/done/looks.md, step 6): the operating point that each simulation of
the StrongARM's test `decisions` at ss and 125 degC on gf180mcuD kept, read
without PyArrow. Each call's capture, a plot of one row of the tail inside
the block, which the decisions' type doesn't probe, and of an output; and
each device that the capture lists, each quantity with its unit, the
block's MOSFETs by their schematic names."""

import sys
import unittest

from ledare.spec.look.dumped import Dumps

DUMPS = Dumps("", "", "")

CALLS = ['"decisions/10/cycles/0"', '"decisions/11/cycles/0"']

# The listing's words of a MOSFET's quantities, each with its unit.
MOSFET_UNITS = {
    "id": "A",
    "vgs": "V",
    "vds": "V",
    "vbs": "V",
    "vth": "V",
    "vdsat": "V",
    "gm": "S",
    "gds": "S",
    "gmbs": "S",
    "cgg": "F",
    "cgs": "F",
    "cgd": "F",
}


class SitsTablesTest(unittest.TestCase):
    def test_each_call_has_one_capture_of_no_analysis(self) -> None:
        plots = DUMPS.table("plots.arrow").records()
        self.assertEqual(
            [
                (p["call"], p["stage"], p["analysis"], p["role"], p["rows"], p["file"])
                for p in plots
            ],
            [
                (CALLS[0], "0", "null", '"capture"', "1", '"plots/0.arrow"'),
                (CALLS[1], "0", "null", '"capture"', "1", '"plots/1.arrow"'),
            ],
        )
        # Each capture's operating point was found.
        self.assertEqual([p["solved"] for p in plots], ["1", "1"])

    def test_a_capture_holds_the_tail_which_no_type_probes(self) -> None:
        for file in ("plots/0.arrow", "plots/1.arrow"):
            capture = DUMPS.plot(file)
            self.assertEqual(list(capture), ["v(DUT/tail)", "v(outp)"])
            tail, outp = capture["v(DUT/tail)"], capture["v(outp)"]
            self.assertEqual((len(tail), len(outp)), (1, 1))
            # Precharged, at the clock's DC value: the outputs at the supply,
            # the tail between them and ground.
            self.assertGreater(tail[0], 0.0)
            self.assertLess(tail[0], outp[0])

    def test_each_device_is_listed_with_each_quantity_and_its_unit(self) -> None:
        devices = DUMPS.table("devices.arrow").records()
        for call in CALLS:
            own = [d for d in devices if d["call"] == call]
            mosfets = sorted({d["device"] for d in own if d["class"] == '"mosfet"'})
            # Each of the block's MOSFETs by its schematic path inside DUT,
            # its card the netlist's of it, before layout.
            self.assertEqual(len(mosfets), 15)
            for device in mosfets:
                self.assertTrue(device.startswith('"DUT/M'), device)
                rows = [d for d in own if d["device"] == device]
                self.assertEqual({d["card"] for d in rows}, {device.replace("/", ".")})
                self.assertEqual(
                    {d["quantity"].strip('"'): d["unit"].strip('"') for d in rows},
                    MOSFET_UNITS,
                )
            # The testbench's sources by their cards, each its current.
            sources = {
                (d["device"], d["quantity"], d["unit"])
                for d in own
                if d["class"] == '"source"'
            }
            self.assertIn(('"VDD"', '"i"', '"A"'), sources)

    def test_the_tails_voltage_is_the_tail_devices_drain_to_source(self) -> None:
        # M0's drain is the tail and its source the ground, so its listed
        # vds is the capture's tail, of the same operating point.
        devices = DUMPS.table("devices.arrow").records()
        for call, file in zip(CALLS, ("plots/0.arrow", "plots/1.arrow"), strict=True):
            vds = next(
                float(d["value"])
                for d in devices
                if d["call"] == call
                and d["device"] == '"DUT/M0"'
                and d["quantity"] == '"vds"'
            )
            self.assertAlmostEqual(vds, DUMPS.plot(file)["v(DUT/tail)"][0], delta=1e-9)


if __name__ == "__main__":
    # The tables' directory and the two dumps, each a runfiles path.
    DUMPS = Dumps(*sys.argv[1:4])
    del sys.argv[1:]
    unittest.main()
