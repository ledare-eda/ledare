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
from collections.abc import Collection, Sequence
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
    words."""
    given = listing_arguments_pb2.GivenArguments(
        arguments=[
            listing_arguments_pb2.GivenArgument(
                option=option, value=value.encode("utf-8", "surrogatepass")
            )
            for option, value in arguments
        ]
    )
    with tempfile.TemporaryDirectory(prefix="ledare_arguments_") as directory:
        given_file = Path(directory) / "given.binpb"
        given_file.write_bytes(given.SerializeToString())
        out = Path(directory) / "arguments.binpb"
        done = subprocess.run(
            [
                str(_runfile(_program(_repository()))),
                "arguments",
                f"--in={given_file}",
                f"--out={out}",
            ],
            capture_output=True,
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
    found = _read([("--declined-estimate", a) for a in arguments])
    return {_text(d.estimate): _text(d.why) for d in found.declined}


def overridden(arguments: Sequence[str]) -> dict[str, dict[str, str]]:
    """`--estimate-override` arguments, "<pdk>|<estimate>|<why>", why the
    block gives its own figure in place of each of Ledare's estimates that
    it overrides, by PDK, then estimate, as listing.py's `overridden` reads
    them."""
    found = _read([("--estimate-override", a) for a in arguments])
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
