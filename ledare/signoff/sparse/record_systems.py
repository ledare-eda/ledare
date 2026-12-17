# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Records the sparse systems that sign-off's Python solves, as step 16a of
proposals/done/layout_in_rust.md did to choose the crate by trial: each matrix
that the electromigration, symmetry and matching checks give SciPy's
`splu`, with the right-hand sides that they solve and SciPy's solutions,
every block's, about 2,800 systems and 10 GB, too many to keep in the
tree.

It reruns each check's report action, as its argv and environment are,
in Bazel's execution root, with a hook on `PYTHONPATH` that wraps `splu`
as `scipy.sparse.linalg` loads (`HOOK`), so that nothing loads NumPy
before the program's threads are held to one, its report written to a
directory of its own. Run it by hand:

    bazel build --build_runfile_links --remote_download_outputs=all \\
        $(bazel query 'kind("signoff_reports|_matching_report|_symmetry_report",
          //blocks/...)')
    bazel aquery --output=jsonproto \\
        'mnemonic("LedareElectromigrationReport|LedareSymmetryReport|LedareMatchingReport",
          set(//blocks/...:*))' > /tmp/actions.json
    bazel run //ledare/signoff/sparse:record_systems -- \\
        --execroot=$(bazel info execution_root) \\
        --actions=/tmp/actions.json --out=/tmp/systems

Each factorization is a file of its own, `<out>/<check>/<matrix>-<sample>.npz`,
named by its matrix's bytes and by its action and its order among that
action's factorizations, so that two that factor the same matrix, in one
action or two, keep their own right-hand sides and solves: `n`, the
matrix's compressed sparse columns (`indptr`, `indices`, `data`,
duplicates summed and rows sorted), up to eight of the right-hand sides
that it solved (`rhs`, one a row) and SciPy's solutions of them (`x`), how
many solves it made (`solves`) and the action that gave it (`caller`, its
label and the outputs that Bazel names it by, their configuration among
them, so that two actions of one label are two callers). A
file is written whole to a temporary name and renamed, so that a reader
never sees one half written. A reader that wants each matrix once groups
the files by `<matrix>`, and takes them in the order of their names.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

# The checks whose actions solve sparse systems, by their mnemonics.
CHECKS = {
    "LedareElectromigrationReport": "electromigration",
    "LedareSymmetryReport": "symmetry",
    "LedareMatchingReport": "matching",
}

# The hook, a sitecustomize.py, which wraps `splu` once
# scipy.sparse.linalg has loaded, recording into LEDARE_SPARSE_RECORD.
HOOK = """
import hashlib
import importlib.abc
import importlib.machinery
import os
import sys

_DIR = os.environ.get("LEDARE_SPARSE_RECORD")
_KEEP = 8


def _install(linalg):
    import numpy as np

    original = linalg.splu
    caller = os.environ.get("LEDARE_SPARSE_CALLER", "")
    factored = [0]

    class Recorded:
        def __init__(self, lu, a):
            self._lu, self._a = lu, a
            self._rhs, self._x, self._solves = [], [], 0
            digest = hashlib.sha256()
            for part in (a.indptr, a.indices, a.data):
                digest.update(np.ascontiguousarray(part).tobytes())
            sample = hashlib.sha256(f"{caller}|{factored[0]}".encode())
            factored[0] += 1
            self._name = (
                digest.hexdigest()[:24] + "-" + sample.hexdigest()[:16] + ".npz"
            )

        def solve(self, b, *args, **kwargs):
            x = self._lu.solve(b, *args, **kwargs)
            self._solves += 1
            bb, xx = np.asarray(b, dtype=np.float64), np.asarray(x, dtype=np.float64)
            if bb.ndim == 1:
                bb, xx = bb[:, None], xx[:, None]
            for k in range(bb.shape[1]):
                if len(self._rhs) < _KEEP:
                    self._rhs.append(bb[:, k].copy())
                    self._x.append(xx[:, k].copy())
            self._write()
            return x

        def _write(self):
            a = self._a
            n = a.shape[0]
            final = os.path.join(_DIR, self._name)
            partial = f"{final}.{os.getpid()}.partial"
            with open(partial, "wb") as out:
                np.savez(
                    out,
                    n=np.int64(n),
                    indptr=a.indptr.astype(np.int64),
                    indices=a.indices.astype(np.int64),
                    data=a.data,
                    rhs=np.array(self._rhs).reshape(len(self._rhs), n),
                    x=np.array(self._x).reshape(len(self._x), n),
                    solves=np.int64(self._solves),
                    caller=np.array(caller),
                )
            os.replace(partial, final)

        def __getattr__(self, name):
            return getattr(self._lu, name)

    def splu(a, *args, **kwargs):
        lu = original(a, *args, **kwargs)
        c = a.tocsc(copy=True)
        c.sum_duplicates()
        c.sort_indices()
        recorded = Recorded(lu, c)
        recorded._write()
        return recorded

    linalg.splu = splu


class _Finder(importlib.abc.MetaPathFinder):
    def find_spec(self, name, path, target=None):
        if name != "scipy.sparse.linalg":
            return None
        sys.meta_path.remove(self)
        spec = importlib.machinery.PathFinder.find_spec(name, path)
        sys.meta_path.insert(0, self)
        if spec is None:
            return None
        run = spec.loader.exec_module

        def exec_module(module):
            run(module)
            _install(module)

        spec.loader.exec_module = exec_module
        return spec


if _DIR:
    sys.meta_path.insert(0, _Finder())
"""

# The flags by which a check's action names its report, and the matching
# check's its evidence beside it, which the rerun writes elsewhere.
_OUTPUTS = ("--report=", "--evidence=")


def actions(path: Path) -> list[dict[str, object]]:
    """The checks' actions of an aquery's jsonproto at `path`: each one's
    target, mnemonic, argv and environment."""
    found = json.loads(path.read_text())
    targets = {target["id"]: target["label"] for target in found.get("targets", [])}
    return [
        {
            "label": targets[action["targetId"]],
            "check": CHECKS[action["mnemonic"]],
            "argv": action["arguments"],
            "env": {
                pair["key"]: pair["value"]
                for pair in action.get("environmentVariables", [])
            },
        }
        for action in found.get("actions", [])
        if action["mnemonic"] in CHECKS
    ]


def rerun(
    action: dict[str, object], execroot: Path, hook: Path, out: Path
) -> str | None:
    """Reruns `action` in `execroot` with the hook, recording into
    `out/<check>`; its label where it fails, else None."""
    recorded = out / str(action["check"])
    recorded.mkdir(parents=True, exist_ok=True)
    argv = action["argv"]
    env = action["env"]
    assert isinstance(argv, list) and isinstance(env, dict)
    # The action by its label and its outputs as Bazel names them, their
    # configuration's directory among them, which no other action shares,
    # as two actions of one label (a target's in two configurations) don't.
    outputs = [
        argument[len(flag) :]
        for argument in argv
        for flag in _OUTPUTS
        if argument.startswith(flag)
    ]
    caller = " ".join([str(action["label"]), *outputs])
    with tempfile.TemporaryDirectory() as directory:
        command = []
        for argument in argv:
            for flag in _OUTPUTS:
                if argument.startswith(flag):
                    name = Path(argument[len(flag) :]).name
                    argument = flag + str(Path(directory) / name)
            command.append(argument)
        environment = {
            **os.environ,
            **env,
            "PYTHONPATH": str(hook),
            "LEDARE_SPARSE_RECORD": str(recorded),
            "LEDARE_SPARSE_CALLER": caller,
        }
        done = subprocess.run(
            command, cwd=execroot, env=environment, capture_output=True, text=True
        )
    print(action["label"], done.returncode, flush=True)
    if done.returncode:
        print(done.stderr[-2000:], file=sys.stderr)
        return str(action["label"])
    return None


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--execroot", required=True, type=Path)
    parser.add_argument("--actions", required=True, type=Path)
    parser.add_argument("--out", required=True, type=Path)
    parser.add_argument("--jobs", type=int, default=6)
    args = parser.parse_args(argv)
    # Each action runs in the execution root, so the paths that it is given
    # are made absolute here, from the directory that `bazel run` was run
    # in, which it names, rather than the runfiles that it runs the script
    # in.
    here = Path(os.environ.get("BUILD_WORKING_DIRECTORY", os.getcwd()))
    out, execroot, listed = (
        (here / path).resolve() for path in (args.out, args.execroot, args.actions)
    )
    with tempfile.TemporaryDirectory() as directory:
        hook = Path(directory)
        (hook / "sitecustomize.py").write_text(HOOK)
        with ThreadPoolExecutor(args.jobs) as pool:
            failed = [
                label
                for label in pool.map(
                    lambda action: rerun(action, execroot, hook, out),
                    actions(listed),
                )
                if label
            ]
    if failed:
        print("failed:", ", ".join(failed), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
