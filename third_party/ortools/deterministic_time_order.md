<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# CP-SAT's deterministic time depends on the hash tables that its thread allocated before

The report of the defect that `deterministic_time_order.patch` fixes, written to
be filed with OR-Tools as it stands (README.md, "Patches"). It goes when the
patch is dropped.

## The defect

With one worker, and the same model and parameters, the deterministic time that
`SolveWithParameters` reports (`CpSolverResponse::deterministic_time()`) can
differ in its last bits from one solve to the next in one program, with how many
abseil hash tables the calling thread allocated before the solve. The status,
the solution, the objective and the number of conflicts don't differ in the
cases that we found. Seen at 0ea2bb6cf, a commit of main after 9.15, with abseil
20260817.0.

A program that budgets its solves in deterministic time, and needs the same
answer on every run, as ours does, then gets a budget's outcome that can depend
on what else the thread did before.

## The cause

- Abseil seeds each swiss table's iteration order when the table allocates its
  array, from `RandomSeed()` in `absl/container/internal/raw_hash_set.cc`: a
  `thread_local` counter, advanced by 0xad53 on each draw, XOR its own address.
  `NextHashTableSeed()` truncates that to 8 bits, of which a table keeps 5. So a
  table's iteration order depends on how many tables its thread allocated before
  it, modulo 32. Abseil leaves the order unspecified by design.
- `CpModelPresolver::FindBigVerticalLinearOverlap`
  (`ortools/sat/cp_model_presolve.cc`) iterates `context_->VarToConstraints(x)`,
  an `absl::flat_hash_set<int>`, and for each linear constraint of two or more
  terms constructs a `DeterministicTimer<{.scale = 2.2e-09, .offset = 2.3e-08}>`
  with the number of the constraint's enforcement literals, which advances the
  time limit by 2.3e-08, plus 2.2e-09 for each literal.
  `TimeLimit::AdvanceDeterministicTime` adds each amount into a double.
- While the running total stays within one binade, each addition rounds at the
  same unit, and the total doesn't depend on the amounts' order, but where an
  amount falls exactly halfway between two of its units. Where it crosses a
  power of two among one variable's constraints, which amounts round at the
  finer unit and which at the coarser depends on the order, and the total can
  differ by a unit in the last place or more, which every later addition
  carries. So it takes a variable whose constraints have different numbers of
  enforcement literals, and the total's crossing of a power of two among them:
  it is rare.

## How it was found

Every call of `TimeLimit::AdvanceDeterministicTime` was logged, its amount and
its call site, through a `std::source_location` argument that defaults to the
caller's, in one solve of a model of ours, 136 variables and 598 linear
constraints, in two thread states that gave two deterministic times,
0x1.712f36351b0d2p-8 and 0x1.712f36351b0d1p-8. Each solve made 24,235 calls,
with the same amounts; the two sequences differ only in the order of that
timer's amounts, 2.3e-08 and 2.3e-08 + 2.2e-09, and their running totals first
differ just after the total crosses 2^-8 among them. Of our application's 7,237
recorded solver calls, each of one or more solves, replayed in 16 thread
histories each, this model's was the only deterministic time that moved, at the
8 calls that solve it, and nothing else moved; with the patch below, none moves.

## The reproducer

The program below solves one model on 256 threads, one after another, the t-th
after allocating t tables, so that each solve starts from another state of
abseil's counter: 23 rows x - y_i >= i + 1, every other under an enforcement
literal of its own, and 8 rows z_j - w_j >= j, every variable but the literals
in [-2^31, 2^31], minimizing x. At 0ea2bb6cf it prints two deterministic times,
0x1.5467ded30979bp-11 for 88 threads and 0x1.5467ded30979cp-11 for 168, and with
the patch one, 0x1.5467ded309792p-11, for all 256. The model is sized so that
the running total crosses 2^-12 among x's rows; a commit whose presolve does
other work before may need another size.

```cpp
// Solves one model on 256 threads, one after another, the t-th after
// allocating t abseil hash tables, and prints each deterministic time that
// the solves report, with the number of threads that reported it.
#include <cstdint>
#include <cstdio>
#include <limits>
#include <map>
#include <thread>

#include "absl/container/flat_hash_set.h"
#include "ortools/sat/cp_model.pb.h"
#include "ortools/sat/cp_model_solver.h"
#include "ortools/sat/sat_parameters.pb.h"

namespace sat = operations_research::sat;

int main() {
  constexpr int64_t kBox = int64_t{1} << 31;
  sat::CpModelProto model;
  const auto variable = [&](int64_t lower, int64_t upper) {
    sat::IntegerVariableProto* proto = model.add_variables();
    proto->add_domain(lower);
    proto->add_domain(upper);
    return model.variables_size() - 1;
  };
  // a - b >= lower, under `literal` where it is one.
  const auto at_least = [&](int a, int b, int64_t lower, int literal) {
    sat::ConstraintProto* constraint = model.add_constraints();
    if (literal >= 0) constraint->add_enforcement_literal(literal);
    sat::LinearConstraintProto* linear = constraint->mutable_linear();
    linear->add_vars(a);
    linear->add_coeffs(1);
    linear->add_vars(b);
    linear->add_coeffs(-1);
    linear->add_domain(lower);
    linear->add_domain(std::numeric_limits<int64_t>::max());
  };
  const int x = variable(-kBox, kBox);
  for (int i = 0; i < 23; ++i) {
    const int y = variable(-kBox, kBox);
    at_least(x, y, i + 1, i % 2 == 0 ? variable(0, 1) : -1);
  }
  for (int j = 0; j < 8; ++j) {
    const int z = variable(-kBox, kBox);
    const int w = variable(-kBox, kBox);
    at_least(z, w, j, -1);
  }
  model.mutable_objective()->add_vars(x);
  model.mutable_objective()->add_coeffs(1);

  sat::SatParameters parameters;
  parameters.set_num_workers(1);
  parameters.set_random_seed(1);
  parameters.set_permute_variable_randomly(false);
  parameters.set_permute_presolve_constraint_order(false);
  parameters.set_use_absl_random(false);
  parameters.set_cp_model_presolve(true);
  parameters.set_keep_all_feasible_solutions_in_presolve(true);
  parameters.set_linearization_level(2);
  parameters.set_use_objective_lb_search(true);
  parameters.set_absolute_gap_limit(0);
  parameters.set_relative_gap_limit(0);
  parameters.set_max_deterministic_time(10);

  std::map<double, int> times;
  for (int t = 0; t < 256; ++t) {
    std::thread([&] {
      for (int i = 0; i < t; ++i) {
        const absl::flat_hash_set<int> table = {1, 2};
      }
      const sat::CpSolverResponse response =
          sat::SolveWithParameters(model, parameters);
      ++times[response.deterministic_time()];
    }).join();
  }
  for (const auto& [time, threads] : times) {
    std::printf("%a: %d threads\n", time, threads);
  }
  return times.size() == 1 ? 0 : 1;
}
```

## The patch

The loop counts the constraints that it scans and their enforcement literals, as
integers, and advances the time limit once after it, as it already does for its
binary searches (`binary_search_work`): the same amount, 2.3e-08 for each
constraint and 2.2e-09 for each literal, summed in a fixed order. The total work
can move in its last bits wherever the loop scans two constraints of one
variable or more, as the per-constraint additions each rounded. In a build with
`OR_TOOLS_UTIL_DETERMINISTIC_TIME_PROFILING`, the scans' wall time is then
counted in the enclosing timer's samples, as the binary searches' already is,
where the inner timer took it out before.

A search of `ortools/sat` and `ortools/util` for range-for loops over
`VarToConstraints`, or over containers whose names say that they are maps or
sets, whose bodies advance the deterministic time or count work, found two
others, in probing's propagation callback and in
`FindBigAtMostOneAndLinearOverlap`, both in `cp_model_presolve.cc`, and both
count integers in the loop and advance once after it, which doesn't depend on
the order. Hash containers named otherwise, loops that iterate one otherwise,
and loops that advance the time through a helper weren't searched.

A commit message for it:

```text
CP-SAT: count FindBigVerticalLinearOverlap's scans in a fixed order

The loop over VarToConstraints(x), an absl::flat_hash_set, advanced the
time limit by a different amount for each constraint, with its
enforcement literals. Abseil seeds a table's iteration order from a count
of the tables that its thread allocated before, and a floating-point sum
of different amounts depends on their order where it crosses a power of
two, so the deterministic time of a solve could differ in its last bits
with the thread's history.

Count the scanned constraints and their enforcement literals as integers
and advance the time limit once after the loop, as it does for its binary
searches.
```

```diff
diff -ru a/ortools/sat/cp_model_presolve.cc b/ortools/sat/cp_model_presolve.cc
--- a/ortools/sat/cp_model_presolve.cc
+++ b/ortools/sat/cp_model_presolve.cc
@@ -5815,6 +5815,12 @@
       DeterministicTimer<{.scale = 5.8e-08, .offset = 1.1e-18}> timer(
           time_limit_, context_->VarToConstraints(x).size());
       uint64_t binary_search_work = 0;
+      // The scans of the enforcement literals are counted here and charged
+      // once after the loop: the loop visits the constraints in the iteration
+      // order of a hash set, which differs from table to table, and a
+      // floating-point sum of per-constraint amounts would differ with it.
+      uint64_t num_enforcement_scans = 0;
+      uint64_t enforcement_scan_work = 0;
       for (const int c : context_->VarToConstraints(x)) {
         if (c < 0) continue;
         const ConstraintProto& ct = context_->Constraint(c);
@@ -5824,14 +5830,12 @@
         if (num_terms < 2) continue;
 
         // We don't care about enforcement literal, but we don't want x inside.
-        {
-          DeterministicTimer<{.scale = 2.2e-09, .offset = 2.3e-08}> timer(
-              time_limit_, ct.enforcement_literal().size());
-          for (const int lit : ct.enforcement_literal()) {
-            if (PositiveRef(lit) == x) {
-              in_enforcement = true;
-              break;
-            }
+        ++num_enforcement_scans;
+        enforcement_scan_work += ct.enforcement_literal().size();
+        for (const int lit : ct.enforcement_literal()) {
+          if (PositiveRef(lit) == x) {
+            in_enforcement = true;
+            break;
           }
         }
 
@@ -5848,6 +5852,10 @@
       if (binary_search_work > 0) {
         time_limit_->AdvanceDeterministicTime(1.5e-08 * binary_search_work);
       }
+      if (num_enforcement_scans > 0) {
+        time_limit_->AdvanceDeterministicTime(2.2e-09 * enforcement_scan_work +
+                                              2.3e-08 * num_enforcement_scans);
+      }
     }
 
     // If a Boolean is used in enforcement, we prefer not to combine it with
```
