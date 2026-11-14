"""Writes metric_expectations.txtpb from the Python binding of the native
solver (_cpsat): each of metric_corpus.binpb's models minimized as
metric_corpus_test minimizes it, from its hint with a budget of 20, and
narrowed with a budget of 20, which the crate `cpsat`'s tests hold the C ABI
to (metric_expectations.proto). Run it where the binding or the corpus
changes what it gives:

    bazel run //ic/ledare/layout/routing/lowering:metric_expectations_update
"""

import hashlib
import os
import struct
from pathlib import Path

import numpy as np
from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare.layout.routing.lowering import (
    _cpsat,
    metric_corpus_pb2,
    metric_expectations_pb2,
)

_PACKAGE = "ic/ledare/layout/routing/lowering"

_HEADER = f"""# proto-file: {_PACKAGE}/metric_expectations.proto
# proto-message: ledare.routing.MetricExpectations
#
# What the Python binding of the native solver gave on each of
# metric_corpus.binpb's models, minimized from its hint and narrowed, each
# with a budget of 20, which cpsat_tests.rs holds the C ABI to. Written by
# metric_expectations_update.py; don't edit it by hand.

"""


def _bits(value: float) -> int:
    """``value``'s bits as IEEE 754's double."""
    return struct.unpack("<Q", struct.pack("<d", value))[0]


def expectations(
    corpus: metric_corpus_pb2.MetricCorpus,
) -> metric_expectations_pb2.MetricExpectations:
    """What the binding gives on each of ``corpus``'s models."""
    found = metric_expectations_pb2.MetricExpectations()
    for model in corpus.models:
        rows = (
            np.array(model.starts, dtype=np.int64),
            np.array(model.columns, dtype=np.int32),
            np.array(model.coefficients, dtype=np.int64),
            np.array(model.lower, dtype=np.int64),
            np.array(model.upper, dtype=np.int64),
            np.array(model.column_lower, dtype=np.int64),
            np.array(model.column_upper, dtype=np.int64),
        )
        error, solution = _cpsat.minimize(
            *rows,
            np.array(model.objective, dtype=np.int32),
            np.array(model.costs, dtype=np.int64),
            np.array(model.hint, dtype=np.int64),
            20.0,
        )
        assert error == "", error
        point = np.asarray(solution.point, dtype="<i8").tobytes()
        found.calls.add(
            layout=model.layout,
            number=model.number,
            call="minimize",
            outcome=int(solution.outcome.value),
            objective=solution.objective,
            point_sha256=hashlib.sha256(point).hexdigest(),
            work_bits=_bits(solution.work),
            conflicts=solution.conflicts,
        )
        error, conflict = _cpsat.narrow(*rows, 20.0)
        assert error == "", error
        found.calls.add(
            layout=model.layout,
            number=model.number,
            call="narrow",
            outcome=int(conflict.outcome.value),
            work_bits=_bits(conflict.work),
            conflicts=conflict.conflicts,
            rows=[int(r) for r in conflict.rows],
            solves=conflict.solves,
        )
    return found


def main() -> None:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(f"_main/{_PACKAGE}/metric_corpus.binpb")
    assert path is not None
    corpus = metric_corpus_pb2.MetricCorpus.FromString(Path(path).read_bytes())
    text = _HEADER + text_format.MessageToString(expectations(corpus))
    out = Path(os.environ["BUILD_WORKSPACE_DIRECTORY"], _PACKAGE)
    (out / "metric_expectations.txtpb").write_text(text)


if __name__ == "__main__":
    main()
