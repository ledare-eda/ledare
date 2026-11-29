"""A program of Ledare's run as a process, on files, as the build runs it
(proposals/layout_in_rust.md, Decided 18): how a sweep and a test run a
check's Rust program where they called its Python's function in process.
`run` writes the given inputs to a temporary directory, but an input
given as a file's path, which it passes as it is, runs the program with
its arguments, each formatted with the paths of the inputs and the outputs
by their names ("--circuit={circuit}"), and gives the outputs' bytes.

A program says what it failed with as Python's traceback ends: it writes
`<class>: <words>` to stderr, and a newline, the class by the name that a
traceback gives it, a builtin's alone ("KeyError") and any other's with
its module's ("ledare.layout.tech.TechError"), the words to the end,
newlines and all, and exits with status 1 (a program that writes no
newline after the words is read the same, but of words that end with
one); a command line that it can't read, its usage,
exiting with status 2. `run` raises what a program failed with, of its
class and with its words, as its Python raised it, so that a caller that
met the error in process meets it here (`raised`); where it failed
otherwise, a ProgramError with what it wrote and its exit status, which a
program may give a meaning of its own. The directory is the test's
temporary one where a test runs it (`TEST_TMPDIR`), else one of
`tempfile`'s, and is removed after."""

from __future__ import annotations

import ast
import builtins
import functools
import importlib
import os
import re
import subprocess
import tempfile
from collections.abc import Mapping, Sequence
from pathlib import Path

from python.runfiles import runfiles


class ProgramError(RuntimeError):
    """A program that failed without saying what with, as one that crashed
    or refused its arguments, or that exited with a status of its own:
    `status`, None where it didn't run."""

    def __init__(self, words: str, status: int | None = None) -> None:
        super().__init__(words)
        self.status = status


def located(program: str) -> Path:
    """`program`, a path in the runfiles, "_main/ledare/signoff/voltages/
    voltages_report", where it is, found once for each runfiles that the
    environment names, so that a test that stages runfiles of its own finds
    its own. Raises ProgramError where the runfiles don't hold it, which
    isn't kept: a later call looks again."""
    return _located(
        program,
        os.environ.get("RUNFILES_MANIFEST_FILE"),
        os.environ.get("RUNFILES_DIR"),
    )


@functools.cache
def _located(program: str, manifest: str | None, directory: str | None) -> Path:
    """`located`'s lookup, of the runfiles of `manifest` and `directory`,
    which key it."""
    files = runfiles.Create()
    found = files.Rlocation(program) if files is not None else None
    if found is None or not Path(found).exists():
        raise ProgramError(f"{program} is not in the runfiles; is it a dependency?")
    return Path(found)


def raised(written: str) -> BaseException:
    """The error that a program wrote to stderr, `<class>: <words>`, of its
    class, raised as the Python raised it, so that its `str()`, its `args`
    and its attributes are the Python's:

    - a KeyError of the key that its words write, the key's repr, a str
      or a number; of a key that no literal writes, as a Rect's,
      "Rect(x0=1, y0=2, x1=3, y1=4)", of a stand-in whose repr is the words,
      its `str()` the Python's and its `args` not, a departure, as no
      process gives another its objects;
    - an OSError, its subclasses among them, of its errno, its strerror and
      its file's name, `[Errno 21] Is a directory: '<path>'`, or of the
      first two where the words name no file;
    - a UnicodeDecodeError of its codec, its place and its reason, of an
      object that is a stand-in, which holds the byte that the words name
      at their place; and a UnicodeEncodeError so, of a stand-in str that
      holds the character that they name;
    - of another class whose constructor takes more than words, one made
      bare whose `args` are the words;
    - any other of its words alone;
    - of a class alone, as a traceback writes one whose words are empty, a
      bare StopIteration among them, one of no args.

    A ProgramError of what it wrote where the class isn't an exception's
    that Python finds, or where even a bare one can't be made."""
    # The last line of a traceback, which ends with a newline; words that
    # end with one of their own end with two.
    written = written.removesuffix("\n")
    name, colon, words = written.partition(": ")
    module_name, dot, class_name = name.rpartition(".")
    found: object = None
    try:
        module = importlib.import_module(module_name) if dot else builtins
        found = getattr(module, class_name)
    except (ImportError, AttributeError, ValueError):
        found = None
    if not isinstance(found, type) or not issubclass(found, BaseException):
        return ProgramError(written)
    if not colon:
        # A class alone, as a traceback writes one raised bare, of no
        # words: made of no args, as a bare StopIteration was.
        try:
            return found()
        except Exception:  # noqa: BLE001 - any class's refusal, in its place.
            return ProgramError(written)
    if issubclass(found, KeyError):
        try:
            return found(ast.literal_eval(words))
        except (ValueError, SyntaxError, MemoryError, RecursionError):
            return found(_Shown(words))
    rebuilt: BaseException | None = None
    if issubclass(found, UnicodeDecodeError):
        rebuilt = _decode_error(found, words)
    elif issubclass(found, UnicodeEncodeError):
        rebuilt = _encode_error(found, words)
    elif issubclass(found, OSError):
        rebuilt = _os_error(found, words)
    if rebuilt is not None:
        return rebuilt
    try:
        return found(words)
    except TypeError:
        pass
    try:
        error = found.__new__(found)
        error.args = (words,)
    except Exception:  # noqa: BLE001 - any class's refusal, in its place.
        return ProgramError(written)
    return error


# The words of a Rust `io::Error` (`... (os error N)`), a legacy CPython
# OSError (`[Errno N] ...`), and a UnicodeDecodeError of one byte or of
# several, as CPython writes them (Objects/exceptions.c).
_RUST_OS_ERROR = re.compile(r".* \(os error -?\d+\)\Z", re.DOTALL)
_ERRNO = re.compile(r"\[Errno (-?\d{1,4})\] (.*)", re.DOTALL)
_BYTE = re.compile(
    r"'(.*)' codec can't decode byte 0x([0-9a-f]{2}) in position (\d+): (.*)", re.DOTALL
)
_BYTES = re.compile(
    r"'(.*)' codec can't decode bytes in position (\d+)-(\d+): (.*)", re.DOTALL
)
# The words of a UnicodeEncodeError of one character, as its repr's escape
# writes it, or of several.
_CHARACTER = re.compile(
    r"'(.*)' codec can't encode character "
    r"'\\(?:x([0-9a-f]{2})|u([0-9a-f]{4})|U([0-9a-f]{8}))' in position (\d+): (.*)",
    re.DOTALL,
)
_CHARACTERS = re.compile(
    r"'(.*)' codec can't encode characters in position (\d+)-(\d+): (.*)", re.DOTALL
)

# The longest stand-in object that a UnicodeDecodeError is made of, past
# which one is made bare.
_LONGEST = 1 << 20


def _os_error(found: type[OSError], words: str) -> OSError | None:
    """`found` of its errno, strerror and file's name as `words` write them,
    or None where `words` is in Rust's `<path>: <error> (os error N)` form or
    none is that whose `str()` is the words."""
    if _RUST_OS_ERROR.match(words) is not None:
        return None
    match = _ERRNO.fullmatch(words)
    if match is None:
        return None
    errno, rest = int(match[1]), match[2]
    candidates: list[tuple[object, ...]] = []
    for quote in ("'", '"'):
        at = rest.rfind(": " + quote)
        if at < 0:
            continue
        try:
            filename = ast.literal_eval(rest[at + 2 :])
        except (ValueError, SyntaxError, MemoryError, RecursionError):
            continue
        if isinstance(filename, str):
            candidates.append((errno, rest[:at], filename))
    candidates.append((errno, rest))
    for arguments in candidates:
        try:
            error = found(*arguments)
        except Exception:  # noqa: BLE001 - a subclass's own refusal.
            continue
        if str(error) == words:
            return error
    return None


def _decode_error(
    found: type[UnicodeDecodeError], words: str
) -> UnicodeDecodeError | None:
    """`found` of the codec, the place and the reason that `words` write, of
    a stand-in object that holds the byte that they name at its place, or
    None where none is that whose `str()` is the words."""
    one = _BYTE.fullmatch(words)
    several = _BYTES.fullmatch(words)
    if one is not None:
        codec, start, reason = one[1], int(one[3]), one[4]
        end = start + 1
        stand_in = bytes(start) + bytes([int(one[2], 16)])
    elif several is not None:
        codec, start, end, reason = (
            several[1],
            int(several[2]),
            int(several[3]) + 1,
            several[4],
        )
        stand_in = bytes(end)
    else:
        return None
    if end > _LONGEST:
        return None
    try:
        error = found(codec, stand_in, start, end, reason)
    except Exception:  # noqa: BLE001 - a subclass's own refusal.
        return None
    return error if str(error) == words else None


def _encode_error(
    found: type[UnicodeEncodeError], words: str
) -> UnicodeEncodeError | None:
    """`found` of the codec, the place and the reason that `words` write, of
    a stand-in str that holds the character that they name at its place, or
    None where none is that whose `str()` is the words."""
    one = _CHARACTER.fullmatch(words)
    several = _CHARACTERS.fullmatch(words)
    if one is not None:
        codec, start, reason = one[1], int(one[5]), one[6]
        end = start + 1
        stand_in = "\0" * start + chr(int(one[2] or one[3] or one[4], 16))
    elif several is not None:
        codec, start, end, reason = (
            several[1],
            int(several[2]),
            int(several[3]) + 1,
            several[4],
        )
        stand_in = "\0" * end
    else:
        return None
    if end > _LONGEST:
        return None
    try:
        error = found(codec, stand_in, start, end, reason)
    except Exception:  # noqa: BLE001 - a subclass's own refusal.
        return None
    return error if str(error) == words else None


class _Shown:
    """A KeyError's key that a program wrote as `words`, its repr."""

    def __init__(self, words: str) -> None:
        self.words = words

    def __repr__(self) -> str:
        return self.words


def run(
    program: str,
    arguments: Sequence[str],
    inputs: Mapping[str, bytes | Path],
    outputs: Sequence[str],
) -> dict[str, bytes]:
    """The bytes of `outputs`, by name, that `program`, a path in the
    runfiles, writes, run with `arguments`, each formatted with the paths of
    `inputs`, which are written there first, but those given as a file's
    path, and of `outputs`, by name. Raises what the program failed with,
    of its class and words, or a ProgramError where it failed otherwise."""
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        root = Path(directory)
        paths: dict[str, Path] = {}
        for name, data in inputs.items():
            if isinstance(data, Path):
                paths[name] = data
                continue
            paths[name] = root / name
            paths[name].write_bytes(data)
        for name in outputs:
            paths[name] = root / name
        command = [
            str(located(program)),
            *(argument.format(**paths) for argument in arguments),
        ]
        done = subprocess.run(command, capture_output=True, check=False)
        written = done.stderr.decode("utf-8", errors="replace")
        if done.returncode == 1:
            raise raised(written)
        if done.returncode != 0:
            raise ProgramError(
                f"{program} exited with {done.returncode}:\n{written}", done.returncode
            )
        return {name: paths[name].read_bytes() for name in outputs}
