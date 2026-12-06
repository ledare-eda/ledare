# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That LVS's reference netlist (`//ledare/toolbox/lvs:reference_netlist`)
links nothing of the ngspice simulator's own configuration
(ledare/toolbox/ngspice/simulation.proto) nor the deck compiler that reads
it: it writes a circuit's subcircuits on a PDK's descriptor and its cards'
facts alone, by the writer of cards (`//ledare/toolbox/ngspice/compile/
writer`), so that an edit of the simulator's configuration reruns no LVS
(decisions/pdks_and_tools.md, "`Simulation` is the ngspice simulator's own
format"). Its dependencies are the build's own (`reference_netlist_deps`, a
`genquery`)."""

import unittest

from python.runfiles import runfiles

# The simulator's configuration and the deck compiler, each by its label.
_UNLINKED = (
    "//ledare/toolbox/ngspice:simulation_proto",
    "//ledare/toolbox/ngspice:simulation_rust_proto",
    "//ledare/toolbox/ngspice/compile:compile",
)


def _deps() -> list[str]:
    found = runfiles.Create()
    assert found is not None
    path = found.Rlocation("_main/ledare/toolbox/lvs/reference_netlist_deps")
    assert path is not None
    with open(path) as listing:
        return [line.strip() for line in listing if line.strip()]


class ReferenceNetlistClosureTest(unittest.TestCase):
    def test_the_reference_netlist_links_no_simulators_configuration(self) -> None:
        deps = _deps()
        self.assertIn("//ledare/toolbox/ngspice/compile/writer:writer", deps)
        self.assertIn("//ledare/toolbox/spice:card_format_proto", deps)
        self.assertEqual([found for found in deps if found in _UNLINKED], [])


if __name__ == "__main__":
    unittest.main()
