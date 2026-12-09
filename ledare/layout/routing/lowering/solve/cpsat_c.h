// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The metric solve's solver (cpsat.h) behind a C ABI, for the lowering's Rust
// (the crate `cpsat`, cpsat.rs): each array as a pointer and a length, which
// the caller owns and which must outlive the call, and a result that the
// solver owns until LedareCpsatFree releases it. No exception crosses the
// boundary, as none may unwind into Rust: each call catches every one that its
// C++ raises, as std::bad_alloc where memory runs out, and answers with a
// status that says so and a message of static storage, allocating nothing;
// and a result's message is empty unless the solver failed or raised, so that
// a caller tells a result from a failure by the status alone.

#ifndef LEDARE_LAYOUT_ROUTING_LOWERING_CPSAT_C_H_
#define LEDARE_LAYOUT_ROUTING_LOWERING_CPSAT_C_H_

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

// A borrowed array of int64 values: `size` of them from `data`, which may be
// null where `size` is 0.
struct LedareCpsatInt64s {
  const int64_t* data;
  size_t size;
};

// A borrowed array of int32 values, as LedareCpsatInt64s.
struct LedareCpsatInt32s {
  const int32_t* data;
  size_t size;
};

// cpsat.h's Rows: integer rows in compressed sparse rows, their bounds, the
// columns' bounds, and each row's enforcement literal, its column (-1 for
// none) and whether 0 enforces it (1) rather than 1 (0), both empty where no
// row has one.
struct LedareCpsatRows {
  struct LedareCpsatInt64s starts;
  struct LedareCpsatInt32s columns;
  struct LedareCpsatInt64s coefficients;
  struct LedareCpsatInt64s lower;
  struct LedareCpsatInt64s upper;
  struct LedareCpsatInt64s column_lower;
  struct LedareCpsatInt64s column_upper;
  struct LedareCpsatInt32s enforcement_column;
  struct LedareCpsatInt32s enforcement_negated;
};

// cpsat.h's Levels: the objectives in compressed sparse rows, the ties, and
// the groups of columns that others determine.
struct LedareCpsatLevels {
  struct LedareCpsatInt64s lead_starts;
  struct LedareCpsatInt32s lead_columns;
  struct LedareCpsatInt64s lead_costs;
  struct LedareCpsatInt32s ties;
  struct LedareCpsatInt64s before_starts;
  struct LedareCpsatInt32s before;
  struct LedareCpsatInt64s after_starts;
  struct LedareCpsatInt32s after;
};

// cpsat.h's Parts: of each level, each row's parts in compressed sparse rows,
// and each level's number of parts.
struct LedareCpsatParts {
  struct LedareCpsatInt64s starts;
  struct LedareCpsatInt32s parts;
  struct LedareCpsatInt32s counts;
};

// cpsat.h's SolveLimits: the deterministic time, the conflicts and the CP-SAT
// workers of one solve of a call.
struct LedareCpsatSolveLimits {
  double work;
  int64_t conflicts;
  int32_t workers;
};

// cpsat.h's Outcome, by its value.
enum {
  kLedareCpsatOptimal = 0,
  kLedareCpsatInfeasible = 1,
  kLedareCpsatUnanchored = 2,
  kLedareCpsatWorkLimit = 3,
  kLedareCpsatBudget = 4,
  kLedareCpsatConflictLimit = 5,
};

// How a call ended: the solver answered (its outcome says how the solve
// ended), the solver failed with its message (arrays that disagree, a row that
// the box could overflow, a point that breaks a row), or its C++ raised an
// exception, which the call caught, with a message of static storage.
enum {
  kLedareCpsatAnswered = 0,
  kLedareCpsatFailed = 1,
  kLedareCpsatRaised = 2,
};

// cpsat.h's constants, the work, conflict and worker defaults a build's.
struct LedareCpsatConstants {
  int64_t box;
  int64_t no_lower;
  int64_t no_upper;
  double work_limit;
  int64_t conflict_limit;
  int32_t workers;
};

// What a call gave back: how it ended, the message, empty where the solver
// answered, and else what cpsat.h's Solution, Solved or Conflict holds; a
// field that the call's own result lacks is 0 or empty. The arrays and the
// message are the solver's, valid until LedareCpsatFree releases them; a
// result that holds nothing to release has no owner.
struct LedareCpsatResult {
  int32_t status;
  const char* error;
  size_t error_size;
  int32_t outcome;
  // Minimize's optimum.
  int64_t objective;
  // Solve's level that stopped it.
  int32_t level;
  // Minimize's and Solve's point, one value per column.
  struct LedareCpsatInt64s point;
  // Solve's optima, one per objective.
  struct LedareCpsatInt64s optima;
  // Narrow's rows, in their order.
  struct LedareCpsatInt32s rows;
  // Narrow's kept parts: of each level that it reached, the parts
  // `kept[kept_starts[l]..kept_starts[l + 1])`, and whether every solve of
  // that level ended, 1, or not, 0.
  struct LedareCpsatInt64s kept_starts;
  struct LedareCpsatInt32s kept;
  struct LedareCpsatInt32s needed;
  double work;
  int64_t conflicts;
  int32_t solves;
  // What holds the arrays and the message, the solver's; null where they are
  // empty or of static storage.
  void* owner;
};

struct LedareCpsatConstants LedareCpsatConstantsOf(void);

// cpsat.h's Minimize, `objective_columns` and `objective_costs` its
// Objective.
struct LedareCpsatResult LedareCpsatMinimize(
    const struct LedareCpsatRows* rows,
    struct LedareCpsatInt32s objective_columns,
    struct LedareCpsatInt64s objective_costs, struct LedareCpsatInt64s hint,
    double budget, struct LedareCpsatSolveLimits limits);

// cpsat.h's Solve.
struct LedareCpsatResult LedareCpsatSolve(
    const struct LedareCpsatRows* rows, const struct LedareCpsatLevels* levels,
    double budget, struct LedareCpsatSolveLimits limits);

// cpsat.h's Narrow, by `parts` first.
struct LedareCpsatResult LedareCpsatNarrow(
    const struct LedareCpsatRows* rows, const struct LedareCpsatParts* parts,
    double budget, struct LedareCpsatSolveLimits limits);

// cpsat.h's SolveParametersOf: 1 with `parameters` set, 0 where the budget is
// gone, and -1 where its C++ raised an exception, which the call caught.
int32_t LedareCpsatSolveParametersOf(double budget, double spent,
                                     struct LedareCpsatSolveLimits limits,
                                     struct LedareCpsatSolveLimits* parameters);

// cpsat.h's SolveProbingLevelOf: 1 with `probing_level` set, and -1 where its
// C++ raised an exception, which the call caught.
int32_t LedareCpsatSolveProbingLevelOf(struct LedareCpsatSolveLimits limits,
                                       int32_t parallel,
                                       int32_t* probing_level);

// Releases what `result` holds, once; its arrays and its message are then
// gone.
void LedareCpsatFree(struct LedareCpsatResult* result);

#ifdef __cplusplus
}  // extern "C"
#endif

#endif  // LEDARE_LAYOUT_ROUTING_LOWERING_CPSAT_C_H_
