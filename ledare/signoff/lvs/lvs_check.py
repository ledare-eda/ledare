"""LVS of a block's layout against its schematic: what LVS's report action
(ledare/signoff/lvs/lvs.py), a sweep and tests run (`lvs_report`). A module of
its own, which loads LVS's report alone and none of the other checks' code,
so that a change to another check's report or code reruns no LVS
(decisions/verification.md, "A report is in a file that only its readers
load"), nor the schematic, the netlister or the extraction with parasitics,
which verified.py runs after it (`extract_verified`).
"""

from __future__ import annotations

from pathlib import Path

from ledare.layout import eda
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.lvs import lvs_report_pb2, mim_sizes


def lvs_report(
    magic: Path, netgen: Path, pdk: pdk_lib.Pdk, gds: Path, spice: Path, workdir: Path
) -> lvs_report_pb2.LvsReport:
    """Compares the top cell of `gds` with the subcircuit of the same name in
    `spice`, in `workdir`: by netgen, and the MIM capacitors' sizes, which
    netgen takes for black boxes, in each cell's frame by Ledare's own
    reading (`mim_sizes`), whose differences fail the sizes too."""
    gds_sha256 = eda.gds_sha256(gds)
    cell, layout_netlist = eda.extract(magic, pdk, gds, workdir)
    result = eda.lvs(netgen, pdk, (layout_netlist, cell), (spice, cell), workdir)
    # The MIM capacitors' sizes, which netgen takes for black boxes.
    unlike = mim_sizes.unlike(
        layout_netlist.read_text(), spice.read_text(), pdk.descriptor
    )
    return lvs_report_pb2.LvsReport(
        cell=cell,
        pdk=pdk.name,
        netlists_match=result.netlists_match,
        properties_match=result.properties_match and not unlike,
        result=result.result,
        gds_sha256=gds_sha256,
        unlike_sizes=unlike,
    )
