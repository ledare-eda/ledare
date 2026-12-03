<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: GPL-3.0-only
-->

# The in-process sweep's recorded cases

What the in-process sweep's Python wrote, recorded before it went
(`docs/proposals/done/bazel_sweeps.md`, step 3), which `../in_process_tests.rs`
holds the sweep table crate's renderer to:

- `tables/<nn>_<test>.txtpb`: a `ledare.SweepReport` that a case of
  `sweep_test.py` gave `sweep.table`. Beside it, `tables/<nn>_<test>.txt` holds
  the table that `sweep.table` wrote of it, followed by one newline.
- `columns/<nn>_<test>.txtpb`: a `ledare.VariantReport` holding the one report
  whose column a case read, through `_electromigration`, `_symmetry`,
  `_signoff`, `_matching` or `_volts`. The test renders it in a table of that
  variant alone.

`<nn>` is the case's place among the calls, from 01, and `<test>` is the
`sweep_test.py` test that made the call. `TABLES` and `COLUMNS` in
`in_process_tests.rs` give each case's other inputs: the checks that read the
pool, the block's figures for its transients, whether the sweep had a layout,
and, for a column, the words that it showed.

## Where they came from

The Python was `ledare/sweep/sweep.py` and `sweep_test.py` as of `626723776` on
main, the last commit before they went. Their files under `ledare/sweep` were
the same in the tree that the capture ran in.

The capture put the hook below into `sweep_test.py` immediately before its
`if __name__ == "__main__":` guard, so that it wraps the functions before
`unittest.main()` runs the tests (appended after the guard, it would never run),
and ran `bazel test //ledare/sweep:sweep_test`. The hook wrote one JSON line for
each outermost call of the wrapped functions to `oracle.jsonl` in the test's
undeclared outputs. A script then wrote each call of `table` that returned, and
each column's call, as these files, in the order of the calls. The 91 calls were
33 tables, 25 columns, 20 quantities, which `QUANTITIES` holds, and 13 counts,
which the tests of `counted` in `in_process_tests.rs` hold.

```python
import inspect as _inspect
import json as _json

_DEPTH = [0]
_OUT = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR", tempfile.gettempdir())) / "oracle.jsonl"


def _test_id() -> str:
    for frame in _inspect.stack():
        found = frame.frame.f_locals.get("self")
        if isinstance(found, unittest.TestCase) and frame.function.startswith("test_"):
            return found.id()
    return "?"


def _text(value: object) -> object:
    if isinstance(value, Message):
        return {"type": value.DESCRIPTOR.full_name, "text": text_format.MessageToString(value)}
    if isinstance(value, sweep.PoolCheck):
        return f"{value.check}|{value.program}|{'cells' if value.cells else ''}"
    if isinstance(value, (list, tuple)):
        return [_text(v) for v in value]
    if isinstance(value, dict) or isinstance(value, Mapping):
        return {str(k): _text(v) for k, v in value.items()}
    if dataclasses.is_dataclass(value):
        return {"dataclass": type(value).__name__, **{k: _text(v) for k, v in dataclasses.asdict(value).items()}}
    if isinstance(value, float):
        return repr(value)
    return value


def _wrap(name: str) -> None:
    original = getattr(sweep, name)

    def wrapped(*args: Any, **kwargs: Any) -> Any:
        top = _DEPTH[0] == 0
        _DEPTH[0] += 1
        entry: dict[str, object] = {"test": _test_id(), "function": name, "args": _text(list(args)), "kwargs": _text(kwargs)} if top else {}
        try:
            result = original(*args, **kwargs)
        except BaseException as error:
            if top:
                entry["raised"] = f"{type(error).__name__}: {error}"
                with _OUT.open("a") as lines:
                    lines.write(_json.dumps(entry) + "\n")
            raise
        finally:
            _DEPTH[0] -= 1
        if top:
            entry["result"] = _text(result)
            with _OUT.open("a") as lines:
                lines.write(_json.dumps(entry) + "\n")
        return result

    setattr(sweep, name, wrapped)


for _name in ("table", "quantity", "_electromigration", "_symmetry", "_signoff", "_volts", "_matching", "shortfalls", "counted", "estimated_columns"):
    _wrap(_name)
```

The files make two changes to what the Python recorded. Each file starts with
the license and the proto's name, as the repository's text protos do. Each
traceback in a recorded error has its files cut to their paths in the
repository, or in Python's library, because the test's sandbox before them named
the machine's own directories. Neither change reaches a table: a column shows a
multiline error's last line.
