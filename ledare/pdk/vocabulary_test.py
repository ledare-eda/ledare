# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds each PDK's vocabulary of the cells of an extracted netlist
(ledare/circuit/magic_netlist.rs, `vocabulary`), by which the extraction
reads Magic's netlist and the deck compiler holds a module of cards
(ledare/toolbox/ngspice/compile/body.rs), to both of Ledare's
copies of its models, `<pdk>_models` and `<pdk>_mismatch_models`:

- each cell that an X card may instantiate is a subcircuit that each copy
  defines, and each parameter that the grammar lets the card give it, in
  each of its definitions, is one of its interface's: declared on its
  `.subckt` card, or, where that card declares none, as SKY130's
  subcircuits declare theirs, on the `.param` cards right after it, before
  any element; never one that a `.param` card of its body assigns after
  that, which the subcircuit computes for itself, and which an instance's
  parameter of its name would override, as ngspice moves every `.param` of
  a subcircuit's body onto its `.subckt` card (inpcom.c,
  `inp_add_params_to_subckt`);
- each model that a D card may name is a diode's model, `.model <name> d`,
  in each copy, whose parameters are ngspice's instance parameters of a
  diode that scale its junction, `area` and `pj`."""

from __future__ import annotations

import re
import unittest
from collections.abc import Collection, Iterator
from dataclasses import dataclass
from pathlib import Path

from ledare.circuit import extraction_testing
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing

_PDKS = ("gf180mcuD", "sky130A")
# The names that a card assigns, `name=value`, outside its quoted and
# braced expressions.
_ASSIGNED = re.compile(r"([A-Za-z_]\w*)\s*=(?!=)")
_EXPRESSION = re.compile(r"'[^']*'|\{[^}]*\}")
# ngspice's instance parameters of a diode that scale its junction.
_DIODE = {"area", "pj"}


@dataclass(frozen=True)
class _Definition:
    """A subcircuit's definition in a file: the parameters of its
    interface, and those that its body assigns after it."""

    path: Path
    interface: frozenset[str]
    assigned: frozenset[str]


def _cards(text: str) -> Iterator[str]:
    """The cards of `text`, each with its continuation lines, without its
    comment lines."""
    card: str | None = None
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("*"):
            continue
        if stripped.startswith("+"):
            if card is not None:
                card += " " + stripped[1:]
            continue
        if card is not None:
            yield card
        card = stripped
    if card is not None:
        yield card


def _assigned(card: str) -> set[str]:
    """The names that `card` assigns, in lower case."""
    return {name.lower() for name in _ASSIGNED.findall(_EXPRESSION.sub("", card))}


def _definitions(root: Path, cells: Collection[str]) -> dict[str, list[_Definition]]:
    """Each definition of each of `cells`, in lower case, in the files under
    `root`."""
    wanted = {cell.lower() for cell in cells}
    pattern = re.compile(
        r"(?im)^\s*\.subckt\s+(" + "|".join(map(re.escape, sorted(wanted))) + r")\s"
    )
    found: dict[str, list[_Definition]] = {cell: [] for cell in wanted}
    for path in sorted(p for p in root.rglob("*") if p.is_file()):
        text = path.read_text(errors="replace")
        if pattern.search(text) is None:
            continue
        cards = iter(_cards(text))
        for card in cards:
            words = card.split()
            if words[0].lower() != ".subckt" or words[1].lower() not in wanted:
                continue
            interface = _assigned(card)
            declared = bool(interface)
            assigned: set[str] = set()
            element = False
            for inner in cards:
                keyword = inner.split()[0].lower()
                if keyword.startswith(".ends"):
                    break
                if keyword.startswith(".para"):
                    if declared or element:
                        assigned |= _assigned(inner)
                    else:
                        interface |= _assigned(inner)
                elif not keyword.startswith("."):
                    element = True
            found[words[1].lower()].append(
                _Definition(path, frozenset(interface), frozenset(assigned))
            )
    return found


def _models(root: Path, names: Collection[str]) -> dict[str, list[str]]:
    """The type of each `.model` card of each of `names`, in lower case, in
    the files under `root`."""
    wanted = {name.lower() for name in names}
    pattern = re.compile(
        r"(?im)^\s*\.model\s+("
        + "|".join(map(re.escape, sorted(wanted)))
        + r")\s+(\w+)"
    )
    found: dict[str, list[str]] = {name: [] for name in wanted}
    for path in sorted(p for p in root.rglob("*") if p.is_file()):
        for name, kind in pattern.findall(path.read_text(errors="replace")):
            found[name.lower()].append(kind.lower())
    return found


class VocabularyTest(unittest.TestCase):
    def test_each_cells_parameters_are_its_interfaces_in_both_copies(self) -> None:
        for name in _PDKS:
            pdk = pdk_testing.load(name)
            vocabulary = extraction_testing.vocabulary(pdk)
            for copy, root in (
                ("models", pdk_lib.models_root(pdk)),
                ("mismatch_models", pdk_lib.mismatch_root(pdk)),
            ):
                definitions = _definitions(root, vocabulary.subcircuits)
                for cell, allowed in sorted(vocabulary.subcircuits.items()):
                    found = definitions[cell.lower()]
                    with self.subTest(pdk=name, copy=copy, cell=cell):
                        self.assertTrue(found, f"no file of the copy defines {cell}")
                        for definition in found:
                            where = definition.path.relative_to(root)
                            self.assertEqual(
                                sorted(allowed - definition.interface),
                                [],
                                f"{where}: {cell}'s interface is "
                                f"{sorted(definition.interface)}",
                            )
                            self.assertEqual(
                                sorted(allowed & definition.assigned),
                                [],
                                f"{where}: {cell}'s body assigns them",
                            )
                models = _models(root, vocabulary.models)
                for model, allowed in sorted(vocabulary.models.items()):
                    with self.subTest(pdk=name, copy=copy, model=model):
                        self.assertTrue(models[model.lower()])
                        self.assertEqual(set(models[model.lower()]), {"d"})
                        self.assertLessEqual(set(allowed), _DIODE)

    def test_an_internal_parameter_is_found(self) -> None:
        """A parameter that a subcircuit computes, as gf180mcuD's copies'
        MOSFET subcircuits compute their estimate of the stress, isn't of
        its interface, which a parameter of the vocabulary would be."""
        pdk = pdk_testing.load("gf180mcuD")
        cell = pdk.descriptor.device_classes[0].nmos.cell
        definitions = _definitions(pdk_lib.models_root(pdk), [cell])[cell]
        # The definitions that the copy writes the estimate into.
        stressed = [d for d in definitions if "ledare_stress" in d.interface]
        self.assertTrue(stressed)
        for definition in stressed:
            self.assertIn("ledare_stress_on", definition.assigned)
            self.assertNotIn("ledare_stress_on", definition.interface)


if __name__ == "__main__":
    unittest.main()
