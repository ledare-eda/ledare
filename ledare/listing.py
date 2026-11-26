"""What a block lists for its checks, as a check's test reads it from its
arguments, which BUILD writes from the block's LedareBlockInfo:

- the block's extracted `CheckExceptions` binary files on the process,
  `--listed=<check>|<rlocation>` (`listed`);
- a parent's children's extracted `CheckExceptions` binary files,
  `--listed-child=<target>|<check>|<rlocation>` (`listed_children`);
- Ledare's estimates that the block declines, which are no check's,
  `--declined-estimate=<estimate>|<why>` (`declined`), and those that it
  gives its own figure for, `--estimate-override=<pdk>|<estimate>|<why>`
  (`overridden`), whose names and values the actions get, and the reports
  give, of a model's data; of a check's figures, which no action gets, the
  block's own figures, `--estimate-figure=<pdk>|<estimate>|<figure>|<value>`
  (`figures`);
- its own figures for the transients of a class of its devices, in place
  of the voltage figures that hold them at DC, which are no check's
  listing either, as each states the figure that holds the items and
  accepts no shortfall,
  `--transient-figure=<pdk>|<class>|<peak>|<duty>|<why>`
  (`transient_figures`).

A test names the checks that it reads, and refuses a line of another. Each
check's test parses its items in its own form, as its failures name a
shortfall: the electromigration test a net and a layer, "vdd: m3"
(ledare/signoff/electromigration/report.py, `known_wires`).

The reading is the crate `listing`'s (listing.rs), through its binding,
`ledare._listing`, which this module gives until the tests' program is
Rust (proposals/layout_in_rust.md, step 16i-15): each str goes to it as
`str.encode("utf-8", "surrogatepass")` writes it, and comes back decoded
so, so that its code points, a lone surrogate's among them, are kept
whatever the filesystem's encoding. Its refusals come back as values,
which this module raises (`_raised`), so that each is raised, and chained,
as this module raised it."""

from __future__ import annotations

from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from google.protobuf.message import DecodeError, Message
from python.runfiles import runfiles

from ledare import _listing


@dataclass(frozen=True)
class Entry:
    """A listed shortfall's reason and optional pin. For a PDK figure,
    `at_most` bounds its ratio; for redundant cuts and Us of diffusion it
    is their exact count."""

    why: str
    at_most: float | None = None


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def type_name(value: object) -> str:
    """The name of `value`'s type for a refusal's words, as an exact str:
    read through `type`'s own descriptor, so that no hook of its metaclass
    runs, and copied as `str`'s own `__str__` copies a str's subclass, so
    that no `__format__` of the name's runs either."""
    return str.__str__(type.__dict__["__name__"].__get__(type(value)))


def a_float(value: object, what: str) -> float:
    """`value`, a float, as a judge's binding takes a figure: a TypeError
    of another type, an int among them, which the binding would convert to
    a float, as the Python's verdict didn't, but computed and compared with
    exactly (proposals/layout_in_rust.md, step 16i). No caller gives one: a
    report's figures and what the listing reads are floats. The words name
    the type alone: the value's repr would run its own `__repr__`, and an
    int's of more digits than Python writes raises a ValueError."""
    if type(value) is not float:
        raise TypeError(f"{what} is a float, not {type_name(value)}")
    return value


def a_pin(at_most: float | None) -> float | None:
    """An entry's `at_most`, None or a float (`a_float`)."""
    return None if at_most is None else a_float(at_most, "an entry's at_most")


def known_fields(message: Message) -> bytes:
    """`message`'s bytes as a judge's binding reads them: of its known
    fields alone, a copy's whose unknown fields are discarded
    (`DiscardUnknownFields`), so that a field that Python's protobuf keeps
    as unknown, of a number it doesn't know or of a wire type that isn't
    its field's, is no field to the binding's either, as it was none to the
    Python's verdict. The message itself keeps them. Until the tests'
    program is Rust (proposals/layout_in_rust.md, step 16i-15)."""
    copy = type(message)()
    copy.CopyFrom(message)
    copy.DiscardUnknownFields()
    return copy.SerializeToString()


def _code(text: str) -> bytes:
    """`text`'s code points, as the binding takes a str."""
    return text.encode("utf-8", "surrogatepass")


def _encoded(arguments: Sequence[str]) -> list[bytes]:
    return [_code(argument) for argument in arguments]


def _reader(
    locate: Callable[[str], Path],
) -> Callable[[bytes], tuple[Path, bytes]]:
    """The crate's reader of the file at an rlocation: its path, which is
    named only where its bytes don't decode, as this module named it, and
    its bytes; or the OSError of `locate` or of reading it."""

    def read(rlocation: bytes) -> tuple[Path, bytes]:
        path = locate(rlocation.decode("utf-8", "surrogatepass"))
        return path, path.read_bytes()

    return read


def _raised(found: tuple[Any, ...]) -> tuple[Any, ...]:
    """What the binding found, but its refusal raised, as this module
    raised it: a ValueError of its words; of a file that couldn't be read,
    from its OSError, raised again in a handler of it, so that the chain is
    the one that the read's `except` made; of a file that doesn't decode,
    from protobuf's DecodeError, raised so."""
    kind = found[0]
    if kind == "ok":
        return found[1:]
    if kind == "value":
        raise ValueError(found[1])
    if kind == "unreadable":
        _, error, check, rlocation = found
        # Raised again for its handler, its own context kept: the error that
        # it was raised in handling, which raising it again would replace.
        context, suppressed = error.__context__, error.__suppress_context__
        try:
            raise error
        except OSError as unread:
            unread.__context__, unread.__suppress_context__ = context, suppressed
            raise ValueError(
                f"cannot read CheckExceptions for {check} from {rlocation}: {unread}"
            ) from unread
    _, decode, check, path = found
    try:
        raise DecodeError(decode)
    except DecodeError as error:
        raise ValueError(
            f"corrupt CheckExceptions for {check} in {path}: {error}"
        ) from error


def _entries(found: dict[str, tuple[str, float | None]]) -> dict[str, Entry]:
    return {name: Entry(why, at_most) for name, (why, at_most) in found.items()}


def listed(
    arguments: Sequence[str],
    checks: Collection[str],
    *,
    locate: Callable[[str], Path] = _runfile,
) -> tuple[dict[str, dict[str, Entry]], dict[str, str]]:
    """`--listed` arguments, "<check>|<rlocation>", each naming an extracted
    `CheckExceptions` binary file for one check. Returns `(entries, unchecked)`
    with a key in `entries` for each check in `checks` (empty when absent) and
    `unchecked` mapping checks that opted out to their reason."""
    names = list(checks)
    entries, unchecked = _raised(
        _listing.listed(_encoded(arguments), names, _reader(locate))
    )
    return {check: _entries(found) for check, found in entries.items()}, unchecked


def listed_children(
    arguments: Sequence[str],
    checks: Collection[str],
    *,
    locate: Callable[[str], Path] = _runfile,
) -> tuple[dict[str, dict[str, dict[str, Entry]]], dict[str, dict[str, str]]]:
    """`--listed-child` arguments, "<target>|<check>|<rlocation>", a parent's
    children's extracted `CheckExceptions` binary files, by the child's target:
    returns `(entries_by_target, unchecked_by_target)`."""
    encoded = _encoded(arguments)
    entries, unchecked = _raised(
        _listing.listed_children(encoded, list(checks), _reader(locate))
    )
    return {
        target: {check: _entries(found) for check, found in by_check.items()}
        for target, by_check in entries.items()
    }, unchecked


def declined(arguments: Sequence[str]) -> dict[str, str]:
    """`--declined-estimate` arguments, "<estimate>|<why>", why the block
    declines each of Ledare's estimates that it declines, by estimate."""
    (found,) = _raised(_listing.declined(_encoded(arguments)))
    return found


def overridden(arguments: Sequence[str]) -> dict[str, dict[str, str]]:
    """`--estimate-override` arguments, "<pdk>|<estimate>|<why>", why the
    block gives its own figure in place of each of Ledare's estimates that
    it overrides, by PDK, then estimate."""
    (found,) = _raised(_listing.overridden(_encoded(arguments)))
    return found


@dataclass(frozen=True)
class Taken:
    """What a block takes of Ledare's estimates of a check's figures on a
    process, as its check's test reads it: why it declines each that it
    declines, by estimate (`declined`), and why it gives its own figures in
    place of each that it overrides, and those figures, by estimate, then
    figure, "" where the estimate has one (`overridden`, `figures`)."""

    declined: dict[str, str]
    overridden: dict[str, str]
    figures: dict[str, dict[str, float]]

    def of(self, names: Collection[str]) -> Taken:
        """What the block takes of the estimates of `names` alone, as the
        test of a check that reads them gets it."""
        return Taken(
            {n: why for n, why in self.declined.items() if n in names},
            {n: why for n, why in self.overridden.items() if n in names},
            {n: given for n, given in self.figures.items() if n in names},
        )


def taken(
    declined_arguments: Sequence[str],
    overridden_arguments: Sequence[str],
    figure_arguments: Sequence[str],
    pdk: str,
) -> Taken:
    """What the block takes of Ledare's estimates on `pdk`, from its
    `--declined-estimate`, `--estimate-override` and `--estimate-figure`
    arguments. Raises ValueError where a figure has no override; an
    override of a model's data has none, its value the reports'."""
    found = figures(figure_arguments).get(pdk, {})
    whys = overridden(overridden_arguments).get(pdk, {})
    stray = sorted(set(found) - set(whys))
    if stray:
        raise ValueError(
            f"{', '.join(stray)} on {pdk} has a figure without its --estimate-override"
        )
    return Taken(declined(declined_arguments), whys, found)


def figures(arguments: Sequence[str]) -> dict[str, dict[str, dict[str, float]]]:
    """`--estimate-figure` arguments, "<pdk>|<estimate>|<figure>|<value>",
    the block's own figures in place of Ledare's estimates of a check's
    figures, by PDK, then estimate, then figure, "" of an estimate that has
    one."""
    (found,) = _raised(_listing.figures(_encoded(arguments)))
    return found


def stale(taken: Taken, held: Mapping[str, int], check: str, pdk: str) -> list[str]:
    """What is wrong with what a target takes of Ledare's estimates that
    `check`'s report says it held, `held`, by estimate, each with how many
    items the check held to it: a decline or an override of one that the
    check held nothing to, or that it didn't hold at all, as nothing in the
    block rests on it (decisions/blocks.md, "A block declines one of
    Ledare's estimates ...")."""
    names = {**taken.declined, **taken.overridden}
    counted = {name: bool(held[name]) for name in sorted(names) if name in held}
    return _listing.stale(
        _encoded(list(taken.declined)),
        _encoded(list(taken.overridden)),
        _encoded(list(counted)),
        list(counted.values()),
        _code(check),
        _code(pdk),
    )


@dataclass(frozen=True)
class TransientFigure:
    """A block's own figure for the transients of a class of its devices,
    in place of the voltage figures that hold them at DC: `peak`, the most
    that a value may be as a ratio to the figure that holds it at DC, above
    1, and `duty`, the most of a period that it may stay past that figure, a
    fraction, with why the block gives it (decisions/verification.md, "A
    block may hold its devices' transients to a figure of its own, ...")."""

    peak: float
    duty: float
    why: str


def transient_figures(
    arguments: Sequence[str],
) -> dict[str, dict[str, TransientFigure]]:
    """`--transient-figure` arguments, "<pdk>|<class>|<peak>|<duty>|<why>",
    the block's own figures for its devices' transients, by PDK, then device
    class."""
    return {
        pdk: {
            device_class: TransientFigure(peak, duty, why)
            for device_class, (peak, duty, why) in by.items()
        }
        for pdk, by in _raised(_listing.transient_figures(_encoded(arguments)))[
            0
        ].items()
    }
