# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The circuit parity test's own pieces: how an operation's exception ends
it, how a declared intent's expansion ends, a module's symmetry, the
package's canonical form and its modules' hashes, validation's problems,
the scrambled package and its answers held to the package's, and where two
answers first differ."""

from __future__ import annotations

import unittest

from google.protobuf import text_format

from ledare.circuit import (
    canonical,
    circuit_pb2,
    electrical,
    net_images_pb2,
    symmetry,
    validate,
)
from ledare.circuit.parity import parity, parity_pb2
from ledare.pdk.pdk import PdkError
from ledare.schematic.procedural import declarations_pb2

_PACKAGE = """
top: "cell"
modules { name: "child" kind: MANUFACTURABLE }
modules {
  name: "cell"
  kind: MANUFACTURABLE
  ports { name: "a" }
  ports { name: "b" }
  netlist {
    nets: "a"
    nets: "b"
    nets: "c"
    instances {
      name: "X1"
      module: "child"
      connections { port: "p" net: "a" }
      connections { port: "q" net: "b" }
    }
    devices { name: "M1" }
    devices { name: "M2" }
    intents {
      match {
        members: "M1"
        members: "M2"
        members: "M3"
        geometry: UNIT_DEVICES
        geometry: PROXIMITY
        electrical: WIRING_DROP_MATCH
      }
    }
    intents { match { members: "M1" members: "M2" } }
    intents { symmetry { a: "M1" b: "M2" } }
    intents { mirrored { a: "M3" b: "M4" } }
    intents {
      mirror_parasitics {
        capacitance: true
        nets: "a"
        nets: "b"
        exclude_capacitances { a: "a" b: "b" }
        exclude_capacitances { a: "c" b: "d" }
      }
    }
  }
}
"""

_SCRAMBLED = """
top: "cell"
modules {
  name: "cell"
  kind: MANUFACTURABLE
  ports { name: "a" }
  ports { name: "b" }
  netlist {
    nets: "c"
    nets: "b"
    nets: "a"
    instances {
      name: "X1"
      module: "child"
      connections { port: "q" net: "b" }
      connections { port: "p" net: "a" }
    }
    devices { name: "M2" }
    devices { name: "M1" }
    intents {
      mirror_parasitics {
        capacitance: true
        nets: "b"
        nets: "a"
        exclude_capacitances { a: "d" b: "c" }
        exclude_capacitances { a: "b" b: "a" }
      }
    }
    intents { mirrored { a: "M4" b: "M3" } }
    intents { symmetry { a: "M2" b: "M1" } }
    intents { match { members: "M1" members: "M2" } }
    intents {
      match {
        members: "M3"
        members: "M2"
        members: "M1"
        electrical: WIRING_DROP_MATCH
      }
    }
    intents {
      match { members: "M3" members: "M2" members: "M1" geometry: PROXIMITY }
    }
    intents {
      match { members: "M3" members: "M2" members: "M1" geometry: UNIT_DEVICES }
    }
  }
}
modules { name: "child" kind: MANUFACTURABLE }
"""


def _package(text: str) -> circuit_pb2.Package:
    return text_format.Parse(text, circuit_pb2.Package())


class EndedTest(unittest.TestCase):
    def test_each_class_of_error_has_its_ending(self) -> None:
        def raising(error: Exception) -> parity._Ended[int]:
            def call() -> int:
                raise error

            return parity._ended("operation", call)

        self.assertEqual(parity._ended("operation", lambda: 3).value, 3)
        pdk = raising(PdkError("too small"))
        self.assertEqual(
            (pdk.ending, pdk.error), (parity_pb2.ERROR, "PdkError: too small")
        )
        for error, words in (
            (symmetry.SymmetryError("cell: M1"), "SymmetryError: cell: M1"),
            (electrical.ExclusionError("refers"), "ExclusionError: refers"),
        ):
            ended = raising(error)
            self.assertEqual((ended.ending, ended.error), (parity_pb2.ERROR, words))
        self.assertEqual(raising(KeyError("d")).ending, parity_pb2.MISSING)
        self.assertEqual(raising(ValueError("no kind")).ending, parity_pb2.UNSUPPORTED)
        with self.assertRaisesRegex(
            parity._Raised, "operation raised ZeroDivisionError: by 0"
        ):
            raising(ZeroDivisionError("by 0"))


def _expanded(text: str) -> parity_pb2.Expanded:
    return parity._expanded(
        "operation", text_format.Parse(text, declarations_pb2.DeclaredIntent())
    )


class ExpandedTest(unittest.TestCase):
    def test_an_intent_is_expanded_with_its_source(self) -> None:
        preset = _expanded('minimal_match { members: "M1" members: "M2" }')
        self.assertEqual(preset.ending, parity_pb2.VALUE)
        self.assertEqual(
            [sourced.source for sourced in preset.intents], ["minimal_match"] * 5
        )
        group = _expanded('group { kind: "common_centroid" members: "M1" }')
        (sourced,) = group.intents
        self.assertEqual(sourced.source, "CommonCentroid")
        self.assertEqual(
            circuit_pb2.Intent.FromString(sourced.intent),
            circuit_pb2.Intent(
                match=circuit_pb2.MatchGroup(
                    members=["M1"], geometry=[circuit_pb2.MatchGroup.COMMON_CENTROID]
                )
            ),
        )

    def test_the_scripts_error_is_an_error_and_the_callers_unsupported(self) -> None:
        for text in (
            'minimal_match { without: "common_centroid" }',
            'precise_match { electrical { names: "same_well" } }',
            'group { kind: "CommonCentroid" }',
            "dummy_switch { numerator: -1 denominator: 2 }",
            # Python's protobuf refuses a term past 64 bits.
            "dummy_switch { numerator: -9223372036854775808 denominator: -1 }",
        ):
            with self.subTest(text):
                self.assertEqual(_expanded(text).ending, parity_pb2.ERROR)
        # A ratio over 0, a ZeroDivisionError, and an intent of no word, a
        # ValueError of the finish's.
        for text in ("dummy_switch { numerator: 1 }", ""):
            with self.subTest(text):
                self.assertEqual(_expanded(text).ending, parity_pb2.UNSUPPORTED)


_SYMMETRIC = """
top: "cell"
modules {
  name: "cell"
  ports { name: "i1" }
  ports { name: "i2" }
  netlist {
    nets: "i1"
    nets: "i2"
    nets: "vss"
    devices {
      name: "M1"
      mosfet { d: "vss" g: "i1" s: "vss" b: "vss" polarity: NMOS }
    }
    devices {
      name: "M2"
      mosfet { d: "vss" g: "i2" s: "vss" b: "vss" polarity: NMOS }
    }
    intents { symmetry { a: "M1" b: "M2" } }
    intents { mirror_parasitics { capacitance: true } }
    intents {
      mirror_parasitics {
        exclude_capacitances { a: "i1" b: "vss" }
      }
    }
  }
}
modules {
  name: "spice"
  external_spice { subckt: "spice" }
}
"""


class SymmetryTest(unittest.TestCase):
    def test_each_netlist_module_has_its_symmetry(self) -> None:
        (cell,) = parity._symmetry(_package(_SYMMETRIC))
        mapped = [(p.a, p.b) for p in cell.mirror.map]
        self.assertEqual(mapped, [("i1", "i2"), ("i2", "i1"), ("vss", "vss")])
        self.assertEqual(cell.partial, cell.mirror)
        self.assertEqual(
            [(p.a, p.b) for p in cell.pairs.map], [("M1", "M2"), ("M2", "M1")]
        )
        self.assertEqual(cell.mirrored.ending, parity_pb2.VALUE)
        self.assertEqual(list(cell.mirrored.map), [])
        # Each mirror parasitics declaration's, in the intents' order.
        self.assertEqual(
            [(e.ending, e.error) for e in cell.exclusions],
            [
                (parity_pb2.VALUE, ""),
                (
                    parity_pb2.ERROR,
                    "ExclusionError: capacitance exclusions need capacitance enabled",
                ),
            ],
        )
        self.assertEqual(cell.images.ending, parity_pb2.VALUE)
        self.assertEqual(
            net_images_pb2.NetImages.FromString(cell.images.bytes),
            net_images_pb2.NetImages(
                images=[
                    net_images_pb2.NetImage(net="i1", image="i2"),
                    net_images_pb2.NetImage(net="i2", image="i1"),
                ]
            ),
        )

    def test_a_failure_ends_its_operation_alone(self) -> None:
        package = _package(_SYMMETRIC)
        package.modules[0].netlist.intents.add().mirrored.a = "M1"
        package.modules[0].netlist.intents[-1].mirrored.b = "M9"
        (cell,) = parity._symmetry(package)
        self.assertEqual(cell.pairs.ending, parity_pb2.VALUE)
        self.assertEqual(
            (cell.mirrored.ending, cell.mirrored.error),
            (
                parity_pb2.ERROR,
                "SymmetryError: cell: M1 is in a symmetric pair and a mirrored pair",
            ),
        )
        self.assertEqual(cell.mirror.ending, parity_pb2.VALUE)
        self.assertEqual(cell.partial.ending, parity_pb2.ERROR)
        # The images say why, as their own value.
        self.assertEqual(cell.images.ending, parity_pb2.VALUE)
        self.assertEqual(
            net_images_pb2.NetImages.FromString(cell.images.bytes).no_symmetry,
            "cell: M1 is in a symmetric pair and a mirrored pair",
        )


class CanonicalTest(unittest.TestCase):
    def test_the_package_is_canonical_and_each_module_has_its_hash(self) -> None:
        package = _package(_SYMMETRIC)
        answer = parity._canonical(package)
        self.assertEqual(answer.ending, parity_pb2.VALUE)
        self.assertEqual(
            circuit_pb2.Package.FromString(answer.package),
            canonical.canonicalize(package),
        )
        # Each module's, in the package's order.
        self.assertEqual(
            [(h.module, h.ending, h.hash) for h in parity._hashes(package)],
            [
                (name, parity_pb2.VALUE, canonical.module_hash(package, name))
                for name in ("cell", "spice")
            ],
        )

    def test_a_failure_ends_its_operation_alone(self) -> None:
        # A device of no kind, which an exclusion's resolution reads.
        package = _package(_SYMMETRIC)
        cell = package.modules[0].netlist
        cell.devices.add(name="M3")
        cell.intents.add().mirror_parasitics.CopyFrom(
            circuit_pb2.MirrorParasitics(
                capacitance=True,
                exclude_capacitances=[circuit_pb2.NetPair(a="i1", b="vss")],
            )
        )
        self.assertEqual(
            parity._canonical(package),
            parity_pb2.Canonical(ending=parity_pb2.UNSUPPORTED),
        )
        self.assertEqual(
            [(h.module, h.ending) for h in parity._hashes(package)],
            [("cell", parity_pb2.UNSUPPORTED), ("spice", parity_pb2.VALUE)],
        )
        # A child that the package lacks.
        package = _package(_SYMMETRIC)
        package.modules[0].netlist.instances.add(name="X1", module="gone")
        self.assertEqual(parity._canonical(package).ending, parity_pb2.VALUE)
        self.assertEqual(
            [(h.module, h.ending, h.hash) for h in parity._hashes(package)][0],
            ("cell", parity_pb2.MISSING, ""),
        )


class ProblemsTest(unittest.TestCase):
    def test_the_problems_are_validations_in_its_order(self) -> None:
        package = _package(_SYMMETRIC)
        found = list(validate.problems(package))
        self.assertGreater(len(found), 1)
        self.assertEqual(
            parity._problems(package),
            parity_pb2.Problems(ending=parity_pb2.VALUE, problems=found),
        )
        # A valid package has none.
        valid = circuit_pb2.Package(top="")
        self.assertEqual(
            parity._problems(valid), parity_pb2.Problems(ending=parity_pb2.VALUE)
        )

    def test_a_polarity_of_no_name_in_a_matched_group_is_unsupported(self) -> None:
        package = _package(_SYMMETRIC)
        cell = package.modules[0].netlist
        text_format.Merge("polarity: 7", cell.devices[1].mosfet)
        cell.intents.add().match.CopyFrom(
            circuit_pb2.MatchGroup(
                members=["M1", "M2"], geometry=[circuit_pb2.MatchGroup.UNIT_DEVICES]
            )
        )
        self.assertEqual(
            parity._problems(package),
            parity_pb2.Problems(ending=parity_pb2.UNSUPPORTED),
        )


class ScrambledTest(unittest.TestCase):
    def test_the_orders_that_the_canonical_form_discards_are_reversed(self) -> None:
        self.assertEqual(parity.scrambled(_package(_PACKAGE)), _package(_SCRAMBLED))

    def test_the_package_is_left_as_it_is(self) -> None:
        package = _package(_PACKAGE)
        parity.scrambled(package)
        self.assertEqual(package, _package(_PACKAGE))


def _hashed(*hashes: tuple[str, str]) -> list[parity_pb2.ModuleHash]:
    return [
        parity_pb2.ModuleHash(module=module, ending=parity_pb2.VALUE, hash=hash)
        for module, hash in hashes
    ]


class UnscrambledTest(unittest.TestCase):
    def test_answers_that_the_canonical_form_undoes_differ_in_none(self) -> None:
        """Only the canonical form and the hashes are held, these by their
        module, as the scrambling reverses the modules."""
        form = parity_pb2.Canonical(ending=parity_pb2.VALUE, package=b"\x12\x01x")
        original = parity_pb2.Answers(
            encoded=b"", canonical=form, hashes=_hashed(("a", "1"), ("b", "2"))
        )
        scrambled = parity_pb2.Answers(
            encoded=b"\x12\x01x", canonical=form, hashes=_hashed(("b", "2"), ("a", "1"))
        )
        self.assertEqual(parity.unscrambled(original, scrambled), [])

    def test_a_canonical_form_differs_at_the_path_of_its_field(self) -> None:
        package = _package(_PACKAGE)
        as_is = package.SerializeToString(deterministic=True)
        package.modules[1].netlist.devices[1].name = "M3"
        (found,) = parity.unscrambled(
            parity_pb2.Answers(
                canonical=parity_pb2.Canonical(ending=parity_pb2.VALUE, package=as_is)
            ),
            parity_pb2.Answers(
                canonical=parity_pb2.Canonical(
                    ending=parity_pb2.VALUE,
                    package=package.SerializeToString(deterministic=True),
                )
            ),
        )
        self.assertTrue(found.startswith("canonical: the encodings differ"), found)
        self.assertIn("\n  as it is: ", found)
        self.assertIn("\n  scrambled: ", found)
        self.assertIn(
            ".name (field 1, at index 0 on the wire): as it is 0a024d32 "
            "scrambled 0a024d33",
            found,
        )

    def test_a_hash_differs_by_its_module(self) -> None:
        (found,) = parity.unscrambled(
            parity_pb2.Answers(hashes=_hashed(("a", "1"), ("b", "2"))),
            parity_pb2.Answers(hashes=_hashed(("b", "3"), ("a", "1"))),
        )
        self.assertEqual(
            found,
            "hashes, by module, [1]:\n"
            '  as it is:  module: "b" ending: VALUE hash: "2"\n'
            '  scrambled: module: "b" ending: VALUE hash: "3"',
        )


class DifferencesTest(unittest.TestCase):
    def test_the_same_answers_have_none(self) -> None:
        answers = parity_pb2.Answers(encoded=b"\x12\x01x")
        self.assertEqual(parity.differences(answers, answers), [])

    def test_an_encoding_differs_at_the_path_of_its_field(self) -> None:
        package = _package(_PACKAGE)
        python = package.SerializeToString(deterministic=True)
        package.modules[1].netlist.devices[1].name = "M3"
        rust = package.SerializeToString(deterministic=True)
        (found,) = parity.differences(
            parity_pb2.Answers(encoded=python), parity_pb2.Answers(encoded=rust)
        )
        self.assertIn(
            "Package.modules (field 1, at index 1 on the wire)"
            ".netlist (field 4, at index 4 on the wire)"
            ".devices (field 3, at index 5 on the wire)"
            ".name (field 1, at index 0 on the wire): python 0a024d32 rust 0a024d33",
            found,
        )

    def test_a_canonical_form_differs_in_its_ending_or_its_encoding(self) -> None:
        python = parity_pb2.Answers(
            canonical=parity_pb2.Canonical(
                ending=parity_pb2.VALUE, package=b"\x12\x01x"
            )
        )
        rust = parity_pb2.Answers(
            canonical=parity_pb2.Canonical(ending=parity_pb2.UNSUPPORTED)
        )
        self.assertEqual(
            parity.differences(python, rust),
            ["canonical: python ends VALUE, rust UNSUPPORTED"],
        )
        rust.canonical.CopyFrom(
            parity_pb2.Canonical(ending=parity_pb2.VALUE, package=b"\x12\x01y")
        )
        (found,) = parity.differences(python, rust)
        self.assertIn("\n  python: 120178\n  rust:   120179\n", found)
        self.assertIn(
            "Package.top (field 2, at index 0 on the wire): python 120178 rust 120179",
            found,
        )

    def test_problems_differ_in_their_endings_or_at_the_first_words(self) -> None:
        python = parity_pb2.Answers(
            problems=parity_pb2.Problems(
                ending=parity_pb2.VALUE, problems=["cell: a", "cell: b\x1c"]
            )
        )
        rust = parity_pb2.Answers(
            problems=parity_pb2.Problems(ending=parity_pb2.UNSUPPORTED)
        )
        self.assertEqual(
            parity.differences(python, rust),
            ["problems: python ends VALUE, rust UNSUPPORTED"],
        )
        rust.problems.CopyFrom(
            parity_pb2.Problems(
                ending=parity_pb2.VALUE, problems=["cell: a", "cell: b", "cell: c"]
            )
        )
        self.assertEqual(
            parity.differences(python, rust),
            [
                "problems: 2 (python) and 3 (rust), first differing at [1]:\n"
                "  python: 'cell: b\\x1c'\n"
                "  rust:   'cell: b'"
            ],
        )
        rust.problems.problems[1] = "cell: b\x1c"
        self.assertEqual(
            parity.differences(python, rust),
            [
                "problems: 2 (python) and 3 (rust), first differing at [2]:\n"
                "  python: (none)\n"
                "  rust:   'cell: c'"
            ],
        )

    def test_an_answer_differs_with_both_sides(self) -> None:
        python = parity_pb2.Answers(
            made=[parity_pb2.Made(name="M1", ending=parity_pb2.VALUE)]
        )
        rust = parity_pb2.Answers()
        (found,) = parity.differences(python, rust)
        self.assertEqual(
            found,
            'made[0]:\n  python: name: "M1" ending: VALUE\n  rust:   (none)',
        )

    def test_an_expanded_intent_differs_decoded_with_its_bytes(self) -> None:
        intent = circuit_pb2.Intent(sensitive=circuit_pb2.Sensitive(net="a"))
        python = parity_pb2.Answers(
            expanded=[
                parity_pb2.Expanded(
                    ending=parity_pb2.VALUE,
                    intents=[
                        parity_pb2.Sourced(
                            source="Sensitive", intent=intent.SerializeToString()
                        )
                    ],
                )
            ]
        )
        rust = parity_pb2.Answers(
            expanded=[parity_pb2.Expanded(ending=parity_pb2.ERROR)]
        )
        (found,) = parity.differences(python, rust)
        self.assertEqual(
            found,
            "expanded[0]:\n"
            "  python: ending: VALUE intents { source: 'Sensitive' intent: "
            '{ sensitive { net: "a" } } (2a030a0161) }\n'
            "  rust:   ending: ERROR",
        )

    def test_a_modules_symmetry_differs_with_its_images_decoded(self) -> None:
        images = net_images_pb2.NetImages(
            images=[net_images_pb2.NetImage(net="a", image="b")]
        )
        python = parity_pb2.Answers(
            symmetry=[
                parity_pb2.ModuleSymmetry(
                    module="cell",
                    images=parity_pb2.Encoded(
                        ending=parity_pb2.VALUE, bytes=images.SerializeToString()
                    ),
                )
            ]
        )
        rust = parity_pb2.Answers(
            symmetry=[
                parity_pb2.ModuleSymmetry(
                    module="cell", images=parity_pb2.Encoded(ending=parity_pb2.MISSING)
                )
            ]
        )
        (found,) = parity.differences(python, rust)
        self.assertEqual(
            found,
            "symmetry[0]:\n"
            '  python: module: "cell" images: VALUE '
            '{ images { net: "a" image: "b" } }\n'
            '  rust:   module: "cell" images: MISSING {  }',
        )


if __name__ == "__main__":
    unittest.main()
