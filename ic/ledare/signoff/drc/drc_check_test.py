"""Guideline landing attribution uses recorded shape provenance."""

from __future__ import annotations

import unittest

from ic.drc import report_pb2, rules_pb2
from ic.ledare.layout import cell_pb2
from ic.ledare.signoff.drc import drc_check


def _landing(x1: int = 260) -> report_pb2.Violation:
    return report_pb2.Violation(
        places=[
            report_pb2.Place(
                cell="top",
                bounds_nm=report_pb2.Rect(x0=0, y0=0, x1=x1, y1=260),
            )
        ]
    )


def _shape(layer: str, source: cell_pb2.Shape.Source) -> cell_pb2.Shape:
    return cell_pb2.Shape(
        layer=layer,
        rect=cell_pb2.Rect(x0=0, y0=0, x1=260, y1=260),
        source=source,
    )


class OriginTest(unittest.TestCase):
    def test_report_keeps_guidelines_and_provenance_separate(self) -> None:
        package = report_pb2.Report(cell="top", pdk="gf180mcuD", guideline_findings=1)
        deck = package.decks.add()
        deck.configuration.id = "guidelines"
        output = deck.rules.add(name="DMF.5_Via1_Metal1", kind=rules_pb2.guideline)
        output.violations.add().CopyFrom(_landing())
        cells = cell_pb2.Library(
            top="top",
            cells=[
                cell_pb2.Cell(
                    name="top",
                    geometry=cell_pb2.Geometry(
                        shapes=[_shape("m1", cell_pb2.Shape.GENERATED)]
                    ),
                )
            ],
        )
        found = drc_check.adapt(package, cells)
        self.assertEqual(found.violations, 0)
        self.assertEqual(found.guideline_findings, 1)
        self.assertEqual(found.guideline_origins[0].source, cell_pb2.Shape.GENERATED)

    def test_split_output_matches_the_checked_conductor_and_rounding(self) -> None:
        shapes = {"top": [_shape("m1", cell_pb2.Shape.GENERATED)]}
        self.assertEqual(
            drc_check._origin("DMF.5_Via1_Metal1", _landing(261), shapes),
            cell_pb2.Shape.GENERATED,
        )
        self.assertEqual(
            drc_check._origin("DMF.5_Via1_Metal2", _landing(), shapes),
            cell_pb2.Shape.UNKNOWN,
        )

    def test_hand_drawn_shape_takes_responsibility_for_an_overlap(self) -> None:
        shapes = {
            "top": [
                _shape("m1", cell_pb2.Shape.GENERATED),
                _shape("m1", cell_pb2.Shape.BLOCK),
            ]
        }
        self.assertEqual(
            drc_check._origin("DMF.5_Via1_Metal1", _landing(), shapes),
            cell_pb2.Shape.BLOCK,
        )

    def test_two_generated_shapes_jointly_cover_a_landing(self) -> None:
        shapes = {
            "top": [
                cell_pb2.Shape(
                    layer="m1",
                    rect=cell_pb2.Rect(x0=0, y0=0, x1=130, y1=260),
                    source=cell_pb2.Shape.GENERATED,
                ),
                cell_pb2.Shape(
                    layer="m1",
                    rect=cell_pb2.Rect(x0=130, y0=0, x1=260, y1=260),
                    source=cell_pb2.Shape.GENERATED,
                ),
            ]
        }
        self.assertEqual(
            drc_check._origin("DMF.5_Via1_Metal1", _landing(), shapes),
            cell_pb2.Shape.GENERATED,
        )
        shapes["top"][1].source = cell_pb2.Shape.BLOCK
        self.assertEqual(
            drc_check._origin("DMF.5_Via1_Metal1", _landing(), shapes),
            cell_pb2.Shape.BLOCK,
        )

    def test_poly2_output_reads_recorded_poly_source(self) -> None:
        shapes = {"top": [_shape("poly", cell_pb2.Shape.GENERATED)]}
        self.assertEqual(
            drc_check._origin("DMF.5_Contact_Poly2", _landing(), shapes),
            cell_pb2.Shape.GENERATED,
        )

    def test_every_landing_output_has_its_provenance_whatever_its_id(self) -> None:
        """Provenance is the deck's output's, a cut's landing on a
        conductor, whatever guideline names it: the readers judge by it the
        PDK's end pads' guideline. An output of a line, which names no cut,
        has none."""
        shapes = {"top": [_shape("m1", cell_pb2.Shape.GENERATED)]}
        self.assertEqual(
            drc_check._origin("XP.5_Via1_Metal1", _landing(), shapes),
            cell_pb2.Shape.GENERATED,
        )
        self.assertEqual(
            drc_check._origin("DFM.2_Metal1", _landing(), shapes),
            cell_pb2.Shape.UNKNOWN,
        )


if __name__ == "__main__":
    unittest.main()
