"""The Python lowering as a program, which the Rust program (lower.rs,
`:lower`) replaced as the lowering's interface for every caller
(ic/ledare/docs/routing.md, "Lowering a request"), and which goes with the
Python lowering (proposals/lowering_in_rust.md, step 10c): it reads a
request (lowering.proto's `LoweringRequest`), lowers it, and writes its
result (`Result`):

    bazel run //ic/ledare/layout/routing/lowering:lower_python -- \
        <request> <result>

Each is a binary protobuf file, its path relative to where `bazel run` was
invoked, or `-` for stdin or stdout. A request is one of the four that the
library's entries take: a first request (`passes.first`), a drawing request
(`passes.drawing`), a failed lowering's room (`passes.room_of`) or the room
that a request needs (`passes.needed_room`). Its result is what the entry
returned, a drawing, a decision, a room or none, or the failure that it
raised, by its fields (`messages.failure_of`).

Its exit status, numbered as the solver's kernel numbers its own:

- 0: the result is written, a failure among them, a fault that the
  lowering recognises (`metric.Fault`) too;
- 1: the request is malformed: its bytes don't decode, its kind is unset,
  or its conversion refuses it, naming the field, which stderr says; so is
  one that breaks the messages' own rules, which the library would refuse
  in its own words, as a graph that repeats a spacing's name;
- 2: the command line is wrong;
- 3: the entry raised what is none of the lowering's failures, an
  unexpected exception, a Rust panic of an extension's among them, a bug,
  whose traceback stderr gives, and no result is written; so too where its
  result holds what no message may, a
  conflict's factor of more than the digits that its decoding takes
  (messages.py's `_factor_text`), which its traceback says;
- 4: its own I/O failed: it couldn't read the request or write the result.

It writes a result whole or not at all: to a file beside the result's, which
replaces it once closed, so that a write that fails leaves what was there.
"""

from __future__ import annotations

import argparse
import contextlib
import os
import sys
import tempfile
import traceback
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any

from google.protobuf.message import DecodeError

from ic.ledare.layout.routing.lowering import lowering_pb2, messages, passes
from ic.ledare.layout.routing.lowering.metric import Room
from ic.ledare.layout.routing.lowering.results import Decision, Drawn

# The exit statuses (the module's docstring).
MALFORMED = 1
USAGE = 2
BUG = 3
IO = 4


class Malformed(ValueError):
    """A request that the program refuses before the lowering sees it: its
    kind unset, or what its conversion refuses (exit 1)."""


def lowered(request: lowering_pb2.LoweringRequest) -> lowering_pb2.Result:
    """What lowering ``request`` gives: its entry's result, or the failure
    that the entry raised. Malformed where the request is, and whatever
    the entry raises that is none of the lowering's failures, unchanged."""
    entry, argument = _entry(request)
    try:
        found = entry(argument)
    except Exception as error:
        try:
            failure = messages.failure_of(error)
        except TypeError:
            failure = None
        if failure is None:
            raise  # ``error``, a bug's, with its traceback
        return lowering_pb2.Result(failure=failure)
    return _result(found)


def panicked(error: BaseException) -> bool:
    """Whether ``error`` is a Rust panic of an extension's, pyo3's
    PanicException, which derives from BaseException rather than Exception:
    a bug's, as any other unexpected exception is (exit 3), not one to end
    the interpreter with."""
    kind = type(error)
    return kind.__module__ == "pyo3_runtime" and kind.__name__ == "PanicException"


def _entry(
    request: lowering_pb2.LoweringRequest,
) -> tuple[Callable[[Any], object], object]:
    """The entry that ``request`` asks for, and its request converted back."""
    which = request.WhichOneof("request")
    try:
        if which == "first":
            return passes.first, messages.request_of_message(request.first)
        if which == "drawing":
            return passes.drawing, messages.drawing_of_message(request.drawing)
        if which == "room":
            return passes.room_of, messages.room_request_of_message(request.room)
        if which == "needed_room":
            needed = messages.request_of_message(request.needed_room)
            return passes.needed_room, needed
    except ValueError as error:
        raise Malformed(str(error)) from None
    raise Malformed("request: its kind (first, drawing, room or needed_room) is unset")


def _result(found: object) -> lowering_pb2.Result:
    if isinstance(found, Drawn):
        return lowering_pb2.Result(drawn=messages.message_of(found))
    if isinstance(found, Decision):
        return lowering_pb2.Result(decision=messages.message_of(found))
    if isinstance(found, Room):
        return lowering_pb2.Result(room=messages.message_of(found))
    if found is None:
        return lowering_pb2.Result(no_room=True)
    raise TypeError(f"an entry returned {type(found).__name__}")


def main(argv: Sequence[str]) -> int:
    """Lower the request that ``argv`` names into the result that it
    names, and return the exit status."""
    parser = argparse.ArgumentParser(
        prog="lower",
        description="Lower a LoweringRequest's file into its Result's (lower.py).",
        allow_abbrev=False,
    )
    parser.add_argument("request", help="the LoweringRequest's file, or -")
    parser.add_argument("result", help="the Result's file, or -")
    try:
        args = parser.parse_args(argv)
    except SystemExit as exit:
        return USAGE if exit.code else 0
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", "."))
    try:
        data = (
            sys.stdin.buffer.read()
            if args.request == "-"
            else (here / args.request).read_bytes()
        )
    except OSError as error:
        print(f"lower: can't read {args.request}: {error}", file=sys.stderr)
        return IO
    try:
        request = lowering_pb2.LoweringRequest.FromString(data)
    except DecodeError as error:
        print(f"lower: can't decode {args.request}: {error}", file=sys.stderr)
        return MALFORMED
    try:
        result = lowered(request)
    except Malformed as error:
        print(f"lower: {args.request} is malformed: {error}", file=sys.stderr)
        return MALFORMED
    except Exception:  # noqa: BLE001 - a bug's, reported as one.
        traceback.print_exc()
        return BUG
    except BaseException as error:
        if not panicked(error):
            raise
        traceback.print_exc()
        return BUG
    try:
        if args.result == "-":
            _written_out(result.SerializeToString())
        else:
            written(here / args.result, result.SerializeToString())
    except OSError as error:
        print(f"lower: can't write {args.result}: {error}", file=sys.stderr)
        return IO
    return 0


def written(path: Path, data: bytes) -> None:
    """``data`` written to ``path`` whole or not at all: to a file beside it
    first, which replaces it once closed, so that a write that fails
    leaves what was there. An OSError where it can't. The comparison's
    cache writes so too (compare.py), and the Rust program (lower.rs)."""
    descriptor, temporary = tempfile.mkstemp(
        dir=path.parent, prefix=f".{path.name}.", suffix=".partial"
    )
    try:
        with os.fdopen(descriptor, "wb") as file:
            # As open() would make it, mkstemp's being for the owner alone.
            mask = os.umask(0)
            os.umask(mask)
            os.fchmod(file.fileno(), 0o666 & ~mask)
            file.write(data)
        os.replace(temporary, path)
    except BaseException:
        with contextlib.suppress(OSError):
            os.unlink(temporary)
        raise


def _written_out(data: bytes) -> None:
    """``data`` written to stdout and flushed. An OSError where it can't,
    after which stdout goes to /dev/null: what stays in its buffer would
    fail again as the interpreter flushes it at exit, and make the status
    120."""
    out = sys.stdout.buffer
    try:
        out.write(data)
        out.flush()
    except OSError:
        null = os.open(os.devnull, os.O_WRONLY)
        os.dup2(null, out.fileno())
        os.close(null)
        raise


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
