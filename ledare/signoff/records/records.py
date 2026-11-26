"""What the sign-off report records of a layout's cells, read in Rust
(records.rs, proposals/layout_in_rust.md, step 15g1): the statements of the
rows' least figures and of gaps alike, the G13 findings, the least-width
lines and the end pads, which the sign-off program records and the end pads'
and gaps' tests read with a guideline's reader. The cells cross as their
library's message, the rules as the PDK's descriptor."""

from __future__ import annotations

from ledare.layout import cell_pb2
from ledare.layout.tech import Tech, TechError
from ledare.signoff import _report, report_pb2


def record(
    found: report_pb2.SignoffReport, tech: Tech, library: cell_pb2.Library
) -> None:
    """Records in `found` what the cells of `library` record, on `tech`'s
    rules, after what it holds: `stated_least_rows`, `stated_gaps_alike`,
    `g13_lines`, `stated_least_widths`, `unstated_least_widths`,
    `stated_no_end_pads`, `end_pad_landings` and `end_pads`, as
    `signoff_records::records` gives them. A placement or a record moved
    past 64 bits is an OverflowError, a least-width metal or an end-pad
    reading that the descriptor gives no rule a TechError. The rules are
    those of `tech`'s PDK's descriptor as it stands, which `measure` reads
    unchanged since it made `tech`; a caller that changes the descriptor
    after making `tech` gets the changed rules here, where `tech`'s own
    methods keep the copy made with it."""
    found.MergeFromString(
        _report.signoff_records(
            library.SerializeToString(),
            tech.pdk.descriptor.SerializeToString(),
            TechError,
        )
    )
