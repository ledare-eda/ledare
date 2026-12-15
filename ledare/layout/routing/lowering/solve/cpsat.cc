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

#include "absl/container/flat_hash_map.h"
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

// A row of a model: the original rows' and the levels' held optima alike;
// with its enforcement literal (Rows), the column whose value enforces it, -1
// where it always holds, and whether 0 enforces it rather than 1.
struct Row {
  absl::Span<const int32_t> columns;
  absl::Span<const int64_t> coefficients;
  int64_t lower;
  int64_t upper;
  int32_t enforcement = -1;
  bool negated = false;
};

// The value of an enforcement column at which its row holds: 1, or 0 where
// its literal is negated. Its other value, of [0, 1], is its literal's false.
int64_t Enforcing(bool negated) { return negated ? 0 : 1; }

// Whether `row`'s literal enforces it at `point`, one value per column: always
// without one.
bool Enforced(const Row& row, absl::Span<const int64_t> point) {
  return row.enforcement < 0 ||
         point[row.enforcement] == Enforcing(row.negated);
}

// CP-SAT's negation of `literal`, a reference to a Boolean variable.
int32_t Not(int32_t literal) { return -literal - 1; }

// CP-SAT's literal of `variable`, a Boolean variable, true where its value
// enforces a row: the variable, or its negation where `negated`.
int32_t LiteralOf(int32_t variable, bool negated) {
  return negated ? Not(variable) : variable;
}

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

absl::uint128 AbsU128(absl::int128 value) {
  if (value >= 0) return static_cast<absl::uint128>(value);
  return -static_cast<absl::uint128>(value);
}

// Exact ceil(num / den) for den > 0.
absl::int128 CeilDiv(absl::int128 num, absl::int128 den) {
  if (num >= 0) return (num + den - 1) / den;
  return -((-num) / den);
}

// Exact floor(num / den) for den > 0.
absl::int128 FloorDiv(absl::int128 num, absl::int128 den) {
  if (num >= 0) return num / den;
  return -(((-num) + den - 1) / den);
}

// Guards signed 128-bit multiplication and accumulation well below 2^127.
constexpr absl::uint128 kSafeInt128Limit = absl::uint128{1} << 124;

bool MulExceedsSafe128(absl::int128 a, absl::int128 b) {
  const absl::uint128 ua = AbsU128(a);
  if (ua == 0) return false;
  return AbsU128(b) > kSafeInt128Limit / ua;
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

// Refuses enforcement literals (Rows) that disagree with the rows: arrays of
// another length than the rows', where either isn't empty; a negation that
// isn't 0 or 1, or of no literal; a column that isn't one of the rows', or
// whose own bounds don't lie within [0, 1].
absl::Status CheckEnforcement(const Rows& rows) {
  if (rows.enforcement_column.empty() && rows.enforcement_negated.empty()) {
    return absl::OkStatus();
  }
  if (rows.enforcement_column.size() != rows.lower.size() ||
      rows.enforcement_negated.size() != rows.lower.size()) {
    return absl::InvalidArgumentError(
        "the rows' enforcement literals aren't one for each row");
  }
  for (int r = 0; r < rows.num_rows(); ++r) {
    const int32_t column = rows.enforcement_column[r];
    const int32_t negated = rows.enforcement_negated[r];
    if (negated != 0 && negated != 1) {
      return absl::InvalidArgumentError(
          absl::StrCat("row ", r, "'s enforcement literal is negated by ",
                       negated, ", neither 0 nor 1"));
    }
    if (column == -1) {
      if (negated != 0) {
        return absl::InvalidArgumentError(
            absl::StrCat("row ", r, " negates no enforcement literal"));
      }
      continue;
    }
    if (column < 0 || column >= rows.num_columns()) {
      return absl::InvalidArgumentError(
          absl::StrCat("row ", r, " is enforced by no column ", column));
    }
    if (rows.column_lower[column] < 0 || rows.column_upper[column] > 1) {
      return absl::InvalidArgumentError(
          absl::StrCat("row ", r, " is enforced by column ", column,
                       ", whose bounds don't lie within [0, 1]"));
    }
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
  if (absl::Status status = CheckEnforcement(rows); !status.ok()) {
    return status;
  }
  const bool enforced = !rows.enforcement_column.empty();
  std::vector<Row> out;
  out.reserve(rows.num_rows());
  for (int r = 0; r < rows.num_rows(); ++r) {
    const int64_t begin = rows.starts[r];
    const int64_t size = rows.starts[r + 1] - begin;
    Row row{rows.columns.subspan(begin, size),
            rows.coefficients.subspan(begin, size), rows.lower[r],
            rows.upper[r]};
    if (enforced) {
      row.enforcement = rows.enforcement_column[r];
      row.negated = rows.enforcement_negated[r] != 0;
    }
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
// -1 where it meets every row. A row that its literal doesn't enforce at
// `point` holds there.
int Broken(absl::Span<const Row> rows, absl::Span<const int64_t> point) {
  for (size_t r = 0; r < rows.size(); ++r) {
    if (!Enforced(rows[r], point)) continue;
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
// column's variable, or -1. A row with an enforcement literal (Rows) is left
// out where `fixed` fixes its column at its literal's false, and is a plain
// row where at its enforcing value; else its constraint is enforced by its
// literal too, and where its terms are its constant alone, it is left out
// where that meets its bounds, and is else the clause that its literal (and,
// where guarded, its assumption) isn't true: its literal false, never the
// model infeasible.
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
  // A literal that the model assumes, which enforces a guarded row.
  auto assumed = [&]() {
    const int32_t literal = built.model.variables_size();
    auto* proto = built.model.add_variables();
    proto->add_domain(0);
    proto->add_domain(1);
    built.model.add_assumptions(literal);
    built.literals.push_back(literal);
    return literal;
  };
  for (const Row& row : rows) {
    // The literal that enforces the row where its column is open, a
    // reference that is negative where negated; none where the row holds as
    // a plain one.
    std::optional<int32_t> enforcer;
    if (row.enforcement >= 0) {
      if (is_fixed(row.enforcement)) {
        if (point[row.enforcement] != Enforcing(row.negated)) {
          if (guarded) built.literals.push_back(-1);
          continue;
        }
      } else {
        const int64_t lo = ColumnLower(bounds, row.enforcement);
        const int64_t hi = ColumnUpper(bounds, row.enforcement);
        if (lo == hi) {
          if (lo != Enforcing(row.negated)) {
            if (guarded) built.literals.push_back(-1);
            continue;
          }
        } else {
          enforcer = LiteralOf(variable(row.enforcement), row.negated);
        }
      }
    }
    absl::int128 shift = 0;
    bool open = false;
    for (size_t i = 0; i < row.columns.size(); ++i) {
      if (is_fixed(row.columns[i])) {
        shift += absl::int128{row.coefficients[i]} * point[row.columns[i]];
      } else if (row.coefficients[i] != 0) {
        open = true;
      }
    }
    const bool impossible =
        open ? row.lower > row.upper : (shift < row.lower || shift > row.upper);
    if (enforcer.has_value() && impossible) {
      // No point meets its bounds, or its constant breaks them, wherever its
      // literal holds: the clause that its literal, and its assumption where
      // guarded, isn't true.
      auto* clause = built.model.add_constraints()->mutable_bool_or();
      clause->add_literals(Not(*enforcer));
      if (guarded) clause->add_literals(Not(assumed()));
      continue;
    }
    if (!open || impossible) {
      if (impossible) {
        if (guarded) {
          built.model.add_constraints()->mutable_bool_or()->add_literals(
              Not(assumed()));
        } else {
          built.infeasible = true;
        }
      } else if (guarded) {
        built.literals.push_back(-1);
      }
      continue;
    }
    auto* constraint = built.model.add_constraints();
    if (enforcer.has_value()) constraint->add_enforcement_literal(*enforcer);
    if (guarded) constraint->add_enforcement_literal(assumed());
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
// fixed seed, presolve without dual reductions or probing, the linear
// relaxation with cuts, and the work limits. Presolve keeps every feasible
// solution, which leaves out its dual reductions, whose rounds ran to their cap
// of 1,000 on first solves, narrowing free columns' domains from the box a step
// at a time: 0.21 s, where the solve without them takes 0.02 s
// (third_party/ortools/README.md). Presolve probing (`cp_model_probing_level`)
// is set to 0: with dual reductions already disabled, probing spends
// substantial deterministic work on the lowering's big-M and difference models
// without improving optima or conflict cores (-37.9% deterministic work across
// checked-in block layouts, -23.0% across corpus Narrow calls, and faster
// freed-order solves). On one worker, `use_objective_lb_search` stays on:
// without it, linear scan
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
  parameters.set_cp_model_probing_level(0);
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
  int solves = 0;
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

// Which columns the rows and the levels broken so far settle (Solve): exact
// 128-bit integer domain propagation over every row (original rows, locked lead
// optima, reflections, and big-M rows once their binaries fix) and, once Lead 0
// returns a verified feasible point, the groups that others determine. Bounds
// start at each column's own bounds (or the box [-kBox, kBox]) and only tighten
// as leads lock and ties fix; an empty domain or contradictory row marks the
// system infeasible before Lead 0, a column whose bounds meet is fixed at that
// unique value without reading any point, a hinted lead already at its proven
// lower bound skips CP-SAT, and a tie already at its proven lower bound needs
// no solve. Both term visits and column-adjacency scans are charged against a
// deterministic propagation step budget proportional to rows + nonzeros,
// keeping propagation work O(rows + nonzeros) across the solve even on
// high-degree columns, wide rows, or creeping nearly-parallel bounds; if the
// budget runs out, propagation stops cleanly (leaving bounds looser, never
// unsound or falsely infeasible) while fixed columns and determined groups
// continue to be tracked and remaining open levels fall back to CP-SAT. A row
// with an enforcement literal (Rows) propagates as a plain row once its column
// is fixed at its enforcing value, and not at all once at the other; while its
// column is open, it tightens no term, but where its terms can't meet its
// bounds with its column at its enforcing value, it fixes its column at the
// other, its literal false. Fixing or tightening the column queues the row
// again.
class Settled {
 public:
  Settled(absl::Span<const Row> rows, const Rows& bounds, const Levels& levels)
      : lower_(bounds.num_columns()),
        upper_(bounds.num_columns()),
        fixed_(bounds.num_columns(), false),
        rows_of_(bounds.num_columns()),
        by_(bounds.num_columns()) {
    const int num_columns = bounds.num_columns();
    for (int column = 0; column < num_columns; ++column) {
      lower_[column] = ColumnLower(bounds, column);
      upper_[column] = ColumnUpper(bounds, column);
      if (lower_[column] > upper_[column]) infeasible_ = true;
    }
    rows_.reserve(rows.size());
    in_queue_.reserve(rows.size());
    uint64_t total_terms = 0;
    for (const Row& row : rows) {
      AppendRow(row.columns, row.coefficients, row.lower, row.upper,
                row.enforcement, row.negated, /*expand_budget=*/false,
                &total_terms);
    }
    const uint64_t units =
        static_cast<uint64_t>(rows_.size()) + total_terms + 1;
    const uint64_t max_units =
        std::numeric_limits<uint64_t>::max() / kPropagationStepsPerUnit;
    step_limit_ = units >= max_units ? std::numeric_limits<uint64_t>::max()
                                     : units * kPropagationStepsPerUnit;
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
    if (infeasible_) return;
    std::vector<int32_t> initial_fixed;
    for (int column = 0; column < num_columns; ++column) {
      if (lower_[column] == upper_[column]) initial_fixed.push_back(column);
    }
    (void)MarkFixedFromBounds(initial_fixed, /*point=*/{});
    for (size_t r = 0; r < rows_.size(); ++r) Enqueue(static_cast<int>(r));
    (void)Propagate(/*point=*/{});
  }

  bool Infeasible() const { return infeasible_; }

  bool Fixes(int32_t column) const { return fixed_[column]; }

  int64_t Lower(int32_t column) const { return lower_[column]; }

  int64_t Upper(int32_t column) const { return upper_[column]; }

  int64_t Value(int32_t column) const { return lower_[column]; }

  // Exact 128-bit lower bound of `objective` over the current column bounds.
  absl::int128 ObjectiveLowerBound(const Objective& objective) const {
    std::vector<Term> terms;
    terms.reserve(objective.columns.size());
    for (size_t i = 0; i < objective.columns.size(); ++i) {
      if (objective.costs[i] != 0) {
        terms.push_back({objective.columns[i], objective.costs[i]});
      }
    }
    std::sort(terms.begin(), terms.end(),
              [](const Term& a, const Term& b) { return a.column < b.column; });
    size_t out = 0;
    for (size_t i = 0; i < terms.size(); ++i) {
      if (out > 0 && terms[out - 1].column == terms[i].column) {
        terms[out - 1].coefficient += terms[i].coefficient;
      } else {
        terms[out++] = terms[i];
      }
    }
    terms.resize(out);
    absl::int128 bound = 0;
    for (const Term& term : terms) {
      if (term.coefficient > 0) {
        bound += term.coefficient * absl::int128{lower_[term.column]};
      } else if (term.coefficient < 0) {
        bound += term.coefficient * absl::int128{upper_[term.column]};
      }
    }
    return bound;
  }

  // Enables determined groups once Lead 0 has returned a verified feasible
  // `point`, flushing every group whose determining columns are already fixed.
  absl::Status EnableDetermined(absl::Span<const int64_t> point) {
    determined_active_ = true;
    std::vector<int32_t> ready;
    for (size_t g = 0; g < determined_.size(); ++g) {
      if (unfixed_[g] == 0) {
        ready.insert(ready.end(), determined_[g].begin(), determined_[g].end());
      }
    }
    if (ready.empty()) return absl::OkStatus();
    return Fix(ready, point);
  }

  // Adds a locked row (e.g., a lead optimum), expands the step budget
  // proportionally to 1 + its canonical terms, and propagates.
  absl::Status AddRow(absl::Span<const int32_t> columns,
                      absl::Span<const int64_t> coefficients, int64_t lower,
                      int64_t upper, absl::Span<const int64_t> point) {
    if (infeasible_) return absl::OkStatus();
    if (AppendRow(columns, coefficients, lower, upper, /*enforcement=*/-1,
                  /*negated=*/false, /*expand_budget=*/true,
                  /*total_terms=*/nullptr)) {
      Enqueue(static_cast<int>(rows_.size()) - 1);
      return Propagate(point);
    }
    return absl::OkStatus();
  }

  // Fixes every column in `columns` at its value in `point`, closes any groups
  // that they determine, and propagates the tighter bounds across all rows.
  absl::Status Fix(absl::Span<const int32_t> columns,
                   absl::Span<const int64_t> point) {
    if (absl::Status status = MarkFixedAtPoint(columns, point); !status.ok()) {
      return status;
    }
    return Propagate(point);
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
    // Its enforcement literal (Row's): its column, -1 where it always holds.
    int32_t enforcement = -1;
    bool negated = false;
  };

  // Fixes `column` at its literal's false, the value other than Enforcing's,
  // where a row that it enforces can't hold; infeasible where its bounds
  // leave no such value.
  void Unenforce(int32_t column, bool negated) {
    const int64_t value = 1 - Enforcing(negated);
    if (value < lower_[column] || value > upper_[column]) {
      infeasible_ = true;
      return;
    }
    lower_[column] = value;
    upper_[column] = value;
  }

  // Whether `row`'s terms can meet its bounds within the current bounds with
  // its enforcement column, where among them, at its enforcing value, in
  // exact 128-bit arithmetic.
  bool CanHold(const CanonicalRow& row) const {
    absl::int128 max_act = 0;
    absl::int128 min_act = 0;
    for (const Term& term : row.terms) {
      const int32_t c = term.column;
      const absl::int128 a = term.coefficient;
      const absl::int128 lo =
          c == row.enforcement ? Enforcing(row.negated) : lower_[c];
      const absl::int128 hi =
          c == row.enforcement ? Enforcing(row.negated) : upper_[c];
      max_act += a > 0 ? a * hi : a * lo;
      min_act += a > 0 ? a * lo : a * hi;
    }
    return !((row.lower != kNoLower && max_act < absl::int128{row.lower}) ||
             (row.upper != kNoUpper && min_act > absl::int128{row.upper}));
  }

  bool AppendRow(absl::Span<const int32_t> columns,
                 absl::Span<const int64_t> coefficients, int64_t lower,
                 int64_t upper, int32_t enforcement, bool negated,
                 bool expand_budget, uint64_t* total_terms) {
    if (lower == kNoLower && upper == kNoUpper) return false;
    if (lower != kNoLower && upper != kNoUpper && lower > upper) {
      if (enforcement >= 0) {
        Unenforce(enforcement, negated);
      } else {
        infeasible_ = true;
      }
      return false;
    }
    // Combine duplicate columns in 128 bits and drop zeroed terms: a column
    // fixed at 0 lets a row's raw coefficients exceed 64 bits (RowsOf).
    std::vector<Term> terms;
    terms.reserve(columns.size());
    for (size_t i = 0; i < columns.size(); ++i) {
      terms.push_back({columns[i], coefficients[i]});
    }
    std::sort(terms.begin(), terms.end(),
              [](const Term& a, const Term& b) { return a.column < b.column; });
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
    if (terms.empty()) {
      if ((lower != kNoLower && 0 < lower) ||
          (upper != kNoUpper && 0 > upper)) {
        if (enforcement >= 0) {
          Unenforce(enforcement, negated);
        } else {
          infeasible_ = true;
        }
      }
      return false;
    }
    const int row_index = static_cast<int>(rows_.size());
    for (const Term& term : terms) {
      rows_of_[term.column].push_back(row_index);
    }
    // A row is queued again where its enforcement column is fixed or
    // tightened, as where a term's is.
    const bool apart =
        enforcement >= 0 &&
        std::none_of(terms.begin(), terms.end(),
                     [&](const Term& t) { return t.column == enforcement; });
    if (apart) rows_of_[enforcement].push_back(row_index);
    const uint64_t term_count =
        static_cast<uint64_t>(terms.size()) + (apart ? 1 : 0);
    if (expand_budget) {
      const uint64_t base = std::max(step_limit_, steps_);
      const uint64_t add_units = 1 + term_count;
      const uint64_t max_add = (std::numeric_limits<uint64_t>::max() - base) /
                               kPropagationStepsPerUnit;
      if (add_units >= max_add) {
        step_limit_ = std::numeric_limits<uint64_t>::max();
      } else {
        step_limit_ = base + add_units * kPropagationStepsPerUnit;
      }
    } else if (total_terms != nullptr) {
      *total_terms += term_count;
    }
    rows_.push_back(
        CanonicalRow{std::move(terms), lower, upper, enforcement, negated});
    in_queue_.push_back(false);
    return true;
  }

  void ClearQueue() {
    for (const int row_index : queue_) {
      in_queue_[row_index] = false;
    }
    queue_.clear();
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

  // Marks columns whose bounds met (`lower_[c] == upper_[c]`) as fixed without
  // overwriting their bounds from `point`. If determined groups are active,
  // cascades any newly ready groups at `point`.
  absl::Status MarkFixedFromBounds(absl::Span<const int32_t> columns,
                                   absl::Span<const int64_t> point) {
    std::vector<int32_t> determined_ready;
    for (const int32_t column : columns) {
      if (!point.empty() && point[column] != lower_[column]) {
        return absl::InternalError(
            absl::StrCat("column ", column, " fixed at ", lower_[column],
                         " disagrees with the feasible point ", point[column]));
      }
      if (fixed_[column]) continue;
      fixed_[column] = true;
      EnqueueColumnRows(column);
      for (const int g : by_[column]) {
        if (--unfixed_[g] == 0 && determined_active_) {
          determined_ready.insert(determined_ready.end(),
                                  determined_[g].begin(), determined_[g].end());
        }
      }
    }
    if (!determined_ready.empty()) {
      return MarkFixedAtPoint(determined_ready, point);
    }
    return absl::OkStatus();
  }

  // Fixes `columns` at their values in `point` (verifying each agrees with
  // `[lower_, upper_]`) and cascades any determined groups that become ready.
  absl::Status MarkFixedAtPoint(absl::Span<const int32_t> columns,
                                absl::Span<const int64_t> point) {
    std::vector<int32_t> pending(columns.begin(), columns.end());
    while (!pending.empty()) {
      const int32_t column = pending.back();
      pending.pop_back();
      if (point[column] < lower_[column] || point[column] > upper_[column]) {
        return absl::InternalError(
            absl::StrCat("feasible point ", point[column], " for column ",
                         column, " lies outside propagated bounds [",
                         lower_[column], ", ", upper_[column], "]"));
      }
      if (fixed_[column]) continue;
      fixed_[column] = true;
      lower_[column] = point[column];
      upper_[column] = point[column];
      EnqueueColumnRows(column);
      for (const int g : by_[column]) {
        if (--unfixed_[g] == 0 && determined_active_) {
          for (const int32_t other : determined_[g]) {
            pending.push_back(other);
          }
        }
      }
    }
    return absl::OkStatus();
  }

  absl::Status Propagate(absl::Span<const int64_t> point) {
    std::vector<int32_t> newly_fixed;
    while (!queue_.empty()) {
      if (infeasible_ || steps_ >= step_limit_) {
        ClearQueue();
        break;
      }
      const int row_index = queue_.front();
      queue_.pop_front();
      in_queue_[row_index] = false;
      const CanonicalRow& row = rows_[row_index];
      if (row.enforcement >= 0) {
        const int32_t e = row.enforcement;
        if (lower_[e] == upper_[e] && lower_[e] != Enforcing(row.negated)) {
          // Not enforced: it holds whatever its terms are.
          steps_ += 1;
          continue;
        }
        if (lower_[e] != upper_[e]) {
          // Open: it tightens no term, but where it can't hold with its
          // literal true, its literal is false.
          steps_ += 1 + static_cast<uint64_t>(row.terms.size());
          if (CanHold(row)) continue;
          Unenforce(e, row.negated);
          if (infeasible_) {
            ClearQueue();
            return absl::OkStatus();
          }
          if (absl::Status status =
                  MarkFixedFromBounds(absl::MakeConstSpan(&e, 1), point);
              !status.ok()) {
            ClearQueue();
            return status;
          }
          continue;
        }
        // Enforced: a plain row.
      }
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

      if ((row.lower != kNoLower && max_act < absl::int128{row.lower}) ||
          (row.upper != kNoUpper && min_act > absl::int128{row.upper})) {
        infeasible_ = true;
        ClearQueue();
        return absl::OkStatus();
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
            if (next > upper_[c]) {
              infeasible_ = true;
              ClearQueue();
              return absl::OkStatus();
            }
            if (next > lower_[c]) {
              const int64_t next64 = static_cast<int64_t>(next);
              min_act += a * (next - absl::int128{lower_[c]});
              lower_[c] = next64;
              record_tightened(c);
            }
          } else {
            const absl::int128 pos_a = -a;
            const absl::int128 rem =
                (max_act - a * absl::int128{lower_[c]}) - lo_bound;
            const absl::int128 next = FloorDiv(rem, pos_a);
            if (next < lower_[c]) {
              infeasible_ = true;
              ClearQueue();
              return absl::OkStatus();
            }
            if (next < upper_[c]) {
              const int64_t next64 = static_cast<int64_t>(next);
              min_act += a * (next - absl::int128{upper_[c]});
              upper_[c] = next64;
              record_tightened(c);
            }
          }
        }
      }

      if (row.upper != kNoUpper && min_act > absl::int128{row.upper}) {
        infeasible_ = true;
        ClearQueue();
        return absl::OkStatus();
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
            if (next < lower_[c]) {
              infeasible_ = true;
              ClearQueue();
              return absl::OkStatus();
            }
            if (next < upper_[c]) {
              upper_[c] = static_cast<int64_t>(next);
              record_tightened(c);
            }
          } else {
            const absl::int128 pos_a = -a;
            const absl::int128 rem =
                (min_act - a * absl::int128{upper_[c]}) - hi_bound;
            const absl::int128 next = CeilDiv(rem, pos_a);
            if (next > upper_[c]) {
              infeasible_ = true;
              ClearQueue();
              return absl::OkStatus();
            }
            if (next > lower_[c]) {
              lower_[c] = static_cast<int64_t>(next);
              record_tightened(c);
            }
          }
        }
      }

      if (!newly_fixed.empty()) {
        if (absl::Status status = MarkFixedFromBounds(newly_fixed, point);
            !status.ok()) {
          ClearQueue();
          return status;
        }
      }
    }
    return absl::OkStatus();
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
  bool infeasible_ = false;
  bool determined_active_ = false;
};

struct ExactTerm {
  int32_t col;
  absl::int128 coeff;

  bool operator==(const ExactTerm& other) const = default;

  template <typename H>
  friend H AbslHashValue(H h, const ExactTerm& term) {
    return H::combine(std::move(h), term.col, absl::Int128Low64(term.coeff),
                      absl::Int128High64(term.coeff));
  }
};

struct ExactRow {
  std::vector<ExactTerm> terms;
  bool has_lower = false;
  absl::int128 lower = 0;
  bool has_upper = false;
  absl::int128 upper = 0;
};

// A row whose enforcement literal the domains leave open (BuildForSolve): its
// exact terms and bounds, and its literal, the column whose value enforces it
// and whether 0 does rather than 1.
struct GuardedRow {
  ExactRow row;
  int32_t enforcement;
  bool negated;
};

// Sorts `terms` by column, combines duplicates in exact 128-bit arithmetic,
// and drops zeroed terms. Returns false if any combined coefficient exceeds
// kSafeInt128Limit.
bool CoalesceExactTerms(std::vector<ExactTerm>& terms) {
  std::sort(
      terms.begin(), terms.end(),
      [](const ExactTerm& a, const ExactTerm& b) { return a.col < b.col; });
  size_t out = 0;
  for (size_t i = 0; i < terms.size(); ++i) {
    if (out > 0 && terms[out - 1].col == terms[i].col) {
      terms[out - 1].coeff += terms[i].coeff;
      if (AbsU128(terms[out - 1].coeff) > kSafeInt128Limit) return false;
    } else {
      terms[out++] = terms[i];
    }
  }
  terms.resize(out);
  std::erase_if(terms, [](const ExactTerm& t) { return t.coeff == 0; });
  return true;
}

// Exact per-side activity ceiling accepted by OR-Tools `ValidateCpModel`
// (`LinearOverflowChecker` in `cp_model_checker.cc`: `kint64max / 2 == 2^62 -
// 1`).
constexpr int64_t kMaxValidatorActivity =
    std::numeric_limits<int64_t>::max() / 2;

// Matches OR-Tools `LinearOverflowChecker` in exact 128-bit arithmetic: each
// coefficient must fit in `[-int64_max, int64_max]` (rejecting `INT64_MIN`),
// and the separate negative and positive corner activity sums must stay within
// `[-kMaxValidatorActivity, kMaxValidatorActivity]`.
bool ExceedsValidatorActivity(absl::Span<const ExactTerm> terms,
                              absl::Span<const int64_t> dom_lo,
                              absl::Span<const int64_t> dom_hi) {
  constexpr absl::int128 kMax = kMaxValidatorActivity;
  constexpr absl::uint128 kMaxCoeff =
      static_cast<absl::uint128>(std::numeric_limits<int64_t>::max());
  absl::int128 sum_min = 0;
  absl::int128 sum_max = 0;
  for (const ExactTerm& term : terms) {
    if (AbsU128(term.coeff) > kMaxCoeff) return true;
    const int64_t lo = dom_lo[term.col];
    const int64_t hi = dom_hi[term.col];
    if (MulExceedsSafe128(term.coeff, lo) ||
        MulExceedsSafe128(term.coeff, hi)) {
      return true;
    }
    const absl::int128 prod1 = term.coeff * absl::int128{lo};
    const absl::int128 prod2 = term.coeff * absl::int128{hi};
    sum_min += std::min<absl::int128>(0, std::min(prod1, prod2));
    sum_max += std::max<absl::int128>(0, std::max(prod1, prod2));
    if (sum_min < -kMax || sum_max > kMax) return true;
  }
  return false;
}

// Tightens `[dom_lo[col], dom_hi[col]]` from `coeff * x_col in [lo, hi]`.
// Returns false if the tightened domain is empty (infeasible).
bool TightenDomain1Term(int32_t col, absl::int128 coeff, bool has_lo,
                        absl::int128 lo, bool has_hi, absl::int128 hi,
                        std::vector<int64_t>& dom_lo,
                        std::vector<int64_t>& dom_hi) {
  if (coeff < 0) {
    coeff = -coeff;
    const bool old_has_lo = has_lo;
    const absl::int128 old_lo = lo;
    has_lo = has_hi;
    lo = has_hi ? -hi : 0;
    has_hi = old_has_lo;
    hi = old_has_lo ? -old_lo : 0;
  }
  if (has_lo) {
    const absl::int128 next = CeilDiv(lo, coeff);
    if (next > dom_hi[col]) return false;
    if (next > dom_lo[col]) dom_lo[col] = static_cast<int64_t>(next);
  }
  if (has_hi) {
    const absl::int128 next = FloorDiv(hi, coeff);
    if (next < dom_lo[col]) return false;
    if (next < dom_hi[col]) dom_hi[col] = static_cast<int64_t>(next);
  }
  return dom_lo[col] <= dom_hi[col];
}

// Canonicalizes a multi-term row so its first coefficient is positive and
// deduplicates identical term vectors in deterministic first-seen order by
// intersecting `[lower, upper]` in exact 128-bit arithmetic. Returns false on
// an empty bound intersection (infeasible).
bool NormalizeAndInsertRow(
    ExactRow&& row, std::vector<ExactRow>& out,
    absl::flat_hash_map<std::vector<ExactTerm>, size_t>& index_of) {
  if (!row.has_lower && !row.has_upper) return true;
  if (row.has_lower && row.has_upper && row.lower > row.upper) return false;
  if (row.terms[0].coeff < 0) {
    for (ExactTerm& term : row.terms) term.coeff = -term.coeff;
    const bool old_has_lo = row.has_lower;
    const absl::int128 old_lo = row.lower;
    row.has_lower = row.has_upper;
    row.lower = row.has_upper ? -row.upper : 0;
    row.has_upper = old_has_lo;
    row.upper = old_has_lo ? -old_lo : 0;
  }
  const auto [it, inserted] = index_of.emplace(row.terms, out.size());
  if (inserted) {
    out.push_back(std::move(row));
    return true;
  }
  ExactRow& existing = out[it->second];
  if (row.has_lower && (!existing.has_lower || row.lower > existing.lower)) {
    existing.has_lower = true;
    existing.lower = row.lower;
  }
  if (row.has_upper && (!existing.has_upper || row.upper < existing.upper)) {
    existing.has_upper = true;
    existing.upper = row.upper;
  }
  return !existing.has_lower || !existing.has_upper ||
         existing.lower <= existing.upper;
}

// Exact simplified model built for `Solve`: tight `Settled` bounds,
// canonicalized/deduplicated rows, optional exact 128-bit 2-variable unit
// affine elimination (`x_c = sign_of[c] * x_{root_of[c]} + offset_of[c]`), and
// algebraically redundant row/bound pruning.
struct SolveBuilt {
  CpModelProto model;
  bool infeasible = false;
  bool overflow = false;
  // An enforcement literal whose column the elimination substituted by a root
  // that no literal is (LiteralAt): the build without elimination keeps it.
  bool unsupported_literal = false;
  bool all_singleton_fixed = false;
  bool has_open_binary = false;
  std::vector<int32_t> variable_of;
  std::vector<int32_t> root_of;
  std::vector<int8_t> sign_of;
  std::vector<absl::int128> offset_of;
  std::vector<int64_t> dom_lo;
  std::vector<int64_t> dom_hi;
  absl::int128 obj_constant = 0;
};

// What an enforcement literal is over a build's domains and its elimination
// (LiteralAt).
enum class LiteralState { kTrue, kFalse, kOpen, kUnsupported };

struct MappedLiteral {
  LiteralState state;
  // Where open: the root whose value enforces the row, a column of domain
  // [0, 1], and whether 0 does rather than 1.
  int32_t column = -1;
  bool negated = false;
};

// The literal of `column`, which enforces a row at its value Enforcing(
// `negated`), as the elimination substitutes it, `sign * root + offset`:
// true or false where its root is fixed; open where its root's domain is
// [0, 1], its column then the root or `1 - root`, the root's literal or its
// negation; unsupported where its root is another column, as an elimination
// by an equality of a Boolean column and a wider one can leave it, which a
// build without elimination never does, its columns their own roots.
MappedLiteral LiteralAt(const SolveBuilt& built, int32_t column, bool negated) {
  const int32_t root = built.root_of[column];
  const absl::int128 sign = built.sign_of[column];
  const absl::int128 offset = built.offset_of[column];
  if (built.dom_lo[root] == built.dom_hi[root]) {
    const absl::int128 value = sign * built.dom_lo[root] + offset;
    return {value == Enforcing(negated) ? LiteralState::kTrue
                                        : LiteralState::kFalse};
  }
  if (built.dom_lo[root] == 0 && built.dom_hi[root] == 1) {
    if (sign == 1 && offset == 0) return {LiteralState::kOpen, root, negated};
    if (sign == -1 && offset == 1) return {LiteralState::kOpen, root, !negated};
  }
  return {LiteralState::kUnsupported};
}

// Fixes `column`, an open literal's root of domain [0, 1], at its literal's
// false, where a row that it enforces can't hold; false where its domain
// leaves no such value.
bool Unenforce(SolveBuilt& built, int32_t column, bool negated) {
  const int64_t value = 1 - Enforcing(negated);
  if (value < built.dom_lo[column] || value > built.dom_hi[column]) {
    return false;
  }
  built.dom_lo[column] = value;
  built.dom_hi[column] = value;
  return true;
}

// Whether a row's constant alone, its terms none, meets its bounds.
bool ConstantHolds(const ExactRow& row) {
  return !((row.has_lower && 0 < row.lower) ||
           (row.has_upper && 0 > row.upper));
}

// `row` over `built`'s roots (BuildForSolve's Stage 3) in `out`: each term's
// column by its root, at its value where the root is fixed, the constants moved
// into its bounds, in exact 128-bit arithmetic; false where a product or a sum
// could pass kSafeInt128Limit.
bool Substituted(const SolveBuilt& built, const ExactRow& row, ExactRow& out) {
  absl::int128 shift = 0;
  out.terms.clear();
  out.terms.reserve(row.terms.size());
  for (const ExactTerm& term : row.terms) {
    const int32_t r = built.root_of[term.col];
    const absl::int128 a = term.coeff;
    if (built.dom_lo[r] == built.dom_hi[r]) {
      const absl::int128 val = absl::int128{built.sign_of[term.col]} *
                                   absl::int128{built.dom_lo[r]} +
                               built.offset_of[term.col];
      if (MulExceedsSafe128(a, val)) return false;
      shift += a * val;
      if (AbsU128(shift) > kSafeInt128Limit) return false;
    } else {
      if (built.offset_of[term.col] != 0) {
        if (MulExceedsSafe128(a, built.offset_of[term.col])) return false;
        shift += a * built.offset_of[term.col];
        if (AbsU128(shift) > kSafeInt128Limit) return false;
      }
      out.terms.push_back({r, a * absl::int128{built.sign_of[term.col]}});
    }
  }
  if (!CoalesceExactTerms(out.terms)) return false;
  out.has_lower = row.has_lower;
  out.lower = row.has_lower ? row.lower - shift : 0;
  out.has_upper = row.has_upper;
  out.upper = row.has_upper ? row.upper - shift : 0;
  return !((row.has_lower && AbsU128(out.lower) > kSafeInt128Limit) ||
           (row.has_upper && AbsU128(out.upper) > kSafeInt128Limit));
}

// What BuildForSolve's Stage 5 makes of a row over the roots (Prune).
enum class Pruned { kKept, kRedundant, kInfeasible, kOverflow };

// `row`, its terms roots, over `built`'s domains (BuildForSolve's Stage 5),
// in `out`: its fixed roots' part moved into its bounds, its open terms, and
// those of its bounds that its open terms don't meet everywhere (kKept);
// kRedundant where they meet both, or where it has no open terms and its
// constant meets them; kInfeasible where nothing meets them; kOverflow where a
// product or a sum could pass kSafeInt128Limit, or its constraint OR-Tools'
// activity check.
Pruned Prune(const SolveBuilt& built, const ExactRow& row, ExactRow& out) {
  absl::int128 shift = 0;
  std::vector<ExactTerm> open_terms;
  open_terms.reserve(row.terms.size());
  for (const ExactTerm& term : row.terms) {
    const int32_t r = term.col;
    if (built.dom_lo[r] == built.dom_hi[r]) {
      if (MulExceedsSafe128(term.coeff, built.dom_lo[r])) {
        return Pruned::kOverflow;
      }
      shift += term.coeff * absl::int128{built.dom_lo[r]};
      if (AbsU128(shift) > kSafeInt128Limit) return Pruned::kOverflow;
    } else {
      open_terms.push_back(term);
    }
  }
  const absl::int128 lo = row.has_lower ? row.lower - shift : 0;
  const absl::int128 hi = row.has_upper ? row.upper - shift : 0;
  if (open_terms.empty()) {
    if ((row.has_lower && 0 < lo) || (row.has_upper && 0 > hi)) {
      return Pruned::kInfeasible;
    }
    return Pruned::kRedundant;
  }
  absl::int128 min_act = 0;
  absl::int128 max_act = 0;
  for (const ExactTerm& term : open_terms) {
    const int32_t r = term.col;
    if (MulExceedsSafe128(term.coeff, built.dom_lo[r]) ||
        MulExceedsSafe128(term.coeff, built.dom_hi[r])) {
      return Pruned::kOverflow;
    }
    if (term.coeff > 0) {
      min_act += term.coeff * absl::int128{built.dom_lo[r]};
      max_act += term.coeff * absl::int128{built.dom_hi[r]};
    } else {
      min_act += term.coeff * absl::int128{built.dom_hi[r]};
      max_act += term.coeff * absl::int128{built.dom_lo[r]};
    }
    if (AbsU128(min_act) > kSafeInt128Limit ||
        AbsU128(max_act) > kSafeInt128Limit) {
      return Pruned::kOverflow;
    }
  }
  if ((row.has_lower && lo > max_act) || (row.has_upper && hi < min_act)) {
    return Pruned::kInfeasible;
  }
  const bool keep_lo = row.has_lower && lo > min_act;
  const bool keep_hi = row.has_upper && hi < max_act;
  if (!keep_lo && !keep_hi) return Pruned::kRedundant;
  if (ExceedsValidatorActivity(open_terms, built.dom_lo, built.dom_hi)) {
    return Pruned::kOverflow;
  }
  out = {std::move(open_terms), keep_lo, lo, keep_hi, hi};
  return Pruned::kKept;
}

// A row with an open enforcement literal (GuardedRow) takes no part in Stage
// 1's deduplication or its 1-term tightening, nor in Stage 2's elimination:
// while its literal is open, it bounds nothing. Its terms and its literal are
// substituted as the elimination and the domains substitute every row's: it is
// dropped where its literal is false, and is a plain row from the stage where
// its literal is true. Where it can't hold with its literal open, its literal
// is false: its root fixed so in Stages 1 and 3, and a row that fixes it so in
// Stage 5, never the model infeasible. In Stage 6 its constraint is enforced
// by its literal, CP-SAT's half-reification.
SolveBuilt BuildForSolve(absl::Span<const Row> rows, const Rows& bounds,
                         const Objective& objective, const Settled& settled,
                         absl::Span<const int64_t> point, bool hinted,
                         bool allow_elim) {
  SolveBuilt built;
  const int num_columns = bounds.num_columns();
  built.dom_lo.resize(num_columns);
  built.dom_hi.resize(num_columns);
  built.root_of.resize(num_columns);
  built.sign_of.assign(num_columns, 1);
  built.offset_of.assign(num_columns, 0);
  for (int c = 0; c < num_columns; ++c) {
    built.dom_lo[c] = settled.Lower(c);
    built.dom_hi[c] = settled.Upper(c);
    built.root_of[c] = c;
    if (built.dom_lo[c] > built.dom_hi[c]) {
      built.infeasible = true;
      return built;
    }
  }

  // Stage 1: Canonicalize all rows in exact 128-bit arithmetic, tightening
  // local domains from 1-term rows and deduplicating identical term vectors;
  // a row whose literal the domains leave open is set apart (`guarded`), a row
  // whose literal they fix false dropped, and one whose literal they fix true
  // a plain row.
  std::vector<ExactRow> deduped;
  deduped.reserve(rows.size());
  absl::flat_hash_map<std::vector<ExactTerm>, size_t> index_of;
  index_of.reserve(rows.size());
  std::vector<GuardedRow> guarded;
  for (const Row& row : rows) {
    // The row's enforcement column where the domains leave it open, else -1.
    int32_t enforcement = -1;
    if (row.enforcement >= 0) {
      const int32_t e = row.enforcement;
      if (built.dom_lo[e] != built.dom_hi[e]) {
        enforcement = e;
      } else if (built.dom_lo[e] != Enforcing(row.negated)) {
        continue;
      }
    }
    if (row.lower == kNoLower && row.upper == kNoUpper) continue;
    if (row.lower != kNoLower && row.upper != kNoUpper &&
        row.lower > row.upper) {
      if (enforcement >= 0 && Unenforce(built, enforcement, row.negated)) {
        continue;
      }
      built.infeasible = true;
      return built;
    }
    absl::int128 shift = 0;
    std::vector<ExactTerm> terms;
    terms.reserve(row.columns.size());
    for (size_t i = 0; i < row.columns.size(); ++i) {
      const int32_t c = row.columns[i];
      const absl::int128 a = row.coefficients[i];
      if (a == 0) continue;
      if (built.dom_lo[c] == built.dom_hi[c]) {
        shift += a * absl::int128{built.dom_lo[c]};
      } else {
        terms.push_back({c, a});
      }
    }
    if (!CoalesceExactTerms(terms)) {
      built.overflow = true;
      return built;
    }
    const bool has_lo = row.lower != kNoLower;
    const bool has_hi = row.upper != kNoUpper;
    const absl::int128 lo = has_lo ? absl::int128{row.lower} - shift : 0;
    const absl::int128 hi = has_hi ? absl::int128{row.upper} - shift : 0;
    if (terms.empty()) {
      if ((has_lo && 0 < lo) || (has_hi && 0 > hi)) {
        if (enforcement >= 0 && Unenforce(built, enforcement, row.negated)) {
          continue;
        }
        built.infeasible = true;
        return built;
      }
      continue;
    }
    if (enforcement >= 0) {
      guarded.push_back({{std::move(terms), has_lo, lo, has_hi, hi},
                         enforcement,
                         row.negated});
      continue;
    }
    if (terms.size() == 1) {
      if (!TightenDomain1Term(terms[0].col, terms[0].coeff, has_lo, lo, has_hi,
                              hi, built.dom_lo, built.dom_hi)) {
        built.infeasible = true;
        return built;
      }
      continue;
    }
    if (!NormalizeAndInsertRow({std::move(terms), has_lo, lo, has_hi, hi},
                               deduped, index_of)) {
      built.infeasible = true;
      return built;
    }
  }

  // Stage 2 (optional): Exact 128-bit 2-variable unit affine elimination via
  // deterministic Weighted Union-Find (`x_c = sign[c] * x_{root[c]} + off[c]`,
  // smaller column index becomes root).
  if (allow_elim) {
    std::vector<int32_t> path;
    auto find = [&](int32_t c) {
      path.clear();
      int32_t cur = c;
      while (built.root_of[cur] != cur) {
        path.push_back(cur);
        cur = built.root_of[cur];
      }
      const int32_t r = cur;
      for (auto it = path.rbegin(); it != path.rend(); ++it) {
        const int32_t node = *it;
        const int32_t p = built.root_of[node];
        built.offset_of[node] +=
            absl::int128{built.sign_of[node]} * built.offset_of[p];
        built.sign_of[node] =
            static_cast<int8_t>(built.sign_of[node] * built.sign_of[p]);
        built.root_of[node] = r;
      }
      return r;
    };

    for (const ExactRow& row : deduped) {
      if (row.terms.size() != 2 || !row.has_lower || !row.has_upper ||
          row.lower != row.upper) {
        continue;
      }
      const absl::int128 a0 = row.terms[0].coeff;  // > 0
      const absl::int128 a1 = row.terms[1].coeff;
      if (a1 != a0 && a1 != -a0) continue;
      if (row.lower % a0 != 0) {
        built.infeasible = true;
        return built;
      }
      const absl::int128 rhs = row.lower / a0;
      const int32_t u = row.terms[0].col;
      const int32_t v = row.terms[1].col;
      const int8_t t = a1 > 0 ? 1 : -1;
      const int32_t ru = find(u);
      const int32_t rv = find(v);
      const int8_t cu = built.sign_of[u];
      const int8_t cv = static_cast<int8_t>(t * built.sign_of[v]);
      const absl::int128 rem =
          rhs - built.offset_of[u] - absl::int128{t} * built.offset_of[v];
      if (ru == rv) {
        if (cu + cv == 0) {
          if (rem != 0) {
            built.infeasible = true;
            return built;
          }
        } else {
          if (rem % 2 != 0) {
            built.infeasible = true;
            return built;
          }
          const absl::int128 val = rem / (2 * cu);
          if (val < built.dom_lo[ru] || val > built.dom_hi[ru]) {
            built.infeasible = true;
            return built;
          }
          built.dom_lo[ru] = built.dom_hi[ru] = static_cast<int64_t>(val);
        }
      } else {
        const int32_t root = std::min(ru, rv);
        const int32_t child = std::max(ru, rv);
        const int8_t c_root = root == ru ? cu : cv;
        const int8_t c_child = child == ru ? cu : cv;
        const int8_t s_new = static_cast<int8_t>(-c_child * c_root);
        const absl::int128 o_new = absl::int128{c_child} * rem;
        const absl::int128 lo_from_child =
            s_new > 0 ? absl::int128{built.dom_lo[child]} - o_new
                      : o_new - absl::int128{built.dom_hi[child]};
        const absl::int128 hi_from_child =
            s_new > 0 ? absl::int128{built.dom_hi[child]} - o_new
                      : o_new - absl::int128{built.dom_lo[child]};
        const absl::int128 new_lo =
            std::max(absl::int128{built.dom_lo[root]}, lo_from_child);
        const absl::int128 new_hi =
            std::min(absl::int128{built.dom_hi[root]}, hi_from_child);
        if (new_lo > new_hi) {
          built.infeasible = true;
          return built;
        }
        built.dom_lo[root] = static_cast<int64_t>(new_lo);
        built.dom_hi[root] = static_cast<int64_t>(new_hi);
        built.root_of[child] = root;
        built.sign_of[child] = s_new;
        built.offset_of[child] = o_new;
      }
    }
    for (int c = 0; c < num_columns; ++c) (void)find(c);
  }

  // Stage 3: Substitute roots and newly-fixed singletons into all rows,
  // tightening newly 1-term rows and re-deduplicating deterministically; each
  // guarded row's literal too, the row dropped, a plain row, or set apart again
  // over the roots as its literal is false, true or open.
  std::vector<ExactRow> current = std::move(deduped);
  constexpr int kMaxSubstPasses = 4;
  for (int pass = 0; pass < kMaxSubstPasses; ++pass) {
    bool newly_fixed = false;
    std::vector<ExactRow> next;
    next.reserve(current.size());
    absl::flat_hash_map<std::vector<ExactTerm>, size_t> next_index;
    next_index.reserve(current.size());
    // Places `row`, a plain row over the roots: its constant checked, a
    // 1-term row's domain tightened, any other kept in `next`; false where it
    // can't hold.
    auto place = [&](ExactRow&& row) {
      if (row.terms.empty()) return ConstantHolds(row);
      if (row.terms.size() == 1) {
        const int32_t r = row.terms[0].col;
        const bool was_fixed = built.dom_lo[r] == built.dom_hi[r];
        if (!TightenDomain1Term(r, row.terms[0].coeff, row.has_lower, row.lower,
                                row.has_upper, row.upper, built.dom_lo,
                                built.dom_hi)) {
          return false;
        }
        if (!was_fixed && built.dom_lo[r] == built.dom_hi[r]) {
          newly_fixed = true;
        }
        return true;
      }
      return NormalizeAndInsertRow(std::move(row), next, next_index);
    };
    for (const ExactRow& row : current) {
      ExactRow substituted;
      if (!Substituted(built, row, substituted)) {
        built.overflow = true;
        return built;
      }
      if (!place(std::move(substituted))) {
        built.infeasible = true;
        return built;
      }
    }
    std::vector<GuardedRow> still;
    still.reserve(guarded.size());
    for (const GuardedRow& row : guarded) {
      const MappedLiteral literal =
          LiteralAt(built, row.enforcement, row.negated);
      if (literal.state == LiteralState::kUnsupported) {
        built.unsupported_literal = true;
        return built;
      }
      if (literal.state == LiteralState::kFalse) continue;
      ExactRow substituted;
      if (!Substituted(built, row.row, substituted)) {
        built.overflow = true;
        return built;
      }
      if (literal.state == LiteralState::kTrue) {
        if (!place(std::move(substituted))) {
          built.infeasible = true;
          return built;
        }
        continue;
      }
      if (substituted.terms.empty()) {
        if (!ConstantHolds(substituted)) {
          if (!Unenforce(built, literal.column, literal.negated)) {
            built.infeasible = true;
            return built;
          }
          newly_fixed = true;
        }
        continue;
      }
      still.push_back(
          {std::move(substituted), literal.column, literal.negated});
    }
    guarded = std::move(still);
    current = std::move(next);
    if (!newly_fixed) break;
  }

  // Stage 4: Substitute the objective and check its worst-case activity guard.
  absl::int128 obj_const = 0;
  std::vector<ExactTerm> obj_terms;
  obj_terms.reserve(objective.columns.size());
  for (size_t i = 0; i < objective.columns.size(); ++i) {
    const int32_t c = objective.columns[i];
    const absl::int128 a = objective.costs[i];
    if (a == 0) continue;
    const int32_t r = built.root_of[c];
    if (built.dom_lo[r] == built.dom_hi[r]) {
      const absl::int128 val =
          absl::int128{built.sign_of[c]} * absl::int128{built.dom_lo[r]} +
          built.offset_of[c];
      if (MulExceedsSafe128(a, val)) {
        built.overflow = true;
        return built;
      }
      obj_const += a * val;
      if (AbsU128(obj_const) > kSafeInt128Limit) {
        built.overflow = true;
        return built;
      }
    } else {
      if (built.offset_of[c] != 0) {
        if (MulExceedsSafe128(a, built.offset_of[c])) {
          built.overflow = true;
          return built;
        }
        obj_const += a * built.offset_of[c];
        if (AbsU128(obj_const) > kSafeInt128Limit) {
          built.overflow = true;
          return built;
        }
      }
      obj_terms.push_back({r, a * absl::int128{built.sign_of[c]}});
    }
  }
  if (!CoalesceExactTerms(obj_terms)) {
    built.overflow = true;
    return built;
  }
  if (ExceedsValidatorActivity(obj_terms, built.dom_lo, built.dom_hi)) {
    built.overflow = true;
    return built;
  }
  built.obj_constant = obj_const;

  // Stage 5: Prune algebraically redundant bounds/rows and verify the
  // validator activity guard on every surviving constraint; a guarded row
  // that can't hold, its literal open, the row that fixes its literal false.
  std::vector<ExactRow> surviving;
  surviving.reserve(current.size());
  for (const ExactRow& row : current) {
    ExactRow kept;
    switch (Prune(built, row, kept)) {
      case Pruned::kOverflow:
        built.overflow = true;
        return built;
      case Pruned::kInfeasible:
        built.infeasible = true;
        return built;
      case Pruned::kRedundant:
        continue;
      case Pruned::kKept:
        surviving.push_back(std::move(kept));
        continue;
    }
  }
  std::vector<GuardedRow> surviving_guarded;
  surviving_guarded.reserve(guarded.size());
  for (const GuardedRow& row : guarded) {
    const MappedLiteral literal =
        LiteralAt(built, row.enforcement, row.negated);
    if (literal.state == LiteralState::kUnsupported) {
      built.unsupported_literal = true;
      return built;
    }
    if (literal.state == LiteralState::kFalse) continue;
    const bool open = literal.state == LiteralState::kOpen;
    ExactRow kept;
    switch (Prune(built, row.row, kept)) {
      case Pruned::kOverflow:
        built.overflow = true;
        return built;
      case Pruned::kInfeasible:
        if (!open) {
          built.infeasible = true;
          return built;
        }
        {
          const absl::int128 value = 1 - Enforcing(literal.negated);
          surviving.push_back(
              {{{literal.column, 1}}, true, value, true, value});
        }
        continue;
      case Pruned::kRedundant:
        continue;
      case Pruned::kKept:
        if (open) {
          surviving_guarded.push_back(
              {std::move(kept), literal.column, literal.negated});
        } else {
          surviving.push_back(std::move(kept));
        }
        continue;
    }
  }

  // Stage 6: Emit CpModelProto.
  built.variable_of.assign(num_columns, -1);
  auto variable = [&](int32_t root) {
    if (built.variable_of[root] < 0) {
      built.variable_of[root] = built.model.variables_size();
      auto* proto = built.model.add_variables();
      proto->add_domain(built.dom_lo[root]);
      proto->add_domain(built.dom_hi[root]);
    }
    return built.variable_of[root];
  };

  if (hinted && obj_terms.empty()) {
    // Objective reduced to a constant on a hinted level: `point` is already
    // proven optimal with 0 open objective variables.
    return built;
  }

  if (!hinted) {
    bool any_open_root = false;
    for (int r = 0; r < num_columns; ++r) {
      if (built.root_of[r] == r && built.dom_lo[r] < built.dom_hi[r]) {
        any_open_root = true;
        break;
      }
    }
    if (surviving.empty() && surviving_guarded.empty() && !any_open_root) {
      built.all_singleton_fixed = true;
      return built;
    }
    for (int r = 0; r < num_columns; ++r) {
      if (built.root_of[r] == r && built.dom_lo[r] < built.dom_hi[r]) {
        (void)variable(r);
      }
    }
  }

  for (const ExactRow& row : surviving) {
    auto* linear = built.model.add_constraints()->mutable_linear();
    for (const ExactTerm& term : row.terms) {
      linear->add_vars(variable(term.col));
      linear->add_coeffs(static_cast<int64_t>(term.coeff));
    }
    linear->add_domain(row.has_lower ? static_cast<int64_t>(row.lower)
                                     : kNoLower);
    linear->add_domain(row.has_upper ? static_cast<int64_t>(row.upper)
                                     : kNoUpper);
  }

  for (const GuardedRow& row : surviving_guarded) {
    auto* constraint = built.model.add_constraints();
    constraint->add_enforcement_literal(
        LiteralOf(variable(row.enforcement), row.negated));
    auto* linear = constraint->mutable_linear();
    for (const ExactTerm& term : row.row.terms) {
      linear->add_vars(variable(term.col));
      linear->add_coeffs(static_cast<int64_t>(term.coeff));
    }
    linear->add_domain(row.row.has_lower ? static_cast<int64_t>(row.row.lower)
                                         : kNoLower);
    linear->add_domain(row.row.has_upper ? static_cast<int64_t>(row.row.upper)
                                         : kNoUpper);
  }

  auto* proto_obj = built.model.mutable_objective();
  for (const ExactTerm& term : obj_terms) {
    proto_obj->add_vars(variable(term.col));
    proto_obj->add_coeffs(static_cast<int64_t>(term.coeff));
  }

  if (hinted) {
    for (int r = 0; r < num_columns; ++r) {
      if (built.variable_of[r] < 0) continue;
      built.model.mutable_solution_hint()->add_vars(built.variable_of[r]);
      built.model.mutable_solution_hint()->add_values(point[r]);
    }
  }

  for (int c = 0; c < num_columns; ++c) {
    if (bounds.column_lower[c] == 0 && bounds.column_upper[c] == 1 &&
        built.variable_of[built.root_of[c]] >= 0) {
      built.has_open_binary = true;
      break;
    }
  }

  return built;
}

// Whether every variable in `model`'s objective has a domain contained in
// [0, 1] (a pure-Boolean objective, which cannot box-step across wide ±2^31
// integer domains).
bool IsBooleanObjective(const CpModelProto& model) {
  const auto& obj = model.objective();
  if (obj.vars_size() == 0) return false;
  for (const int32_t var : obj.vars()) {
    const auto& domain = model.variables(var).domain();
    if (domain.size() != 2 || domain.Get(0) < 0 || domain.Get(1) > 1) {
      return false;
    }
  }
  return true;
}

absl::StatusOr<Minimized> MinimizeRowsForSolve(
    absl::Span<const Row> rows, const Rows& bounds, const Objective& objective,
    const Settled& settled, absl::Span<const int64_t> point, bool hinted,
    bool is_lead, const SolveLimits& limit, const SolveLimits& limits,
    bool parallel) {
  SolveBuilt built;
  Minimized minimized;
  for (const bool allow_elim : {true, false}) {
    built = BuildForSolve(rows, bounds, objective, settled, point, hinted,
                          allow_elim);
    if (built.overflow) {
      if (allow_elim) continue;
      return absl::InternalError(
          "simplified model exceeded CP-SAT activity bounds without "
          "elimination");
    }
    if (built.unsupported_literal) {
      if (allow_elim) continue;
      return absl::InternalError(
          "an enforcement literal that the simplified model can't hold "
          "without elimination");
    }
    if (built.infeasible) {
      minimized.outcome = Outcome::kInfeasible;
      return minimized;
    }
    if (hinted && built.model.objective().vars_size() == 0) {
      const absl::int128 value =
          Value(objective.columns, objective.costs, point);
      if (value != built.obj_constant) {
        return absl::InternalError(
            "simplified objective constant disagrees with the feasible point");
      }
      minimized.outcome = Outcome::kOptimal;
      minimized.objective = static_cast<int64_t>(value);
      minimized.point.assign(point.begin(), point.end());
      return minimized;
    }
    if (!hinted && built.all_singleton_fixed) {
      std::vector<int64_t> reconstructed(bounds.num_columns(), 0);
      for (int c = 0; c < bounds.num_columns(); ++c) {
        const int32_t r = built.root_of[c];
        const absl::int128 val =
            absl::int128{built.sign_of[c]} * absl::int128{built.dom_lo[r]} +
            built.offset_of[c];
        if (val < ColumnLower(bounds, c) || val > ColumnUpper(bounds, c)) {
          return absl::InternalError(absl::StrCat("reconstructed column ", c,
                                                  " lies outside its bounds"));
        }
        reconstructed[c] = static_cast<int64_t>(val);
      }
      if (const int broken = Broken(rows, reconstructed); broken >= 0) {
        return absl::InternalError(
            absl::StrCat("simplified point breaks row ", broken));
      }
      const absl::int128 value =
          Value(objective.columns, objective.costs, reconstructed);
      if (value != built.obj_constant) {
        return absl::InternalError(
            "simplified objective constant disagrees with the singleton point");
      }
      minimized.outcome = Outcome::kOptimal;
      minimized.objective = static_cast<int64_t>(value);
      minimized.point = std::move(reconstructed);
      return minimized;
    }
    const std::string invalid =
        operations_research::sat::ValidateCpModel(built.model);
    if (invalid.empty()) break;
    if (allow_elim) continue;
    return absl::InternalError(absl::StrCat("an invalid model: ", invalid));
  }
  const bool use_workers = parallel && limit.workers > 1 &&
                           built.model.objective().vars_size() > 0 &&
                           built.has_open_binary;
  SatParameters params = Parameters(limit, use_workers);
  // On a single worker, a pure-Boolean lead solve (such as the decide pass's
  // fewest-single-cuts and pads'-line-ends objectives) cannot box-step across
  // ±2^31 integer domains. Interleaving `default` (LP linearization_level=2)
  // and `core` (optimize_with_core, linearization_level=0) inside one
  // single-threaded deterministic solve (`SequentialLoop`) keeps LP reasoning
  // for tight geometry-coupled models while letting core-guided SAT solve
  // large weak-LP big-M open-order models, sharing objective bounds and
  // incumbents between chunks without any hard cutoff or extra threads.
  if (!use_workers && is_lead && built.has_open_binary &&
      built.model.objective().vars_size() > 1 &&
      IsBooleanObjective(built.model)) {
    params.set_interleave_search(true);
    params.set_use_objective_lb_search(false);
    params.add_subsolvers("default");
    params.add_subsolvers("core");
    params.add_filter_subsolvers("default");
    params.add_filter_subsolvers("core");
  }
  const CpSolverResponse response =
      operations_research::sat::SolveWithParameters(built.model, params);
  minimized.solves = 1;
  minimized.work = response.deterministic_time();
  minimized.conflicts = response.num_conflicts();
  switch (response.status()) {
    case CpSolverStatus::OPTIMAL:
      break;
    case CpSolverStatus::INFEASIBLE:
      minimized.outcome = Outcome::kInfeasible;
      return minimized;
    case CpSolverStatus::FEASIBLE:
    case CpSolverStatus::UNKNOWN:
      minimized.outcome = Stopped(limit, limits, response.deterministic_time());
      return minimized;
    default:
      return absl::InternalError(
          absl::StrCat("CP-SAT refused the model: ", response.solution_info()));
  }

  const int num_columns = bounds.num_columns();
  std::vector<int64_t> root_val(num_columns, 0);
  for (int r = 0; r < num_columns; ++r) {
    if (built.root_of[r] != r) continue;
    if (built.variable_of[r] >= 0) {
      root_val[r] = response.solution(built.variable_of[r]);
    } else if (built.dom_lo[r] == built.dom_hi[r]) {
      root_val[r] = built.dom_lo[r];
    } else if (hinted) {
      root_val[r] = point[r];
    }
  }
  std::vector<int64_t> reconstructed(num_columns, 0);
  for (int c = 0; c < num_columns; ++c) {
    const int32_t r = built.root_of[c];
    const absl::int128 val =
        absl::int128{built.sign_of[c]} * absl::int128{root_val[r]} +
        built.offset_of[c];
    if (val < ColumnLower(bounds, c) || val > ColumnUpper(bounds, c)) {
      return absl::InternalError(
          absl::StrCat("reconstructed column ", c, " lies outside its bounds"));
    }
    reconstructed[c] = static_cast<int64_t>(val);
  }
  if (const int broken = Broken(rows, reconstructed); broken >= 0) {
    return absl::InternalError(
        absl::StrCat("CP-SAT's optimum breaks row ", broken));
  }
  const absl::int128 value =
      Value(objective.columns, objective.costs, reconstructed);
  if (built.model.objective().vars_size() > 0) {
    const absl::int128 bound =
        absl::int128{response.inner_objective_lower_bound()} +
        built.obj_constant;
    if (value != bound) {
      return absl::InternalError(absl::StrCat(
          "CP-SAT called ", static_cast<int64_t>(value),
          " optimal with the bound ", static_cast<int64_t>(bound)));
    }
  }
  minimized.outcome = Outcome::kOptimal;
  minimized.objective = static_cast<int64_t>(value);
  minimized.point = std::move(reconstructed);
  return minimized;
}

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

int32_t SolveProbingLevelOf(const SolveLimits& limits, bool parallel) {
  return Parameters(limits, parallel).cp_model_probing_level();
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
  if (!Limit(budget, 0.0, limits).has_value()) {
    solved.outcome = Outcome::kBudget;
    return solved;
  }
  std::vector<Row> held = *all;
  Settled settled(held, rows, levels);
  if (settled.Infeasible()) {
    solved.outcome = Outcome::kInfeasible;
    solved.level = 0;
    return solved;
  }
  std::vector<int64_t> point(rows.num_columns(), 0);
  // Runs a level, from `point` where it isn't the first, and keeps its point;
  // false where it stopped the solve.
  auto level = [&](int index, const Objective& objective,
                   bool parallel) -> absl::StatusOr<bool> {
    solved.level = index;
    const std::optional<SolveLimits> limit = Limit(budget, solved.work, limits);
    if (!limit.has_value()) {
      solved.outcome = Outcome::kBudget;
      return false;
    }
    const bool hinted = index > 0;
    const bool is_lead = index < num_leads;
    absl::StatusOr<Minimized> minimized =
        MinimizeRowsForSolve(held, rows, objective, settled, point, hinted,
                             is_lead, *limit, limits, parallel);
    if (!minimized.ok()) {
      return absl::Status(
          minimized.status().code(),
          absl::StrCat("level ", index, ": ", minimized.status().message()));
    }
    solved.solves += minimized->solves;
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
    bool skip_lead = false;
    if (k > 0) {
      const absl::int128 current =
          Value(leads[k].columns, leads[k].costs, point);
      const absl::int128 lb = settled.ObjectiveLowerBound(leads[k]);
      if (lb > current) {
        return absl::InternalError(absl::StrCat(
            "level ", k, ": propagated lower bound ", static_cast<int64_t>(lb),
            " exceeds the feasible point's objective ",
            static_cast<int64_t>(current)));
      }
      skip_lead = (lb == current);
    }
    if (!skip_lead) {
      absl::StatusOr<bool> went = level(k, leads[k], /*parallel=*/true);
      if (!went.ok()) return went.status();
      if (!*went) return solved;
    }
    if (k == 0) {
      if (absl::Status status = settled.EnableDetermined(point); !status.ok()) {
        return status;
      }
      if (settled.Infeasible()) {
        return absl::InternalError(
            "level 0: propagated bounds became infeasible after Lead 0");
      }
    }
    const int64_t optimum =
        static_cast<int64_t>(Value(leads[k].columns, leads[k].costs, point));
    solved.optima.push_back(optimum);
    held.push_back({leads[k].columns, leads[k].costs, optimum, optimum});
    if (absl::Status status = settled.AddRow(leads[k].columns, leads[k].costs,
                                             optimum, optimum, point);
        !status.ok()) {
      return status;
    }
    if (settled.Infeasible()) {
      return absl::InternalError(absl::StrCat(
          "level ", k, ": propagated bounds became infeasible after locking"));
    }
  }
  if (!levels.ties.empty()) {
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
      while (i < levels.ties.size() && !open(levels.ties[i])) {
        if (absl::Status status = settled.Fix({levels.ties[i]}, point);
            !status.ok()) {
          return status;
        }
        ++i;
      }
      if (i == levels.ties.size()) break;
      // A run of binary ties, up to kTieRun unfixed unique binaries, minimized
      // in one solve, each weighted by twice the weights of those after it in
      // the run, which their own solves in turn, each holding those before,
      // would leave as it does: whichever of two points of 0s and 1s is the
      // less at the run's first column where they differ is the less by these
      // weights. Already-fixed binaries and duplicate entries in the span
      // cannot move and don't consume weight slots, while unfixed binaries
      // currently at 0 stay in the batch because minimizing an earlier binary
      // can flip them from 0 to 1.
      if (binary(levels.ties[i])) {
        std::vector<int32_t> batch;
        batch.reserve(kTieRun);
        size_t end = i;
        while (end < levels.ties.size() && binary(levels.ties[end])) {
          const int32_t column = levels.ties[end];
          if (settled.Fixes(column) ||
              std::find(batch.begin(), batch.end(), column) != batch.end()) {
            ++end;
            continue;
          }
          if (batch.size() == kTieRun) break;
          batch.push_back(column);
          ++end;
        }
        std::vector<int64_t> weights;
        weights.reserve(batch.size());
        for (size_t k = 0; k < batch.size(); ++k) {
          weights.push_back(int64_t{1} << (batch.size() - 1 - k));
        }
        absl::StatusOr<bool> went =
            level(num_leads + static_cast<int>(i),
                  {batch, batch.size() == 1 ? absl::MakeConstSpan(one)
                                            : absl::MakeConstSpan(weights)},
                  /*parallel=*/true);
        if (!went.ok()) return went.status();
        if (!*went) return solved;
        if (absl::Status status =
                settled.Fix(levels.ties.subspan(i, end - i), point);
            !status.ok()) {
          return status;
        }
        i = end;
      } else {
        const absl::Span<const int32_t> columns = levels.ties.subspan(i, 1);
        absl::StatusOr<bool> went =
            level(num_leads + static_cast<int>(i), {columns, one},
                  /*parallel=*/false);
        if (!went.ok()) return went.status();
        if (!*went) return solved;
        if (absl::Status status = settled.Fix(columns, point); !status.ok()) {
          return status;
        }
        ++i;
      }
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
  std::vector<int64_t> default_point(rows.num_columns(), 0);
  for (int c = 0; c < rows.num_columns(); ++c) {
    const int64_t lo = ColumnLower(rows, c);
    const int64_t hi = ColumnUpper(rows, c);
    if (lo <= hi) {
      if (default_point[c] < lo) default_point[c] = lo;
      if (default_point[c] > hi) default_point[c] = hi;
    }
  }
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
    if (built.infeasible) {
      if (core != nullptr) core->clear();
      return Holds::kNo;
    }
    absl::StatusOr<Result> result =
        Run(built, default_point, rows.num_columns(), *limit,
            /*parallel=*/false);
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
    if ((*all)[r].columns.empty() && (*all)[r].enforcement < 0) {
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
  // The groups of the rows that the parts keep that share columns, a row's
  // enforcement column among its own, each in the rows' order, the smallest
  // first, and of those as large, the first to begin.
  const auto first_of = [&](const Row& row) {
    return row.columns.empty() ? row.enforcement : row.columns[0];
  };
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
    if (row.enforcement >= 0) {
      parent[find(row.enforcement)] = find(first_of(row));
    }
  }
  std::vector<std::vector<int32_t>> groups;
  absl::flat_hash_map<int32_t, int> group_of;
  for (const int32_t r : base) {
    const int32_t root = find(first_of((*all)[r]));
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
