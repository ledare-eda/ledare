# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The table of output kinds classifies each output that the ledger maps."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from third_party.drc import output_kinds, output_kinds_pb2
from third_party.drc import rules_pb2 as pb


def _entry(
    kind: pb.RuleKind,
    purposes: list[pb.GuidelinePurpose],
    deck: str,
    outputs: list[tuple[str, str]],
    title: str = "",
) -> pb.RuleEntry:
    return pb.RuleEntry(
        kind=kind,
        purposes=purposes,
        decks=[
            pb.DeckCoverage(
                deck=deck,
                title=title,
                outputs=[
                    pb.RuleOutput(name=name, guideline=guideline)
                    for name, guideline in outputs
                ],
            )
        ],
    )


class OutputKindsTest(unittest.TestCase):
    def test_a_rule_takes_precedence_and_guidelines_merge_purposes(self) -> None:
        ledger = pb.RuleLedger(
            rules=[
                _entry(pb.rule, [], "own", [("B.1", "")]),
                _entry(
                    pb.guideline,
                    [pb.reliability],
                    "guidelines",
                    [("SH.2_COMP", "SH.2"), ("PL.6", "PL.6")],
                    "contact spacing",
                ),
                _entry(
                    pb.guideline,
                    [pb.manufacturing_yield, pb.reliability],
                    "guidelines",
                    [("SH.2_COMP", "SH.2")],
                    "contact spacing",
                ),
                _entry(pb.rule, [], "guidelines", [("PL.6", "PL.6")], "poly"),
                _entry(pb.rule, [], "klayout_drc", [("A.1", "")]),
            ]
        )
        table = output_kinds.kinds(ledger)
        self.assertEqual(
            [(o.deck, o.name) for o in table.outputs],
            [
                ("guidelines", "PL.6"),
                ("guidelines", "SH.2_COMP"),
                ("klayout_drc", "A.1"),
                ("own", "B.1"),
            ],
        )
        shared, guideline, *rules = table.outputs
        self.assertEqual(shared.kind, pb.rule)
        self.assertEqual(list(shared.purposes), [])
        self.assertEqual((shared.title, shared.guideline), ("poly", "PL.6"))
        self.assertEqual(guideline.kind, pb.guideline)
        self.assertEqual(
            list(guideline.purposes), [pb.manufacturing_yield, pb.reliability]
        )
        self.assertEqual(
            (guideline.title, guideline.guideline), ("contact spacing", "SH.2")
        )
        self.assertEqual([o.kind for o in rules], [pb.rule, pb.rule])

    def test_main_writes_the_table_and_names_the_file_it_cannot_parse(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "rules.txtpb"
            output = Path(directory) / "output_kinds.binpb"
            source.write_text(
                'rules { kind: guideline purposes: rf_noise decks { deck: "g" '
                'title: "t" outputs { name: "N.1" guideline: "N.1" } } }\n'
            )
            self.assertEqual(output_kinds.main([str(source), str(output)]), 0)
            table = output_kinds_pb2.OutputKinds.FromString(output.read_bytes())
            self.assertEqual(
                table,
                output_kinds_pb2.OutputKinds(
                    outputs=[
                        output_kinds_pb2.OutputKind(
                            deck="g",
                            name="N.1",
                            kind=pb.guideline,
                            purposes=[pb.rf_noise],
                            title="t",
                            guideline="N.1",
                        )
                    ]
                ),
            )
            source.write_text("rules { nonsense: 1 }\n")
            self.assertEqual(output_kinds.main([str(source), str(output)]), 1)


if __name__ == "__main__":
    unittest.main()
