"""Guideline findings, their output-count pins, and Ledare's verdict.

The package keeps guideline outputs apart from mandatory rules, and its
report gives each its published guideline ID (`drc.Rule.guideline`). A
block's decline accepts output names and their finding counts. A changed
place appears in the committed sign-off page. The guideline IDs that a
check of Ledare's judges in the deck's place are the PDK's answer
(`Signoff.package_guidelines`), which callers pass as sets: the matched
cuts' outputs are scoped by the sign-off check's matching intent and
judged there. So are the two that G13 answers, whose findings are read
with what the block states and what G13 recorded: the relaxed widths'
and the end pads'.

The verdict is the crate `guidelines`'s (guidelines.rs), a judge's, which
this gives through its binding, `_guidelines`, until the tests' program is
Rust (proposals/layout_in_rust.md, step 16i-15): a message crosses as the
bytes of its known fields (`listing.known_fields`), a str as its code
points, and a finding as its output, violation and source. A file of
declines is read and decoded here, so that its errors are Python's own,
and the crate judges what it holds.
"""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf.message import DecodeError, Message
from python.runfiles import runfiles

from drc import report_pb2
from ledare import exceptions_pb2, listing
from ledare.signoff import report_pb2 as signoff_pb2
from ledare.signoff.drc import drc_report_pb2
from ledare.signoff.guidelines import _guidelines

# The blocker that G13's end-pad pass records where a block's
# `no_notch_fill` statement keeps out a pad that needs a same-net fill
# (relaxed_rules.STATED_FILL), with the statement's reason beside it; and
# the one that it records where the metal there already covers the pad
# (relaxed_rules.COVERED): the end is padded. The crate's, which it reads
# them by.
NO_NOTCH_FILL, ALREADY_COVERED = _guidelines.blockers()


@dataclass(frozen=True)
class Finding:
    """One package guideline marker and its recorded landing source."""

    output: str
    purposes: tuple[int, ...]
    violation: report_pb2.Violation
    source: int


def _named(value: object) -> str:
    """The name of `value`'s type for a refusal's words, without a hook
    (`listing.type_name`)."""
    return listing.type_name(value)


def _code(text: str) -> bytes:
    """`text`'s code points, as the binding takes a str: a TypeError of
    another type, a str's subclass among them, whose `encode` would run."""
    if type(text) is not str:
        raise TypeError(f"a name is a str, not {_named(text)}")
    return text.encode("utf-8", "surrogatepass")


def _message(value: Message, kind: type[Message], what: str) -> bytes:
    """`value`'s known fields, as the binding takes a message: a TypeError
    of a message of another type, which would cross as its bytes, read as
    the other's."""
    if type(value) is not kind:
        raise TypeError(f"{what} is a {kind.__name__}, not {_named(value)}")
    return listing.known_fields(value)


def _finding(finding: Finding) -> tuple[bytes, bytes, int]:
    """`finding` as the binding takes it: a TypeError of another type."""
    if type(finding) is not Finding:
        raise TypeError(f"a finding is a Finding, not {_named(finding)}")
    return (
        _code(finding.output),
        _message(finding.violation, report_pb2.Violation, "a finding's violation"),
        finding.source,
    )


def _signoff(signoff: signoff_pb2.SignoffReport | None) -> bytes | None:
    if signoff is None:
        return None
    return _message(signoff, signoff_pb2.SignoffReport, "a sign-off report")


# The collections of guideline IDs that the binding takes, as the callers
# give them: the sign-off file's repeated fields (`package_guidelines`),
# and sets, tuples and lists. Any other, a str, an iterator or a dict
# among them, would be read otherwise than the Python's `in` read it.
_IDS = (
    set,
    frozenset,
    tuple,
    list,
    type(signoff_pb2.SignoffReport().checked),
)


def _ids(names: Collection[str], what: str) -> list[bytes]:
    """`names`, guideline IDs, as the binding takes them: a TypeError of a
    collection of another type, or of an ID that isn't a str. Its type is
    compared by identity, so that no metaclass's `__eq__` runs."""
    if not any(type(names) is kind for kind in _IDS):
        raise TypeError(
            f"{what} are a set, a frozenset, a tuple, a list or a repeated "
            f"field of strs, not {_named(names)}"
        )
    found = list(names)
    if any(type(name) is not str for name in found):
        raise TypeError(f"{what} are strs")
    return [_code(name) for name in found]


def _accepted(
    accepted: Mapping[str, tuple[dict[str, int], str]],
) -> list[tuple[bytes, list[tuple[bytes, int]]]]:
    """A block's declines as the binding takes them: a TypeError of a
    mapping that isn't a dict, or of counts that aren't."""
    if type(accepted) is not dict:
        raise TypeError(f"the declines are a dict, not {_named(accepted)}")
    found = []
    for name, (counts, _) in accepted.items():
        if type(counts) is not dict:
            raise TypeError(f"a decline's counts are a dict, not {_named(counts)}")
        found.append((_code(name), [(_code(o), count) for o, count in counts.items()]))
    return found


def _raised(found: tuple) -> object:
    """The binding's value, or the ValueError whose words it gives."""
    value, refused = found
    if refused is not None:
        raise ValueError(refused)
    return value


def grouped(report: drc_report_pb2.DrcReport) -> dict[str, list[Finding]]:
    """All findings under each guideline ID that the report gives, without
    merging their places. Raises ValueError of an output that isn't a
    guideline's or names no ID, or of origins or a count that don't count
    the findings."""
    found = _raised(
        _guidelines.grouped(_message(report, drc_report_pb2.DrcReport, "a report"))
    )
    assert isinstance(found, list)
    return {
        name: [
            Finding(
                report.guidelines[output].name,
                tuple(report.guidelines[output].purposes),
                report.guidelines[output].violations[violation],
                source,
            )
            for output, violation, source in at
        ]
        for name, at in found
    }


def output_counts(findings: Sequence[Finding]) -> dict[str, int]:
    """The number of markers for each output, including repeated places."""
    return dict(_guidelines.output_counts([_finding(f) for f in findings]))


def places(findings: Sequence[Finding]) -> str:
    """The exact output and typed place of each finding for a reviewer."""
    return _guidelines.places([_finding(f) for f in findings])


def stated_width_why(
    finding: Finding, signoff: signoff_pb2.SignoffReport | None
) -> str:
    """Why a DFM.2 marker's line keeps the least width, if stated: the
    reason of a stated line that the marker meets, where each drawing whose
    least-width line meets it (`StatedLeastWidth.scope`), a line that it
    drew unstated among them (`unstated_least_widths`), states a line that
    it meets; "" where none does, or where one drawing's line meets it
    unstated and none of that drawing's that meets it is stated, as a
    wire that a cell continues from a subcell's stated one, or a line
    beside it."""
    return _guidelines.stated_width_why(_finding(finding), _signoff(signoff))


def stated_pad_why(finding: Finding, signoff: signoff_pb2.SignoffReport | None) -> str:
    """Why a DMF.5 marker's cut keeps its end without a pad, as a block's
    `no_end_pads` statement says; "" where none covers it. There must be
    evidence of each end that the marker may be of, each its own drawing's
    statement's: a subcell's statement explains no end of its placer's
    where the placer's metal lands on the subcell's cut, nor one that a
    blocker keeps, which `measured_pad_blocker` gives, nor a marker at a
    cut where no end is known. An end is one of the cut's ends in a cell,
    by its direction, of its layer, on its metal: one that G13's end-pad
    pass judged (`end_pads`), or one that the sign-off read at a stated
    cut among the assembled metal (`end_pad_landings`), with each drawing
    whose metal draws it."""
    return _guidelines.stated_pad_why(_finding(finding), _signoff(signoff))


def measured_pad_blocker(
    finding: Finding, signoff: signoff_pb2.SignoffReport | None
) -> str:
    """What G13's end-pad pass recorded as keeping a pad from a generated
    DMF.5 marker's cut: no room for one, or a notch beside more of its net
    that the same-net fill can't close, or the pad left out to keep a
    mirrored pair or a matched group alike, or a neighbouring pad that
    wants the same room, or a block's `no_notch_fill` statement
    (`NO_NOTCH_FILL`); "" where it recorded none, or drew the pad, or found
    the end already covered, each a difference between Ledare's reading
    of DMF.5 and the deck's, or where another end that it left without a
    pad at the cut, of whichever drawing judged it, says no reason of its
    own."""
    return _guidelines.measured_pad_blocker(_finding(finding), _signoff(signoff))


def stated_fill_why(finding: Finding, signoff: signoff_pb2.SignoffReport | None) -> str:
    """Why a generated DMF.5 marker's cut keeps its end without a pad that
    needs G13's same-net fill, as a block's `no_notch_fill` statement
    says; "" where none keeps it out, or where another end at the cut that
    the pass left without a pad says no reason of its own."""
    return _guidelines.stated_fill_why(_finding(finding), _signoff(signoff))


def unflagged_ends(
    findings: Sequence[Finding], signoff: signoff_pb2.SignoffReport, cell: str
) -> list[signoff_pb2.EndPadFinding]:
    """The ends in `cell` that G13's end-pad pass left without a pad, but
    for those that it found already covered, where `findings`, the markers
    of the PDK's guideline of end pads, have none of the end's cut layer on
    its metal at its cut: each at a cut that Ledare generated, the only
    cuts that the pass judges, where Ledare's reading of the guideline and
    the deck's differ, as a generated marker without a recorded blocker is
    the other way (`measured_pad_blocker`). A marker names its cut and
    metal but no direction, so an end is flagged by any marker at its cut
    on its metal."""
    return [
        signoff.end_pads[k]
        for k in _guidelines.unflagged_ends(
            [_finding(f) for f in findings],
            _message(signoff, signoff_pb2.SignoffReport, "a sign-off report"),
            _code(cell),
        )
    ]


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def listed_declines(
    paths: Sequence[str],
    *,
    locate: Callable[[str], Path] = _runfile,
) -> dict[str, tuple[dict[str, int], str]]:
    """Read extracted `GuidelineDeclines` binary files into
    `{guideline: ({output: count}, why)}`."""
    found: dict[str, tuple[dict[str, int], str]] = {}
    for path in paths:
        message = exceptions_pb2.GuidelineDeclines()
        try:
            resolved = locate(path)
            raw = resolved.read_bytes()
        except OSError as error:
            raise ValueError(
                f"cannot read GuidelineDeclines from {path}: {error}"
            ) from error
        try:
            message.ParseFromString(raw)
        except DecodeError as error:
            raise ValueError(
                f"corrupt GuidelineDeclines in {resolved}: {error}"
            ) from error
        read = _raised(
            _guidelines.declines(
                _code(path),
                listing.known_fields(message),
                [_code(name) for name in found],
            )
        )
        assert isinstance(read, list)
        for name, counts, why in read:
            found[name] = (dict(counts), why)
    return found


def scope(
    report: drc_report_pb2.DrcReport,
    signoff: signoff_pb2.SignoffReport,
    matched: Collection[str],
) -> tuple[dict[str, int], list[str]]:
    """Count deck markers outside matching intent and compare shared cuts,
    of the guideline IDs that the matched cuts' check judges, `matched`, a
    set, a tuple, a list or a repeated field of them (a TypeError of
    another). Raises ValueError of the report's guidelines (`grouped`)."""
    # Refused before either report is read, as `problems` refuses.
    ids = _ids(matched, "the matched cuts' guideline IDs")
    found = _raised(
        _guidelines.scope(
            _message(report, drc_report_pb2.DrcReport, "a report"),
            _message(signoff, signoff_pb2.SignoffReport, "a sign-off report"),
            ids,
        )
    )
    assert isinstance(found, tuple)
    outside, errors = found
    return dict(outside), errors


def problems(
    report: drc_report_pb2.DrcReport,
    accepted: Mapping[str, tuple[dict[str, int], str]],
    judged: Collection[str],
    matched: Collection[str],
    signoff: signoff_pb2.SignoffReport | None = None,
    relaxed_widths: Collection[str] = (),
    end_pads: Collection[str] = (),
) -> list[str]:
    """Unaccepted findings, changed pins, and obsolete declines, but of the
    guideline IDs that Ledare's checks judge, `judged`, `matched` the
    matched cuts' among them, which their checks hold; and G13's findings
    that nothing explains, or that differ from the block's decline of
    `G13`. The findings of `relaxed_widths`, the guidelines that find
    parallel least-width lines, are less those that a `least_widths`
    statement of `signoff` covers; those of `end_pads`, the guidelines
    that find narrow lines' end landings, are judged by their landings'
    provenance, a generated one's by the blocker that G13 recorded
    (`measured_pad_blocker`), and each end that G13's pass left without a
    pad where they find none fails (`unflagged_ends`). Each set is the
    PDK's answer (`Signoff.package_guidelines`), or a set, a tuple or a
    list of them: a TypeError of any other collection, a str or an
    iterator among them, and of declines that aren't a dict of dicts.
    Raises ValueError of the report's guidelines (`grouped`)."""
    declined = _accepted(accepted)
    ids = (
        _ids(judged, "the judged guideline IDs"),
        _ids(matched, "the matched cuts' guideline IDs"),
        _ids(relaxed_widths, "the relaxed widths' guideline IDs"),
        _ids(end_pads, "the end pads' guideline IDs"),
    )
    found = _raised(
        _guidelines.problems(
            _message(report, drc_report_pb2.DrcReport, "a report"),
            declined,
            ids[0],
            ids[1],
            _signoff(signoff),
            ids[2],
            ids[3],
        )
    )
    assert isinstance(found, list)
    return found
