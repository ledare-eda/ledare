// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

// Direct SMP/KLU unit tests for klu_refactor_rgrowth.patch.
//
// Exercises invariants that high-level SPICE decks alone can mask:
// 1. Common->tol restoration immediately after SMPluFac / SMPreorder returns
//    (before any later SMPreorder reloads pivrel), on both success and error.
// 2. OOM (KLU_OUT_OF_MEMORY) fault injection inside replacement klu_factor
//    (on rung 0 and on an escalated rung): KLUmatrixNumeric stays non-NULL,
//    E_NOMEM and Common->status == KLU_OUT_OF_MEMORY are preserved, Common->tol
//    is restored, and a subsequent SMPluFac recovers cleanly with zero null
//    refactors.
// 3. Replacement-factorization singularity: a 3x3 matrix that passes
//    klu_refactor with severe pivot growth, enters klu_refactor_check_rgrowth,
//    and fails with KLU_SINGULAR inside replacement klu_factor.
// 4. Exhausted ladder with severe growth (N=56, eps=1.0 vs N=26, eps=1.0):
//    corrupted solves are rejected via SMPsolve's residual check (E_BADMATRIX)
//    including on repeated SMPluFac calls where rg >= KLUrgrowthFloor, while
//    accurate solves with small rgrowth pass.
// 5. Diagnostic failure (non-finite rgrowth) and zero rgrowth (overflowed U):
//    kept distinct from positive measured growth and never set KLUrgrowthFloor
//    to 0.0.

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ngspice/config.h"
#include "ngspice/iferrmsg.h"
#include "ngspice/klu.h"
#include "ngspice/smpdefs.h"
#include "ngspice/sperror.h"

#define CHECK(cond)                                                          \
  do {                                                                       \
    if (!(cond)) {                                                           \
      fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond);        \
      return 1;                                                              \
    }                                                                        \
  } while (0)

static klu_common* g_oom_common = NULL;
static double g_oom_target_tol = -1.0;
static int g_oom_remaining = 0;

static void* FaultInjectMalloc(size_t size) {
  if (g_oom_remaining > 0 && g_oom_common != NULL &&
      (g_oom_target_tol < 0.0 || g_oom_common->tol == g_oom_target_tol)) {
    g_oom_remaining--;
    return NULL;
  }
  return malloc(size);
}

static void* FaultInjectCalloc(size_t count, size_t size) {
  if (g_oom_remaining > 0 && g_oom_common != NULL &&
      (g_oom_target_tol < 0.0 || g_oom_common->tol == g_oom_target_tol)) {
    g_oom_remaining--;
    return NULL;
  }
  return calloc(count, size);
}

static void ArmOom(KLUmatrix* klu, double target_tol, int count) {
  g_oom_common = klu->KLUmatrixCommon;
  g_oom_target_tol = target_tol;
  g_oom_remaining = count;
  klu->KLUmatrixCommon->malloc_memory = FaultInjectMalloc;
  klu->KLUmatrixCommon->calloc_memory = FaultInjectCalloc;
}

static void DisarmOom(KLUmatrix* klu) {
  g_oom_remaining = 0;
  g_oom_target_tol = -1.0;
  g_oom_common = NULL;
  klu->KLUmatrixCommon->malloc_memory = malloc;
  klu->KLUmatrixCommon->calloc_memory = calloc;
}

static int InitDenseMatrix(SMPmatrix* mat, int n) {
  memset(mat, 0, sizeof(*mat));
  mat->CKTkluMODE = CKTkluON;
  mat->CKTkluMemGrowFactor = 1.2;
  if (SMPnewMatrix(mat, n) != 0) {
    return 1;
  }
  for (int i = 1; i <= n; i++) {
    for (int j = 1; j <= n; j++) {
      (void)SMPmakeElt(mat, i, j);
    }
  }
  SMPconvertCOOtoCSC(mat);
  mat->SMPkluMatrix->KLUloadDiagGmin = 0;
  if (SMPpreOrder(mat) != 0) {
    SMPdestroy(mat);
    return 1;
  }
  return 0;
}

static void FillDense(SMPmatrix* mat, int n, const double* row_major) {
  KLUmatrix* klu = mat->SMPkluMatrix;
  for (int col = 0; col < n; col++) {
    for (int p = klu->KLUmatrixAp[col]; p < klu->KLUmatrixAp[col + 1]; p++) {
      int row = klu->KLUmatrixAi[p];
      klu->KLUmatrixAx[p] = row_major[row * n + col];
    }
  }
}

static void FillWilkinson(double* a, int n, double eps) {
  for (int i = 0; i < n; i++) {
    for (int j = 0; j < n; j++) {
      if (i == j) {
        a[i * n + j] = eps;
      } else if (j == n - 1) {
        a[i * n + j] = 1.0;
      } else if (i > j) {
        a[i * n + j] = -1.0;
      } else {
        a[i * n + j] = 1.0e-25;
      }
    }
  }
}

static int TestTolRestoredImmediatelyAfterEscalation(void) {
  const int n = 26;
  SMPmatrix mat;
  double* a = (double*)malloc((size_t)(n * n) * sizeof(double));
  CHECK(a != NULL);
  CHECK(InitDenseMatrix(&mat, n) == 0);
  KLUmatrix* klu = mat.SMPkluMatrix;

  // Start strictly diagonally dominant (eps = 100.0) at stock pivrel = 1e-3 so
  // SMPreorder keeps diagonal pivots with healthy rgrowth (> 0.5).
  FillWilkinson(a, n, 100.0);
  FillDense(&mat, n, a);
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
  CHECK(klu->KLUmatrixCommon->tol == 1e-3);
  CHECK(klu->KLUrgrowthCheckResidual == 0);

  // Drop diagonal to 0.15 -> SMPluFac must escalate through 0.1 to 0.5 and
  // restore Common->tol == 1e-3 immediately on return (no intervening
  // SMPreorder).
  FillWilkinson(a, n, 0.15);
  FillDense(&mat, n, a);
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
  CHECK(klu->KLUmatrixCommon->tol == 1e-3);
  CHECK(klu->KLUrgrowthCheckResidual == 0);
  CHECK(klu_rgrowth(klu->KLUmatrixAp, klu->KLUmatrixAi, klu->KLUmatrixAx,
                    klu->KLUmatrixSymbolic, klu->KLUmatrixNumeric,
                    klu->KLUmatrixCommon) != 0);
  CHECK(klu->KLUmatrixCommon->rgrowth >= 1e-2);

  // Repeat with an explicit non-default pivrel = 0.05.
  FillWilkinson(a, n, 100.0);
  FillDense(&mat, n, a);
  CHECK(SMPreorder(&mat, 1e-13, 0.05, 0.0) == 0);
  CHECK(klu->KLUmatrixCommon->tol == 0.05);
  FillWilkinson(a, n, 0.15);
  FillDense(&mat, n, a);
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
  CHECK(klu->KLUmatrixCommon->tol == 0.05);

  // Direct SMPreorder escalation also restores Common->tol immediately.
  FillWilkinson(a, n, 0.15);
  FillDense(&mat, n, a);
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
  CHECK(klu->KLUmatrixCommon->tol == 1e-3);
  CHECK(klu->KLUrgrowthCheckResidual == 0);

  SMPdestroy(&mat);
  free(a);

  // Also test the top ladder rung (tol = 1.0) in SMPluFac (N = 56, eps = 0.55)
  // with explicit pivrel = 0.5 restored immediately on return.
  {
    const int n56 = 56;
    SMPmatrix mat56;
    double* a56 = (double*)malloc((size_t)(n56 * n56) * sizeof(double));
    CHECK(a56 != NULL);
    CHECK(InitDenseMatrix(&mat56, n56) == 0);
    KLUmatrix* klu56 = mat56.SMPkluMatrix;

    FillWilkinson(a56, n56, 100.0);
    FillDense(&mat56, n56, a56);
    CHECK(SMPreorder(&mat56, 1e-13, 0.5, 0.0) == 0);
    CHECK(klu56->KLUmatrixCommon->tol == 0.5);

    FillWilkinson(a56, n56, 0.55);
    FillDense(&mat56, n56, a56);
    CHECK(SMPluFac(&mat56, 1e-13, 0.0) == 0);
    CHECK(klu56->KLUmatrixCommon->tol == 0.5);
    CHECK(klu56->KLUrgrowthCheckResidual == 0);
    CHECK(klu_rgrowth(klu56->KLUmatrixAp, klu56->KLUmatrixAi,
                      klu56->KLUmatrixAx, klu56->KLUmatrixSymbolic,
                      klu56->KLUmatrixNumeric, klu56->KLUmatrixCommon) != 0);
    CHECK(klu56->KLUmatrixCommon->rgrowth >= 1e-2);

    SMPdestroy(&mat56);
    free(a56);
  }
  return 0;
}

static int TestOomDuringReplacementKeepsNumericAndReportsEnomem(void) {
  // Subtest A: OOM on rung 0 (saved_tol) in decaying-diagonal 2x2.
  {
    SMPmatrix mat;
    const double a0[4] = {20.0, 10.0, 10.0, 10.0};
    const double a1[4] = {1e-17, 10.0, 10.0, 10.0};
    double rhs[3] = {0.0, 10.0, 20.0};
    double spare[3] = {0.0, 0.0, 0.0};

    CHECK(InitDenseMatrix(&mat, 2) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;
    FillDense(&mat, 2, a0);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
    klu_numeric* prev_numeric = klu->KLUmatrixNumeric;
    CHECK(prev_numeric != NULL);

    FillDense(&mat, 2, a1);
    ArmOom(klu, -1.0, 1);
    int rc = SMPluFac(&mat, 1e-13, 0.0);
    DisarmOom(klu);

    CHECK(rc == E_NOMEM);
    CHECK(klu->KLUmatrixCommon->status == KLU_OUT_OF_MEMORY);
    CHECK(klu->KLUmatrixNumeric == prev_numeric);
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    CHECK(klu->KLUrgrowthFloor >= 1e-4);

    // Retry SMPluFac directly (no SMPreorder): must succeed cleanly on the
    // preserved Numeric object and solve accurately.
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    CHECK(klu->KLUmatrixNumeric != NULL);
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    SMPsolve(&mat, rhs, spare);
    CHECK(klu->KLUsolveError == 0);
    CHECK(fabs(rhs[1] - 1.0) < 1e-12);
    CHECK(fabs(rhs[2] - 1.0) < 1e-12);
    SMPdestroy(&mat);
  }

  // Subtest B: OOM on escalated rung tol = 0.5 (after saved_tol and 0.1
  // succeeded on N = 26, eps = 0.15).
  {
    const int n = 26;
    SMPmatrix mat;
    double* a = (double*)malloc((size_t)(n * n) * sizeof(double));
    CHECK(a != NULL);
    CHECK(InitDenseMatrix(&mat, n) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;

    FillWilkinson(a, n, 100.0);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);

    FillWilkinson(a, n, 0.15);
    FillDense(&mat, n, a);
    ArmOom(klu, 0.5, 1);
    int rc = SMPluFac(&mat, 1e-13, 0.0);
    DisarmOom(klu);

    CHECK(rc == E_NOMEM);
    CHECK(klu->KLUmatrixCommon->status == KLU_OUT_OF_MEMORY);
    CHECK(klu->KLUmatrixNumeric != NULL);
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);

    // Next SMPluFac recovers cleanly.
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    CHECK(klu_rgrowth(klu->KLUmatrixAp, klu->KLUmatrixAi, klu->KLUmatrixAx,
                      klu->KLUmatrixSymbolic, klu->KLUmatrixNumeric,
                      klu->KLUmatrixCommon) != 0);
    CHECK(klu->KLUmatrixCommon->rgrowth >= 1e-2);

    SMPdestroy(&mat);
    free(a);
  }
  return 0;
}

static int TestSingularDuringReplacementFactorization(void) {
  SMPmatrix mat;
  const double a0[9] = {10.0, 1.0, 1.0, 1.0, 10.0, 1.0, 1.0, 1.0, 10.0};
  // Stale diagonal pivots (0,1,2) in klu_refactor produce non-zero U22 = +4
  // with rgrowth ~ 3e-17, entering klu_refactor_check_rgrowth; fresh pivoting
  // in replacement klu_factor discovers exact rank deficiency (KLU_SINGULAR).
  const double a1[9] = {3e-17, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 2.0};

  CHECK(InitDenseMatrix(&mat, 3) == 0);
  KLUmatrix* klu = mat.SMPkluMatrix;
  FillDense(&mat, 3, a0);
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
  klu_numeric* prev_numeric = klu->KLUmatrixNumeric;
  CHECK(prev_numeric != NULL);

  // Confirm klu_refactor itself returns TRUE with severe pivot growth, so
  // SMPluFac genuinely enters klu_refactor_check_rgrowth.
  FillDense(&mat, 3, a1);
  CHECK(klu_refactor(klu->KLUmatrixAp, klu->KLUmatrixAi, klu->KLUmatrixAx,
                     klu->KLUmatrixSymbolic, klu->KLUmatrixNumeric,
                     klu->KLUmatrixCommon) != 0);
  CHECK(klu_rgrowth(klu->KLUmatrixAp, klu->KLUmatrixAi, klu->KLUmatrixAx,
                    klu->KLUmatrixSymbolic, klu->KLUmatrixNumeric,
                    klu->KLUmatrixCommon) != 0);
  CHECK(klu->KLUmatrixCommon->rgrowth < 1e-4);

  int rc = SMPluFac(&mat, 1e-13, 0.0);
  CHECK(rc == E_SINGULAR);
  CHECK(klu->KLUmatrixCommon->status == KLU_SINGULAR);
  CHECK(klu->KLUmatrixNumeric == prev_numeric);
  CHECK(klu->KLUmatrixCommon->tol == 1e-3);

  SMPdestroy(&mat);
  return 0;
}

static int TestExhaustedLadderChecksResidual(void) {
  // Subtest A: N = 56, eps = 1.0 exhausts the ladder at rgrowth ~ 2.78e-17
  // and produces a corrupted solve; SMPsolve must report E_BADMATRIX on both
  // the initial exhausted-ladder solve and on a repeated SMPluFac call where
  // rg >= KLUrgrowthFloor.
  {
    const int n = 56;
    SMPmatrix mat;
    double* a = (double*)malloc((size_t)(n * n) * sizeof(double));
    double* rhs = (double*)calloc((size_t)(n + 1), sizeof(double));
    double* spare = (double*)calloc((size_t)(n + 1), sizeof(double));
    CHECK(a != NULL && rhs != NULL && spare != NULL);
    CHECK(InitDenseMatrix(&mat, n) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;

    FillWilkinson(a, n, 100.0);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);

    FillWilkinson(a, n, 1.0);
    FillDense(&mat, n, a);
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    CHECK(klu->KLUrgrowthCheckResidual == 1);
    CHECK(klu->KLUrgrowthFloor > 0.0);

    rhs[1] = 2.0;
    rhs[n] = 1.0;
    SMPsolve(&mat, rhs, spare);
    CHECK(klu->KLUsolveError == E_BADMATRIX);

    // Repeat SMPluFac (now rg >= KLUrgrowthFloor, but rg < 1e-4): residual
    // check must stay armed and keep rejecting the corrupted solve.
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    CHECK(klu->KLUrgrowthCheckResidual == 1);
    memset(rhs, 0, (size_t)(n + 1) * sizeof(double));
    rhs[1] = 2.0;
    rhs[n] = 1.0;
    SMPsolve(&mat, rhs, spare);
    CHECK(klu->KLUsolveError == E_BADMATRIX);

    SMPdestroy(&mat);
    free(a);
    free(rhs);
    free(spare);
  }

  // Subtest B: N = 26, eps = 1.0 exhausts the ladder at rgrowth ~ 2.98e-8
  // (< 1e-4), but its linear residual is 0.0; SMPsolve must accept it.
  {
    const int n = 26;
    SMPmatrix mat;
    double* a = (double*)malloc((size_t)(n * n) * sizeof(double));
    double* rhs = (double*)calloc((size_t)(n + 1), sizeof(double));
    double* spare = (double*)calloc((size_t)(n + 1), sizeof(double));
    CHECK(a != NULL && rhs != NULL && spare != NULL);
    CHECK(InitDenseMatrix(&mat, n) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;

    FillWilkinson(a, n, 100.0);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);

    FillWilkinson(a, n, 1.0);
    FillDense(&mat, n, a);
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    CHECK(klu->KLUrgrowthCheckResidual == 1);
    CHECK(klu->KLUrgrowthFloor > 0.0);

    rhs[1] = 2.0;
    rhs[n] = 1.0;
    SMPsolve(&mat, rhs, spare);
    CHECK(klu->KLUsolveError == 0);
    CHECK(fabs(rhs[n - 1] - (-0.5)) < 1e-10);

    SMPdestroy(&mat);
    free(a);
    free(rhs);
    free(spare);
  }
  return 0;
}

static int TestDiagnosticFailureAndZeroGrowthDistinct(void) {
  SMPmatrix mat;
  const double a_ok[4] = {20.0, 10.0, 10.0, 10.0};
  // With scale = 0, |a00| == |a10| == 1.0 keeps diagonal pivot even at
  // tol = 1.0, so U11 = 1e308 - (-1.0)*1e308 overflows to +inf and klu_rgrowth
  // computes 1e308 / inf == 0.0 on every rung.
  const double a_zero_rg[4] = {1.0, 1e308, -1.0, 1e308};
  const double a_overflow[4] = {1e-300, 1e20, 1e20, 1.0};
  double rhs[3] = {0.0, 1e20, 1e20 + 1.0};
  double spare[3] = {0.0, 0.0, 0.0};

  CHECK(InitDenseMatrix(&mat, 2) == 0);
  KLUmatrix* klu = mat.SMPkluMatrix;
  klu->KLUmatrixCommon->scale = 0;
  FillDense(&mat, 2, a_ok);
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);

  // Unrecoverable rgrowth == 0.0 across all rungs must fail with E_BADMATRIX,
  // NEVER lower KLUrgrowthFloor to 0.0, restore Common->tol, and keep failing
  // on a second SMPluFac call (never passing rg >= floor == 0.0).
  FillDense(&mat, 2, a_zero_rg);
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == E_BADMATRIX);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);
  CHECK(klu->KLUmatrixCommon->tol == 1e-3);
  CHECK(klu->KLUmatrixNumeric != NULL);
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == E_BADMATRIX);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);

  // Return to a healthy matrix: must recover cleanly.
  klu->KLUmatrixCommon->scale = 2;
  FillDense(&mat, 2, a_ok);
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);

  // Overflowed U during klu_refactor gives rgrowth == 0.0 -> must NOT pass
  // as healthy, must re-pivot via fresh klu_factor, and solve accurately.
  klu->KLUmatrixCommon->scale = 0;
  FillDense(&mat, 2, a_ok);
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
  FillDense(&mat, 2, a_overflow);
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);
  CHECK(klu->KLUrgrowthCheckResidual == 0);
  SMPsolve(&mat, rhs, spare);
  CHECK(klu->KLUsolveError == 0);
  CHECK(fabs(rhs[1] - 1.0) < 1e-12);
  CHECK(fabs(rhs[2] - 1.0) < 1e-12);

  SMPdestroy(&mat);
  return 0;
}

int main(void) {
  if (TestTolRestoredImmediatelyAfterEscalation() != 0) return 1;
  if (TestOomDuringReplacementKeepsNumericAndReportsEnomem() != 0) return 1;
  if (TestSingularDuringReplacementFactorization() != 0) return 1;
  if (TestExhaustedLadderChecksResidual() != 0) return 1;
  if (TestDiagnosticFailureAndZeroGrowthDistinct() != 0) return 1;
  printf("ALL_KLU_RGROWTH_UNIT_TESTS_PASSED\n");
  return 0;
}
