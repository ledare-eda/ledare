// Python's view of the metric solve's solver (cpsat.h): numpy arrays in, and
// out a message, empty unless the solver failed, with the result. No error
// crosses the boundary as an exception: Python raises what the message says.

#include <cstdint>
#include <string>
#include <tuple>
#include <utility>
#include <vector>

#include "absl/status/statusor.h"
#include "absl/types/span.h"
#include "ic/ledare/layout/routing/lowering/cpsat.h"
#include "nanobind/nanobind.h"
#include "nanobind/ndarray.h"
#include "nanobind/stl/string.h"
#include "nanobind/stl/tuple.h"

namespace ledare::routing {
namespace {

namespace nb = ::nanobind;

template <typename T>
using Array = nb::ndarray<const T, nb::ndim<1>, nb::c_contig, nb::device::cpu>;

template <typename T>
using Owned = nb::ndarray<nb::numpy, const T, nb::ndim<1>>;

template <typename T>
absl::Span<const T> SpanOf(const Array<T>& array) {
  return absl::Span<const T>(array.data(), array.shape(0));
}

// A view of `values`, which the Python object that holds them keeps alive.
template <typename T>
Owned<T> View(const std::vector<T>& values) {
  return Owned<T>(values.data(), {values.size()}, nb::handle());
}

Rows RowsOf(const Array<int64_t>& starts, const Array<int32_t>& columns,
            const Array<int64_t>& coefficients, const Array<int64_t>& lower,
            const Array<int64_t>& upper, const Array<int64_t>& column_lower,
            const Array<int64_t>& column_upper) {
  return Rows{
      .starts = SpanOf(starts),
      .columns = SpanOf(columns),
      .coefficients = SpanOf(coefficients),
      .lower = SpanOf(lower),
      .upper = SpanOf(upper),
      .column_lower = SpanOf(column_lower),
      .column_upper = SpanOf(column_upper),
  };
}

template <typename T>
std::tuple<std::string, T> Returned(absl::StatusOr<T> result) {
  if (!result.ok()) {
    return {std::string(result.status().message()), T()};
  }
  return {"", *std::move(result)};
}

std::tuple<std::string, Solution> MinimizeArrays(
    const Array<int64_t>& starts, const Array<int32_t>& columns,
    const Array<int64_t>& coefficients, const Array<int64_t>& lower,
    const Array<int64_t>& upper, const Array<int64_t>& column_lower,
    const Array<int64_t>& column_upper, const Array<int32_t>& objective,
    const Array<int64_t>& costs, const Array<int64_t>& hint, double budget) {
  const Rows rows = RowsOf(starts, columns, coefficients, lower, upper,
                           column_lower, column_upper);
  nb::gil_scoped_release released;
  return Returned(
      Minimize(rows, {SpanOf(objective), SpanOf(costs)}, SpanOf(hint), budget));
}

std::tuple<std::string, Solved> SolveArrays(
    const Array<int64_t>& starts, const Array<int32_t>& columns,
    const Array<int64_t>& coefficients, const Array<int64_t>& lower,
    const Array<int64_t>& upper, const Array<int64_t>& column_lower,
    const Array<int64_t>& column_upper, const Array<int64_t>& lead_starts,
    const Array<int32_t>& lead_columns, const Array<int64_t>& lead_costs,
    const Array<int32_t>& ties, const Array<int64_t>& before_starts,
    const Array<int32_t>& before, const Array<int64_t>& after_starts,
    const Array<int32_t>& after, double budget) {
  const Rows rows = RowsOf(starts, columns, coefficients, lower, upper,
                           column_lower, column_upper);
  const Levels levels{
      .lead_starts = SpanOf(lead_starts),
      .lead_columns = SpanOf(lead_columns),
      .lead_costs = SpanOf(lead_costs),
      .ties = SpanOf(ties),
      .before_starts = SpanOf(before_starts),
      .before = SpanOf(before),
      .after_starts = SpanOf(after_starts),
      .after = SpanOf(after),
  };
  nb::gil_scoped_release released;
  return Returned(Solve(rows, levels, budget));
}

std::tuple<std::string, Conflict> NarrowArrays(
    const Array<int64_t>& starts, const Array<int32_t>& columns,
    const Array<int64_t>& coefficients, const Array<int64_t>& lower,
    const Array<int64_t>& upper, const Array<int64_t>& column_lower,
    const Array<int64_t>& column_upper, double budget) {
  const Rows rows = RowsOf(starts, columns, coefficients, lower, upper,
                           column_lower, column_upper);
  nb::gil_scoped_release released;
  return Returned(Narrow(rows, budget));
}

}  // namespace
}  // namespace ledare::routing

NB_MODULE(_cpsat, module) {  // NOLINT: the name is Python's.
  namespace nb = ::nanobind;
  using ::ledare::routing::Conflict;
  using ::ledare::routing::Outcome;
  using ::ledare::routing::Solution;
  using ::ledare::routing::Solved;
  module.attr("BOX") = ::ledare::routing::kBox;
  module.attr("NO_LOWER") = ::ledare::routing::kNoLower;
  module.attr("NO_UPPER") = ::ledare::routing::kNoUpper;
  module.attr("WORK_LIMIT") = ::ledare::routing::kWorkLimit;
  nb::enum_<Outcome>(module, "Outcome")
      .value("OPTIMAL", Outcome::kOptimal)
      .value("INFEASIBLE", Outcome::kInfeasible)
      .value("UNANCHORED", Outcome::kUnanchored)
      .value("WORK_LIMIT", Outcome::kWorkLimit)
      .value("BUDGET", Outcome::kBudget);
  nb::class_<Solution>(module, "Solution")
      .def_ro("outcome", &Solution::outcome)
      .def_ro("objective", &Solution::objective)
      .def_prop_ro(
          "point",
          [](const Solution& solution) {
            return ::ledare::routing::View(solution.point);
          },
          nb::rv_policy::reference_internal)
      .def_ro("work", &Solution::work)
      .def_ro("conflicts", &Solution::conflicts);
  nb::class_<Solved>(module, "Solved")
      .def_ro("outcome", &Solved::outcome)
      .def_ro("level", &Solved::level)
      .def_prop_ro(
          "optima",
          [](const Solved& solved) {
            return ::ledare::routing::View(solved.optima);
          },
          nb::rv_policy::reference_internal)
      .def_prop_ro(
          "point",
          [](const Solved& solved) {
            return ::ledare::routing::View(solved.point);
          },
          nb::rv_policy::reference_internal)
      .def_ro("work", &Solved::work)
      .def_ro("conflicts", &Solved::conflicts)
      .def_ro("solves", &Solved::solves);
  nb::class_<Conflict>(module, "Conflict")
      .def_ro("outcome", &Conflict::outcome)
      .def_prop_ro(
          "rows",
          [](const Conflict& conflict) {
            return ::ledare::routing::View(conflict.rows);
          },
          nb::rv_policy::reference_internal)
      .def_ro("work", &Conflict::work)
      .def_ro("conflicts", &Conflict::conflicts)
      .def_ro("solves", &Conflict::solves);
  module.def("minimize", &::ledare::routing::MinimizeArrays);
  module.def("solve", &::ledare::routing::SolveArrays);
  module.def("narrow", &::ledare::routing::NarrowArrays);
}
