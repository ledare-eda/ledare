"""The native solver solves the corpus's metric solves (metric_corpus.binpb)
as recorded: the ten profiled layouts' solves of each kind, from the point
that each started from, HiGHS's verdict and optimum; the three faults of
HiGHS's, their optima; a clearance that HiGHS called unbounded, a minimum
over the box beyond half of it; and an infeasible solve, the conflict that
it narrows to. A version of OR-Tools that solves one otherwise fails here, as
does a change to how the solver builds its models."""

import unittest
from pathlib import Path

import numpy as np
from python.runfiles import runfiles

from ic.ledare.layout.routing.lowering import _cpsat, metric_corpus_pb2

_Model = metric_corpus_pb2.MetricModel

_Rows = tuple[
    np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray, np.ndarray
]


def _corpus() -> metric_corpus_pb2.MetricCorpus:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(
        "_main/ic/ledare/layout/routing/lowering/metric_corpus.binpb"
    )
    assert path is not None
    return metric_corpus_pb2.MetricCorpus.FromString(Path(path).read_bytes())


def _rows(model: _Model) -> _Rows:
    return (
        np.array(model.starts, dtype=np.int64),
        np.array(model.columns, dtype=np.int32),
        np.array(model.coefficients, dtype=np.int64),
        np.array(model.lower, dtype=np.int64),
        np.array(model.upper, dtype=np.int64),
        np.array(model.column_lower, dtype=np.int64),
        np.array(model.column_upper, dtype=np.int64),
    )


_OUTCOMES = {
    _Model.OPTIMAL: _cpsat.Outcome.OPTIMAL,
    _Model.INFEASIBLE: _cpsat.Outcome.INFEASIBLE,
    _Model.UNBOUNDED: _cpsat.Outcome.OPTIMAL,
}


class MetricCorpusTest(unittest.TestCase):
    def test_every_solve_is_solved_as_recorded(self) -> None:
        corpus = _corpus()
        layouts = {m.layout for m in corpus.models if m.kind != "fault"}
        self.assertEqual(len(layouts), 10)
        self.assertEqual(sum(m.kind == "fault" for m in corpus.models), 3)
        for model in corpus.models:
            with self.subTest(layout=model.layout, number=model.number):
                rows = _rows(model)
                error, solution = _cpsat.minimize(
                    *rows,
                    np.array(model.objective, dtype=np.int32),
                    np.array(model.costs, dtype=np.int64),
                    np.array(model.hint, dtype=np.int64),
                    20.0,
                )
                self.assertEqual(error, "")
                self.assertEqual(solution.outcome, _OUTCOMES[model.verdict])
                if model.verdict == _Model.OPTIMAL:
                    self.assertEqual(solution.objective, model.optimum)
                if model.verdict == _Model.UNBOUNDED:
                    # A clearance that HiGHS called unbounded: the minimum
                    # over the box is near its edge, which fails any space.
                    self.assertLess(solution.objective, -_cpsat.BOX // 2)
                if model.verdict == _Model.INFEASIBLE:
                    error, conflict = _cpsat.narrow(*rows, 20.0)
                    self.assertEqual(error, "")
                    self.assertEqual(conflict.outcome, _cpsat.Outcome.INFEASIBLE)
                    self.assertEqual(conflict.rows.tolist(), list(model.conflict))


if __name__ == "__main__":
    unittest.main()
