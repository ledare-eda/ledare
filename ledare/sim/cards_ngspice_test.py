# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds what the netlister writes of a module of cards (circuit.proto's
`Cards`, ledare/toolbox/ngspice/compile/body.rs) to ngspice itself, and what
it refuses to what ngspice would make of it.

- Names and nodes: an R card's name with each letter, digit and "_", and
  a node with each of them, one name of a node joined to another by ".",
  each node between two resistors from the module's pins, the currents
  through which hold it to be a node of its own; letters in lower case in
  one module and in upper case in another, as ngspice reads them
  regardless of case.
- Numbers, in each position, of each form that a card has there and at
  its bounds, 21 digits and an exponent of two: ngspice reads an R or a
  C card's value and a D card's parameter as the integer of its digits
  times a power of ten (`_evaluated`), which the test holds to the bit,
  within 2e-15 of Ledare's reading (ledare/circuit/cards.py's `number`);
  and an X card's parameter as Ledare reads it, to the bit, which a
  device of the subcircuit takes through 16 digits (`_substituted`), to
  the bit too. Past the bounds, ngspice's readings part, a NaN in a C
  card's value and 0 in a parameter, or 0 in one and not in the other,
  which the netlister refuses.
- The cells and parameters of each PDK's descriptor (`_vocabulary`): each
  MOSFET class's cell with each of its parameters, held at the model's
  instance, gf180mcuD's to the bit, sky130A's, which its models scale
  (`.option scale`), within 1e-15; each passive's cell, with each of its
  parameters, held to change the device that it sets; and each diode's,
  a subcircuit's X card or a model's D card, held to the bit.
- What the netlister refuses, as ngspice would read it: a parameter that
  overrides one that the subcircuit computes (`ledare_stress_on`), a node
  that joins one inside an instance (`x0.11`), an R or a C card's
  parameter, which changes it (`m=`, `r=`, `scale=`), and `temper`, on
  which ngspice crashes.
"""

from __future__ import annotations

import math
import os
import re
import string
import subprocess
import tempfile
import unittest
from pathlib import Path

from ledare.circuit import cards_testing, circuit_pb2
from ledare.circuit.cards import number
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import section_files
from ledare.pdk import testing as pdk_testing
from ledare.schematic import parts
from ledare.schematic.schematic import Block, Netlist, ground
from ledare.sim import kernel
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice.compile import netlister_testing

# The characters of a name and of a node, but for their first, by the case
# of their letters.
_NAMES = {
    "lower": string.ascii_lowercase + string.digits + "_",
    "upper": string.ascii_uppercase,
}
# The digits and exponents of numbers at the grammar's bounds and within
# them: a mantissa of one digit and of 21, with a "." or without, and an
# exponent of each sign and of one and two digits.
_MANTISSAS = (
    "1",
    "20",
    "0.3",
    "29.5116",
    "0.0597004",
    "8.89313802",
    "123456789",
    "9" * 21,
    "1" + "0" * 20,
    "0." + "0" * 19 + "1",
    "9.876543210987654321",
    "0.000102166939",
    "0",
)
_EXPONENTS = ("", "e-3", "e+3", "e-05", "e+12", "e-99", "e+99", "e-34")
# The suffixes that each position has.
_PARAMETERS = ("", "f", "p", "n", "u", "m")
_SUFFIXES = {"R": ("",), "C": _PARAMETERS, "X": _PARAMETERS, "D": _PARAMETERS}
# ngspice's powers of ten of the suffixes (inpeval.c).
_POWERS = {"t": 12, "g": 9, "meg": 6, "k": 3, "m": -3, "u": -6, "n": -9, "p": -12}
_POWERS |= {"f": -15, "a": -18}
_FORM = re.compile(
    r"([+-]?)(\d*)(?:\.(\d*))?(?:[eEdD]([+-]?)(\d+))?(meg|[tgkmunpfa])?", re.IGNORECASE
)


def _evaluated(text: str) -> float:
    """`text` as ngspice reads a card's value or an instance's parameter
    of a device, as INPevaluate does (inpeval.c): the integer of its
    digits, accumulated in a double, times the power of ten that its
    fraction, its exponent and its suffix leave, pow's."""
    found = _FORM.fullmatch(text)
    assert found is not None, text
    sign, whole, fraction, exponent_sign, exponent, suffix = found.groups()
    mantis = 0.0
    power = 0
    for digit in whole:
        mantis = 10 * mantis + ord(digit) - ord("0")
    for digit in fraction or "":
        mantis = 10 * mantis + ord(digit) - ord("0")
        power -= 1
    if suffix:
        power += _POWERS[suffix.lower()]
    power += (-1 if exponent_sign == "-" else 1) * int(exponent or "0")
    return (-1 if sign == "-" else 1) * mantis * 10.0**power


def _substituted(value: float) -> float:
    """What a device of a subcircuit takes of the subcircuit's parameter
    whose value is `value`: ngspice writes it with 16 digits in the
    device's card (numparam's xpressn.c, `double_to_string`), which it
    reads as it reads any card's (`_evaluated`)."""
    return _evaluated(("% 23.15e" % value).strip())


def _run(deck: str) -> subprocess.CompletedProcess[str]:
    """ngspice's run of `deck`, in batch mode, with Ledare's `hsa`. Its
    output is read with any byte that isn't UTF-8 replaced, as ngspice can
    write stray bytes as it crashes, which the tests that expect a crash
    (`test_temper`) read only for its exit code."""
    path, environment = kernel.ngspice()
    with tempfile.TemporaryDirectory() as directory:
        (Path(directory) / ".spiceinit").write_text("set ngbehavior=hsa\n")
        (Path(directory) / "deck.cir").write_text(deck)
        return subprocess.run(
            [path, "-b", "deck.cir"],
            cwd=directory,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=300,
            env={**os.environ, **environment},
        )


def _ngspice(deck: str) -> str:
    """ngspice's output of `deck`, which it must run to its end."""
    ran = _run(deck)
    assert ran.returncode == 0, ran.stdout + ran.stderr
    return ran.stdout + ran.stderr


def _printed(output: str, vector: str) -> float:
    """The value that ngspice printed of `vector`, with 18 digits, which
    holds a double to the bit."""
    found = re.search(rf"^{re.escape(vector)} = (\S+)$", output, re.MULTILINE)
    assert found is not None, f"{vector} isn't printed:\n{output}"
    return float(found.group(1))


def _printing(vectors: list[str]) -> str:
    return "".join(f"print {vector}\n" for vector in vectors)


def _block(name: str, pins: list[str], cards: list[str]) -> Block:
    """A block of module `name`, of `cards`, each a card's words."""
    module = circuit_pb2.Module(
        name=name,
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=[
            circuit_pb2.Port(name=pin, direction=circuit_pb2.Port.INOUT) for pin in pins
        ],
        cards=cards_testing.cards("\n".join(cards)),
    )
    return Block(circuit_pb2.Package(top=name, modules=[module]))


def _vocabulary(
    pdk: pdk_lib.Pdk,
) -> tuple[dict[str, frozenset[str]], dict[str, frozenset[str]]]:
    """The cells that `pdk`'s cards may instantiate, each with the parameters
    that a card may give it, as the netlister holds a body to them
    (ledare/circuit/magic_netlist.rs's `vocabulary`): the subcircuits, of X
    cards, and the models, of D cards."""
    subcircuits: dict[str, frozenset[str]] = {}
    models: dict[str, frozenset[str]] = {}
    mosfets = frozenset(simulation_lib.cards_of(pdk).mosfet_parameters)
    descriptor = pdk.descriptor
    for c in descriptor.device_classes:
        for mosfet in (c.nmos, c.pmos):
            subcircuits.setdefault(mosfet.cell, mosfets)
    for r in descriptor.resistor_classes:
        subcircuits.setdefault(
            r.cell, frozenset(n for n in (r.spice.width, r.spice.length) if n)
        )
    for c in descriptor.capacitor_classes:
        for cell in (c.cell, c.extracted_cell):
            if cell:
                subcircuits.setdefault(
                    cell, frozenset(n for n in (c.spice.width, c.spice.length) if n)
                )
    for d in descriptor.diode_classes:
        found = subcircuits if d.spice.subcircuit else models
        found.setdefault(
            d.cell, frozenset(n for n in (d.spice.area, d.spice.perimeter) if n)
        )
    return subcircuits, models


def _models(pdk: pdk_lib.Pdk) -> str:
    """The lines that include Ledare's copy of `pdk`'s models, at its typical
    corners, with its diodes'."""
    simulation = simulation_lib.simulation_of(pdk)
    root = pdk_lib.models_root(pdk)
    (typical,) = [c for c in simulation.corners if c.name == "tt"]
    files = [
        *simulation.includes,
        *(
            section_files.section_file(lib.file, lib.section)
            for lib in [
                *simulation.always,
                *simulation.diodes,
                *typical.libs,
                *typical.passive_corners[0].libs,
            ]
        ),
    ]
    return "".join(f'.include "{root / name}"\n' for name in files)


def _deck(
    dut: Block,
    vectors: list[str],
    pdk: pdk_lib.Pdk | None = None,
    scale: float | None = None,
) -> str:
    """A deck of `dut`, as the netlister writes it, with `pdk`'s models,
    between a source of 1 V at its pin `a` and ground at its pin `b`, that
    prints each of `vectors` after an operating point."""
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VA", parts.vsource(1.0), p="a", n="gnd")
    bench.add("DUT", dut, a="a", b="gnd")
    package = bench.build("bench", [ground("gnd")]).package
    circuit = netlister_testing.circuit(
        package,
        pdk,
        stress_scales=None if scale is None else {dut.name: scale},
    )
    head = _models(pdk) if pdk is not None else ""
    return (
        f"* the written form\n{head}{circuit}\n"
        f".control\nset numdgt=17\nop\n{_printing(vectors)}.endc\n.end\n"
    )


def _numbers(kind: str) -> list[str]:
    """The numbers of every form that the grammar has in a position of a
    card of `kind`, of each mantissa, exponent and suffix."""
    return [
        mantissa + exponent + suffix
        for mantissa in _MANTISSAS
        for exponent in _EXPONENTS
        for suffix in _SUFFIXES[kind]
    ]


def _refused(
    module: str,
    cards: list[str],
    pdk: pdk_lib.Pdk | None,
    pins: tuple[str, str] = ("a", "b"),
) -> str:
    """The netlister's refusal of module `module` of `cards`, of `pins`."""
    try:
        netlister_testing.circuit(
            _deck_package(_block(module, list(pins), cards), pins),
            pdk,
            stress_scales={module: 1.0}
            if pdk is not None
            and simulation_lib.simulation_of(pdk).HasField("stress_subcircuits")
            else None,
        )
    except ValueError as error:
        return str(error)
    raise AssertionError(f"the netlister writes {cards}")


def _deck_package(
    dut: Block, pins: tuple[str, str] = ("a", "b")
) -> circuit_pb2.Package:
    """A testbench of `dut`, its first pin driven and its second grounded."""
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    bench.add("VA", parts.vsource(1.0), p="a", n="gnd")
    bench.place("DUT", dut, {pins[0]: "a", pins[1]: "gnd"})
    return bench.build("bench", [ground("gnd")]).package


class NamesTest(unittest.TestCase):
    def test_names_and_nodes(self) -> None:
        for case, characters in _NAMES.items():
            cards: list[str] = []
            # Each node's resistance to the pin `b`, which sets the current
            # from `a` through it.
            ohms: dict[str, float] = {}
            for index, character in enumerate([*characters, "."]):
                tag = character if character != "." else "dot"
                node = f"n{character}" if character != "." else "n.d"
                ohms[tag] = 100.0 * (index + 1)
                cards += [
                    f"R{tag}a a {node} 1000",
                    f"R{tag}b {node} b {ohms[tag]!r}",
                ]
            vectors = [f"@r.xdut.r{tag.lower()}a[i]" for tag in ohms]
            output = _ngspice(_deck(_block("dut", ["a", "b"], cards), vectors))
            for tag, resistance in ohms.items():
                with self.subTest(case=case, node=tag):
                    current = _printed(output, f"@r.xdut.r{tag.lower()}a[i]")
                    self.assertAlmostEqual(
                        current * (1000 + resistance), 1.0, delta=1e-12
                    )


class NumbersTest(unittest.TestCase):
    def test_each_position_reads_each_number_as_stated(self) -> None:
        """ngspice's reading of an R and a C card's value and of a D card's
        parameter, `_evaluated`'s to the bit and within 2e-15 of Ledare's;
        of an X card's parameter, Ledare's to the bit, held in ngspice by
        a difference of 0, and of its device, `_substituted`'s."""
        positions = {kind: _numbers(kind) for kind in "RCXD"}
        lines = [
            "* numbers",
            ".subckt k p q pq=1 ref=1",
            "c0 p q {1 + (pq - ref) / ref * 1e20}",
            "c1 p q {pq}",
            ".ends k",
            ".model dd d",
            ".subckt dut a b",
        ]
        vectors: dict[str, tuple[str, str]] = {}
        for kind, values in positions.items():
            for index, value in enumerate(values):
                name = f"{kind.lower()}{index}"
                if kind == "R":
                    # Of at least 1 milliohm, the grammar's least.
                    if number(value) >= 1e-3:
                        lines.append(f"R{name} a b {value}")
                        vectors[f"@r.xdut.r{name}[resistance]"] = (kind, value)
                elif kind == "C":
                    lines.append(f"C{name} a b {value}")
                    vectors[f"@c.xdut.c{name}[capacitance]"] = (kind, value)
                elif kind == "D":
                    lines.append(f"D{name} a b dd area={value}")
                    vectors[f"@d.xdut.d{name}[area]"] = (kind, value)
                elif number(value) != 0:
                    lines.append(f"X{name} a b k pq={value} ref={number(value)!r}")
                    vectors[f"@c.xdut.x{name}.c0[capacitance]"] = ("=", value)
                    vectors[f"@c.xdut.x{name}.c1[capacitance]"] = (kind, value)
        # No source, so that the operating point is 0 V everywhere, at
        # values at the bounds.
        lines += [".ends dut", "Xdut a 0 dut"]
        deck = "\n".join(lines) + "\n"
        deck += f".control\nset numdgt=17\nop\n{_printing(list(vectors))}.endc\n.end\n"
        output = _ngspice(deck)
        for vector, (kind, value) in vectors.items():
            with self.subTest(position=kind, value=value):
                found = _printed(output, vector)
                if kind == "=":
                    self.assertEqual(found, 1.0)
                elif kind == "X":
                    self.assertEqual(found, _substituted(number(value)))
                else:
                    self.assertEqual(found, _evaluated(value))
                    ledare = number(value)
                    self.assertLessEqual(abs(found - ledare), 2e-15 * abs(ledare))

    def test_past_the_bounds_ngspices_readings_part(self) -> None:
        """An exponent of three digits, which the grammar refuses, reads past
        a double's normal range: a NaN in a C card's value but 0 in a
        parameter, and below it, apart by a percent, as a device of the
        subcircuit takes the parameter."""
        values = ("0e309", "100e-310")
        lines = [
            "* past the bounds",
            ".subckt k p q pq=1",
            "c1 p q {pq}",
            ".ends k",
            ".subckt dut a b",
            *(f"C{i} a b {value}" for i, value in enumerate(values)),
            *(f"X{i} a b k pq={value}" for i, value in enumerate(values)),
            ".ends dut",
            "Xdut a 0 dut",
        ]
        vectors = [f"@c.xdut.c{i}[capacitance]" for i in range(len(values))]
        vectors += [f"@c.xdut.x{i}.c1[capacitance]" for i in range(len(values))]
        # Printed without an analysis, which a NaN may fail.
        ran = _run(
            "\n".join(lines)
            + f"\n.control\nset numdgt=17\n{_printing(vectors)}.endc\n.end\n"
        )
        output = ran.stdout + ran.stderr
        self.assertTrue(math.isnan(_printed(output, "@c.xdut.c0[capacitance]")))
        self.assertEqual(_printed(output, "@c.xdut.x0.c1[capacitance]"), 0.0)
        card, parameter = (
            _printed(output, f"@c.xdut.{name}[capacitance]") for name in ("c1", "x1.c1")
        )
        self.assertGreater(abs(parameter / card - 1), 0.01)
        for value in values:
            with self.subTest(value=value):
                self.assertRegex(
                    _refused("dut", [f"C0 a b {value}"], None), "isn't a number"
                )


class VocabularyTest(unittest.TestCase):
    def test_gf180mcuds_cells_and_parameters(self) -> None:
        pdk = pdk_testing.load("gf180mcuD")
        mosfet = {
            "w": "1u",
            "l": "2.8e-07",
            "ad": "0.26p",
            "as": "0.52p",
            "pd": "1.52u",
            "ps": "2.52u",
            "nrd": "0.164556",
            "nrs": "0.0828147",
            "sa": "6.56e-06",
            "sb": "4.4e-07",
        }
        self._held(
            pdk,
            mosfet,
            "m0",
            exact=True,
            passives={
                # The cell's device that each of its parameters sets.
                "cap_mim_2f0_m4m5_noshield": (
                    {"c_width": "5u", "c_length": "5u"},
                    "@c.{}.c_cap[capacitance]",
                ),
                "cap_mim_2f0fF": (
                    {"c_width": "5u", "c_length": "5u"},
                    "@c.{}.c_cap[capacitance]",
                ),
                "ppolyf_u_1k": (
                    {"r_width": "1u", "r_length": "10u"},
                    "@c.{}.c1[capacitance]",
                ),
                "ppolyf_u": (
                    {"r_width": "1u", "r_length": "10u"},
                    "@c.{}.c1[capacitance]",
                ),
            },
        )

    def test_sky130as_cells_and_parameters(self) -> None:
        pdk = pdk_testing.load("sky130A")
        mosfet = {
            "w": "1",
            "l": "0.15",
            "ad": "0.28",
            "as": "0.53",
            "pd": "2.28",
            "ps": "4.53",
            "nrd": "0.14",
            "nrs": "0.07",
            "sa": "0.44",
            "sb": "1.2",
        }
        self._held(
            pdk,
            mosfet,
            "m{cell}",
            exact=False,
            passives={
                "sky130_fd_pr__cap_mim_m3_1": (
                    {"w": "10", "l": "10"},
                    "@c.{}.c1[capacitance]",
                ),
                "sky130_fd_pr__res_high_po_0p35": (
                    {"l": "10"},
                    "@c.{}.c1[capacitance]",
                ),
            },
        )

    def _held(
        self,
        pdk: pdk_lib.Pdk,
        mosfet: dict[str, str],
        model: str,
        exact: bool,
        passives: dict[str, tuple[dict[str, str], str]],
    ) -> None:
        """Each cell of `pdk`'s vocabulary with each of its parameters:
        a MOSFET's, `mosfet`, at its model's instance, `model`, to the bit
        where `exact`, else at the models' scale; a passive's, each of
        `passives`' parameters doubled in a card of its own, which changes
        the device that it names; a diode's, a subcircuit's or a model's,
        at its D device, to the bit."""
        subcircuits, models = _vocabulary(pdk)
        self.assertEqual(
            set(subcircuits) - set(passives),
            {
                *(
                    cell
                    for c in pdk.descriptor.device_classes
                    for cell in (c.nmos.cell, c.pmos.cell)
                ),
                *(c.cell for c in pdk.descriptor.diode_classes if c.spice.subcircuit),
            },
        )
        cards: list[str] = []
        checks: list[tuple[str, str, float]] = []
        changed: list[tuple[str, str]] = []
        unit = simulation_lib.cards_of(pdk).length_unit_m
        powers = {"ad": 2, "as": 2, "nrd": 0, "nrs": 0}
        # Each MOSFET cell's least length, in the netlists' unit, at which
        # a bin of its models takes it.
        least = {
            m.cell: f"{m.min_length_nm * 1e-9 / unit:g}"
            for c in pdk.descriptor.device_classes
            for m in (c.nmos, c.pmos)
        }
        for index, (cell, allowed) in enumerate(sorted(subcircuits.items())):
            name = f"x{index}"
            if allowed == frozenset(mosfet):
                given = {**mosfet, "l": least[cell]}
                cards.append(
                    f"X{index} a a a a {cell} "
                    + " ".join(f"{p}={v}" for p, v in given.items())
                )
                device = model.format(cell=cell)
                for parameter, value in given.items():
                    scale = unit ** powers.get(parameter, 1)
                    checks.append(
                        (
                            f"@m.xdut.{name}.{device}[{parameter}]",
                            parameter,
                            _substituted(number(value)) * scale,
                        )
                    )
            elif cell in passives:
                given, vector = passives[cell]
                self.assertEqual(set(given), allowed)
                pins = " a b b" if "res" in cell or "ppoly" in cell else " a b"
                cards.append(
                    f"X{index}{pins} {cell} "
                    + " ".join(f"{p}={v}" for p, v in given.items())
                )
                for k, parameter in enumerate(sorted(given)):
                    doubled = {**given, parameter: _doubled(given[parameter])}
                    cards.append(
                        f"X{index}d{k}{pins} {cell} "
                        + " ".join(f"{p}={v}" for p, v in doubled.items())
                    )
                    changed.append(
                        (
                            vector.format(f"xdut.{name}"),
                            vector.format(f"xdut.{name}d{k}"),
                        )
                    )
            else:
                # A diode of a subcircuit, its area and perimeter.
                values = dict(zip(sorted(allowed), ("1", "4"), strict=True))
                cards.append(
                    f"X{index} b a {cell} "
                    + " ".join(f"{p}={v}" for p, v in values.items())
                )
                for parameter, value in values.items():
                    checks.append(
                        (
                            f"@d.xdut.{name}.d0[{'area' if parameter == 'area' else 'pj'}]",
                            parameter,
                            _substituted(number(value)),
                        )
                    )
        for index, (model_name, allowed) in enumerate(sorted(models.items())):
            values = dict(zip(sorted(allowed), ("1p", "4u"), strict=True))
            cards.append(
                f"D{index} b a {model_name} "
                + " ".join(f"{p}={v}" for p, v in values.items())
            )
            for parameter, value in values.items():
                checks.append(
                    (f"@d.xdut.d{index}[{parameter}]", parameter, _evaluated(value))
                )
        scale = (
            1.0
            if simulation_lib.simulation_of(pdk).HasField("stress_subcircuits")
            else None
        )
        vectors = [vector for vector, _, _ in checks]
        vectors += [vector for pair in changed for vector in pair]
        output = _ngspice(_deck(_block("dut", ["a", "b"], cards), vectors, pdk, scale))
        for vector, parameter, expected in checks:
            with self.subTest(pdk=pdk.name, vector=vector):
                found = _printed(output, vector)
                if exact:
                    self.assertEqual(found, expected)
                else:
                    self.assertAlmostEqual(found, expected, delta=1e-15 * abs(expected))
        for given, doubled in changed:
            with self.subTest(pdk=pdk.name, vector=doubled):
                self.assertNotEqual(_printed(output, given), _printed(output, doubled))


def _doubled(value: str) -> str:
    """`value`, a number of the grammar, twice."""
    suffix = value[-1] if value[-1] in "fpnum" else ""
    return f"{float(value.removesuffix(suffix)) * 2!r}{suffix}"


class RefusedTest(unittest.TestCase):
    """What the netlister refuses, held to what ngspice would make of it."""

    def test_a_parameter_that_the_subcircuit_computes(self) -> None:
        """gf180mcuD's MOSFET subcircuit computes its estimate of the stress
        from the netlister's scale, which an instance's parameter of the
        name would override: the threshold and the mobility then as
        without it. The grammar refuses each."""
        pdk = pdk_testing.load("gf180mcuD")
        finger = "X0 b a b b nfet_03v3 w=1u l=2.8e-07 sa=3e-07 sb=3e-07"
        overrides = ("", "ledare_stress_on=0", "ledare_stress_dvth0=0")
        lines = [".subckt dut a b"]
        lines += [
            f"{finger.replace('X0', f'X{i}')} ledare_stress=1 {override}".rstrip()
            for i, override in enumerate(overrides)
        ]
        lines.append(".ends dut")
        vectors = [
            f"@m.xdut.x{i}.m0[{p}]" for i in range(len(overrides)) for p in ("delvto",)
        ]
        output = _ngspice(
            f"* overrides\n{_models(pdk)}"
            + "\n".join(lines)
            + f"\nVA a 0 1\nXdut a 0 dut\n.control\nset numdgt=17\nop\n"
            f"{_printing(vectors)}.endc\n.end\n"
        )
        estimate = _printed(output, "@m.xdut.x0.m0[delvto]")
        self.assertGreater(abs(estimate), 1e-3)
        for index, override in enumerate(overrides[1:], start=1):
            with self.subTest(override=override):
                self.assertEqual(_printed(output, f"@m.xdut.x{index}.m0[delvto]"), 0)
                self.assertRegex(
                    _refused("dut", [f"{finger} {override}"], pdk), "netlister's own"
                )

    def test_a_node_named_inside_an_instance(self) -> None:
        """gf180mcuD's poly resistor has nodes of its own, `11` and `21`,
        which a module's node named `x0.11` would join: the resistor's body
        then in parallel with what the node holds. The grammar refuses it,
        as any node whose first name is an instance's."""
        pdk = pdk_testing.load("gf180mcuD")
        resistor = "X0 a b b ppolyf_u_1k r_width=1u r_length=10u"
        output = _ngspice(
            f"* a node inside an instance\n{_models(pdk)}"
            f".subckt dut a b\n{resistor}\nR0 x0.11 b 1000\n.ends dut\n"
            f".subckt apart a b\n{resistor}\nR0 n.11 b 1000\n.ends apart\n"
            "VA a 0 1\nXdut a 0 dut\nXapart a 0 apart\n"
            ".control\nset numdgt=17\nop\nprint @r.xdut.x0.rt1[i] @r.xapart.x0.rt1[i]\n"
            ".endc\n.end\n"
        )
        self.assertGreater(
            _printed(output, "@r.xdut.x0.rt1[i]"),
            1.5 * _printed(output, "@r.xapart.x0.rt1[i]"),
        )
        self.assertRegex(
            _refused("dut", [resistor, "R0 x0.11 b 1000"], pdk), "inside X0"
        )

    def test_a_node_named_as_an_instance_alone(self) -> None:
        """A node of an instance's name alone, `x0` beside X0, is a node of
        its own, as `n0` is: ngspice names a node inside X0 `x0.<node>`.
        The netlister writes it, as Magic's nodes of a block's net `x0`
        would be."""
        pdk = pdk_testing.load("gf180mcuD")
        resistor = "X0 a b b ppolyf_u_1k r_width=1u r_length=10u"
        output = _ngspice(
            f"* an instance's name alone\n{_models(pdk)}"
            f".subckt bare a b\n{resistor}\nR0 a x0 3000\nR1 x0 b 1000\n.ends bare\n"
            f".subckt apart a b\n{resistor}\nR0 a n0 3000\nR1 n0 b 1000\n.ends apart\n"
            "VA a 0 1\nXbare a 0 bare\nXapart a 0 apart\n"
            ".control\nset numdgt=17\nop\n"
            "print v(xbare.x0) v(xapart.n0) @r.xbare.x0.rt1[i] @r.xapart.x0.rt1[i]\n"
            ".endc\n.end\n"
        )
        self.assertAlmostEqual(_printed(output, "v(xbare.x0)"), 0.25, delta=1e-12)
        self.assertAlmostEqual(_printed(output, "v(xapart.n0)"), 0.25, delta=1e-12)
        self.assertAlmostEqual(
            _printed(output, "@r.xbare.x0.rt1[i]")
            / _printed(output, "@r.xapart.x0.rt1[i]"),
            1,
            delta=1e-12,
        )
        netlister_testing.circuit(
            _deck_package(
                _block("bare", ["a", "b"], [resistor, "R0 a x0 3000", "R1 x0 b 1000"])
            ),
            pdk,
            stress_scales={"bare": 1.0}
            if simulation_lib.simulation_of(pdk).HasField("stress_subcircuits")
            else None,
        )

    def test_a_parameter_of_an_r_or_a_c_card(self) -> None:
        """ngspice takes a capacitor's `m=` and a resistor's `m=`, `r=` and
        `scale=` as changing it, which the grammar refuses, and which a typed
        card of a resistor or a capacitor can't hold."""
        cards = {
            "C0 a b 1f m=1000": ("@c.xdut.c0[capacitance]", 1e-12),
            "R1 a b 1000 m=2": ("@r.xdut.r1[i]", 2e-3),
            "R2 a b 1000 r=2000": ("@r.xdut.r2[i]", 0.5e-3),
            "R3 a b 1000 scale=2": ("@r.xdut.r3[i]", 0.5e-3),
        }
        output = _ngspice(
            "* parameters\n.subckt dut a b\n" + "\n".join(cards) + "\n.ends dut\n"
            "VA a 0 1\nXdut a 0 dut\n.control\nset numdgt=17\nop\n"
            f"{_printing([v for v, _ in cards.values()])}.endc\n.end\n"
        )
        for card, (vector, value) in cards.items():
            with self.subTest(card=card):
                self.assertAlmostEqual(_printed(output, vector) / value, 1, delta=1e-12)
                with self.assertRaisesRegex(ValueError, "parameter"):
                    cards_testing.card(card)

    def test_temper(self) -> None:
        """ngspice fails on a node, a pin or a subcircuit named `temper`, in
        any case, as the netlister would write it: it crashes, or now and
        then stops with an error instead, so the test holds it to failing,
        not to how; the netlister refuses each."""
        for name in ("temper", "TEMPER"):
            for subckt, pins, card in (
                ("dut", ("a", "b"), f"R0 a {name} 1000"),
                ("dut", ("a", name), f"R0 a {name} 1000"),
                (name, ("a", "b"), "R0 a b 1000"),
            ):
                with self.subTest(name=name, subckt=subckt, pins=pins):
                    ran = _run(
                        f"* temper\n.subckt {subckt} {' '.join(pins)}\n{card}\n"
                        f"R1 a b 1000\n.ends\nVA a 0 1\nXdut a 0 {subckt}\n"
                        ".control\nop\n.endc\n.end\n"
                    )
                    self.assertNotEqual(ran.returncode, 0)
                    self.assertRegex(
                        _refused(subckt, [card, "R1 a b 1000"], None, pins),
                        "temperature",
                    )

    def test_a_subcircuit_named_as_the_ground(self) -> None:
        """ngspice reads a subcircuit's name `gnd`, in any case, as the global
        ground's, 0, in the instance's X card but not in the .subckt card, so
        that the instance finds no subcircuit; the grammar refuses it."""
        for name in ("gnd", "GND"):
            with self.subTest(name=name):
                ran = _run(
                    f"* ground\n.subckt {name} a b\nR0 a b 1000\n.ends\n"
                    f"VA a 0 1\nXdut a 0 {name}\n.control\nop\n.endc\n.end\n"
                )
                self.assertNotEqual(ran.returncode, 0)
                self.assertIn(
                    "Too few parameters for subcircuit", ran.stdout + ran.stderr
                )
                self.assertRegex(_refused(name, ["R0 a b 1000"], None), "global ground")


class DiodeTest(unittest.TestCase):
    def test_a_gf180mcud_diode_as_magic_extracts_it(self) -> None:
        """Magic's D card of a GF180MCU diode, a model of the PDK's, reads
        and simulates, its area and its perimeter as written."""
        pdk = pdk_testing.load("gf180mcuD")
        card = "D0 b a diode_nd2ps_03v3 pj=4u area=1p"
        output = _ngspice(
            _deck(
                _block("dut", ["a", "b"], [card]),
                ["@d.xdut.d0[area]", "@d.xdut.d0[pj]", "@d.xdut.d0[id]"],
                pdk,
            )
        )
        self.assertEqual(_printed(output, "@d.xdut.d0[area]"), _evaluated("1p"))
        self.assertEqual(_printed(output, "@d.xdut.d0[pj]"), _evaluated("4u"))
        # Reverse biased, at 1 V, a leakage.
        self.assertLess(_printed(output, "@d.xdut.d0[id]"), 0)


if __name__ == "__main__":
    unittest.main()
