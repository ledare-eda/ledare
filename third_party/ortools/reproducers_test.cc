// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

// The reproducers of the three issues of CP-SAT 9.15's wrong answers whose
// fixes the pinned commit holds, of a creep that an earlier pin's propagation
// ran out of memory on, and of a solve's work that depended on the hash tables
// that its thread had allocated before, which a patch fixes (README.md), each
// solved as its report or its finding solved it: a version that answers as
// those did fails here.

#include <sys/resource.h>
#include <sys/wait.h>
#include <unistd.h>

#if defined(__APPLE__)
#include <libproc.h>
#endif

#include <algorithm>
#include <cerrno>
#include <chrono>
#include <csignal>
#include <cstdint>
#include <fstream>
#include <functional>
#include <iostream>
#include <limits>
#include <memory>
#include <new>
#include <set>
#include <sstream>
#include <string>
#include <thread>
#include <vector>

#include "absl/container/flat_hash_set.h"
#include "absl/status/status.h"
#include "absl/status/statusor.h"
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

struct Memory {
  uint64_t address_space;
  uint64_t resident;
};

absl::StatusOr<Memory> ProcessMemory(pid_t pid) {
  if (pid <= 0) return absl::InvalidArgumentError("not a process id");
#if defined(__APPLE__)
  proc_taskinfo info = {};
  const int size = static_cast<int>(sizeof(info));
  if (proc_pidinfo(pid, PROC_PIDTASKINFO, 0, &info, size) != size) {
    return absl::InternalError("proc_pidinfo could not read process memory");
  }
  return Memory{info.pti_virtual_size, info.pti_resident_size};
#elif defined(__linux__)
  uint64_t pages = 0;
  uint64_t resident = 0;
  std::ifstream statm("/proc/" + std::to_string(pid) + "/statm");
  const auto page_size = sysconf(_SC_PAGESIZE);
  if (!(statm >> pages >> resident) || page_size <= 0 || pages == 0 ||
      pages > std::numeric_limits<uint64_t>::max() / page_size ||
      resident > pages) {
    return absl::InternalError("could not read process memory from statm");
  }
  return Memory{pages * page_size, resident * page_size};
#else
#error "The reproducer's memory guard needs a native process-memory API"
#endif
}

#if defined(__linux__)
absl::Status LimitAddressSpace(uint64_t most) {
  rlimit limit = {};
  if (getrlimit(RLIMIT_AS, &limit) != 0) {
    return absl::ErrnoToStatus(errno, "getrlimit(RLIMIT_AS)");
  }
  // Keep any stricter inherited limit, and never raise a hard limit.
  limit.rlim_cur = std::min(limit.rlim_cur, static_cast<rlim_t>(most));
  limit.rlim_max = std::min(limit.rlim_max, limit.rlim_cur);
  if (setrlimit(RLIMIT_AS, &limit) != 0) {
    return absl::ErrnoToStatus(errno, "setrlimit(RLIMIT_AS)");
  }
  return absl::OkStatus();
}
#endif

absl::StatusOr<int> StopChild(pid_t pid) {
  // Keep the pid unreaped until after kill, so it cannot be reused. A
  // child that already exited remains ours; killing its zombie is harmless.
  if (kill(pid, SIGKILL) != 0 && errno != ESRCH) {
    return absl::ErrnoToStatus(errno, "kill");
  }
  int status = 0;
  pid_t reaped;
  do {
    reaped = waitpid(pid, &status, 0);
  } while (reaped < 0 && errno == EINTR);
  if (reaped != pid) return absl::ErrnoToStatus(errno, "reap guarded child");
  return status;
}

// Returns an exit status, with 2 for memory exhaustion. The parent watches
// resident growth on both OSes: Darwin's older RLIMIT_AS implementations do
// not enforce an allocation limit. Linux also retains the immediate address-
// space cap. Sampling every 5 ms bounds the creep practically, not exactly;
// neither the watchdog nor a failure to read memory can leave a child running.
absl::StatusOr<int> GuardedChild(
    const std::function<int()>& work, uint64_t growth,
    bool limit_address_space = true,
    std::chrono::milliseconds timeout = std::chrono::seconds(30),
    const std::function<absl::StatusOr<Memory>(pid_t)>& memory =
        ProcessMemory) {
  const auto baseline = memory(getpid());
  if (!baseline.ok()) return baseline.status();
  if (growth > std::numeric_limits<uint64_t>::max() - baseline->address_space) {
    return absl::InvalidArgumentError("memory budget overflow");
  }
  // A fork need not inherit the parent's resident set. Hold the child
  // before work until the parent has measured the child's own baseline.
  // Closing the pipe releases it without risking SIGPIPE in the parent.
  int gate[2];
  if (pipe(gate) != 0) return absl::ErrnoToStatus(errno, "pipe");
  const pid_t pid = fork();
  if (pid < 0) {
    const auto error = absl::ErrnoToStatus(errno, "fork");
    close(gate[0]);
    close(gate[1]);
    return error;
  }
  if (pid == 0) {
    close(gate[1]);
    char token;
    ssize_t received;
    do {
      received = read(gate[0], &token, 1);
    } while (received < 0 && errno == EINTR);
    close(gate[0]);
    if (received != 0) _exit(3);
#if defined(__linux__)
    if (limit_address_space) {
      const absl::Status limited =
          LimitAddressSpace(baseline->address_space + growth);
      if (!limited.ok()) {
        std::cerr << limited << std::endl;
        _exit(3);
      }
    }
#else
    (void)limit_address_space;
#endif
    try {
      _exit(work());
    } catch (const std::bad_alloc&) {
      _exit(2);
    }
  }
  close(gate[0]);
  const auto child_baseline = memory(pid);
  absl::Status initial;
  if (!child_baseline.ok()) {
    initial = child_baseline.status();
  } else if (growth >
             std::numeric_limits<uint64_t>::max() - child_baseline->resident) {
    initial = absl::InvalidArgumentError("memory budget overflow");
  }
  if (!initial.ok()) {
    const auto stopped = StopChild(pid);
    close(gate[1]);
    return stopped.ok() ? initial : stopped.status();
  }
  close(gate[1]);
  // Keep the pid unreaped while inspecting it, so it cannot be reused.
  const auto end = std::chrono::steady_clock::now() + timeout;
  absl::Status stopped;
  for (;;) {
    int status = 0;
    const pid_t waited = waitpid(pid, &status, WNOHANG);
    if (waited < 0 && errno == EINTR) continue;
    if (waited < 0) return absl::ErrnoToStatus(errno, "waitpid");
    if (waited == pid) {
      if (!WIFEXITED(status)) {
        return absl::InternalError("guarded child died from a signal");
      }
      if (WEXITSTATUS(status) == 3) {
        return absl::InternalError("could not prepare guarded child");
      }
      return WEXITSTATUS(status);
    }
    const auto used = memory(pid);
    if (!used.ok()) {
      // proc_pidinfo may fail for a child that just exited. Inspect its
      // exit status after reaping; a live unreadable child must be stopped.
      stopped = used.status();
    } else if (used->resident > child_baseline->resident + growth) {
      stopped = absl::ResourceExhaustedError("resident-memory growth limit");
    } else if (std::chrono::steady_clock::now() >= end) {
      stopped =
          absl::DeadlineExceededError("guarded child exceeded its deadline");
    } else {
      std::this_thread::sleep_for(std::chrono::milliseconds(5));
      continue;
    }
    const auto reaped = StopChild(pid);
    if (!reaped.ok()) return reaped.status();
    status = *reaped;
    if (!used.ok() && WIFEXITED(status) && WEXITSTATUS(status) != 3) {
      return WEXITSTATUS(status);
    }
    if (absl::IsResourceExhausted(stopped)) return 2;
    return stopped;
  }
}

// The solver's correctness and work assertions run inside the memory guard.
int InfeasibleWithinAUnit(const CpModelProto& model,
                          const SatParameters& parameters) {
  const auto result = GuardedChild(
      [&] {
        const CpSolverResponse response =
            operations_research::sat::SolveWithParameters(model, parameters);
        return response.status() == CpSolverStatus::INFEASIBLE &&
                       response.deterministic_time() < 1
                   ? 0
                   : 1;
      },
      uint64_t{1} << 30);
  EXPECT_TRUE(result.ok()) << result.status();
  return result.value_or(-1);
}

TEST(ReproducersTest,
     MemoryGuardStopsResidentGrowthWithoutAnAddressSpaceLimit) {
  const auto result = GuardedChild(
      [] {
        // Volatile writes commit pages, rather than merely reserving virtual
        // space, and keep them resident until the watchdog stops the child.
        const std::unique_ptr<volatile char[]> bytes(
            new volatile char[64 << 20]);
        for (int i = 0; i < (64 << 20); ++i) bytes[i] = 1;
        for (;;) pause();
        return 0;
      },
      32 << 20, false, std::chrono::seconds(30),
      [](pid_t pid) -> absl::StatusOr<Memory> {
        auto used = ProcessMemory(pid);
        // Make the parent's RSS larger than the child's allocation on any
        // host, so comparing against the parent would miss the growth.
        if (used.ok() && pid == getpid()) used->resident += 128 << 20;
        return used;
      });
  ASSERT_TRUE(result.ok()) << result.status();
  EXPECT_EQ(*result, 2);
}

TEST(ReproducersTest, MemoryGuardFailsClosedAndReapsWhenMeasurementFails) {
  // Both the initial baseline and a later monitoring sample can fail.
  for (const int readable : {0, 1}) {
    pid_t child = 0;
    int samples = 0;
    const auto result = GuardedChild(
        [] {
          for (;;) pause();
          return 0;
        },
        32 << 20, false, std::chrono::seconds(30),
        [&](pid_t pid) -> absl::StatusOr<Memory> {
          if (pid == getpid()) return ProcessMemory(pid);
          child = pid;
          if (samples++ < readable) return ProcessMemory(pid);
          return absl::UnavailableError("test: cannot measure child");
        });
    EXPECT_TRUE(absl::IsUnavailable(result.status())) << result.status();
    ASSERT_GT(child, 0);
    int status = 0;
    EXPECT_EQ(waitpid(child, &status, WNOHANG), -1);
    EXPECT_EQ(errno, ECHILD);
  }
}

TEST(ReproducersTest, MemoryGuardBoundsTimeAndKeepsExitStatus) {
  const auto exited = GuardedChild([] { return 1; }, 32 << 20, false);
  ASSERT_TRUE(exited.ok()) << exited.status();
  EXPECT_EQ(*exited, 1);
  const auto expired = GuardedChild(
      [] {
        for (;;) pause();
        return 0;
      },
      32 << 20, false, std::chrono::milliseconds(50));
  EXPECT_TRUE(absl::IsDeadlineExceeded(expired.status())) << expired.status();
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
  // Default CP-SAT parameters (with probing on) as documented in README.md.
  EXPECT_EQ(InfeasibleWithinAUnit(
                model, Parameters("num_workers: 1 max_deterministic_time: 10 "
                                  "permute_variable_randomly: false "
                                  "permute_presolve_constraint_order: false "
                                  "use_absl_random: false")),
            0)
      << "1: not infeasible within a unit of work; 2: out of memory";
  // Metric-solve parameters (linearization_level: 2,
  // keep_all_feasible_solutions_in_presolve: true) at probing levels 2 and 0.
  for (const int probing_level : {2, 0}) {
    SatParameters parameters = Parameters(
        "num_workers: 1 random_seed: 1 permute_variable_randomly: false "
        "permute_presolve_constraint_order: false use_absl_random: false "
        "cp_model_presolve: true "
        "keep_all_feasible_solutions_in_presolve: true "
        "linearization_level: 2 use_objective_lb_search: true "
        "absolute_gap_limit: 0 relative_gap_limit: 0 "
        "max_deterministic_time: 10 max_number_of_conflicts: 100000");
    parameters.set_cp_model_probing_level(probing_level);
    EXPECT_EQ(InfeasibleWithinAUnit(model, parameters), 0)
        << "probing_level=" << probing_level
        << "; 1: not infeasible within a unit of work; 2: out of memory";
  }
}

// One of the metric solve's first solves that crept so (README.md): the rows
// of `Constraints` that a probe built, the same three rows among others, as
// the metric solve (ledare/layout/routing/lowering/solve/cpsat.cc) solves them.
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
  for (const int probing_level : {2, 0}) {
    SatParameters parameters = Parameters(
        "num_workers: 1 random_seed: 1 permute_variable_randomly: false "
        "permute_presolve_constraint_order: false use_absl_random: false "
        "cp_model_presolve: true "
        "keep_all_feasible_solutions_in_presolve: true "
        "linearization_level: 2 use_objective_lb_search: true "
        "absolute_gap_limit: 0 relative_gap_limit: 0 "
        "max_deterministic_time: 10 max_number_of_conflicts: 100000");
    parameters.set_cp_model_probing_level(probing_level);
    EXPECT_EQ(InfeasibleWithinAUnit(model, parameters), 0)
        << "probing_level=" << probing_level
        << "; 1: not infeasible within a unit of work; 2: out of memory";
  }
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
// (ledare/layout/routing/lowering/solve/cpsat.cc) solves them: the pin's sum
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
