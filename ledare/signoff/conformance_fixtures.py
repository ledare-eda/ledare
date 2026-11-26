"""The conformance suite's fixtures (fixture_files.py) that the sign-off
program reports (conformance_test.py): each hazard's layout of
hazard_fixtures.py's `FIXTURES`, on both PDKs, read on the PDK's own
descriptor and reported by its whole catalogue with Ledare's estimates, as
the suite measured them in its own process before step 15j, the antenna's
among them, which a deck answers, so that the program's failure on it fails
the suite as it did:

- `<hazard>`: the hazard's fixture, by its field of `Signoff`;
- `redundant_cuts_two`: the redundant cuts' fixture with a second cut on its
  pad, a pitch in from its one;
- `redundant_cuts_stated`: the redundant cuts' fixture, its cell stating
  that its net b keeps single cuts;
- `matched_cuts_unmatched`: the matched cuts' pair unmatched;
- `repaired_in_cell`, `repaired_in_child`: the antenna fixture repaired by a
  diode on its long wire's net, in its cell or in a cell of its own."""

from __future__ import annotations

from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.signoff import fixture_files, hazard_fixtures
from ledare.signoff.fixture_files import Fixture


def _of(fixture: hazard_fixtures.Fixture, pdk: pdk_lib.Pdk) -> Fixture:
    """`fixture`'s cells on `pdk`, reported by its whole catalogue."""
    return Fixture(fixture.cell.library(pdk.name), fixture.circuit, pdk)


def _hazard(hazard: str) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_lib.load(name)
        return _of(hazard_fixtures.FIXTURES[hazard](pdk), pdk)

    return case


def _redundant(stated: bool) -> fixture_files.Case:
    """The redundant cuts' fixture's cells, `stated` that their net b keeps
    single cuts, or else with a second cut on the pad, a pitch in from its
    one."""

    def case(name: str) -> Fixture:
        pdk = pdk_lib.load(name)
        fixture = hazard_fixtures.redundant_cuts(pdk)
        library = fixture.cell.library(pdk.name)
        (top,) = [c for c in library.cells if c.name == library.top]
        if stated:
            top.geometry.single_cuts.add(nets=["b"], why="a test's")
        else:
            via = Tech(pdk).cut_between("m1", "m2")
            (cut,) = [s for s in top.geometry.shapes if s.layer == via.name]
            moved = Rect.of(cut.rect).moved(-(via.size_nm + via.space_nm), 0)
            top.geometry.shapes.add(layer=via.name, net=cut.net, rect=moved.proto())
        return Fixture(library, fixture.circuit, pdk)

    return case


def _unmatched(name: str) -> Fixture:
    pdk = pdk_lib.load(name)
    return _of(hazard_fixtures.matched_cuts(pdk, matched=False), pdk)


def _repaired(in_child: bool) -> fixture_files.Case:
    def case(name: str) -> Fixture:
        pdk = pdk_lib.load(name)
        return _of(hazard_fixtures.repaired_antenna(pdk, in_child), pdk)

    return case


CASES: dict[str, fixture_files.Case] = {
    **{hazard: _hazard(hazard) for hazard in hazard_fixtures.FIXTURES},
    "redundant_cuts_two": _redundant(stated=False),
    "redundant_cuts_stated": _redundant(stated=True),
    "matched_cuts_unmatched": _unmatched,
    "repaired_in_cell": _repaired(in_child=False),
    "repaired_in_child": _repaired(in_child=True),
}


if __name__ == "__main__":
    fixture_files.main(CASES)
