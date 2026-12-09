// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

#include "ledare/layout/routing/lowering/solve/cpsat_c.h"

#include <cstdint>
#include <cstring>
#include <new>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "absl/status/status.h"
#include "absl/status/statusor.h"
#include "absl/types/span.h"
#include "ledare/layout/routing/lowering/solve/cpsat.h"

namespace ledare::routing {
namespace {

static_assert(static_cast<int>(Outcome::kOptimal) == kLedareCpsatOptimal);
static_assert(static_cast<int>(Outcome::kInfeasible) == kLedareCpsatInfeasible);
static_assert(static_cast<int>(Outcome::kUnanchored) == kLedareCpsatUnanchored);
static_assert(static_cast<int>(Outcome::kWorkLimit) == kLedareCpsatWorkLimit);
static_assert(static_cast<int>(Outcome::kBudget) == kLedareCpsatBudget);
static_assert(static_cast<int>(Outcome::kConflictLimit) ==
              kLedareCpsatConflictLimit);

// The messages of a call whose C++ raised an exception, of static storage, so
// that answering with one allocates nothing.
constexpr char kOutOfMemory[] = "the solver's C++ ran out of memory";
constexpr char kException[] = "the solver's C++ raised an exception";

// What a result's arrays and message are views of, until LedareCpsatFree.
struct Owner {
  std::string error;
  std::vector<int64_t> point;
  std::vector<int64_t> optima;
  std::vector<int32_t> rows;
  std::vector<int64_t> kept_starts;
  std::vector<int32_t> kept;
  std::vector<int32_t> needed;
};

absl::Span<const int64_t> SpanOf(LedareCpsatInt64s values) {
  return absl::Span<const int64_t>(values.data, values.size);
}

absl::Span<const int32_t> SpanOf(LedareCpsatInt32s values) {
  return absl::Span<const int32_t>(values.data, values.size);
}

LedareCpsatInt64s ViewOf(const std::vector<int64_t>& values) {
  return {.data = values.data(), .size = values.size()};
}

LedareCpsatInt32s ViewOf(const std::vector<int32_t>& values) {
  return {.data = values.data(), .size = values.size()};
}

SolveLimits LimitsOf(LedareCpsatSolveLimits limits) {
  return SolveLimits{.work = limits.work,
                     .conflicts = limits.conflicts,
                     .workers = limits.workers};
}

Rows RowsOf(const LedareCpsatRows& rows) {
  return Rows{
      .starts = SpanOf(rows.starts),
      .columns = SpanOf(rows.columns),
      .coefficients = SpanOf(rows.coefficients),
      .lower = SpanOf(rows.lower),
      .upper = SpanOf(rows.upper),
      .column_lower = SpanOf(rows.column_lower),
      .column_upper = SpanOf(rows.column_upper),
      .enforcement_column = SpanOf(rows.enforcement_column),
      .enforcement_negated = SpanOf(rows.enforcement_negated),
  };
}

// cpsat.h's Parts of `parts`, none where null.
Parts PartsOf(const LedareCpsatParts* parts) {
  if (parts == nullptr) return Parts{};
  return Parts{
      .starts = SpanOf(parts->starts),
      .parts = SpanOf(parts->parts),
      .counts = SpanOf(parts->counts),
  };
}

// The result of `status` that holds `error`, `point`, `optima`, `rows` and
// the kept parts, `kept_starts`, `kept` and `needed`, the rest empty, with an
// owner of them only where one isn't empty: a result with nothing to release
// allocates nothing.
LedareCpsatResult ResultOf(int32_t status, std::string error,
                           std::vector<int64_t> point,
                           std::vector<int64_t> optima,
                           std::vector<int32_t> rows,
                           std::vector<int64_t> kept_starts = {},
                           std::vector<int32_t> kept = {},
                           std::vector<int32_t> needed = {}) {
  LedareCpsatResult result{};
  result.status = status;
  if (error.empty() && point.empty() && optima.empty() && rows.empty() &&
      kept_starts.empty() && kept.empty() && needed.empty()) {
    return result;
  }
  auto* owner = new Owner{.error = std::move(error),
                          .point = std::move(point),
                          .optima = std::move(optima),
                          .rows = std::move(rows),
                          .kept_starts = std::move(kept_starts),
                          .kept = std::move(kept),
                          .needed = std::move(needed)};
  result.error = owner->error.data();
  result.error_size = owner->error.size();
  result.point = ViewOf(owner->point);
  result.optima = ViewOf(owner->optima);
  result.rows = ViewOf(owner->rows);
  result.kept_starts = ViewOf(owner->kept_starts);
  result.kept = ViewOf(owner->kept);
  result.needed = ViewOf(owner->needed);
  result.owner = owner;
  return result;
}

// The result of a call that failed, with the solver's message.
LedareCpsatResult Failed(const absl::Status& status) {
  return ResultOf(kLedareCpsatFailed, std::string(status.message()), {}, {},
                  {});
}

// The result of a call whose C++ raised: `message`, of static storage, and no
// owner, so that it allocates nothing.
LedareCpsatResult Raised(const char* message) {
  LedareCpsatResult result{};
  result.status = kLedareCpsatRaised;
  result.error = message;
  result.error_size = std::strlen(message);
  return result;
}

// What `call` gives, or, where it raises, which every allocation of the
// solver's C++ and of the result may, the result that says so.
template <typename Call>
LedareCpsatResult Guarded(Call call) noexcept {
  try {
    return call();
  } catch (const std::bad_alloc&) {
    return Raised(kOutOfMemory);
  } catch (...) {
    return Raised(kException);
  }
}

}  // namespace
}  // namespace ledare::routing

extern "C" {

LedareCpsatConstants LedareCpsatConstantsOf() {
  return LedareCpsatConstants{
      .box = ::ledare::routing::kBox,
      .no_lower = ::ledare::routing::kNoLower,
      .no_upper = ::ledare::routing::kNoUpper,
      .work_limit = ::ledare::routing::kWorkLimit,
      .conflict_limit = ::ledare::routing::kConflictLimit,
      .workers = ::ledare::routing::kWorkers,
  };
}

LedareCpsatResult LedareCpsatMinimize(const LedareCpsatRows* rows,
                                      LedareCpsatInt32s objective_columns,
                                      LedareCpsatInt64s objective_costs,
                                      LedareCpsatInt64s hint, double budget,
                                      LedareCpsatSolveLimits limits) {
  namespace routing = ::ledare::routing;
  return routing::Guarded([&] {
    absl::StatusOr<routing::Solution> found = routing::Minimize(
        routing::RowsOf(*rows),
        {.columns = routing::SpanOf(objective_columns),
         .costs = routing::SpanOf(objective_costs)},
        routing::SpanOf(hint), budget, routing::LimitsOf(limits));
    if (!found.ok()) {
      return routing::Failed(found.status());
    }
    LedareCpsatResult result = routing::ResultOf(
        kLedareCpsatAnswered, "", std::move(found->point), {}, {});
    result.outcome = static_cast<int32_t>(found->outcome);
    result.objective = found->objective;
    result.work = found->work;
    result.conflicts = found->conflicts;
    return result;
  });
}

LedareCpsatResult LedareCpsatSolve(const LedareCpsatRows* rows,
                                   const LedareCpsatLevels* levels,
                                   double budget,
                                   LedareCpsatSolveLimits limits) {
  namespace routing = ::ledare::routing;
  return routing::Guarded([&] {
    const routing::Levels given{
        .lead_starts = routing::SpanOf(levels->lead_starts),
        .lead_columns = routing::SpanOf(levels->lead_columns),
        .lead_costs = routing::SpanOf(levels->lead_costs),
        .ties = routing::SpanOf(levels->ties),
        .before_starts = routing::SpanOf(levels->before_starts),
        .before = routing::SpanOf(levels->before),
        .after_starts = routing::SpanOf(levels->after_starts),
        .after = routing::SpanOf(levels->after),
    };
    absl::StatusOr<routing::Solved> found = routing::Solve(
        routing::RowsOf(*rows), given, budget, routing::LimitsOf(limits));
    if (!found.ok()) {
      return routing::Failed(found.status());
    }
    LedareCpsatResult result =
        routing::ResultOf(kLedareCpsatAnswered, "", std::move(found->point),
                          std::move(found->optima), {});
    result.outcome = static_cast<int32_t>(found->outcome);
    result.level = found->level;
    result.work = found->work;
    result.conflicts = found->conflicts;
    result.solves = found->solves;
    return result;
  });
}

LedareCpsatResult LedareCpsatNarrow(const LedareCpsatRows* rows,
                                    const LedareCpsatParts* parts,
                                    double budget,
                                    LedareCpsatSolveLimits limits) {
  namespace routing = ::ledare::routing;
  return routing::Guarded([&] {
    absl::StatusOr<routing::Conflict> found =
        routing::Narrow(routing::RowsOf(*rows), routing::PartsOf(parts), budget,
                        routing::LimitsOf(limits));
    if (!found.ok()) {
      return routing::Failed(found.status());
    }
    // The kept parts flattened, none where it narrowed by no level.
    std::vector<int64_t> kept_starts;
    std::vector<int32_t> kept;
    std::vector<int32_t> needed;
    if (!found->kept.empty()) {
      kept_starts.push_back(0);
      for (size_t level = 0; level < found->kept.size(); ++level) {
        kept.insert(kept.end(), found->kept[level].begin(),
                    found->kept[level].end());
        kept_starts.push_back(static_cast<int64_t>(kept.size()));
        needed.push_back(found->needed[level] ? 1 : 0);
      }
    }
    LedareCpsatResult result = routing::ResultOf(
        kLedareCpsatAnswered, "", {}, {}, std::move(found->rows),
        std::move(kept_starts), std::move(kept), std::move(needed));
    result.outcome = static_cast<int32_t>(found->outcome);
    result.work = found->work;
    result.conflicts = found->conflicts;
    result.solves = found->solves;
    return result;
  });
}

int32_t LedareCpsatSolveParametersOf(double budget, double spent,
                                     LedareCpsatSolveLimits limits,
                                     LedareCpsatSolveLimits* parameters) {
  namespace routing = ::ledare::routing;
  try {
    const std::optional<routing::SolveLimits> found =
        routing::SolveParametersOf(budget, spent, routing::LimitsOf(limits));
    if (!found.has_value()) return 0;
    *parameters = {.work = found->work,
                   .conflicts = found->conflicts,
                   .workers = found->workers};
    return 1;
  } catch (...) {
    return -1;
  }
}

int32_t LedareCpsatSolveProbingLevelOf(LedareCpsatSolveLimits limits,
                                       int32_t parallel,
                                       int32_t* probing_level) {
  namespace routing = ::ledare::routing;
  try {
    *probing_level =
        routing::SolveProbingLevelOf(routing::LimitsOf(limits), parallel != 0);
    return 1;
  } catch (...) {
    return -1;
  }
}

void LedareCpsatFree(LedareCpsatResult* result) {
  delete static_cast<::ledare::routing::Owner*>(result->owner);
  *result = LedareCpsatResult{};
}

}  // extern "C"
