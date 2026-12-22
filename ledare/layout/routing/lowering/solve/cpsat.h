// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// The metric solve's solver: CP-SAT on integer rows that the lowering hands
// over as arrays, through cpsat_c.h's C ABI (decisions/routing.md,
// "The metric solve runs CP-SAT, ...").
//
// A model is rows lower <= a.x <= upper over integer columns, each within its
// own bounds, a row with an enforcement literal holding only where its literal
// does (Rows). Columns that have none stand within the box, [-kBox, kBox], in
// every solve and every query: every point that a solve returns, and so every
// drawing, lies in it, so that a minimum over the box bounds every drawing. A
// solve whose result puts such a column beyond half the box is a fault of the
// model, as no coordinate of a layout comes near it. Every solve runs with
// presolve but without its dual reductions or probing, within work limits that
// are the same on every machine, a call's own (SolveLimits); a build's run on
// one
// worker, and a tool's may give Solve's lead objectives and binary tie runs
// more where binaries are open, Minimize, Narrow and coordinate ties always on
// one; an optimum counts only where CP-SAT's integer bound equals it exactly,
// and its point is checked against every row in exact integers.

#ifndef LEDARE_LAYOUT_ROUTING_LOWERING_CPSAT_H_
#define LEDARE_LAYOUT_ROUTING_LOWERING_CPSAT_H_

#include <cstdint>
#include <limits>
#include <optional>
#include <vector>

#include "absl/status/statusor.h"
#include "absl/types/span.h"

namespace ledare::routing {

// The bound of a row or a column that has none.
inline constexpr int64_t kNoLower = std::numeric_limits<int64_t>::min();
inline constexpr int64_t kNoUpper = std::numeric_limits<int64_t>::max();

// The half-width of the box that columns without bounds of their own stand in,
// in grid units: 2^31, 2.1 m at 1 nm.
inline constexpr int64_t kBox = int64_t{1} << 31;

// The most deterministic time, in CP-SAT's units, that one solve may take, a
// build's (SolveLimits).
inline constexpr double kWorkLimit = 50.0;

// The most conflicts that one solve may take, a build's: a deterministic
// backstop, as CP-SAT's deterministic time can misaccount, as it did where a
// search without presolve climbed a free column's domain one value per conflict
// (third_party/ortools/README.md).
inline constexpr int64_t kConflictLimit = 100'000;

// The CP-SAT workers of a build's solve.
inline constexpr int32_t kWorkers = 1;

// The most that one solve of a call may take: deterministic time, in CP-SAT's
// units, positive and finite, conflicts, positive, and CP-SAT workers,
// positive, used for Solve's lead objectives and binary tie runs where binaries
// are open (decisions/routing.md, "Budget the metric solve's work in CP-SAT's
// deterministic time and its conflicts, ..."). A build's are the defaults; a
// tool that a designer runs may give others, through the lowering's program
// (lower.rs's flags).
struct SolveLimits {
  double work = kWorkLimit;
  int64_t conflicts = kConflictLimit;
  int32_t workers = kWorkers;
};

// Rows of integer linear constraints in compressed sparse rows: row r has the
// coefficients `coefficients[starts[r]..starts[r + 1])` on the columns
// `columns[starts[r]..starts[r + 1])`, and holds where
// `lower[r] <= a.x <= upper[r]`. The spans are borrowed: they must outlive the
// call that takes them.
struct Rows {
  absl::Span<const int64_t> starts;
  absl::Span<const int32_t> columns;
  absl::Span<const int64_t> coefficients;
  absl::Span<const int64_t> lower;
  absl::Span<const int64_t> upper;
  // Each column's bounds, kNoLower or kNoUpper where it has none.
  absl::Span<const int64_t> column_lower;
  absl::Span<const int64_t> column_upper;
  // Each row's enforcement literal
  // (proposals/done/lowering_construction_choices.md, "Conditional encoding:
  // ..."): both empty where no row has one, a plain model, which every call
  // solves as it did before rows had them; else one of each per row.
  // `enforcement_column[r]` is -1 where row r always holds,
  // `enforcement_negated[r]` then 0; else the column, whose own bounds lie
  // within [0, 1], whose value enforces the row: 1, or 0 where
  // `enforcement_negated[r]` is 1. A row that its literal doesn't enforce
  // holds whatever its terms are, and a row that its terms break wherever its
  // literal holds forces its literal false, never the whole model infeasible.
  // A row with a literal may have no terms.
  absl::Span<const int32_t> enforcement_column;
  absl::Span<const int32_t> enforcement_negated;

  int num_rows() const { return static_cast<int>(lower.size()); }
  int num_columns() const { return static_cast<int>(column_lower.size()); }
};

// The sum of `costs[i]` times column `columns[i]`.
struct Objective {
  absl::Span<const int32_t> columns;
  absl::Span<const int64_t> costs;
};

enum class Outcome {
  // Every level has an optimum, which its bound proves.
  kOptimal,
  // No point meets the rows.
  kInfeasible,
  // A solve's result, a tie or a column of an objective, without bounds of its
  // own lies beyond half the box: nothing anchors it.
  kUnanchored,
  // A solve reached its SolveLimits' deterministic time before it proved
  // either.
  kWorkLimit,
  // The budget ran out before or during a solve.
  kBudget,
  // A solve stopped short of its deterministic-time limit at its SolveLimits'
  // conflict cap.
  kConflictLimit,
};

struct Solution {
  Outcome outcome = Outcome::kWorkLimit;
  // Where kOptimal: the optimum, and its point, one value per column.
  int64_t objective = 0;
  std::vector<int64_t> point;
  // The deterministic time and the conflicts that the solve took.
  double work = 0.0;
  int64_t conflicts = 0;
};

// Minimizes `objective` over `rows`, from `hint`, one value per column where
// given (empty where not), within `budget` of deterministic time and `limits`:
// the minimum over the box, never unbounded. Returns InvalidArgument where a
// limit isn't positive (and finite), the arrays disagree or the box could
// overflow a row, and Internal where CP-SAT's point breaks a row or its bound
// doesn't prove its optimum.
absl::StatusOr<Solution> Minimize(const Rows& rows, const Objective& objective,
                                  absl::Span<const int64_t> hint, double budget,
                                  const SolveLimits& limits);

// A metric solve's levels (IntegerMetric.solve): objectives minimized in turn,
// each optimum then held, and then the columns that break the ties, each at
// its least in turn, but where the rows already settle it or the point stands
// at its own lower bound, as a binary at 0; a run of binary ties, as many as
// 24, is one solve, each weighted by twice the weights of those after it,
// which gives what solving each in turn gives.
struct Levels {
  // The objectives, in compressed sparse rows as Rows' are.
  absl::Span<const int64_t> lead_starts;
  absl::Span<const int32_t> lead_columns;
  absl::Span<const int64_t> lead_costs;
  // The columns whose least values break the ties, in turn.
  absl::Span<const int32_t> ties;
  // Groups of columns that others determine wherever a point meets the rows
  // (IntegerMetric's `determined`): group g is the columns
  // `after[after_starts[g]..after_starts[g + 1])`, which the columns
  // `before[before_starts[g]..before_starts[g + 1])` determine.
  absl::Span<const int64_t> before_starts;
  absl::Span<const int32_t> before;
  absl::Span<const int64_t> after_starts;
  absl::Span<const int32_t> after;
};

struct Solved {
  // kOptimal, or what stopped the solve at `level`.
  Outcome outcome = Outcome::kWorkLimit;
  // The level that stopped it: an objective's index, or the number of
  // objectives plus a tie's.
  int level = 0;
  // Each objective's optimum.
  std::vector<int64_t> optima;
  // Where kOptimal or kUnanchored, the point, one value per column.
  std::vector<int64_t> point;
  // The deterministic time, the most conflicts of a solve, and the solves that
  // it took: a tie that the rows settle takes none.
  double work = 0.0;
  int64_t conflicts = 0;
  int solves = 0;
};

// Solves `levels` over `rows` within `budget` of deterministic time, each solve
// within `limits`: the first objective from nothing, and each level after it
// from the point before it, over the columns that the rows and the levels
// before it leave open. Returns InvalidArgument and Internal as Minimize does,
// and Internal where a level's optimum is worse than the point that it started
// from.
absl::StatusOr<Solved> Solve(const Rows& rows, const Levels& levels,
                             double budget, const SolveLimits& limits);

struct Conflict {
  // kInfeasible where `rows` can't all hold, each of them needed; kOptimal
  // where every group of the rows can hold; kWorkLimit, kConflictLimit or
  // kBudget where the narrowing stopped first, `rows` those that can't all
  // hold so far.
  Outcome outcome = Outcome::kInfeasible;
  // Rows, in their order.
  std::vector<int32_t> rows;
  // Of each level of the parts that it narrowed by first (Parts), the parts
  // that it kept, ascending, and whether every solve of that level ended, so
  // that each kept part is needed with the others; as many levels as it
  // reached, fewer where the budget ran out.
  std::vector<std::vector<int32_t>> kept;
  std::vector<bool> needed;
  // The deterministic time, the most conflicts of a solve, and the solves.
  double work = 0.0;
  int64_t conflicts = 0;
  int solves = 0;
};

// What the rows are parts of, which a narrowing drops whole before it drops
// rows (decisions/routing.md, "An infeasible lowering reports a conflict:
// ..."): levels, coarsest first, as a drawing's frames and then its items,
// `counts[l]` the parts of level l, and of each level each row's parts in
// compressed sparse rows: row r of level l is of the parts
// `parts[starts[l * (num_rows + 1) + r]..starts[l * (num_rows + 1) + r + 1])`,
// each from 0 to `counts[l] - 1`. A row may be of several parts of a level, and
// one of none is never dropped at that level. No levels, the default, narrows
// by rows alone.
struct Parts {
  absl::Span<const int64_t> starts;
  absl::Span<const int32_t> parts;
  absl::Span<const int32_t> counts;

  int num_levels() const { return static_cast<int>(counts.size()); }
};

// Narrows infeasible `rows` to rows that can't all hold, each of them needed:
// first, of each level of `parts` in turn, a deletion filter over its parts
// that the rows kept so far are of, which drops a part's rows where the rest
// still can't hold, by plain solves of the rows, which ask for no core, its
// solves that stop counting as holding, so that it goes on past them, within
// 32 trials a level and half of `budget` for every level together, past which
// it keeps the parts not yet dropped, so that the other half is left for the
// rows; then, of the rows that the parts kept, of the groups of rows
// that share columns, the smallest that can't hold by itself, then the rows
// that CP-SAT's assumptions single out of it, then a deletion filter, which
// keeps what it can't drop in the order that it tries them, all within
// `budget` of deterministic time, each solve within `limits`. Every solve of
// the rows' narrowing enforces each row by a literal that the solve assumes,
// and a row with an enforcement literal (Rows) by both, so that it holds where
// it is assumed and its own literal holds; a group shares an enforcement
// column as it shares a term's. A budget that runs out stops the rows'
// narrowing at once, with the rows of the parts kept. Returns InvalidArgument
// and Internal as Minimize does, and InvalidArgument for a row without terms
// or an enforcement literal, or parts whose arrays disagree with the rows or
// each other.
absl::StatusOr<Conflict> Narrow(const Rows& rows, const Parts& parts,
                                double budget, const SolveLimits& limits);

// Narrow by rows alone, with no parts.
absl::StatusOr<Conflict> Narrow(const Rows& rows, double budget,
                                const SolveLimits& limits);

// The deterministic time and the conflicts that CP-SAT's parameters give a
// solve within `limits` with `spent` of `budget` gone, as Minimize, Solve and
// Narrow set them, read back from the parameters themselves; none where the
// budget is gone. A seam for the tests, which hold a call's limits to be what
// CP-SAT is given, a tool's above a build's too.
std::optional<SolveLimits> SolveParametersOf(double budget, double spent,
                                             const SolveLimits& limits);

// The `cp_model_probing_level` that CP-SAT's parameters set for `limits` and
// `parallel`, read back from the parameters themselves. A seam for the tests.
int32_t SolveProbingLevelOf(const SolveLimits& limits, bool parallel);

}  // namespace ledare::routing

#endif  // LEDARE_LAYOUT_ROUTING_LOWERING_CPSAT_H_
