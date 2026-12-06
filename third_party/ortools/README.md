<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# OR-Tools

MODULE.bazel fetches OR-Tools with `http_archive` at a pinned commit of its main
branch, for CP-SAT, the metric solve's solver
(`ledare/layout/routing/lowering/solve/cpsat.h`; decisions/routing.md, "The
metric solve runs CP-SAT, ..."), and builds only the C++ library that CP-SAT
needs, in a configuration of its own (`native.bzl`; decisions/pdks_and_tools.md,
"OR-Tools' CP-SAT is built from source by Bazel, ...").

## The pin

0ea2bb6cf, a commit of main after 9.15. It holds the fixes of 9.15's wrong
answers, google/or-tools#5552 (c38c95ed5), #5293 (e6253f4a6) and #5564
(cdd729192 and a change before it), and of those in CP-SAT's cuts (1506bf8c8,
cuts that called feasible models infeasible) and its LP (784b6c791, 2aef4917d),
and c243e84's of level-zero propagation, which crept across the box until it ran
out of memory (below). `reproducers_test` solves each issue's reproducer as its
report did, each of which 9.15 answers wrongly: #5552's model, written from its
Python, and #5293's and #5564's, which MODULE.bazel fetches, at a commit and by
checksum, rather than copying them in, as neither carries a license; and the
creep's three rows, on which 1506bf8c8, the pin before, ran out of memory.

Replace the archive with `bazel_dep` at the same apparent name when an
appropriate release is in the Bazel Central Registry and has the fixes that
Ledare needs. To qualify a release, check that `reproducers_test` and
`//ledare/layout/routing/lowering/solve:cpsat_rust_test` pass, regenerating
`metric_expectations.txtpb` where only the work moves
(`metric_expectations_update`), and that the layouts' goldens hold. Also build
the lowering tool from a module that depends on Ledare.

For a downstream smoke test, give the consumer a root BUILD file, declare
`bazel_dep(name = "ledare", repo_name = "ledare_fixture")`, and use
`local_path_override` to select the Ledare checkout under test. Register the
consumer's C++ and Rust toolchains, with Rust edition 2024, and build
`@ledare_fixture//ledare/layout/routing/lowering/program:lower` with
`--experimental_isolated_extension_usages`. On macOS, set both
`--macos_minimum_os` and `--host_macos_minimum_os` to `15.0`, as in Ledare's
`.bazelrc`.

## Patches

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
  `cpsat_rust_test`'s `assumptions_hold_where_the_lp_solution_is_integral` fails
  without it. Drop it once OR-Tools has the fix: the upstream issue is to be
  filed.
- `deterministic_time_order.patch` makes a solve's deterministic time, the
  metric solve's work, independent of the hash tables that its thread allocated
  before. Presolve's `FindBigVerticalLinearOverlap` (cp_model_presolve.cc) added
  an amount for each constraint of a variable to the work, which differs with
  the constraint's enforcement literals, in the order of `VarToConstraints`, an
  `absl::flat_hash_set`, whose order abseil seeds from a count of the tables
  that the thread allocated before (abseil 20260817.0's `RandomSeed` in
  raw_hash_set.cc, of which a table keeps 5 bits: 32 orders); and a
  floating-point sum of such amounts depends on their order where it crosses a
  power of two. So a solve's work could differ in its last bit with what the
  thread solved before: of the 7,237 native calls of the lowering's full
  recording, each replayed in 16 histories, one model's work moved, at the 8
  calls that solve it, by a unit in the last place, and nothing else of any
  call. The patch counts the scans as integers and adds their amount once after
  the loop, as the loop already adds its binary searches': the same amount,
  summed in a fixed order. With it, no call's work moves in those histories, and
  against the pin only works move: 6,303 of the calls', by a relative 1.4e-12 at
  most, and 90 of the 128 that metric_expectations.txtpb holds, by 2.8e-12 at
  most. `reproducers_test`'s `AMetricSolvesWorkDoesntDependOnTheThreadsTables`
  solves a model sized so that the pin's sum crosses 2^-12 among one variable's
  rows, in each of 256 states, each a thread that allocates its number of tables
  first, and fails without the patch, with two works; at another commit the
  crossing can fall elsewhere, so that the test passes without the patch too,
  which is to be checked when the pin moves. Drop it once OR-Tools has the fix:
  [deterministic_time_order.md](deterministic_time_order.md) is the upstream
  report, to be filed, and goes with the patch.

## A search without presolve that climbs a domain

Without presolve, on one worker, CP-SAT 9.15 and the pin take a feasible model
of five free columns, `x0 - x1 >= 118` and `x0 + x1 = 0` (three columns in no
row), a value of `x0` at a time from its domain's bottom, one conflict each, and
count about 5e-7 of their deterministic units a conflict for it: 77,674
conflicts in 10 s, 0.042 units, so that a deterministic limit doesn't stop it in
any time that matters. With presolve, whose affine relations make it trivial, it
solves at once, which is one reason the metric solve runs with presolve
(decisions/routing.md, "The metric solve runs CP-SAT, ..."); it bounds each
solve's conflicts too (`kConflictLimit` in cpsat.h, 100,000, where a layout's
solves took 1,881 at most and a test's 6,240, and at Ledare fbcbaa972 every
layout's 247 at most), a deterministic backstop for a clock that can misaccount,
and `cpsat_rust_test` (`a_model_whose_search_climbed_a_domain_solves_at_once`)
holds that the model solves at once, by itself and in a narrowing. The upstream
issue is to be filed.

## A level-zero propagation that crept across the box

Three rows over free columns, `x >= y`, `y >= z + 2` and `x + y = 2z`, add up to
0 >= 4, and raise each other's lower bounds by 2 a round. 1506bf8c8's level-zero
propagation, in presolve's probing (in the search's own load where probing was
off), crept across the box a round at a time, about 2^30 rounds, keeping a lazy
reason for each bound that it pushed, which nothing freed at level zero, and
counting its work only when it returned, so that neither limit stopped it: 2.6
GB in 10 s, its time and memory in proportion to the box's width, until it ran
out of memory, with CP-SAT's defaults too. A seeded probe of `Constraints`'s
calls found 11 contradictions on which CP-SAT ran out of memory, none of them a
layout's: nine such creeps, in the metric solve's first solves, and two in the
narrowing's searches, which descended a level per value, of which, at the pin,
case 1894's runs to the work limit in 9 s at 69 MB and case 660's still descends
(below). c243e84 keeps no reason at level zero, counts the propagator's work as
its loop goes and stops a propagation loop at level zero too, as before only at
the search's levels: the three rows are infeasible in 0.03 s and 20,008
propagations, and every creep of the probe's in under 0.06 s. `reproducers_test`
holds the three rows, with one worker and otherwise CP-SAT's defaults but its
random orders (in a test, where TEST_TMPDIR is set, CP-SAT turns them on, and
under them the pin's search took its 10 units on these rows in one run of ten),
and case 2643's first solve, seven rows that hold them among others, with the
metric solve's parameters, each in a child process whose address space on Linux
may grow by a gibibyte at most: 1506bf8c8 runs out of it in 3 s on each, and the
pin solves each in tens of milliseconds, the fork's included. `reproducers_test`
(`LevelZeroPropagationThatCreepsEnds`) holds the metric solve's first solve of
the three rows.

The guard checks `getrlimit` and `setrlimit` on Linux. On both Linux and macOS,
the parent also checks resident growth every 5 ms. A pipe holds the child before
its work until the parent has measured the child's starting RSS: a fork's
resident set can be smaller than its parent's. The parent kills and reaps a
child that exceeds a gibibyte of growth or a 30 s wall deadline, or whose memory
it cannot read. Linux reads `statm`; macOS reads `proc_pidinfo`'s
[`proc_taskinfo`](https://github.com/apple-oss-distributions/xnu/blob/xnu-10063.121.3/bsd/sys/proc_info.h),
whose resident size is in bytes. This is a sampled safety guard against the
creep, with possible overshoot between samples, rather than an exact allocation
cap on macOS: Darwin's implementation has changed, from
[`setrlimit` without an `RLIMIT_AS` case](https://github.com/apple-oss-distributions/xnu/blob/xnu-4570.71.2/bsd/kern/kern_resource.c)
to
[one that sets the Mach VM map's limit](https://github.com/apple-oss-distributions/xnu/blob/xnu-10063.121.3/bsd/kern/kern_resource.c).
Resident growth also excludes the large virtual reservations of macOS's
allocator. The guard's tests exercise resident exhaustion with the address-space
limit off, unreadable memory, exit status and the wall deadline; the solve still
has to prove infeasibility within one deterministic unit on both platforms.

## A narrowing's search that descends a level per value

The same probe's case 660, five rows that can't hold (x2 = x3 = x4 by two of
them, so that a third says x0 - x1 = -64 against x0 - x1 >= -2), in the
narrowing's form, each under an assumed literal, at linearization level 2 over
the box: the pin's search, past its first 12,925 conflicts, descends a decision
level per value of a free column without another conflict, 7.06 million
decisions in all, until the work limit of 10 units stops it, as UNKNOWN, after
32.6 s and at 3.8 GB, about 0.9 GB per unit of its work past the descent's
start. So it is bounded but costly: a narrowing can take that more than once,
each trial up to the work limit, and several solves run at once under Bazel's
`--local_test_jobs`, each taking its own. Each solve of a narrowing keeps a work
limit of 10 (metric.rs's `NARROW_WORK_LIMIT`) where a build's other solves have
50 (from 2026-12-05), as at 50 a descent at that rate could take about 40 GB.
The same rows without the literals are infeasible at once, and with
`lp_primal_tolerance` at 1e-10 rather than 1e-7 the narrowing's form is too, in
4 conflicts, which suggests that the LP's relaxation of the rows over the box
hides the contradiction, unconfirmed. No layout's solve or test's reaches it
(`kConflictLimit` stays 100,000: a limit under the descent's start would leave
too little room over the solves' conflicts, decisions/routing.md, "Budget the
metric solve's work in CP-SAT's deterministic time and its conflicts, ...").
`lp_primal_tolerance` stays at CP-SAT's default, 1e-7: the metric solve's
parameters are one pinned configuration for every solve, whose work the limits
were measured in and metric_expectations.txtpb holds to its bits (the same
entry), and 1e-10 moves that work (commit 7e66f9dc4) to end a case that no
layout's solve or test's reaches, that the work limit bounds and whose cause is
unconfirmed. The upstream issue is to be filed.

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

## A solve's work and the solves before it on its thread

**A solve's deterministic time doesn't depend on the solves that ran before it
on its thread, which `deterministic_time_order.patch` keeps ("Patches"), and a
move of the pin must keep.** Before the patch it did: abseil seeds each hash
table's iteration order from a counter per thread (`RandomSeed` and
`NextHashTableSeed` in raw_hash_set.cc), and CP-SAT's presolve summed some of
its work in a table's order. A comparison that lowered request after request in
one process gave one call's work a unit in the last place below what the program
gives, and in a fresh process, calling `NextHashTableSeed` some number of times
and solving nothing else moved that call's work for some counts and not for
others. With the patch, no work of the full recording's 7,237 calls moves in 16
histories each, where one model's did before ("Patches"). So a use that lowers
several requests on one thread, as an in-process fallback or a long-lived
session would, needs no fresh thread for each lowering, on that evidence: a sum
in a table's order that no recorded call reaches isn't ruled out, as the search
for others covered some loops alone (deterministic_time_order.md, "The patch"),
and which side of the work limit or the budget a solve ends on is untested, as
no recorded call ends on either. A lowering still runs alone in its process, as
the program does.
