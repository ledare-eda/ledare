// The reproducers of the three issues of CP-SAT 9.15's wrong answers whose
// fixes the pinned commit holds, of a creep that an earlier pin's propagation
// ran out of memory on, and of a solve's work that depended on the hash tables
// that its thread had allocated before, which a patch fixes (README.md), each
// solved as its report or its finding solved it: a version that answers as
// those did fails here.

#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

#include <cstdint>
#include <fstream>
#include <limits>
#include <memory>
#include <new>
#include <set>
#include <sstream>
#include <string>
#include <thread>
#include <vector>

#include "absl/container/flat_hash_set.h"
#include "google/protobuf/text_format.h"
#include "gtest/gtest.h"
#include "ortools/sat/cp_model.pb.h"
#include "ortools/sat/cp_model_solver.h"
#include "ortools/sat/sat_parameters.pb.h"
#include "rules_cc/cc/runfiles/runfiles.h"

namespace {

using ::operations_research::sat::CpModelProto;
using ::operations_research::sat::CpSolverResponse;
using ::operations_research::sat::CpSolverStatus;
using ::operations_research::sat::SatParameters;
using ::rules_cc::cc::runfiles::Runfiles;

CpModelProto Read(const std::string& location) {
  std::string error;
  const std::unique_ptr<Runfiles> runfiles(Runfiles::CreateForTest(&error));
  EXPECT_NE(runfiles, nullptr) << error;
  std::ifstream in(runfiles->Rlocation(location), std::ios::binary);
  std::stringstream bytes;
  bytes << in.rdbuf();
  CpModelProto model;
  EXPECT_TRUE(model.ParseFromString(bytes.str())) << location;
  return model;
}

SatParameters Parameters(const std::string& text) {
  SatParameters parameters;
  EXPECT_TRUE(google::protobuf::TextFormat::ParseFromString(text, &parameters));
  return parameters;
}

// google/or-tools#5552: dual reductions in presolve gave a wrong optimum, 3
// at (t0, t1) = (3, 4) where (4, 3) costs 1. The report's model, from its
// Python, with one worker and otherwise CP-SAT's defaults.
TEST(ReproducersTest, Issue5552DualReductionsKeepTheOptimum) {
  CpModelProto model;
  ASSERT_TRUE(google::protobuf::TextFormat::ParseFromString(
      R"pb(
        # t0, t1, d, a, e0, l0, e1, l1.
        variables { domain: [ 1, 4 ] }
        variables { domain: [ 0, 4 ] }
        variables { domain: [ -4, 4 ] }
        variables { domain: [ 0, 4 ] }
        variables { domain: [ 0, 4 ] }
        variables { domain: [ 0, 4 ] }
        variables { domain: [ 0, 4 ] }
        variables { domain: [ 0, 4 ] }
        # d == t1 - t0.
        constraints {
          linear {
            vars: [ 2, 1, 0 ]
            coeffs: [ 1, -1, 1 ]
            domain: [ 0, 0 ]
          }
        }
        # a == |d|.
        constraints {
          lin_max {
            target { vars: 3 coeffs: 1 }
            exprs { vars: 2 coeffs: 1 }
            exprs { vars: 2 coeffs: -1 }
          }
        }
        # a >= 1.
        constraints {
          linear {
            vars: 3
            coeffs: 1
            domain: [ 1, 9223372036854775807 ]
          }
        }
        # t0 - 4 == l0 - e0, t1 - 4 == l1 - e1.
        constraints {
          linear {
            vars: [ 0, 5, 4 ]
            coeffs: [ 1, -1, 1 ]
            domain: [ 4, 4 ]
          }
        }
        constraints {
          linear {
            vars: [ 1, 7, 6 ]
            coeffs: [ 1, -1, 1 ]
            domain: [ 4, 4 ]
          }
        }
        objective {
          vars: [ 4, 5, 6, 7 ]
          coeffs: [ 3, 5, 1, 5 ]
        }
      )pb",
      &model));
  const CpSolverResponse response =
      operations_research::sat::SolveWithParameters(
          model, Parameters("num_workers: 1"));
  ASSERT_EQ(response.status(), CpSolverStatus::OPTIMAL);
  EXPECT_EQ(response.objective_value(), 1);
}

// google/or-tools#5293: an int where the coefficients are int64 let presolve
// overflow and certify a wrong optimum. The reporter's model cut down to 192
// constraints, on which 9.15 called 1,834,217 optimal, where it is 1,738,487.
TEST(ReproducersTest, Issue5293PresolveDoesntOverflow) {
  const CpModelProto model =
      Read("ortools_issue_5293/file/repro-192-constraints.pb");
  const CpSolverResponse response =
      operations_research::sat::SolveWithParameters(
          model, Parameters("num_workers: 1 random_seed: 1"));
  ASSERT_EQ(response.status(), CpSolverStatus::OPTIMAL);
  EXPECT_EQ(response.objective_value(), 1738487);
}

// google/or-tools#5564: the linear and at-most-one presolve called a
// feasible model infeasible. The reporter's model, which 9.15 called
// infeasible with presolve and solves without it.
TEST(ReproducersTest, Issue5564PresolveKeepsAFeasibleModelFeasible) {
  const CpModelProto model = Read("ortools_issue_5564/model.pb");
  for (const bool presolve : {false, true}) {
    SatParameters parameters =
        Parameters("num_workers: 1 random_seed: 42 max_deterministic_time: 60");
    parameters.set_cp_model_presolve(presolve);
    const CpSolverResponse response =
        operations_research::sat::SolveWithParameters(model, parameters);
    EXPECT_EQ(response.status(), CpSolverStatus::OPTIMAL)
        << "presolve " << presolve;
  }
}

// Solves `model` in a child process whose address space may grow by a
// gibibyte at most, so that a version that creeps fails there rather than
// taking the machine's memory: 0 where the solve is infeasible within a unit of
// its work, 1 where it isn't, 2 where it ran out of memory.
int InfeasibleWithinAUnit(const CpModelProto& model,
                          const SatParameters& parameters) {
  const pid_t pid = fork();
  if (pid < 0) return -1;
  if (pid == 0) {
    int64_t pages = 0;
    std::ifstream statm("/proc/self/statm");
    statm >> pages;
    const rlim_t most =
        static_cast<rlim_t>(pages * sysconf(_SC_PAGESIZE)) + (rlim_t{1} << 30);
    const rlimit limit = {most, most};
    setrlimit(RLIMIT_AS, &limit);
    try {
      const CpSolverResponse response =
          operations_research::sat::SolveWithParameters(model, parameters);
      _exit(response.status() == CpSolverStatus::INFEASIBLE &&
                    response.deterministic_time() < 1
                ? 0
                : 1);
    } catch (const std::bad_alloc&) {
      _exit(2);
    }
  }
  int status = 0;
  if (waitpid(pid, &status, 0) != pid || !WIFEXITED(status)) return -1;
  return WEXITSTATUS(status);
}

// Three rows whose sum is 0 >= 4, which raise each other's lower bounds by 2
// a round: 1506bf8c8's level-zero propagation, in presolve's probing, crept
// across the domains of +-2^31, keeping a reason for each bound that it
// pushed and counting none of its work, until it ran out of memory in 3 s
// here (README.md, "A level-zero propagation that crept across the box").
// With one worker and otherwise CP-SAT's defaults, but the random orders that
// it turns on where it finds itself in a test (TEST_TMPDIR), under which its
// search took 10 units on these rows in one run of ten.
TEST(ReproducersTest, LevelZeroPropagationThatCreepsEnds) {
  CpModelProto model;
  ASSERT_TRUE(google::protobuf::TextFormat::ParseFromString(
      R"pb(
        # x, y, z.
        variables { domain: [ -2147483648, 2147483648 ] }
        variables { domain: [ -2147483648, 2147483648 ] }
        variables { domain: [ -2147483648, 2147483648 ] }
        # x >= y.
        constraints {
          linear {
            vars: [ 0, 1 ]
            coeffs: [ 1, -1 ]
            domain: [ 0, 9223372036854775807 ]
          }
        }
        # y >= z + 2.
        constraints {
          linear {
            vars: [ 1, 2 ]
            coeffs: [ 1, -1 ]
            domain: [ 2, 9223372036854775807 ]
          }
        }
        # x + y == 2z.
        constraints {
          linear {
            vars: [ 0, 1, 2 ]
            coeffs: [ 1, 1, -2 ]
            domain: [ 0, 0 ]
          }
        }
      )pb",
      &model));
  EXPECT_EQ(InfeasibleWithinAUnit(
                model, Parameters("num_workers: 1 max_deterministic_time: 10 "
                                  "permute_variable_randomly: false "
                                  "permute_presolve_constraint_order: false "
                                  "use_absl_random: false")),
            0)
      << "1: not infeasible within a unit of work; 2: out of memory";
}

// One of the metric solve's first solves that crept so (README.md): the rows
// of `Constraints` that a probe built, the same three rows among others, as
// the metric solve (ic/ledare/layout/routing/lowering/cpsat.cc) solves them.
TEST(ReproducersTest, AMetricSolveThatCreepsEnds) {
  CpModelProto model;
  ASSERT_TRUE(google::protobuf::TextFormat::ParseFromString(
      R"pb(
        # r1, r2, zero, a, b, g.
        variables { domain: [ -2147483648, 2147483648 ] }
        variables { domain: [ -2147483648, 2147483648 ] }
        variables { domain: [ -2147483648, 2147483648 ] }
        variables { domain: [ -2147483648, 2147483648 ] }
        variables { domain: [ -2147483648, 2147483648 ] }
        variables { domain: [ -2147483648, 2147483648 ] }
        # r2 - b >= 2, r1 = r2 as two rows, r2 + r1 == 2b.
        constraints {
          linear {
            vars: [ 1, 4 ]
            coeffs: [ 1, -1 ]
            domain: [ 2, 9223372036854775807 ]
          }
        }
        constraints {
          linear {
            vars: [ 0, 1 ]
            coeffs: [ 1, -1 ]
            domain: [ 0, 9223372036854775807 ]
          }
        }
        constraints {
          linear {
            vars: [ 1, 0 ]
            coeffs: [ 1, -1 ]
            domain: [ 0, 9223372036854775807 ]
          }
        }
        constraints {
          linear {
            vars: [ 1, 0, 4 ]
            coeffs: [ 1, 1, -2 ]
            domain: [ 0, 0 ]
          }
        }
        # g >= |r1 - a|, zero == 0.
        constraints {
          linear {
            vars: [ 5, 0, 3 ]
            coeffs: [ 1, -1, 1 ]
            domain: [ 0, 9223372036854775807 ]
          }
        }
        constraints {
          linear {
            vars: [ 5, 0, 3 ]
            coeffs: [ 1, 1, -1 ]
            domain: [ 0, 9223372036854775807 ]
          }
        }
        constraints {
          linear {
            vars: [ 2 ]
            coeffs: [ 1 ]
            domain: [ 0, 0 ]
          }
        }
        objective {
          vars: [ 3 ]
          coeffs: [ -1 ]
        }
      )pb",
      &model));
  EXPECT_EQ(
      InfeasibleWithinAUnit(
          model,
          Parameters(
              "num_workers: 1 random_seed: 1 permute_variable_randomly: false "
              "permute_presolve_constraint_order: false use_absl_random: false "
              "cp_model_presolve: true "
              "keep_all_feasible_solutions_in_presolve: true "
              "linearization_level: 2 use_objective_lb_search: true "
              "absolute_gap_limit: 0 relative_gap_limit: 0 "
              "max_deterministic_time: 10 max_number_of_conflicts: 100000")),
      0)
      << "1: not infeasible within a unit of work; 2: out of memory";
}

// A metric solve's work, its deterministic time, the same whatever hash
// tables its thread allocated before (README.md, "Patches",
// deterministic_time_order.patch): abseil seeds each table's iteration order
// from a count of the tables that its thread allocated before it, and
// presolve's FindBigVerticalLinearOverlap added an amount for each constraint
// of a variable in the order of a hash set, amounts that differ with the
// constraint's enforcement literals, whose floating-point sum depends on their
// order where it crosses a power of two. The rows x - y_i >= i + 1 for 23
// values of i, every other under a literal of its own, and z_j - w_j >= j for
// 8 values of j, over the box, solved as the metric solve
// (ic/ledare/layout/routing/lowering/cpsat.cc) solves them: the pin's sum
// crosses 2^-12 among x's rows, and its work takes two values, in 88 of the
// 256 states and in 168. Each state is a thread of its own, whose count starts
// at 0, which allocates t tables, t below 256, every value of the byte that
// abseil's seed takes of the count (it keeps 5 bits of it), and then a table
// of 16 ints, whose order shows that the states differ, before it solves.
TEST(ReproducersTest, AMetricSolvesWorkDoesntDependOnTheThreadsTables) {
  constexpr int64_t kBox = int64_t{1} << 31;
  CpModelProto model;
  const auto variable = [&](int64_t lower, int64_t upper) {
    auto* proto = model.add_variables();
    proto->add_domain(lower);
    proto->add_domain(upper);
    return model.variables_size() - 1;
  };
  const auto at_least = [&](int a, int b, int64_t lower, int literal) {
    auto* constraint = model.add_constraints();
    if (literal >= 0) constraint->add_enforcement_literal(literal);
    auto* linear = constraint->mutable_linear();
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
  const SatParameters parameters = Parameters(
      "num_workers: 1 random_seed: 1 permute_variable_randomly: false "
      "permute_presolve_constraint_order: false use_absl_random: false "
      "cp_model_presolve: true keep_all_feasible_solutions_in_presolve: true "
      "linearization_level: 2 use_objective_lb_search: true "
      "absolute_gap_limit: 0 relative_gap_limit: 0 "
      "max_deterministic_time: 10 max_number_of_conflicts: 100000");
  // Each state's work, and the order of its table of 16 ints.
  std::set<double> works;
  std::set<std::vector<int>> orders;
  for (int t = 0; t < 256; ++t) {
    std::thread([&] {
      for (int i = 0; i < t; ++i) {
        const absl::flat_hash_set<int> table = {1, 2};
      }
      absl::flat_hash_set<int> table;
      for (int i = 0; i < 16; ++i) table.insert(i);
      orders.insert(std::vector<int>(table.begin(), table.end()));
      const CpSolverResponse response =
          operations_research::sat::SolveWithParameters(model, parameters);
      EXPECT_EQ(response.status(), CpSolverStatus::OPTIMAL);
      works.insert(response.deterministic_time());
    }).join();
  }
  EXPECT_GT(orders.size(), 1) << "the states don't differ";
  EXPECT_EQ(works.size(), 1) << "the work differs between the states";
}

}  // namespace
