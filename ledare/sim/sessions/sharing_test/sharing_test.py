# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That a session that two pools ask for, at stage 0 and at stage 1, has
one key where the build maps the solver's paths, and two where it doesn't,
and is actually reused (equal nonces) when a shared cache is configured;
and that a session is keyed by its set's models alone, so that an edit of
one set's models reruns that set's sessions alone
(proposals/done/pdk_packages.md, "The map of model sets"), which check.sh holds
by editing the mismatch set's models between two builds of one cache
(`--edited-from`).

Its argument is the listing of both pools' results (`sharing_results`),
each session's protobuf and its plot's file, which the solver's template
declares in the session's directory, each written by a stand-in for the
kernel: its command line, its environment and its inputs, by path and
digest, as its spawn saw them, which make up the session's cache key, the
request's content, and a nonce.
With `--path-mapped`, the build maps the solver's paths, and both pools'
sessions of "x" must have the same key, and those of "xa" and "xb", which
differ by a byte, different keys; with `--assert-reuse`, both pools'
sessions of "x" must also carry the same nonce, failing if the build did
not actually reuse the cached result. Without `--path-mapped`, the two of
"x" must differ in both key and nonce, each keyed by its round's
configuration, and each still the result of its request.
"""

import argparse
import hashlib
import sys

from python.runfiles import Runfiles


def _sessions(text: str) -> dict[tuple[str, str], list[str]]:
    """Each result of the listing, by its pool and set, `<pool>/<set>`, and
    its file's name, as its lines."""
    found: dict[tuple[str, str], list[str]] = {}
    lines: list[str] = []
    for line in text.splitlines():
        if line.startswith("== "):
            _, pool, name = line.split(" ", 2)
            lines = found.setdefault((pool, name), [])
        else:
            lines.append(line)
    return found


def _digest(content: str) -> str:
    return hashlib.sha256(content.encode()).hexdigest()


def _name(content: str) -> str:
    """The session's protobuf in its directory."""
    return _digest(content) + "/session.binpb"


def _key(lines: list[str]) -> list[str]:
    """What a session's cache key is made of, of its result's lines."""
    return [line for line in lines if line.startswith(("argv: ", "env: ", "input: "))]


def _field(lines: list[str], field: str) -> str:
    (found,) = [line for line in lines if line.startswith(field + ": ")]
    return found[len(field) + 2 :]


def check_listing(text: str, *, path_mapped: bool, assert_reuse: bool) -> str:
    """Validate a `sharing_results` listing and return a summary line."""
    sessions = _sessions(text)
    first = sessions[("first/ordinary", _name("x"))]
    second = sessions[("second/ordinary", _name("x"))]
    first_other = sessions[("first/ordinary", _name("xa"))]
    second_other = sessions[("second/ordinary", _name("xb"))]
    dealt = sessions[("first/mismatch", _name("x"))]
    for pool, lines, content in (
        ("first/ordinary", first, "x"),
        ("second/ordinary", second, "x"),
        ("first/ordinary", first_other, "xa"),
        ("second/ordinary", second_other, "xb"),
        ("first/mismatch", dealt, "x"),
    ):
        assert _field(lines, "request") == content, lines
        # The plot's file, declared beside it, of the same spawn.
        assert sessions[(pool, _digest(content) + "/0_0.arrow")] == lines, pool

    # Each set's sessions are keyed by its own models alone: "x" of the
    # mismatch set is another session than "x" of the ordinary set, and an
    # edit of one set's models changes no key of the other's.
    def _models(lines: list[str]) -> set[str]:
        return {
            line.rsplit("/", 1)[-1]
            for line in lines
            if line.startswith("input: ") and line.endswith("models.txt")
        }

    for lines in (first, second, first_other, second_other):
        assert _models(lines) == {"models.txt"}, _key(lines)
    assert _models(dealt) == {"mismatch_models.txt"}, _key(dealt)
    assert _key(first) != _key(dealt), "the sets' sessions of x share a key"
    assert _field(first, "nonce") != _field(dealt, "nonce"), (
        "the sets' sessions of x ran once"
    )

    # Distinct requests must execute independently and produce distinct nonces,
    # so equal nonces between `first` and `second` prove real cache reuse.
    assert _field(first, "nonce") != _field(first_other, "nonce"), (
        "distinct requests in first pool shared a nonce"
    )
    assert _field(first_other, "nonce") != _field(second_other, "nonce"), (
        "requests that differ by a byte shared a nonce"
    )
    assert _field(second, "nonce") != _field(second_other, "nonce"), (
        "distinct requests in second pool shared a nonce"
    )

    solve = "bazel-out/cfg/bin/ledare/sim/sessions/solve/"
    request = f"--request={solve}ordinary_requests/{_digest('x')}.binpb"
    written = [
        f"--output={solve}ordinary_results/{_name('x')}",
        f"--plot={solve}ordinary_results/{_digest('x')}/0_0.arrow",
    ]
    if path_mapped:
        assert request in _field(first, "argv").split(), _field(first, "argv")
        for argument in written:
            assert argument in _field(first, "argv").split(), _field(first, "argv")
        assert _key(first) == _key(second), "\n".join(
            _key(first) + ["--"] + _key(second)
        )
        assert _key(first_other) != _key(second_other), (
            "requests that differ by a byte share a key"
        )
        shared = _field(first, "nonce") == _field(second, "nonce")
        if assert_reuse:
            assert shared, (
                "stage 0's and stage 1's sessions of x were not reused "
                f"(nonces {_field(first, 'nonce')!r} != {_field(second, 'nonce')!r})"
            )
        return "stage 0's and stage 1's session of x have one key%s" % (
            ", and ran once" if shared else "; this build has no cache that shares them"
        )
    assert not assert_reuse, "--assert-reuse requires --path-mapped"
    assert request not in _field(first, "argv").split(), _field(first, "argv")
    assert _key(first) != _key(second), "unmapped paths share a key"
    assert _field(first, "nonce") != _field(second, "nonce"), (
        "unmapped sessions ran once"
    )
    return "without path mapping, each round's session of x has its own key"


def check_edit(before: str, after: str, edited: str) -> str:
    """That of two listings, `before` and `after` an edit of the set
    `edited`'s models, built with one shared cache, each session of the set
    `edited` ran again, its key's models changed, and each of another set
    didn't, its nonce kept, as a session is keyed by its set's models alone
    (proposals/done/pdk_packages.md, "The map of model sets")."""
    was, now = _sessions(before), _sessions(after)
    assert was.keys() == now.keys(), (sorted(was), sorted(now))
    reran, kept = 0, 0
    for (pool, name), lines in now.items():
        if not name.endswith("/session.binpb"):
            continue
        old = was[(pool, name)]
        if pool.endswith("/" + edited):
            assert _key(old) != _key(lines), f"{pool} {name}: its key kept its models"
            assert _field(old, "nonce") != _field(lines, "nonce"), (
                f"{pool} {name}: it didn't run again after its models changed"
            )
            reran += 1
        else:
            assert _key(old) == _key(lines), f"{pool} {name}: its key changed"
            assert _field(old, "nonce") == _field(lines, "nonce"), (
                f"{pool} {name}: it ran again after another set's models changed"
            )
            kept += 1
    assert reran and kept, (reran, kept)
    return (
        f"an edit of the {edited} models reran its {reran} session(s) and kept "
        f"the other {kept}"
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("listing")
    parser.add_argument("--path-mapped", action="store_true")
    parser.add_argument("--assert-reuse", action="store_true")
    parser.add_argument(
        "--edited-from",
        help="the listing before an edit of --edited's models, of the same cache",
    )
    parser.add_argument("--edited", default="mismatch")
    args = parser.parse_args()
    runfiles = Runfiles.Create()
    assert runfiles is not None
    path = runfiles.Rlocation(args.listing)
    assert path is not None, args.listing
    with open(path) as listing:
        text = listing.read()
    if args.edited_from:
        with open(args.edited_from) as before:
            print(check_edit(before.read(), text, args.edited))
        return 0
    summary = check_listing(
        text,
        path_mapped=args.path_mapped,
        assert_reuse=args.assert_reuse,
    )
    print(summary)
    return 0


if __name__ == "__main__":
    sys.exit(main())
