# OR-Tools

MODULE.bazel takes OR-Tools from GitHub at a pinned commit of its main branch,
for CP-SAT, the metric solve's solver
(`ic/ledare/layout/routing/lowering/cpsat.h`; decisions/authored_routing.md,
"The metric solve runs CP-SAT, ..."), and builds only the C++ library that
CP-SAT needs, in a configuration of its own (`native.bzl`;
decisions/pdks_and_tools.md, "OR-Tools' CP-SAT is built from source by Bazel,
...").

## The pin

1506bf8c8 of 2 November 2026: the first commit of main after 9.15 that holds the
fixes of 9.15's wrong answers, google/or-tools#5552 (c38c95ed5), #5293
(e6253f4a6) and #5564 (cdd729192 and a change before it), and of 2 November's in
CP-SAT's cuts (1506bf8c8, cuts that called feasible models infeasible) and its
LP (784b6c791, 2aef4917d). `reproducers_test` solves each issue's reproducer as
its report did, each of which 9.15 answers wrongly: #5552's model, written from
its Python, and #5293's and #5564's, which MODULE.bazel fetches, at a commit and
by checksum, rather than copying them in, as neither carries a license.

Move to v10.0's tag once it exists, with this package's patches, dropping each
that the tag makes moot, and check that `reproducers_test`,
`//ic/ledare/layout/routing/lowering:cpsat_test` and `metric_corpus_test` pass
and the layouts' goldens hold.

## Patches

- `module.patch` trims OR-Tools' MODULE.bazel to the modules that CP-SAT's
  library loads and builds, without its Java, Go, Python and other solvers'
  dependencies, whose extensions would otherwise join the repository's.
- `protobuf_33.patch` calls `RepeatedField::Resize`, which protobuf 33.4 has,
  for `resize`, which OR-Tools takes from protobuf 35 and which does the same,
  so that OR-Tools builds with the repository's protobuf. Drop it with the move
  to protobuf 35.
- `lp_solution_assumptions.patch` makes CP-SAT check a model's assumptions
  before it reports an integral LP solution as a solution: since 96d56eaac (13
  May 2026), at linearization level 2, a model whose rows each hold under an
  assumed literal was reported OPTIMAL with every literal false, as two rows
  that can't both hold, `x - y >= 1` and `y - x >= 1`, each under one, are; the
  metric solve's narrowing assumes a literal for each of its rows.
  `cpsat_test`'s
  `NarrowTest.test_assumptions_hold_where_the_lp_solution_is_integral` fails
  without it. Drop it once OR-Tools has the fix: the upstream issue is to be
  filed.

## A search without presolve that climbs a domain

Without presolve, on one worker, CP-SAT 9.15 and the pin take a feasible model
of five free columns, `x0 - x1 >= 118` and `x0 + x1 = 0` (three columns in no
row), a value of `x0` at a time from its domain's bottom, one conflict each, and
count about 5e-7 of their deterministic units a conflict for it: 77,674
conflicts in 10 s, 0.042 units, so that a deterministic limit doesn't stop it in
any time that matters. With presolve, whose affine relations make it trivial, it
solves at once, which is one reason the metric solve runs with presolve
(decisions/authored_routing.md, "The metric solve runs CP-SAT, ..."); it bounds
each solve's conflicts too (`kConflictLimit` in cpsat.h, 100,000, where the
corpus's solves took 216 at most), a deterministic backstop for a clock that can
misaccount, and `cpsat_test` holds that the model solves at once, by itself and
in a narrowing. The upstream issue is to be filed.

## Presolve's dual reductions

Presolve's dual reductions narrow a column's domain where the objective pushes
it against a single constraint, round by round, which CP-SAT caps at 1,000
rounds (`kMaxNumLoops` in `cp_model_presolve.cc`) and no parameter bounds. On
the metric solve's first solves, whose free columns stand in a box of ±2^31,
they ran to that cap, a step at a time: a first solve of the StrongARM's took
0.21 s and 0.55 deterministic units, where without them it takes 0.02 s and 0.03
units. `keep_all_feasible_solutions_in_presolve` leaves them out, and with them
the reductions behind #5552's wrong optimum; on the 11,155 exported solves it
took the solves without binaries from 32.6 to 20.5 s, and those with them from
103.6 to 96.9 s.
