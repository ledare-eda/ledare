// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

#include "ledare/layout/routing/lowering/solve/cpsat.h"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <deque>
#include <limits>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "absl/numeric/int128.h"
#include "absl/status/status.h"
#include "absl/status/statusor.h"
#include "absl/strings/str_cat.h"
#include "absl/types/span.h"
#include "ortools/sat/cp_model.pb.h"
#include "ortools/sat/cp_model_checker.h"
#include "ortools/sat/cp_model_solver.h"
#include "ortools/sat/sat_parameters.pb.h"

namespace ledare::routing {
namespace {

using ::operations_research::sat::CpModelProto;
using ::operations_research::sat::CpSolverResponse;
using ::operations_research::sat::CpSolverStatus;
using ::operations_research::sat::SatParameters;

// The most that a row's or an objective's terms may add up to at the box's
// corners, which keeps CP-SAT's sums of them within int64.
constexpr absl::int128 kMostActivity = absl::int128{1} << 62;

// The most binary ties that one solve breaks together (Solve): their
// weights, powers of two, stay within what CP-SAT's search and its linear
// relaxation take without loss.
constexpr size_t kTieRun = 24;

// The most trials that a narrowing makes of one level of its parts (Narrow),
// each a candidate set of parts, whose rows it finds by scanning every row
// kept and, where they are any, solves by building their model: work that
// CP-SAT's deterministic time doesn't count, so their number is bounded too,
// a candidate of no rows among them. A deletion filter over a few frames ends
// well within it; one over many items stops at it, its level's parts kept.
constexpr int kPartTrials = 32;

// A row of a model: the original rows' and the levels' held optima alike.
struct Row {
  absl::Span<const int32_t> columns;
  absl::Span<const int64_t> coefficients;
  int64_t lower;
  int64_t upper;
};

// A row's bound less `shift`, the fixed columns' part of its activity: a
// sentinel stays one, and a bound beyond what the row's other terms can add up
// to within the box, kMostActivity, is held there, below it for a lower bound
// that nothing reaches, as no bound, and above it for one that nothing meets.
int64_t Shifted(int64_t bound, absl::int128 shift, bool lower) {
  if (bound == (lower ? kNoLower : kNoUpper)) return bound;
  const absl::int128 shifted = absl::int128{bound} - shift;
  if (lower) {
    if (shifted < -kMostActivity) return kNoLower;
    if (shifted > kMostActivity) return static_cast<int64_t>(kMostActivity + 1);
  } else {
    if (shifted > kMostActivity) return kNoUpper;
    if (shifted < -kMostActivity) {
      return static_cast<int64_t>(-kMostActivity - 1);
    }
  }
  return static_cast<int64_t>(shifted);
}

int64_t ColumnLower(const Rows& rows, int column) {
  const int64_t lower = rows.column_lower[column];
  return lower == kNoLower ? -kBox : lower;
}

int64_t ColumnUpper(const Rows& rows, int column) {
  const int64_t upper = rows.column_upper[column];
  return upper == kNoUpper ? kBox : upper;
}

absl::int128 Magnitude(int64_t value) {
  return value < 0 ? -absl::int128{value} : absl::int128{value};
}

// Whether the terms could add up to more than kMostActivity in magnitude
// within the columns' bounds. Returns as soon as the running sum exceeds
// kMostActivity so extreme inputs can't overflow int128 (each product fits in
// 2^126, and kMostActivity + 2^126 < 2^127).
bool ExceedsMostActivity(absl::Span<const int32_t> columns,
                         absl::Span<const int64_t> coefficients,
                         const Rows& rows) {
  absl::int128 most = 0;
  for (size_t i = 0; i < columns.size(); ++i) {
    const absl::int128 reach =
        std::max(Magnitude(ColumnUpper(rows, columns[i])),
                 Magnitude(ColumnLower(rows, columns[i])));
    most += reach * Magnitude(coefficients[i]);
    if (most > kMostActivity) return true;
  }
  return false;
}

absl::Status CheckColumns(absl::Span<const int32_t> columns, int num_columns) {
  for (const int32_t column : columns) {
    if (column < 0 || column >= num_columns) {
      return absl::InvalidArgumentError(
          absl::StrCat("a term has no column ", column));
    }
  }
  return absl::OkStatus();
}

absl::Status CheckStarts(absl::Span<const int64_t> starts, size_t terms) {
  if (starts.empty() || starts.front() != 0 ||
      starts.back() != static_cast<int64_t>(terms)) {
    return absl::InvalidArgumentError("the starts don't cover the terms");
  }
  for (size_t i = 1; i < starts.size(); ++i) {
    if (starts[i] < starts[i - 1]) {
      return absl::InvalidArgumentError("the starts decrease");
    }
  }
  return absl::OkStatus();
}

// Refuses parts whose arrays disagree with `num_rows` rows or each other: each
// level's starts a run of `num_rows + 1` offsets that don't decrease, the
// first level's from 0, each next level's from where the last one's ended, and
// the last one's to the end of the parts; each part of a level one of its
// `counts`.
absl::Status CheckParts(const Parts& parts, int num_rows) {
  const size_t block = static_cast<size_t>(num_rows) + 1;
  if (parts.starts.size() != block * parts.counts.size()) {
    return absl::InvalidArgumentError(
        "the parts' starts aren't a run of the rows' for each level");
  }
  int64_t at = 0;
  for (int level = 0; level < parts.num_levels(); ++level) {
    if (parts.counts[level] < 0) {
      return absl::InvalidArgumentError(
          absl::StrCat("level ", level, " has fewer than no parts"));
    }
    const absl::Span<const int64_t> starts =
        parts.starts.subspan(level * block, block);
    if (starts.front() != at) {
      return absl::InvalidArgumentError(absl::StrCat(
          "level ", level, "'s parts don't start where the last level's end"));
    }
    for (size_t i = 1; i < starts.size(); ++i) {
      if (starts[i] < starts[i - 1] ||
          starts[i] > static_cast<int64_t>(parts.parts.size())) {
        return absl::InvalidArgumentError(
            absl::StrCat("level ", level, "'s starts don't cover its parts"));
      }
    }
    for (int64_t i = starts.front(); i < starts.back(); ++i) {
      if (parts.parts[i] < 0 || parts.parts[i] >= parts.counts[level]) {
        return absl::InvalidArgumentError(
            absl::StrCat("level ", level, " has no part ", parts.parts[i]));
      }
    }
    at = starts.back();
  }
  if (at != static_cast<int64_t>(parts.parts.size())) {
    return absl::InvalidArgumentError("the starts don't cover the parts");
  }
  return absl::OkStatus();
}

// Refuses limits that bound no solve: a deterministic time that isn't positive
// and finite, which CP-SAT would refuse as a parameter or read as no limit,
// conflicts that aren't positive, or a worker count that isn't positive.
absl::Status CheckLimits(const SolveLimits& limits) {
  if (!(limits.work > 0) || !std::isfinite(limits.work)) {
    return absl::InvalidArgumentError(absl::StrCat(
        "the work limit ", limits.work, " isn't positive and finite"));
  }
  if (limits.conflicts <= 0) {
    return absl::InvalidArgumentError(absl::StrCat(
        "the conflict limit ", limits.conflicts, " isn't positive"));
  }
  if (limits.workers <= 0) {
    return absl::InvalidArgumentError(
        absl::StrCat("the worker count ", limits.workers, " isn't positive"));
  }
  return absl::OkStatus();
}

// The rows as Row, after checking that the arrays agree and that the box can't
// overflow a row.
absl::StatusOr<std::vector<Row>> RowsOf(const Rows& rows) {
  if (rows.starts.size() != rows.lower.size() + 1 ||
      rows.upper.size() != rows.lower.size()) {
    return absl::InvalidArgumentError(
        "the rows' starts and bounds have different numbers of rows");
  }
  if (rows.columns.size() != rows.coefficients.size()) {
    return absl::InvalidArgumentError(
        "the rows' columns and coefficients have different numbers of terms");
  }
  if (rows.column_upper.size() != rows.column_lower.size()) {
    return absl::InvalidArgumentError(
        "the columns' lower and upper bounds have different lengths");
  }
  if (absl::Status status = CheckStarts(rows.starts, rows.columns.size());
      !status.ok()) {
    return status;
  }
  if (absl::Status status = CheckColumns(rows.columns, rows.num_columns());
      !status.ok()) {
    return status;
  }
  std::vector<Row> out;
  out.reserve(rows.num_rows());
  for (int r = 0; r < rows.num_rows(); ++r) {
    const int64_t begin = rows.starts[r];
    const int64_t size = rows.starts[r + 1] - begin;
    Row row{rows.columns.subspan(begin, size),
            rows.coefficients.subspan(begin, size), rows.lower[r],
            rows.upper[r]};
    if (ExceedsMostActivity(row.columns, row.coefficients, rows)) {
      return absl::InvalidArgumentError(absl::StrCat(
          "row ", r, "'s terms could overflow at the box's corners"));
    }
    out.push_back(row);
  }
  return out;
}

absl::int128 Value(absl::Span<const int32_t> columns,
                   absl::Span<const int64_t> coefficients,
                   absl::Span<const int64_t> point) {
  absl::int128 value = 0;
  for (size_t i = 0; i < columns.size(); ++i) {
    value += absl::int128{coefficients[i]} * point[columns[i]];
  }
  return value;
}

// The first row that `point`, one value per column, breaks, in exact integers;
// -1 where it meets every row.
int Broken(absl::Span<const Row> rows, absl::Span<const int64_t> point) {
  for (size_t r = 0; r < rows.size(); ++r) {
    const absl::int128 value =
        Value(rows[r].columns, rows[r].coefficients, point);
    if (value < rows[r].lower || value > rows[r].upper) {
      return static_cast<int>(r);
    }
  }
  return -1;
}

// The model of `rows` over the columns that `fixed` leaves open (every column,
// where it is null), those that it fixes at their values in `point`: a row that
// they leave without terms is left out, and where its constant breaks its
// bounds, as a row without terms of the first solve can, the model can't hold
// (`infeasible`). With `only_used`, only the columns that the rows use are
// variables; else every open one is. Each row of `guarded` is
// enforced by a literal that the model assumes. `variable_of` gets each
// column's variable, or -1.
struct Built {
  CpModelProto model;
  bool infeasible = false;
  std::vector<int32_t> variable_of;
  // The literal of each row, -1 for a row left out, where guarded.
  std::vector<int32_t> literals;
};

Built Build(absl::Span<const Row> rows, const Rows& bounds,
            const std::vector<bool>* fixed, absl::Span<const int64_t> point,
            bool only_used, bool guarded) {
  Built built;
  built.variable_of.assign(bounds.num_columns(), -1);
  auto variable = [&](int32_t column) {
    if (built.variable_of[column] < 0) {
      built.variable_of[column] = built.model.variables_size();
      auto* proto = built.model.add_variables();
      proto->add_domain(ColumnLower(bounds, column));
      proto->add_domain(ColumnUpper(bounds, column));
    }
    return built.variable_of[column];
  };
  auto is_fixed = [&](int32_t column) {
    return fixed != nullptr && (*fixed)[column];
  };
  if (!only_used) {
    for (int column = 0; column < bounds.num_columns(); ++column) {
      if (!is_fixed(column)) variable(column);
    }
  }
  for (const Row& row : rows) {
    absl::int128 shift = 0;
    bool open = false;
    for (size_t i = 0; i < row.columns.size(); ++i) {
      if (is_fixed(row.columns[i])) {
        shift += absl::int128{row.coefficients[i]} * point[row.columns[i]];
      } else if (row.coefficients[i] != 0) {
        open = true;
      }
    }
    if (!open) {
      if (shift < row.lower || shift > row.upper) built.infeasible = true;
      if (guarded) built.literals.push_back(-1);
      continue;
    }
    auto* constraint = built.model.add_constraints();
    if (guarded) {
      const int32_t literal = built.model.variables_size();
      auto* proto = built.model.add_variables();
      proto->add_domain(0);
      proto->add_domain(1);
      constraint->add_enforcement_literal(literal);
      built.model.add_assumptions(literal);
      built.literals.push_back(literal);
    }
    auto* linear = constraint->mutable_linear();
    for (size_t i = 0; i < row.columns.size(); ++i) {
      if (is_fixed(row.columns[i]) || row.coefficients[i] == 0) continue;
      linear->add_vars(variable(row.columns[i]));
      linear->add_coeffs(row.coefficients[i]);
    }
    linear->add_domain(Shifted(row.lower, shift, /*lower=*/true));
    linear->add_domain(Shifted(row.upper, shift, /*lower=*/false));
  }
  return built;
}

// Every solve's parameters: one worker unless `parallel` enables `limit`'s
// workers (Solve's lead objectives and binary tie runs with open binaries), a
// fixed seed, presolve, the linear relaxation with cuts, and the work limits.
// Presolve keeps every feasible solution, which leaves out its dual reductions,
// whose rounds ran to their cap of 1,000 on first solves, narrowing free
// columns' domains from the box a step at a time: 0.21 s, where the solve
// without them takes 0.02 s (third_party/ortools/README.md). On one worker,
// `use_objective_lb_search` stays on: without it, linear scan
// (`MinimizeIntegerVariableWithLinearScanAndLazyEncoding`) can step down a
// wide ±2^31 box domain one unit per feasible solution with zero conflicts and
// negligible deterministic time (hanging >1,000 s on `order_row_track_far`).
// On several workers, `use_objective_lb_search` is left off on the base
// parameters and `objective_lb_search_max_lp` is prepended via
// `extra_subsolvers`, so worker 0 still guards against linear-scan
// box-stepping while the remaining workers (`default_lp`, `core`, `no_lp`,
// `max_lp`) avoid level-0 objective shaving that stalls freed-order big-M
// solves. The permutations and absl's random engine are set off explicitly:
// CP-SAT turns them on where they are unset and it finds itself in a unit test
// (TEST_TMPDIR, which Bazel sets for every test), which would take a test's
// solves down other paths than the layout actions'. SIGINT is left to the
// process, so that a timeout that stops it does.
SatParameters Parameters(const SolveLimits& limit, bool parallel) {
  SatParameters parameters;
  parameters.set_catch_sigint_signal(false);
  parameters.set_max_number_of_conflicts(limit.conflicts);
  parameters.set_num_workers(parallel ? limit.workers : 1);
  parameters.set_random_seed(1);
  parameters.set_permute_variable_randomly(false);
  parameters.set_permute_presolve_constraint_order(false);
  parameters.set_use_absl_random(false);
  parameters.set_cp_model_presolve(true);
  parameters.set_keep_all_feasible_solutions_in_presolve(true);
  parameters.set_linearization_level(2);
  if (parallel && limit.workers > 1) {
    // Keep one portfolio worker on objective-LB search to prevent linear-scan
    // box-stepping on wide ±2^31 domains, while leaving the other workers
    // (default_lp, core, no_lp, max_lp) free of level-0 objective shaving,
    // which stalls freed-order big-M solves.
    parameters.add_extra_subsolvers("objective_lb_search_max_lp");
  } else {
    parameters.set_use_objective_lb_search(true);
  }
  // An optimum is one that CP-SAT's bound proves exactly: no gap is allowed.
  parameters.set_absolute_gap_limit(0);
  parameters.set_relative_gap_limit(0);
  parameters.set_max_deterministic_time(limit.work);
  parameters.set_log_search_progress(false);
  return parameters;
}

// What a solve that `limits` bound may take, of `budget` with `spent` of it
// gone: their deterministic time, or what is left of the budget where that is
// less, their conflicts and their workers; none where the budget is gone.
std::optional<SolveLimits> Limit(double budget, double spent,
                                 const SolveLimits& limits) {
  const double left = budget - spent;
  if (left <= 0) return std::nullopt;
  return SolveLimits{.work = std::min(limits.work, left),
                     .conflicts = limits.conflicts,
                     .workers = limits.workers};
}

// What stopped a solve that `limit`, of `limits` (Limit), bounded, with its
// elapsed deterministic time `work`: `kConflictLimit` where it stopped short
// of `limit.work` (so deterministic time did not expire and a search hit
// `max_number_of_conflicts`); otherwise `kBudget` where remaining budget
// bounded `limit.work` below `limits.work`, else `kWorkLimit`. This compares
// `work` against `limit.work` rather than raw `num_conflicts` against
// `limits.conflicts`: OR-Tools applies `max_number_of_conflicts` per internal
// search while reporting worker 0's cumulative conflicts across searches, so
// cumulative conflicts can exceed the cap before deterministic time expires
// (and in a multi-worker portfolio another worker can hit the cap while worker
// 0 stays below it).
Outcome Stopped(const SolveLimits& limit, const SolveLimits& limits,
                double work) {
  if (work < limit.work) return Outcome::kConflictLimit;
  return limit.work < limits.work ? Outcome::kBudget : Outcome::kWorkLimit;
}

// A solve of `built` within `limit`: its point over every column, the fixed
// ones from `point`, where it found one.
struct Result {
  CpSolverStatus status = CpSolverStatus::UNKNOWN;
  std::vector<int64_t> point;
  // The integer lower bound of the model's objective, without the fixed
  // columns' part.
  int64_t bound = 0;
  double work = 0.0;
  int64_t conflicts = 0;
  std::vector<int32_t> core;
};

absl::StatusOr<Result> Run(const Built& built, absl::Span<const int64_t> point,
                           int num_columns, const SolveLimits& limit,
                           bool parallel) {
  if (const std::string invalid =
          operations_research::sat::ValidateCpModel(built.model);
      !invalid.empty()) {
    return absl::InternalError(absl::StrCat("an invalid model: ", invalid));
  }
  const CpSolverResponse response =
      operations_research::sat::SolveWithParameters(
          built.model, Parameters(limit, parallel));
  Result result;
  result.status = response.status();
  result.work = response.deterministic_time();
  result.conflicts = response.num_conflicts();
  result.bound = response.inner_objective_lower_bound();
  switch (response.status()) {
    case CpSolverStatus::OPTIMAL:
    case CpSolverStatus::FEASIBLE:
      result.point.assign(point.begin(), point.end());
      result.point.resize(num_columns, 0);
      for (int column = 0; column < num_columns; ++column) {
        if (built.variable_of[column] >= 0) {
          result.point[column] = response.solution(built.variable_of[column]);
        }
      }
      break;
    case CpSolverStatus::INFEASIBLE:
      result.core.assign(
          response.sufficient_assumptions_for_infeasibility().begin(),
          response.sufficient_assumptions_for_infeasibility().end());
      break;
    case CpSolverStatus::UNKNOWN:
      break;
    default:
      return absl::InternalError(
          absl::StrCat("CP-SAT refused the model: ", response.solution_info()));
  }
  return result;
}

// A minimization of `objective` over `rows`, the columns that `fixed` fixes at
// `point`'s values, from `point` where `hinted`, within `limit` of `limits`
// (Limit).
struct Minimized {
  Outcome outcome = Outcome::kWorkLimit;
  int64_t objective = 0;
  std::vector<int64_t> point;
  double work = 0.0;
  int64_t conflicts = 0;
};

absl::StatusOr<Minimized> MinimizeRows(
    absl::Span<const Row> rows, const Rows& bounds, const Objective& objective,
    const std::vector<bool>* fixed, absl::Span<const int64_t> point,
    bool hinted, const SolveLimits& limit, const SolveLimits& limits,
    bool parallel) {
  Built built = Build(rows, bounds, fixed, point, /*only_used=*/false,
                      /*guarded=*/false);
  auto* proto = built.model.mutable_objective();
  absl::int128 constant = 0;
  for (size_t i = 0; i < objective.columns.size(); ++i) {
    const int32_t column = objective.columns[i];
    if (built.variable_of[column] < 0) {
      constant += absl::int128{objective.costs[i]} * point[column];
      continue;
    }
    proto->add_vars(built.variable_of[column]);
    proto->add_coeffs(objective.costs[i]);
  }
  if (hinted) {
    for (int column = 0; column < bounds.num_columns(); ++column) {
      if (built.variable_of[column] < 0) continue;
      built.model.mutable_solution_hint()->add_vars(built.variable_of[column]);
      built.model.mutable_solution_hint()->add_values(point[column]);
    }
  }
  Minimized minimized;
  if (built.infeasible) {
    minimized.outcome = Outcome::kInfeasible;
    return minimized;
  }
  bool use_workers = false;
  if (parallel && limit.workers > 1 && proto->vars_size() > 0) {
    for (int column = 0; column < bounds.num_columns(); ++column) {
      if (built.variable_of[column] >= 0 && bounds.column_lower[column] == 0 &&
          bounds.column_upper[column] == 1) {
        use_workers = true;
        break;
      }
    }
  }
  absl::StatusOr<Result> result =
      Run(built, point, bounds.num_columns(), limit, use_workers);
  if (!result.ok()) return result.status();
  minimized.work = result->work;
  minimized.conflicts = result->conflicts;
  switch (result->status) {
    case CpSolverStatus::OPTIMAL:
      break;
    case CpSolverStatus::INFEASIBLE:
      minimized.outcome = Outcome::kInfeasible;
      return minimized;
    default:
      minimized.outcome = Stopped(limit, limits, result->work);
      return minimized;
  }
  if (const int broken = Broken(rows, result->point); broken >= 0) {
    return absl::InternalError(
        absl::StrCat("CP-SAT's optimum breaks row ", broken));
  }
  const absl::int128 value =
      Value(objective.columns, objective.costs, result->point);
  if (proto->vars_size() > 0) {
    const absl::int128 bound = absl::int128{result->bound} + constant;
    if (value != bound) {
      return absl::InternalError(absl::StrCat(
          "CP-SAT called ", static_cast<int64_t>(value),
          " optimal with the bound ", static_cast<int64_t>(bound)));
    }
  }
  minimized.outcome = Outcome::kOptimal;
  minimized.objective = static_cast<int64_t>(value);
  minimized.point = std::move(result->point);
  return minimized;
}

// Which columns the rows and the ties broken so far settle, for the ties
// (IntegerMetric.solve): exact 128-bit integer domain propagation over every
// row (original rows, locked lead optima, reflections, and big-M rows once
// their binaries fix) and the columns that others determine. Bounds start at
// each column's own bounds (or the box [-kBox, kBox]) and only tighten as
// ties are fixed; a column whose bounds meet is fixed at that unique value,
// and a tie already at its proven lower bound needs no solve. Both term visits
// and column-adjacency scans are charged against a deterministic propagation
// step budget proportional to rows + nonzeros, keeping propagation work
// O(rows + nonzeros) across the solve even on high-degree columns, wide rows,
// or creeping nearly-parallel bounds; if the budget runs out, propagation stops
// (leaving bounds looser, never unsound) while fixed columns and determined
// groups continue to be tracked and remaining open ties fall back to CP-SAT.
class Settled {
 public:
  Settled(absl::Span<const Row> rows, const Rows& bounds, const Levels& levels,
          absl::Span<const int64_t> point)
      : lower_(bounds.num_columns()),
        upper_(bounds.num_columns()),
        fixed_(bounds.num_columns(), false),
        rows_of_(bounds.num_columns()),
        by_(bounds.num_columns()) {
    const int num_columns = bounds.num_columns();
    for (int column = 0; column < num_columns; ++column) {
      lower_[column] = ColumnLower(bounds, column);
      upper_[column] = ColumnUpper(bounds, column);
    }
    rows_.reserve(rows.size());
    uint64_t total_terms = 0;
    for (const Row& row : rows) {
      if (row.lower == kNoLower && row.upper == kNoUpper) continue;
      // Combine duplicate columns in 128 bits and drop zeroed terms: a column
      // fixed at 0 lets a row's raw coefficients exceed 64 bits (RowsOf).
      std::vector<Term> terms;
      terms.reserve(row.columns.size());
      for (size_t i = 0; i < row.columns.size(); ++i) {
        terms.push_back({row.columns[i], row.coefficients[i]});
      }
      std::sort(terms.begin(), terms.end(), [](const Term& a, const Term& b) {
        return a.column < b.column;
      });
      size_t out = 0;
      for (size_t i = 0; i < terms.size(); ++i) {
        if (out > 0 && terms[out - 1].column == terms[i].column) {
          terms[out - 1].coefficient += terms[i].coefficient;
        } else {
          terms[out++] = terms[i];
        }
      }
      terms.resize(out);
      std::erase_if(terms, [](const Term& t) { return t.coefficient == 0; });
      if (terms.empty()) continue;
      const int row_index = static_cast<int>(rows_.size());
      for (const Term& term : terms) {
        rows_of_[term.column].push_back(row_index);
      }
      total_terms += static_cast<uint64_t>(terms.size());
      rows_.push_back(CanonicalRow{std::move(terms), row.lower, row.upper});
    }
    const uint64_t units =
        static_cast<uint64_t>(rows_.size()) + total_terms + 1;
    const uint64_t max_units =
        std::numeric_limits<uint64_t>::max() / kPropagationStepsPerUnit;
    step_limit_ = units >= max_units ? std::numeric_limits<uint64_t>::max()
                                     : units * kPropagationStepsPerUnit;
    in_queue_.assign(rows_.size(), false);
    for (size_t g = 0; g + 1 < levels.before_starts.size(); ++g) {
      std::vector<int32_t> before(
          levels.before.begin() + levels.before_starts[g],
          levels.before.begin() + levels.before_starts[g + 1]);
      std::sort(before.begin(), before.end());
      before.erase(std::unique(before.begin(), before.end()), before.end());
      for (const int32_t column : before) {
        by_[column].push_back(static_cast<int>(g));
      }
      determined_.emplace_back(
          levels.after.begin() + levels.after_starts[g],
          levels.after.begin() + levels.after_starts[g + 1]);
      unfixed_.push_back(static_cast<int>(before.size()));
    }
    std::vector<int32_t> initial_fixed;
    for (int column = 0; column < num_columns; ++column) {
      if (lower_[column] == upper_[column]) initial_fixed.push_back(column);
    }
    for (size_t g = 0; g < determined_.size(); ++g) {
      if (unfixed_[g] == 0) {
        for (const int32_t column : determined_[g]) {
          initial_fixed.push_back(column);
        }
      }
    }
    MarkFixed(initial_fixed, point);
    for (size_t r = 0; r < rows_.size(); ++r) Enqueue(static_cast<int>(r));
    Propagate(point);
  }

  bool Fixes(int32_t column) const { return fixed_[column]; }

  int64_t Lower(int32_t column) const { return lower_[column]; }

  const std::vector<bool>& fixed() const { return fixed_; }

  // Fixes every column in `columns` at its value in `point`, closes any groups
  // that they determine, and propagates the tighter bounds across all rows.
  void Fix(absl::Span<const int32_t> columns, absl::Span<const int64_t> point) {
    MarkFixed(columns, point);
    Propagate(point);
  }

 private:
  // Global propagation step budget per (row + nonzero): bounds total term
  // visits and adjacency scans across the entire solve at O(rows + nonzeros).
  // Real blocks stay well below this (folded_cascode ~164x, double_tail ~315x).
  static constexpr uint64_t kPropagationStepsPerUnit = 1024;

  struct Term {
    int32_t column;
    absl::int128 coefficient;
  };

  struct CanonicalRow {
    std::vector<Term> terms;
    int64_t lower;
    int64_t upper;
  };

  // Exact ceil(num / den) for den > 0.
  static absl::int128 CeilDiv(absl::int128 num, absl::int128 den) {
    if (num >= 0) return (num + den - 1) / den;
    return -((-num) / den);
  }

  // Exact floor(num / den) for den > 0.
  static absl::int128 FloorDiv(absl::int128 num, absl::int128 den) {
    if (num >= 0) return num / den;
    return -(((-num) + den - 1) / den);
  }

  void Enqueue(int row_index) {
    if (steps_ < step_limit_ && !in_queue_[row_index]) {
      in_queue_[row_index] = true;
      queue_.push_back(row_index);
    }
  }

  void EnqueueColumnRows(int32_t column) {
    for (const int row_index : rows_of_[column]) {
      if (steps_ >= step_limit_) return;
      ++steps_;
      Enqueue(row_index);
    }
  }

  void MarkFixed(absl::Span<const int32_t> columns,
                 absl::Span<const int64_t> point) {
    std::vector<int32_t> pending(columns.begin(), columns.end());
    while (!pending.empty()) {
      const int32_t column = pending.back();
      pending.pop_back();
      if (fixed_[column]) continue;
      fixed_[column] = true;
      lower_[column] = point[column];
      upper_[column] = point[column];
      EnqueueColumnRows(column);
      for (const int g : by_[column]) {
        if (--unfixed_[g] == 0) {
          for (const int32_t other : determined_[g]) {
            if (!fixed_[other]) pending.push_back(other);
          }
        }
      }
    }
  }

  void Propagate(absl::Span<const int64_t> point) {
    std::vector<int32_t> newly_fixed;
    while (!queue_.empty()) {
      if (steps_ >= step_limit_) {
        queue_.clear();
        break;
      }
      const int row_index = queue_.front();
      queue_.pop_front();
      in_queue_[row_index] = false;
      const CanonicalRow& row = rows_[row_index];
      const uint64_t passes =
          1 + (row.lower != kNoLower ? 1 : 0) + (row.upper != kNoUpper ? 1 : 0);
      steps_ += 1 + passes * static_cast<uint64_t>(row.terms.size());

      absl::int128 max_act = 0;
      absl::int128 min_act = 0;
      for (const Term& term : row.terms) {
        const int32_t c = term.column;
        const absl::int128 a = term.coefficient;
        if (a > 0) {
          max_act += a * absl::int128{upper_[c]};
          min_act += a * absl::int128{lower_[c]};
        } else {
          max_act += a * absl::int128{lower_[c]};
          min_act += a * absl::int128{upper_[c]};
        }
      }

      newly_fixed.clear();
      auto record_tightened = [&](int32_t c) {
        if (lower_[c] == upper_[c]) {
          newly_fixed.push_back(c);
        } else {
          EnqueueColumnRows(c);
        }
      };

      // sum(a_i * x_i) >= row.lower
      if (row.lower != kNoLower) {
        const absl::int128 lo_bound = row.lower;
        for (const Term& term : row.terms) {
          const int32_t c = term.column;
          if (lower_[c] == upper_[c]) continue;
          const absl::int128 a = term.coefficient;
          if (a > 0) {
            const absl::int128 rem =
                lo_bound - (max_act - a * absl::int128{upper_[c]});
            const absl::int128 next = CeilDiv(rem, a);
            if (next > lower_[c]) {
              const int64_t clamped =
                  static_cast<int64_t>(std::min<absl::int128>(next, upper_[c]));
              min_act += a * (absl::int128{clamped} - absl::int128{lower_[c]});
              lower_[c] = clamped;
              record_tightened(c);
            }
          } else {
            const absl::int128 pos_a = -a;
            const absl::int128 rem =
                (max_act - a * absl::int128{lower_[c]}) - lo_bound;
            const absl::int128 next = FloorDiv(rem, pos_a);
            if (next < upper_[c]) {
              const int64_t clamped =
                  static_cast<int64_t>(std::max<absl::int128>(next, lower_[c]));
              min_act += a * (absl::int128{clamped} - absl::int128{upper_[c]});
              upper_[c] = clamped;
              record_tightened(c);
            }
          }
        }
      }

      // sum(a_i * x_i) <= row.upper
      if (row.upper != kNoUpper) {
        const absl::int128 hi_bound = row.upper;
        for (const Term& term : row.terms) {
          const int32_t c = term.column;
          if (lower_[c] == upper_[c]) continue;
          const absl::int128 a = term.coefficient;
          if (a > 0) {
            const absl::int128 rem =
                hi_bound - (min_act - a * absl::int128{lower_[c]});
            const absl::int128 next = FloorDiv(rem, a);
            if (next < upper_[c]) {
              upper_[c] =
                  static_cast<int64_t>(std::max<absl::int128>(next, lower_[c]));
              record_tightened(c);
            }
          } else {
            const absl::int128 pos_a = -a;
            const absl::int128 rem =
                (min_act - a * absl::int128{upper_[c]}) - hi_bound;
            const absl::int128 next = CeilDiv(rem, pos_a);
            if (next > lower_[c]) {
              lower_[c] =
                  static_cast<int64_t>(std::min<absl::int128>(next, upper_[c]));
              record_tightened(c);
            }
          }
        }
      }

      if (!newly_fixed.empty()) MarkFixed(newly_fixed, point);
    }
  }

  std::vector<CanonicalRow> rows_;
  std::vector<int64_t> lower_;
  std::vector<int64_t> upper_;
  std::vector<bool> fixed_;
  std::vector<std::vector<int>> rows_of_;
  // The groups that others determine, those whose determining columns each
  // column is among, and how many of a group's aren't fixed yet.
  std::vector<std::vector<int32_t>> determined_;
  std::vector<std::vector<int>> by_;
  std::vector<int> unfixed_;
  std::deque<int> queue_;
  std::vector<bool> in_queue_;
  uint64_t steps_ = 0;
  uint64_t step_limit_ = 0;
};

}  // namespace

std::optional<SolveLimits> SolveParametersOf(double budget, double spent,
                                             const SolveLimits& limits) {
  const std::optional<SolveLimits> limit = Limit(budget, spent, limits);
  if (!limit.has_value()) return std::nullopt;
  const SatParameters parameters = Parameters(*limit, /*parallel=*/true);
  return SolveLimits{.work = parameters.max_deterministic_time(),
                     .conflicts = parameters.max_number_of_conflicts(),
                     .workers = parameters.num_workers()};
}

absl::StatusOr<Solution> Minimize(const Rows& rows, const Objective& objective,
                                  absl::Span<const int64_t> hint, double budget,
                                  const SolveLimits& limits) {
  if (absl::Status status = CheckLimits(limits); !status.ok()) return status;
  absl::StatusOr<std::vector<Row>> all = RowsOf(rows);
  if (!all.ok()) return all.status();
  if (objective.columns.size() != objective.costs.size()) {
    return absl::InvalidArgumentError(
        "the objective's columns and costs have different lengths");
  }
  if (absl::Status status = CheckColumns(objective.columns, rows.num_columns());
      !status.ok()) {
    return status;
  }
  if (!hint.empty() && hint.size() != static_cast<size_t>(rows.num_columns())) {
    return absl::InvalidArgumentError("the hint has no value for each column");
  }
  if (ExceedsMostActivity(objective.columns, objective.costs, rows)) {
    return absl::InvalidArgumentError(
        "the objective could overflow at the box's corners");
  }
  Solution solution;
  const std::optional<SolveLimits> limit = Limit(budget, 0.0, limits);
  if (!limit.has_value()) {
    solution.outcome = Outcome::kBudget;
    return solution;
  }
  std::vector<int64_t> start(hint.begin(), hint.end());
  start.resize(rows.num_columns(), 0);
  absl::StatusOr<Minimized> minimized = MinimizeRows(
      *all, rows, objective, /*fixed=*/nullptr, start,
      /*hinted=*/!hint.empty(), *limit, limits, /*parallel=*/false);
  if (!minimized.ok()) return minimized.status();
  solution.outcome = minimized->outcome;
  solution.objective = minimized->objective;
  solution.point = std::move(minimized->point);
  solution.work = minimized->work;
  solution.conflicts = minimized->conflicts;
  return solution;
}

absl::StatusOr<Solved> Solve(const Rows& rows, const Levels& levels,
                             double budget, const SolveLimits& limits) {
  if (absl::Status status = CheckLimits(limits); !status.ok()) return status;
  absl::StatusOr<std::vector<Row>> all = RowsOf(rows);
  if (!all.ok()) return all.status();
  if (levels.lead_columns.size() != levels.lead_costs.size()) {
    return absl::InvalidArgumentError(
        "the objectives' columns and costs have different lengths");
  }
  if (absl::Status status =
          CheckStarts(levels.lead_starts, levels.lead_columns.size());
      !status.ok()) {
    return status;
  }
  if (levels.before_starts.size() != levels.after_starts.size()) {
    return absl::InvalidArgumentError(
        "the determined groups' columns have different numbers of groups");
  }
  if (!levels.before_starts.empty()) {
    if (absl::Status status =
            CheckStarts(levels.before_starts, levels.before.size());
        !status.ok()) {
      return status;
    }
    if (absl::Status status =
            CheckStarts(levels.after_starts, levels.after.size());
        !status.ok()) {
      return status;
    }
  }
  for (const auto columns :
       {levels.lead_columns, levels.ties, levels.before, levels.after}) {
    if (absl::Status status = CheckColumns(columns, rows.num_columns());
        !status.ok()) {
      return status;
    }
  }
  const int num_leads = static_cast<int>(levels.lead_starts.size()) - 1;
  if (num_leads < 1) {
    return absl::InvalidArgumentError("the solve has no objective");
  }
  std::vector<Objective> leads;
  for (int k = 0; k < num_leads; ++k) {
    const int64_t begin = levels.lead_starts[k];
    const int64_t size = levels.lead_starts[k + 1] - begin;
    leads.push_back({levels.lead_columns.subspan(begin, size),
                     levels.lead_costs.subspan(begin, size)});
    if (ExceedsMostActivity(leads.back().columns, leads.back().costs, rows)) {
      return absl::InvalidArgumentError(absl::StrCat(
          "objective ", k, " could overflow at the box's corners"));
    }
  }
  Solved solved;
  std::vector<Row> held = *all;
  std::vector<int64_t> point(rows.num_columns(), 0);
  // Runs a level, from `point` where it isn't the first, and keeps its point;
  // false where it stopped the solve.
  auto level = [&](int index, const Objective& objective,
                   const std::vector<bool>* fixed,
                   bool parallel) -> absl::StatusOr<bool> {
    solved.level = index;
    const std::optional<SolveLimits> limit = Limit(budget, solved.work, limits);
    if (!limit.has_value()) {
      solved.outcome = Outcome::kBudget;
      return false;
    }
    const bool hinted = index > 0;
    absl::StatusOr<Minimized> minimized = MinimizeRows(
        held, rows, objective, fixed, point, hinted, *limit, limits, parallel);
    if (!minimized.ok()) {
      return absl::Status(
          minimized.status().code(),
          absl::StrCat("level ", index, ": ", minimized.status().message()));
    }
    ++solved.solves;
    solved.work += minimized->work;
    solved.conflicts = std::max(solved.conflicts, minimized->conflicts);
    if (minimized->outcome != Outcome::kOptimal) {
      solved.outcome = minimized->outcome;
      return false;
    }
    if (hinted && minimized->objective >
                      Value(objective.columns, objective.costs, point)) {
      return absl::InternalError(absl::StrCat(
          "CP-SAT's optimum of level ", index,
          " is worse than the point that it started from, which meets every "
          "row"));
    }
    point = std::move(minimized->point);
    return true;
  };
  for (int k = 0; k < num_leads; ++k) {
    absl::StatusOr<bool> went =
        level(k, leads[k], /*fixed=*/nullptr, /*parallel=*/true);
    if (!went.ok()) return went.status();
    if (!*went) return solved;
    const int64_t optimum =
        static_cast<int64_t>(Value(leads[k].columns, leads[k].costs, point));
    solved.optima.push_back(optimum);
    held.push_back({leads[k].columns, leads[k].costs, optimum, optimum});
  }
  if (!levels.ties.empty()) {
    Settled settled(held, rows, levels, point);
    // Whether a tie needs a solve of its own: a column that nothing settles,
    // whose current value is strictly above its proven integer lower bound.
    auto open = [&](int32_t column) {
      return !settled.Fixes(column) && settled.Lower(column) < point[column];
    };
    auto binary = [&](int32_t column) {
      return rows.column_lower[column] == 0 && rows.column_upper[column] == 1;
    };
    const std::vector<int64_t> one = {1};
    for (size_t i = 0; i < levels.ties.size();) {
      // A run of binary ties, as many as kTieRun, minimized in one solve, each
      // weighted by twice the weights of those after it in the run, which their
      // own solves in turn, each holding those before, would leave as it does:
      // whichever of two points of 0s and 1s is the less at the run's first
      // column where they differ is the less by these weights.
      size_t end = i;
      while (end < levels.ties.size() && end - i < kTieRun &&
             binary(levels.ties[end])) {
        ++end;
      }
      const bool binary_run = end > i;
      if (!binary_run) end = i + 1;
      const absl::Span<const int32_t> columns = levels.ties.subspan(i, end - i);
      if (std::any_of(columns.begin(), columns.end(), open)) {
        std::vector<int64_t> weights;
        for (size_t k = 0; k < columns.size(); ++k) {
          weights.push_back(int64_t{1} << (columns.size() - 1 - k));
        }
        absl::StatusOr<bool> went =
            level(num_leads + static_cast<int>(i),
                  {columns, columns.size() == 1 ? absl::MakeConstSpan(one)
                                                : absl::MakeConstSpan(weights)},
                  &settled.fixed(), /*parallel=*/binary_run);
        if (!went.ok()) return went.status();
        if (!*went) return solved;
      }
      settled.Fix(columns, point);
      i = end;
    }
  }
  if (const int broken = Broken(held, point); broken >= 0) {
    return absl::InternalError(
        absl::StrCat("CP-SAT's point breaks row ", broken));
  }
  solved.level = num_leads + static_cast<int>(levels.ties.size());
  // A result of the solve, a tie or a column of an objective, without bounds
  // of its own and beyond half the box: nothing anchors it, as no coordinate
  // of a layout comes near the box. Other columns are no result: where they
  // stand is CP-SAT's choice, at the box's edge where nothing holds them.
  solved.outcome = Outcome::kOptimal;
  for (const auto columns : {levels.ties, levels.lead_columns}) {
    for (const int32_t column : columns) {
      const bool own = rows.column_lower[column] != kNoLower &&
                       rows.column_upper[column] != kNoUpper;
      if (!own && (point[column] > kBox / 2 || point[column] < -kBox / 2)) {
        solved.outcome = Outcome::kUnanchored;
      }
    }
  }
  solved.point = std::move(point);
  return solved;
}

absl::StatusOr<Conflict> Narrow(const Rows& rows, double budget,
                                const SolveLimits& limits) {
  return Narrow(rows, Parts{}, budget, limits);
}

absl::StatusOr<Conflict> Narrow(const Rows& rows, const Parts& parts,
                                double budget, const SolveLimits& limits) {
  if (absl::Status status = CheckLimits(limits); !status.ok()) return status;
  absl::StatusOr<std::vector<Row>> all = RowsOf(rows);
  if (!all.ok()) return all.status();
  if (absl::Status status = CheckParts(parts, rows.num_rows()); !status.ok()) {
    return status;
  }
  Conflict conflict;
  enum class Holds { kYes, kNo, kStopped };
  // Whether `chosen` rows can hold, by a solve that assumes a literal that
  // enforces each, the narrowing's own form, in which its first solve finds a
  // core, so that each of its solves takes the same path; or, not `guarded`,
  // a plain solve of the rows, which presolve may reduce whole, as a trial of
  // parts asks no core. Where given, `core` gets those of them that CP-SAT's
  // assumptions single out.
  auto holds = [&](absl::Span<const int32_t> chosen, std::vector<int32_t>* core,
                   bool guarded = true,
                   double within = -1.0) -> absl::StatusOr<Holds> {
    const std::optional<SolveLimits> limit =
        Limit(within < 0 ? budget : within, conflict.work, limits);
    if (!limit.has_value()) {
      conflict.outcome = Outcome::kBudget;
      return Holds::kStopped;
    }
    std::vector<Row> subset;
    subset.reserve(chosen.size());
    for (const int32_t r : chosen) subset.push_back((*all)[r]);
    const Built built = Build(subset, rows, /*fixed=*/nullptr, /*point=*/{},
                              /*only_used=*/true, guarded);
    absl::StatusOr<Result> result =
        Run(built, {}, rows.num_columns(), *limit, /*parallel=*/false);
    if (!result.ok()) return result.status();
    ++conflict.solves;
    conflict.work += result->work;
    conflict.conflicts = std::max(conflict.conflicts, result->conflicts);
    switch (result->status) {
      case CpSolverStatus::OPTIMAL:
      case CpSolverStatus::FEASIBLE:
        if (const int broken = Broken(subset, result->point); broken >= 0) {
          return absl::InternalError(
              absl::StrCat("CP-SAT's point breaks row ", chosen[broken]));
        }
        return Holds::kYes;
      case CpSolverStatus::INFEASIBLE:
        if (core != nullptr) {
          std::vector<bool> in_core(built.model.variables_size(), false);
          for (const int32_t literal : result->core) in_core[literal] = true;
          core->clear();
          for (size_t i = 0; i < chosen.size(); ++i) {
            const int32_t literal = built.literals[i];
            if (literal >= 0 && in_core[literal]) core->push_back(chosen[i]);
          }
        }
        return Holds::kNo;
      default:
        conflict.outcome = Stopped(*limit, limits, result->work);
        return Holds::kStopped;
    }
  };
  for (int r = 0; r < rows.num_rows(); ++r) {
    if ((*all)[r].columns.empty()) {
      return absl::InvalidArgumentError(
          absl::StrCat("row ", r, " has no terms"));
    }
  }
  // The rows that the parts keep, all of them before any level drops some,
  // which can't all hold: the solver called them so, and each level drops a
  // part's rows only where what is left still can't hold.
  std::vector<int32_t> base(rows.num_rows());
  for (int r = 0; r < rows.num_rows(); ++r) base[r] = r;
  const size_t block = static_cast<size_t>(rows.num_rows()) + 1;
  // What the parts' trials may spend in all, half of the budget, so that the
  // other half is left for the rows' narrowing, however many of them stop.
  const double allowance = budget / 2;
  bool spent = false;
  for (int level = 0; level < parts.num_levels() && !spent; ++level) {
    const absl::Span<const int64_t> starts =
        parts.starts.subspan(level * block, block);
    const auto of = [&](int32_t r) {
      return parts.parts.subspan(starts[r], starts[r + 1] - starts[r]);
    };
    // The rows of `base` whose parts of this level are all among `kept`, a
    // row of none of them among them.
    std::vector<char> in(parts.counts[level], 0);
    const auto rows_of = [&](absl::Span<const int32_t> kept) {
      std::fill(in.begin(), in.end(), 0);
      for (const int32_t p : kept) in[p] = 1;
      std::vector<int32_t> found;
      for (const int32_t r : base) {
        const absl::Span<const int32_t> its = of(r);
        if (std::all_of(its.begin(), its.end(),
                        [&](int32_t p) { return in[p] != 0; })) {
          found.push_back(r);
        }
      }
      return found;
    };
    // The parts that the rows kept so far are of, ascending.
    std::vector<int32_t> current;
    for (const int32_t r : base) {
      for (const int32_t p : of(r)) current.push_back(p);
    }
    std::sort(current.begin(), current.end());
    current.erase(std::unique(current.begin(), current.end()), current.end());
    // A deletion filter over the parts, as over the rows below, but that a
    // solve stopped by its limits counts as holding, the part kept, and goes
    // on, as each trial is a part's rows whole and the next may end; within
    // kPartTrials trials and what is left of the allowance, past either of
    // which the level ends with the parts not yet dropped, and past the
    // allowance every level after it too.
    bool clean = true;
    int needed = 0;
    int trials = 0;
    int chunk = static_cast<int>(current.size());
    while (needed < static_cast<int>(current.size())) {
      if (trials == kPartTrials ||
          !Limit(allowance, conflict.work, limits).has_value()) {
        spent = trials < kPartTrials;
        clean = false;
        break;
      }
      chunk = std::min(chunk, static_cast<int>(current.size()) - needed);
      std::vector<int32_t> trial(current.begin(), current.begin() + needed);
      trial.insert(trial.end(), current.begin() + needed + chunk,
                   current.end());
      // Every candidate counts, before its rows are scanned, as the scan is
      // the work that the bound is for: one of no rows, which needs no
      // solve, too (Sol's re-review of #301).
      ++trials;
      const std::vector<int32_t> trial_rows = rows_of(trial);
      Holds verdict = Holds::kYes;
      if (!trial_rows.empty()) {
        absl::StatusOr<Holds> found =
            holds(trial_rows, nullptr, /*guarded=*/false, allowance);
        if (!found.ok()) return found.status();
        verdict = *found;
      }
      if (verdict == Holds::kStopped) {
        // Stopped by its own limits, or by the allowance's end, which the
        // next turn of the loop meets: the narrowing goes on either way, as
        // the budget's other half is left.
        conflict.outcome = Outcome::kInfeasible;
        clean = false;
      }
      if (verdict == Holds::kNo) {
        current = std::move(trial);
      } else if (chunk > 1) {
        chunk = (chunk + 1) / 2;
      } else {
        ++needed;
        chunk = static_cast<int>(current.size()) - needed;
      }
    }
    base = rows_of(current);
    conflict.kept.push_back(std::move(current));
    conflict.needed.push_back(clean);
  }
  // The groups of the rows that the parts keep that share columns, each in
  // the rows' order, the smallest first, and of those as large, the first to
  // begin.
  std::vector<int32_t> parent(rows.num_columns());
  for (int column = 0; column < rows.num_columns(); ++column) {
    parent[column] = column;
  }
  auto find = [&](int32_t column) {
    while (parent[column] != column) {
      parent[column] = parent[parent[column]];
      column = parent[column];
    }
    return column;
  };
  for (const int32_t r : base) {
    const Row& row = (*all)[r];
    for (size_t i = 1; i < row.columns.size(); ++i) {
      parent[find(row.columns[i])] = find(row.columns[0]);
    }
  }
  std::vector<std::vector<int32_t>> groups;
  absl::flat_hash_map<int32_t, int> group_of;
  for (const int32_t r : base) {
    const int32_t root = find((*all)[r].columns[0]);
    const auto [it, added] =
        group_of.emplace(root, static_cast<int>(groups.size()));
    if (added) groups.emplace_back();
    groups[it->second].push_back(r);
  }
  std::stable_sort(
      groups.begin(), groups.end(),
      [](const auto& a, const auto& b) { return a.size() < b.size(); });
  std::vector<int32_t> current;
  bool found = false;
  for (const std::vector<int32_t>& group : groups) {
    std::vector<int32_t> core;
    absl::StatusOr<Holds> verdict = holds(group, &core);
    if (!verdict.ok()) return verdict.status();
    if (*verdict == Holds::kStopped) {
      conflict.rows = std::move(base);
      return conflict;
    }
    if (*verdict == Holds::kNo) {
      current = std::move(core);
      found = true;
      break;
    }
  }
  if (!found) {
    conflict.outcome = Outcome::kOptimal;
    return conflict;
  }
  // A deletion filter: drop a chunk of the rows not yet needed, keep the drop
  // where the rest still can't hold, and halve the chunk where they can, down
  // to one row, which is then needed. Rows found needed stay needed as others
  // are dropped.
  int needed = 0;
  int chunk = static_cast<int>(current.size());
  while (needed < static_cast<int>(current.size())) {
    chunk = std::min(chunk, static_cast<int>(current.size()) - needed);
    std::vector<int32_t> trial(current.begin(), current.begin() + needed);
    trial.insert(trial.end(), current.begin() + needed + chunk, current.end());
    absl::StatusOr<Holds> verdict = holds(trial, nullptr);
    if (!verdict.ok()) return verdict.status();
    if (*verdict == Holds::kStopped) break;
    if (*verdict == Holds::kNo) {
      current = std::move(trial);
    } else if (chunk > 1) {
      chunk = (chunk + 1) / 2;
    } else {
      ++needed;
      chunk = static_cast<int>(current.size()) - needed;
    }
  }
  conflict.rows = std::move(current);
  return conflict;
}

}  // namespace ledare::routing
