"""What a block's arguments say it takes of Ledare's estimates, its own
figures for its devices' transients, and the checks that its listings and its
children's opt out of, as the tests' program reads them (`reading
arguments`, arguments.rs; proposals/layout_in_rust.md, step 16i-14), for the
Python that reads them but judges nothing: the qualification table
(ledare/spec/qualification.py), the sweep (ledare/sweep/sweep.py) and the
children test (ledare/children.py). Each call runs the program as a process,
on files, as Decided 18 has it, so that listing.py's binding has no caller
left in them: the arguments given it in a file, so that a value may be of any
length and hold any character, and what it refuses read from the file that it
writes, and raised in its class and words, from what listing.py raised it
from, as listing.py raised it."""

from __future__ import annotations

import builtins
import os
import subprocess
import tempfile
from collections.abc import Callable, Collection, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf.message import DecodeError
from python.runfiles import runfiles

from ledare.signoff.reading_tests import listing_arguments_pb2

# The tests' program, by its path in its repository.
READING = "ledare/signoff/reading_tests/reading"


@dataclass(frozen=True)
class TransientFigure:
    """A block's own figure for its devices' transients of a class: how far
    beyond its DC figure a value may go, a multiple of it (`peak`), for at
    most a fraction of a period (`duty`), and why."""

    peak: float
    duty: float
    why: str


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def _repository() -> str:
    """The canonical name of this module's repository, "" of the main one:
    Ledare's own build's, or of a build that has Ledare as a module, its
    repository's, "mic+"."""
    files = runfiles.Create()
    return files.CurrentRepository() if files is not None else ""


def _program(repository: str) -> str:
    """The tests' program's rlocation in `repository`'s runfiles, of the
    main repository "_main"'s."""
    return f"{repository or '_main'}/{READING}"


def _text(code_points: bytes) -> str:
    """The str of `code_points`, as the program writes a str, UTF-8 with
    surrogates passed."""
    return code_points.decode("utf-8", "surrogatepass")


def _raised(class_name: str, words: str) -> Exception:
    """The exception of the class that the program names, by its name, of
    `words`: a builtin's, or protobuf's DecodeError; a RuntimeError of
    another."""
    if class_name == "google.protobuf.message.DecodeError":
        return DecodeError(words)
    found = getattr(builtins, class_name, None)
    if isinstance(found, type) and issubclass(found, Exception):
        return found(words)
    return RuntimeError(f"{class_name}: {words}")


def _exception(refusal: listing_arguments_pb2.Refusal) -> Exception:
    """The exception that `refusal` names: of an OSError's errno,
    `OSError(errno, strerror, filename)`, of the subclass that its errno
    gives, as the read raised it; else of its class and words."""
    if refusal.HasField("errno"):
        if refusal.HasField("filename"):
            return OSError(
                refusal.errno, refusal.strerror, os.fsdecode(refusal.filename)
            )
        return OSError(refusal.errno, refusal.strerror)
    return _raised(refusal.class_name, _text(refusal.words))


def _strs(checks: Collection[str]) -> None:
    """Refuses `checks` as listing.py's binding took them, as strs of
    UTF-8: the UnicodeEncodeError of the first of a lone surrogate."""
    for check in checks:
        check.encode("utf-8")


def _found(out: Path) -> listing_arguments_pb2.ListingArguments | None:
    """What the program wrote to `out`, none where it wrote nothing that
    decodes."""
    try:
        return listing_arguments_pb2.ListingArguments.FromString(out.read_bytes())
    except (OSError, DecodeError):
        return None


def _read(
    arguments: Sequence[tuple[str, str]],
) -> listing_arguments_pb2.ListingArguments:
    """What the program reads of `arguments`, the mode's options, each its
    option and value, or what it raised, in its class and words, from what
    listing.py raised it from, in a handler of it, as listing.py raised it;
    or, of a program that failed and wrote nothing that decodes, its own
    words. Of no values, only checks or nothing, nothing to read, and no run.
    The program runs in its files' directory, which it names them in, so
    that its command line is ASCII whatever the directory's name."""
    if all(option == "--check" for option, _ in arguments):
        return listing_arguments_pb2.ListingArguments()
    given = listing_arguments_pb2.GivenArguments(
        arguments=[
            listing_arguments_pb2.GivenArgument(
                option=option, value=value.encode("utf-8", "surrogatepass")
            )
            for option, value in arguments
        ]
    )
    with tempfile.TemporaryDirectory(prefix="ledare_arguments_") as directory:
        (Path(directory) / "given.binpb").write_bytes(given.SerializeToString())
        out = Path(directory) / "arguments.binpb"
        # The paths of the environment that the program reads, its runfiles',
        # as this process sees them, so that it reads them alike from its
        # own directory.
        environment = dict(os.environ)
        for name in ("RUNFILES_MANIFEST_FILE", "RUNFILES_DIR"):
            if environment.get(name):
                environment[name] = os.path.abspath(environment[name])
        done = subprocess.run(
            [
                str(_runfile(_program(_repository()))),
                "arguments",
                "--in=given.binpb",
                "--out=arguments.binpb",
            ],
            capture_output=True,
            cwd=directory,
            env=environment,
        )
        found = _found(out) if done.returncode in (0, 1) else None
        if found is not None and found.HasField("refused"):
            error = _exception(found.refused)
            if not found.HasField("cause"):
                raise error
            cause = _exception(found.cause)
            try:
                raise cause
            except type(cause):
                raise error from cause
        if done.returncode != 0 or found is None:
            said = done.stderr.decode("utf-8", "backslashreplace")
            raise RuntimeError(
                f"the tests' program couldn't read the arguments "
                f"(status {done.returncode}): {said}"
            )
        return found


def declined(arguments: Sequence[str]) -> dict[str, str]:
    """`--declined-estimate` arguments, "<estimate>|<why>", why the block
    declines each of Ledare's estimates that it declines, by estimate, as
    listing.py's `declined` reads them."""
    return _declined(_read([("--declined-estimate", a) for a in arguments]))


def _declined(found: listing_arguments_pb2.ListingArguments) -> dict[str, str]:
    """`found`'s declines, by estimate."""
    return {_text(d.estimate): _text(d.why) for d in found.declined}


def overridden(arguments: Sequence[str]) -> dict[str, dict[str, str]]:
    """`--estimate-override` arguments, "<pdk>|<estimate>|<why>", why the
    block gives its own figure in place of each of Ledare's estimates that
    it overrides, by PDK, then estimate, as listing.py's `overridden` reads
    them."""
    return _overridden(_read([("--estimate-override", a) for a in arguments]))


def _overridden(
    found: listing_arguments_pb2.ListingArguments,
) -> dict[str, dict[str, str]]:
    """`found`'s overrides, by PDK, then estimate."""
    by: dict[str, dict[str, str]] = {}
    for o in found.overridden:
        by.setdefault(_text(o.pdk), {})[_text(o.estimate)] = _text(o.why)
    return by


def transient_figures(
    arguments: Sequence[str],
) -> dict[str, dict[str, TransientFigure]]:
    """`--transient-figure` arguments, "<pdk>|<class>|<peak>|<duty>|<why>",
    the block's own figures for its devices' transients, by PDK, then device
    class, as listing.py's `transient_figures` reads them."""
    found = _read([("--transient-figure", a) for a in arguments])
    by: dict[str, dict[str, TransientFigure]] = {}
    for f in found.transient_figures:
        by.setdefault(_text(f.pdk), {})[_text(f.device_class)] = TransientFigure(
            f.peak, f.duty, _text(f.why)
        )
    return by


@dataclass(frozen=True)
class Listing:
    """What a block's arguments say of its declines, its overrides and the
    entries that it lists, as `listing_of` reads them in one run."""

    declined: dict[str, str]
    overridden: dict[str, dict[str, str]]
    entries: dict[str, dict[str, "Entry"]]


@dataclass(frozen=True)
class Entry:
    """An entry of what a block lists for a check: why it accepts the
    shortfall, and the most that it accepts, where it pins one."""

    why: str
    at_most: float | None = None


def listed_entries(
    listed: Sequence[str], checks: Collection[str]
) -> dict[str, dict[str, Entry]]:
    """Of `--listed` arguments, "<check>|<rlocation>", the entries that the
    block lists for each check of `checks`, by check, then name, an empty
    dict of a check that it lists none of, as listing.py's `listed` gives
    them (its `entries`)."""
    _strs(checks)
    found = _read([("--check", c) for c in checks] + [("--listed", a) for a in listed])
    return _entries(found, checks)


def _entries(
    found: listing_arguments_pb2.ListingArguments, checks: Collection[str]
) -> dict[str, dict[str, Entry]]:
    """`found`'s entries, by check of `checks`, then name."""
    by: dict[str, dict[str, Entry]] = {check: {} for check in checks}
    for e in found.listed_entries:
        by.setdefault(_text(e.check), {})[_text(e.name)] = Entry(
            _text(e.why), e.at_most if e.HasField("at_most") else None
        )
    return by


def listing_of(
    *,
    listed: Sequence[str] = (),
    checks: Collection[str] = (),
    declined: Sequence[str] = (),
    overridden: Sequence[str] = (),
    checked: Callable[[dict[str, dict[str, Entry]]], object] | None = None,
) -> Listing:
    """The entries that `--listed` arguments list for each check of
    `checks` (`listed_entries`), and the declines and the overrides
    (`declined`, `overridden`), read in one run of the program, each kind
    refused before the next is read in that order, as a caller that read
    them one call at a time in it met them. `checked`, the caller's check of
    the entries, runs on them before a later kind's refusal is raised, as a
    caller that checked them before it read the next kind raised its own
    refusal first (of a refusal, the entries read again, in a run of their
    own)."""
    _strs(checks)
    try:
        found = _read(
            [("--check", c) for c in checks]
            + [("--listed", a) for a in listed]
            + [("--declined-estimate", a) for a in declined]
            + [("--estimate-override", a) for a in overridden]
        )
    except Exception:
        if checked is not None and (declined or overridden):
            checked(listed_entries(listed, checks))
        raise
    entries = _entries(found, checks)
    if checked is not None:
        checked(entries)
    return Listing(_declined(found), _overridden(found), entries)


def opted_out(listed: Sequence[str], checks: Collection[str]) -> dict[str, str]:
    """Of `--listed` arguments, "<check>|<rlocation>", each check of `checks`
    that the block's listing opts out of, with why, as listing.py's
    `listed` gives them (its `unchecked`)."""
    _strs(checks)
    found = _read([("--check", c) for c in checks] + [("--listed", a) for a in listed])
    return {_text(o.check): _text(o.why) for o in found.opted_out}


def children_opted_out(
    listed_child: Sequence[str], checks: Collection[str]
) -> dict[str, dict[str, str]]:
    """Of `--listed-child` arguments, "<target>|<check>|<rlocation>", each
    check of `checks` that a child's listing opts out of, with why, by the
    child's target, as listing.py's `listed_children` gives them."""
    _strs(checks)
    found = _read(
        [("--check", c) for c in checks] + [("--listed-child", a) for a in listed_child]
    )
    by: dict[str, dict[str, str]] = {}
    for o in found.child_opted_out:
        by.setdefault(_text(o.target), {})[_text(o.check)] = _text(o.why)
    return by
