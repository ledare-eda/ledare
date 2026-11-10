// The reproducers of the three issues of CP-SAT 9.15's wrong answers whose
// fixes the pinned commit holds (README.md), each solved as its report solved
// it: a version that answers as 9.15 did fails here.

#include <fstream>
#include <memory>
#include <sstream>
#include <string>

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

}  // namespace
