"""LVS of a block's layout against its schematic: what LVS's report action
(ic/ledare/signoff/lvs/lvs.py), a sweep and tests run (`lvs_report`). A module of
its own, which loads LVS's report alone and none of the other checks' code,
so that a change to another check's report or code reruns no LVS
(decisions/verification.md, "A report is in a file that only its readers
load"), nor the schematic, the netlister or the extraction with parasitics,
which verified.py runs after it (`extract_verified`).
"""

from __future__ import annotations

from pathlib import Path

from ic.ledare.layout import eda
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.signoff.lvs import lvs_report_pb2


def lvs_report(
    magic: Path, netgen: Path, pdk: pdk_lib.Pdk, gds: Path, spice: Path, workdir: Path
) -> lvs_report_pb2.LvsReport:
    """Compares the top cell of `gds` with the subcircuit of the same name in
    `spice`, in `workdir`."""
    gds_sha256 = eda.gds_sha256(gds)
    cell, layout_netlist = eda.extract(magic, pdk, gds, workdir)
    result = eda.lvs(netgen, pdk, (layout_netlist, cell), (spice, cell), workdir)
    return lvs_report_pb2.LvsReport(
        cell=cell,
        pdk=pdk.name,
        netlists_match=result.netlists_match,
        properties_match=result.properties_match,
        result=result.result,
        gds_sha256=gds_sha256,
    )
