// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

// Direct SMP/KLU unit tests for klu_refactor_rgrowth.patch.
//
// Compiled both with native `long double` and (on x86_64 via
// `@ngspice//:klu_refactor_rgrowth_unit_test_ld64`) with `-mlong-double-64` to
// exercise binary64 `long double` as on Apple arm64.
//
// Exercises invariants that high-level SPICE decks alone can mask:
// 1. Exact ladder rung sequences (`{1e-3}`, `{1e-3, 0.5}`, `{1e-3, 0.5, 1.0}`,
//    explicit `pivrel=0.05 -> {0.05, 0.5}`, `pivrel=0.1 -> {0.1, 0.5}`,
//    `pivrel=0.5 -> {0.5, 1.0}` — verifying `0.1` is skipped as an escalation
//    rung) and immediate `Common->tol` restoration after `SMPluFac` /
//    `SMPreorder` returns (before any later `SMPreorder` reloads `pivrel`).
// 2. OOM (`KLU_OUT_OF_MEMORY`) fault injection inside replacement `klu_factor`
//    (on rung 0 and on escalated rung `0.5`): `KLUmatrixNumeric` stays
//    non-NULL, `E_NOMEM` and `Common->status == KLU_OUT_OF_MEMORY` are
//    preserved, `Common->tol` is restored, and a retry recovers cleanly.
// 3. Replacement-factorization singularity: 3x3 matrix passing `klu_refactor`
//    with severe growth, entering `klu_refactor_check_rgrowth`, and failing
//    with `KLU_SINGULAR` (`E_SINGULAR`) inside replacement `klu_factor`.
// 4. Exhausted ladder (`N = 56, eps = 1.0` vs `N = 26, eps = 1.0`): `SMPsolve`
//    directly returns `E_BADMATRIX` before modifying `RHS` (including on
//    repeated `SMPluFac` calls where `rg >= KLUrgrowthFloor`), while accurate
//    solves return `0`.
// 5. Row-normalized residual scaling under extreme matrix/RHS scaling
//    (`6e307` overflow stress and `1e-305` underflow stress, plus `6e307`
//    corrupted rejection), verified under both native and binary64
//    `long double`.
// 6. False `klu_rgrowth` diagnostic return (`return 0` / `KLU_INVALID`),
//    non-finite (`NAN`) `rgrowth`, and measured zero `rgrowth` (overflowed `U`)
//    kept distinct from valid positive growth without lowering
//    `KLUrgrowthFloor` to `0.0`.
// 7. Global `errMsg` is never written, cleared, or freed across `SMPreorder`,
//    `SMPluFac`, and `SMPsolve` calls (preventing stale messages or freeing an
//    unrelated subsystem's `errMsg`).
// 8. Any rejected non-empty `klu_solve` (`ret == 0` with `KLUmatrixNumeric ==
//    NULL`, `KLUmatrixCommon == NULL`, or stale `KLU_EMPTY_MATRIX` on `N > 0`,
//    even when `KLUrgrowthCheckResidual == 0`) returns an error before touching
//    `RHS`, while empty-matrix (`N == 0`, `KLU_EMPTY_MATRIX`) succeeds.

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ngspice/config.h"
#include "ngspice/iferrmsg.h"
#include "ngspice/klu.h"
#include "ngspice/smpdefs.h"
#include "ngspice/sperror.h"

// Interpose `klu_rgrowth` portably across Linux and macOS static linkers by
// compiling `klu_diagnostics.c` directly into the test binary (same technique
// as `cards.c` uses for `inpcom.c`).
#include "klu_internal.h"
#undef KLU_rgrowth
#define KLU_rgrowth real_klu_rgrowth
#include "klu_diagnostics.c"
#undef KLU_rgrowth

static int g_rgrowth_fail_remaining = 0;
static int g_rgrowth_fail_status = KLU_INVALID;
static int g_rgrowth_nan_remaining = 0;

int klu_rgrowth(int* Ap, int* Ai, double* Ax, klu_symbolic* Symbolic,
                klu_numeric* Numeric, klu_common* Common) {
  if (g_rgrowth_fail_remaining > 0) {
    g_rgrowth_fail_remaining--;
    if (Common != NULL) {
      Common->status = g_rgrowth_fail_status;
    }
    return 0;
  }
  int ok = real_klu_rgrowth(Ap, Ai, Ax, Symbolic, Numeric, Common);
  if (g_rgrowth_nan_remaining > 0) {
    g_rgrowth_nan_remaining--;
    if (Common != NULL) {
      Common->rgrowth = NAN;
    }
  }
  return ok;
}

#define CHECK(cond)                                                          \
  do {                                                                       \
    if (!(cond)) {                                                           \
      fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond);        \
      return 1;                                                              \
    }                                                                        \
  } while (0)

static klu_common* g_hook_common = NULL;
static double g_oom_target_tol = -1.0;
static int g_oom_remaining = 0;
static int g_trace_active = 0;
static double g_trace_tols[16];
static int g_trace_len = 0;

static void RecordTol(void) {
  if (!g_trace_active || g_hook_common == NULL) {
    return;
  }
  double tol = g_hook_common->tol;
  if (g_trace_len == 0 || g_trace_tols[g_trace_len - 1] != tol) {
    if (g_trace_len < (int)(sizeof(g_trace_tols) / sizeof(g_trace_tols[0]))) {
      g_trace_tols[g_trace_len++] = tol;
    }
  }
}

static void* HookMalloc(size_t size) {
  RecordTol();
  if (g_oom_remaining > 0 && g_hook_common != NULL &&
      (g_oom_target_tol < 0.0 || g_hook_common->tol == g_oom_target_tol)) {
    g_oom_remaining--;
    return NULL;
  }
  return malloc(size);
}

static void* HookCalloc(size_t count, size_t size) {
  RecordTol();
  if (g_oom_remaining > 0 && g_hook_common != NULL &&
      (g_oom_target_tol < 0.0 || g_hook_common->tol == g_oom_target_tol)) {
    g_oom_remaining--;
    return NULL;
  }
  return calloc(count, size);
}

static void InstallHooks(KLUmatrix* klu, int trace, double oom_tol,
                         int oom_count) {
  g_hook_common = klu->KLUmatrixCommon;
  g_trace_active = trace;
  g_trace_len = 0;
  g_oom_target_tol = oom_tol;
  g_oom_remaining = oom_count;
  klu->KLUmatrixCommon->malloc_memory = HookMalloc;
  klu->KLUmatrixCommon->calloc_memory = HookCalloc;
}

static void RemoveHooks(KLUmatrix* klu) {
  g_trace_active = 0;
  g_oom_remaining = 0;
  g_oom_target_tol = -1.0;
  g_hook_common = NULL;
  klu->KLUmatrixCommon->malloc_memory = malloc;
  klu->KLUmatrixCommon->calloc_memory = calloc;
}

static int TraceEquals(const double* expected, int count) {
  if (g_trace_len != count) {
    fprintf(stderr, "expected %d tol rungs, got %d:", count, g_trace_len);
    for (int i = 0; i < g_trace_len; i++) {
      fprintf(stderr, " %.6g", g_trace_tols[i]);
    }
    fprintf(stderr, "\n");
    return 0;
  }
  for (int i = 0; i < count; i++) {
    if (g_trace_tols[i] != expected[i]) {
      fprintf(stderr, "rung %d: expected %.6g, got %.6g\n", i, expected[i],
              g_trace_tols[i]);
      return 0;
    }
  }
  return 1;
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

static void FillWilkinsonScaled(double* a, int n, double eps, double factor) {
  for (int i = 0; i < n; i++) {
    for (int j = 0; j < n; j++) {
      if (i == j) {
        a[i * n + j] = eps * factor;
      } else if (j == n - 1) {
        a[i * n + j] = 1.0 * factor;
      } else if (i > j) {
        a[i * n + j] = -1.0 * factor;
      } else {
        a[i * n + j] = 1.0e-25 * factor;
      }
    }
  }
}

static void FillWilkinson(double* a, int n, double eps) {
  FillWilkinsonScaled(a, n, eps, 1.0);
}

static int TestLadderRungsAndImmediateTolRestore(void) {
  // 1. Stock tol = 1e-3 recovery (decaying-diagonal 2x2): stops at {1e-3}.
  {
    SMPmatrix mat;
    const double a0[4] = {20.0, 10.0, 10.0, 10.0};
    const double a1[4] = {1e-17, 10.0, 10.0, 10.0};
    const double want[1] = {1e-3};
    CHECK(InitDenseMatrix(&mat, 2) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;
    FillDense(&mat, 2, a0);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);

    FillDense(&mat, 2, a1);
    InstallHooks(klu, 1, -1.0, 0);
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    RemoveHooks(klu);
    CHECK(TraceEquals(want, 1));
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    CHECK(klu->KLUrgrowthCheckResidual == 0);
    SMPdestroy(&mat);
  }

  // 2. Small-eps escalation (N = 10, eps = 2e-3): skips marginal 0.1 and
  //    escalates directly from 1e-3 to 0.5.
  {
    const int n = 10;
    const double want[2] = {1e-3, 0.5};
    SMPmatrix mat;
    double* a = (double*)malloc((size_t)(n * n) * sizeof(double));
    CHECK(a != NULL);
    CHECK(InitDenseMatrix(&mat, n) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;

    FillWilkinson(a, n, 100.0);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);

    FillWilkinson(a, n, 2e-3);
    FillDense(&mat, n, a);
    InstallHooks(klu, 1, -1.0, 0);
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    RemoveHooks(klu);
    CHECK(TraceEquals(want, 2));
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    CHECK(klu->KLUrgrowthCheckResidual == 0);
    CHECK(klu_rgrowth(klu->KLUmatrixAp, klu->KLUmatrixAi, klu->KLUmatrixAx,
                      klu->KLUmatrixSymbolic, klu->KLUmatrixNumeric,
                      klu->KLUmatrixCommon) != 0);
    CHECK(klu->KLUmatrixCommon->rgrowth >= 1e-2);
    SMPdestroy(&mat);
    free(a);
  }

  // 3. Rung 0.5 (N = 26, eps = 0.15): tries {1e-3, 0.5}, explicit
  //    pivrel = 0.05 -> {0.05, 0.5}, explicit pivrel = 0.1 -> {0.1, 0.5}, and
  //    direct SMPreorder -> {1e-3, 0.5}, restoring Common->tol immediately on
  //    return each time.
  {
    const int n = 26;
    const double want_stock[2] = {1e-3, 0.5};
    const double want_piv005[2] = {0.05, 0.5};
    const double want_piv01[2] = {0.1, 0.5};
    SMPmatrix mat;
    double* a = (double*)malloc((size_t)(n * n) * sizeof(double));
    CHECK(a != NULL);
    CHECK(InitDenseMatrix(&mat, n) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;

    FillWilkinson(a, n, 100.0);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    CHECK(klu->KLUrgrowthCheckResidual == 0);

    FillWilkinson(a, n, 0.15);
    FillDense(&mat, n, a);
    InstallHooks(klu, 1, -1.0, 0);
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    RemoveHooks(klu);
    CHECK(TraceEquals(want_stock, 2));
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    CHECK(klu->KLUrgrowthCheckResidual == 0);
    CHECK(klu_rgrowth(klu->KLUmatrixAp, klu->KLUmatrixAi, klu->KLUmatrixAx,
                      klu->KLUmatrixSymbolic, klu->KLUmatrixNumeric,
                      klu->KLUmatrixCommon) != 0);
    CHECK(klu->KLUmatrixCommon->rgrowth >= 1e-2);

    FillWilkinson(a, n, 100.0);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 0.05, 0.0) == 0);
    CHECK(klu->KLUmatrixCommon->tol == 0.05);
    FillWilkinson(a, n, 0.15);
    FillDense(&mat, n, a);
    InstallHooks(klu, 1, -1.0, 0);
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    RemoveHooks(klu);
    CHECK(TraceEquals(want_piv005, 2));
    CHECK(klu->KLUmatrixCommon->tol == 0.05);

    FillWilkinson(a, n, 100.0);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 0.1, 0.0) == 0);
    CHECK(klu->KLUmatrixCommon->tol == 0.1);
    FillWilkinson(a, n, 0.15);
    FillDense(&mat, n, a);
    InstallHooks(klu, 1, -1.0, 0);
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    RemoveHooks(klu);
    CHECK(TraceEquals(want_piv01, 2));
    CHECK(klu->KLUmatrixCommon->tol == 0.1);

    FillWilkinson(a, n, 0.15);
    FillDense(&mat, n, a);
    InstallHooks(klu, 1, -1.0, 0);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
    RemoveHooks(klu);
    CHECK(TraceEquals(want_stock, 2));
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    CHECK(klu->KLUrgrowthCheckResidual == 0);

    SMPdestroy(&mat);
    free(a);
  }

  // 4. Rung 1.0 (N = 56, eps = 0.55): stock tries {1e-3, 0.5, 1.0}, and
  //    explicit pivrel = 0.5 skips <= 0.5 and tries {0.5, 1.0}.
  {
    const int n56 = 56;
    const double want_stock[3] = {1e-3, 0.5, 1.0};
    const double want_piv05[2] = {0.5, 1.0};
    SMPmatrix mat56;
    double* a56 = (double*)malloc((size_t)(n56 * n56) * sizeof(double));
    CHECK(a56 != NULL);
    CHECK(InitDenseMatrix(&mat56, n56) == 0);
    KLUmatrix* klu56 = mat56.SMPkluMatrix;

    FillWilkinson(a56, n56, 100.0);
    FillDense(&mat56, n56, a56);
    CHECK(SMPreorder(&mat56, 1e-13, 1e-3, 0.0) == 0);
    FillWilkinson(a56, n56, 0.55);
    FillDense(&mat56, n56, a56);
    InstallHooks(klu56, 1, -1.0, 0);
    CHECK(SMPluFac(&mat56, 1e-13, 0.0) == 0);
    RemoveHooks(klu56);
    CHECK(TraceEquals(want_stock, 3));
    CHECK(klu56->KLUmatrixCommon->tol == 1e-3);

    FillWilkinson(a56, n56, 100.0);
    FillDense(&mat56, n56, a56);
    CHECK(SMPreorder(&mat56, 1e-13, 0.5, 0.0) == 0);
    CHECK(klu56->KLUmatrixCommon->tol == 0.5);
    FillWilkinson(a56, n56, 0.55);
    FillDense(&mat56, n56, a56);
    InstallHooks(klu56, 1, -1.0, 0);
    CHECK(SMPluFac(&mat56, 1e-13, 0.0) == 0);
    RemoveHooks(klu56);
    CHECK(TraceEquals(want_piv05, 2));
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
    InstallHooks(klu, 0, -1.0, 1);
    int rc = SMPluFac(&mat, 1e-13, 0.0);
    RemoveHooks(klu);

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
    CHECK(SMPsolve(&mat, rhs, spare) == 0);
    CHECK(fabs(rhs[1] - 1.0) < 1e-12);
    CHECK(fabs(rhs[2] - 1.0) < 1e-12);
    SMPdestroy(&mat);
  }

  // Subtest B: OOM on escalated rung tol = 0.5 (after saved_tol succeeded on
  // N = 26, eps = 0.15).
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
    InstallHooks(klu, 0, 0.5, 1);
    int rc = SMPluFac(&mat, 1e-13, 0.0);
    RemoveHooks(klu);

    CHECK(rc == E_NOMEM);
    CHECK(klu->KLUmatrixCommon->status == KLU_OUT_OF_MEMORY);
    CHECK(klu->KLUmatrixNumeric != NULL);
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);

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
  // Subtest A: N = 56, eps = 1.0 exhausts the ladder across all 3 rungs and
  // produces a corrupted solve; SMPsolve must return E_BADMATRIX before
  // touching RHS (leaving errMsg NULL) on both the initial exhausted-ladder
  // solve and on a repeated SMPluFac call where rg >= KLUrgrowthFloor.
  {
    const int n = 56;
    const double want[3] = {1e-3, 0.5, 1.0};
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
    InstallHooks(klu, 1, -1.0, 0);
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    RemoveHooks(klu);
    CHECK(TraceEquals(want, 3));
    CHECK(klu->KLUmatrixCommon->tol == 1e-3);
    CHECK(klu->KLUrgrowthCheckResidual == 1);
    CHECK(klu->KLUrgrowthFloor > 0.0);

    rhs[0] = 42.0;
    rhs[1] = 2.0;
    rhs[n] = 1.0;
    CHECK(SMPsolve(&mat, rhs, spare) == E_BADMATRIX);
    CHECK(errMsg == NULL);
    CHECK(rhs[0] == 42.0 && rhs[1] == 2.0 && rhs[n] == 1.0);

    // Repeat SMPluFac (now rg >= KLUrgrowthFloor, but rg < 1e-4): residual
    // check must stay armed and keep rejecting the corrupted solve.
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
    CHECK(klu->KLUrgrowthCheckResidual == 1);
    memset(rhs, 0, (size_t)(n + 1) * sizeof(double));
    rhs[0] = 42.0;
    rhs[1] = 2.0;
    rhs[n] = 1.0;
    CHECK(SMPsolve(&mat, rhs, spare) == E_BADMATRIX);
    CHECK(errMsg == NULL);
    CHECK(rhs[0] == 42.0 && rhs[1] == 2.0 && rhs[n] == 1.0);

    // Solving a zero RHS is exact (residual == 0).
    memset(rhs, 0, (size_t)(n + 1) * sizeof(double));
    CHECK(SMPsolve(&mat, rhs, spare) == 0);
    CHECK(errMsg == NULL);

    SMPdestroy(&mat);
    free(a);
    free(rhs);
    free(spare);
  }

  // Subtest B: N = 26, eps = 1.0 exhausts the ladder at rgrowth ~ 2.98e-8
  // (< 1e-4), but its linear residual is 0.0; SMPsolve must return 0.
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
    CHECK(SMPsolve(&mat, rhs, spare) == 0);
    CHECK(errMsg == NULL);
    CHECK(fabs(rhs[n - 1] - (-0.5)) < 1e-10);

    SMPdestroy(&mat);
    free(a);
    free(rhs);
    free(spare);
  }
  return 0;
}

static int TestScaledResidualOverflowAndUnderflowSafe(void) {
#ifdef EXPECT_LONG_DOUBLE_64
  CHECK(sizeof(long double) == sizeof(double));
#endif
  // Subtest A: N = 26, eps = 1.0 scaled by 6e307 (sum |A||x| + |b| ~ 1.6e309 >
  // DBL_MAX). Power-of-two row normalization must prevent denominator overflow
  // even where long double is binary64 (Apple arm64 / -mlong-double-64).
  {
    const int n = 26;
    const double s = 6.0e307;
    SMPmatrix mat;
    double* a = (double*)malloc((size_t)(n * n) * sizeof(double));
    double* rhs = (double*)calloc((size_t)(n + 1), sizeof(double));
    double* spare = (double*)calloc((size_t)(n + 1), sizeof(double));
    CHECK(a != NULL && rhs != NULL && spare != NULL);
    CHECK(InitDenseMatrix(&mat, n) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;

    FillWilkinsonScaled(a, n, 1.0, s);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
    CHECK(klu->KLUrgrowthCheckResidual == 1);

    rhs[1] = 2.0 * s;
    rhs[n] = 1.0 * s;
    CHECK(SMPsolve(&mat, rhs, spare) == 0);
    CHECK(errMsg == NULL);
    CHECK(fabs(rhs[1] - 1.0) < 1e-6);
    CHECK(fabs(rhs[n - 1] - (-0.5)) < 1e-10);
    CHECK(fabs(rhs[n] - 1.0) < 1e-6);

    SMPdestroy(&mat);
    free(a);
    free(rhs);
    free(spare);
  }

  // Subtest B: N = 56, eps = 1.0 scaled by 6e307 must still be rejected.
  {
    const int n = 56;
    const double s = 6.0e307;
    SMPmatrix mat;
    double* a = (double*)malloc((size_t)(n * n) * sizeof(double));
    double* rhs = (double*)calloc((size_t)(n + 1), sizeof(double));
    double* spare = (double*)calloc((size_t)(n + 1), sizeof(double));
    CHECK(a != NULL && rhs != NULL && spare != NULL);
    CHECK(InitDenseMatrix(&mat, n) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;

    FillWilkinsonScaled(a, n, 1.0, s);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
    CHECK(klu->KLUrgrowthCheckResidual == 1);

    rhs[1] = 2.0 * s;
    rhs[n] = 1.0 * s;
    CHECK(SMPsolve(&mat, rhs, spare) == E_BADMATRIX);
    CHECK(errMsg == NULL);

    SMPdestroy(&mat);
    free(a);
    free(rhs);
    free(spare);
  }

  // Subtest C: N = 26, eps = 1.0 scaled down to 1e-305 (underflow stress).
  {
    const int n = 26;
    const double s = 1.0e-305;
    SMPmatrix mat;
    double* a = (double*)malloc((size_t)(n * n) * sizeof(double));
    double* rhs = (double*)calloc((size_t)(n + 1), sizeof(double));
    double* spare = (double*)calloc((size_t)(n + 1), sizeof(double));
    CHECK(a != NULL && rhs != NULL && spare != NULL);
    CHECK(InitDenseMatrix(&mat, n) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;

    FillWilkinsonScaled(a, n, 1.0, s);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
    CHECK(klu->KLUrgrowthCheckResidual == 1);

    rhs[1] = 2.0 * s;
    rhs[n] = 1.0 * s;
    CHECK(SMPsolve(&mat, rhs, spare) == 0);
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
  FillDense(&mat, 2, a_ok);
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
  klu_numeric* prev_numeric = klu->KLUmatrixNumeric;
  CHECK(prev_numeric != NULL);

  // 1. False diagnostic return (klu_rgrowth returns 0, status = KLU_INVALID)
  //    across all rungs: must fail with E_BADMATRIX, keep KLUmatrixNumeric
  //    non-NULL, restore Common->tol, keep KLUrgrowthFloor >= 1e-4, and leave
  //    errMsg untouched.
  g_rgrowth_fail_status = KLU_INVALID;
  g_rgrowth_fail_remaining = 100;
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == E_BADMATRIX);
  g_rgrowth_fail_remaining = 0;
  CHECK(klu->KLUmatrixNumeric == prev_numeric);
  CHECK(klu->KLUmatrixCommon->tol == 1e-3);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);
  CHECK(klu->KLUrgrowthCheckResidual == 0);
  CHECK(errMsg == NULL);

  // 2. Single transient false diagnostic return on SMPluFac: triggers fresh
  //    factorization and recovers cleanly on the replacement's diagnostic.
  g_rgrowth_fail_remaining = 1;
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
  CHECK(g_rgrowth_fail_remaining == 0);
  CHECK(klu->KLUmatrixCommon->tol == 1e-3);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);
  CHECK(errMsg == NULL);

  // 3. Persistent false diagnostic return inside SMPreorder also fails cleanly
  //    with E_BADMATRIX without lowering KLUrgrowthFloor to 0.0.
  g_rgrowth_fail_remaining = 100;
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == E_BADMATRIX);
  g_rgrowth_fail_remaining = 0;
  CHECK(klu->KLUmatrixCommon->tol == 1e-3);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);

  // 4. Non-finite (NaN) rgrowth with klu_rgrowth returning 1 / KLU_OK is also
  //    rejected as a diagnostic failure, keeping KLUrgrowthFloor >= 1e-4.
  g_rgrowth_nan_remaining = 100;
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == E_BADMATRIX);
  g_rgrowth_nan_remaining = 0;
  CHECK(klu->KLUmatrixCommon->tol == 1e-3);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);

  // 5. Measured unrecoverable rgrowth == 0.0 across all rungs must fail with
  //    E_BADMATRIX, NEVER lower KLUrgrowthFloor to 0.0, restore Common->tol,
  //    and keep failing on a second SMPluFac call.
  klu->KLUmatrixCommon->scale = 0;
  FillDense(&mat, 2, a_ok);
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
  FillDense(&mat, 2, a_zero_rg);
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == E_BADMATRIX);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);
  CHECK(klu->KLUmatrixCommon->tol == 1e-3);
  CHECK(klu->KLUmatrixNumeric != NULL);
  CHECK(errMsg == NULL);
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == E_BADMATRIX);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);

  // 6. Recoverable overflowed U during klu_refactor gives rgrowth == 0.0 ->
  //    must NOT pass as healthy, must re-pivot via fresh klu_factor, and solve.
  klu->KLUmatrixCommon->scale = 0;
  FillDense(&mat, 2, a_ok);
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
  FillDense(&mat, 2, a_overflow);
  CHECK(SMPluFac(&mat, 1e-13, 0.0) == 0);
  CHECK(klu->KLUrgrowthFloor >= 1e-4);
  CHECK(klu->KLUrgrowthCheckResidual == 0);
  CHECK(SMPsolve(&mat, rhs, spare) == 0);
  CHECK(fabs(rhs[1] - 1.0) < 1e-12);
  CHECK(fabs(rhs[2] - 1.0) < 1e-12);

  SMPdestroy(&mat);
  return 0;
}

static int TestErrMsgNotMutatedOrFreedAcrossCalls(void) {
  const char* foreign_text = "unrelated subsystem error";
  char* foreign = (char*)malloc(strlen(foreign_text) + 1);
  CHECK(foreign != NULL);
  strcpy(foreign, foreign_text);
  errMsg = foreign;

  // 1. Healthy SMPreorder / SMPluFac / SMPsolve and failing diagnostic /
  //    zero-growth paths must never free, overwrite, or clear foreign errMsg.
  {
    SMPmatrix mat;
    const double a_ok[4] = {20.0, 10.0, 10.0, 10.0};
    const double a_zero_rg[4] = {1.0, 1e308, -1.0, 1e308};
    double rhs[3] = {0.0, 30.0, 20.0};
    double spare[3] = {0.0, 0.0, 0.0};

    CHECK(InitDenseMatrix(&mat, 2) == 0);
    KLUmatrix* klu = mat.SMPkluMatrix;
    FillDense(&mat, 2, a_ok);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
    CHECK(errMsg == foreign && strcmp(errMsg, foreign_text) == 0);

    g_rgrowth_fail_status = KLU_INVALID;
    g_rgrowth_fail_remaining = 100;
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == E_BADMATRIX);
    g_rgrowth_fail_remaining = 0;
    CHECK(errMsg == foreign && strcmp(errMsg, foreign_text) == 0);

    klu->KLUmatrixCommon->scale = 0;
    FillDense(&mat, 2, a_zero_rg);
    CHECK(SMPluFac(&mat, 1e-13, 0.0) == E_BADMATRIX);
    CHECK(errMsg == foreign && strcmp(errMsg, foreign_text) == 0);

    klu->KLUmatrixCommon->scale = 2;
    FillDense(&mat, 2, a_ok);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
    CHECK(SMPsolve(&mat, rhs, spare) == 0);
    CHECK(errMsg == foreign && strcmp(errMsg, foreign_text) == 0);

    SMPdestroy(&mat);
  }

  // 2. Exhausted-ladder residual rejection followed by a passing solve must
  //    never touch foreign errMsg (and with errMsg == NULL must leave NULL so
  //    a later error from another subsystem cannot inherit a stale message).
  {
    const int n = 56;
    SMPmatrix mat;
    double* a = (double*)malloc((size_t)(n * n) * sizeof(double));
    double* rhs = (double*)calloc((size_t)(n + 1), sizeof(double));
    double* spare = (double*)calloc((size_t)(n + 1), sizeof(double));
    CHECK(a != NULL && rhs != NULL && spare != NULL);
    CHECK(InitDenseMatrix(&mat, n) == 0);

    FillWilkinson(a, n, 1.0);
    FillDense(&mat, n, a);
    CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
    rhs[1] = 2.0;
    rhs[n] = 1.0;
    CHECK(SMPsolve(&mat, rhs, spare) == E_BADMATRIX);
    CHECK(errMsg == foreign && strcmp(errMsg, foreign_text) == 0);

    memset(rhs, 0, (size_t)(n + 1) * sizeof(double));
    CHECK(SMPsolve(&mat, rhs, spare) == 0);
    CHECK(errMsg == foreign && strcmp(errMsg, foreign_text) == 0);

    errMsg = NULL;
    free(foreign);
    rhs[1] = 2.0;
    rhs[n] = 1.0;
    CHECK(SMPsolve(&mat, rhs, spare) == E_BADMATRIX);
    CHECK(errMsg == NULL);

    SMPdestroy(&mat);
    free(a);
    free(rhs);
    free(spare);
  }
  return 0;
}

static int TestRejectedKluSolveReturnsErrorBeforeWritingRhs(void) {
  SMPmatrix mat;
  const double a_ok[4] = {20.0, 10.0, 10.0, 10.0};
  double rhs[3] = {7.0, 1.25, -2.5};
  double spare[3] = {0.0, 0.0, 0.0};

  CHECK(InitDenseMatrix(&mat, 2) == 0);
  KLUmatrix* klu = mat.SMPkluMatrix;
  FillDense(&mat, 2, a_ok);
  CHECK(SMPreorder(&mat, 1e-13, 1e-3, 0.0) == 0);
  CHECK(klu->KLUrgrowthCheckResidual == 0);

  klu_numeric* saved_num = klu->KLUmatrixNumeric;
  klu_common* saved_common = klu->KLUmatrixCommon;
  CHECK(saved_num != NULL && saved_common != NULL);

  // 1. Residual checking OFF, KLUmatrixNumeric == NULL -> klu_solve returns 0
  //    with KLU_INVALID; SMPsolve must return E_BADMATRIX before touching RHS.
  klu->KLUmatrixIntermediate[0] = 999.0;
  klu->KLUmatrixIntermediate[1] = -888.0;
  klu->KLUmatrixNumeric = NULL;
  int rc = SMPsolve(&mat, rhs, spare);
  klu->KLUmatrixNumeric = saved_num;
  CHECK(rc == E_BADMATRIX);
  CHECK(rhs[0] == 7.0 && rhs[1] == 1.25 && rhs[2] == -2.5);

  // 2. Residual checking OFF, KLUmatrixCommon == NULL -> returns E_BADMATRIX
  //    before touching RHS.
  rhs[0] = 3.0;
  rhs[1] = 4.5;
  rhs[2] = -6.25;
  klu->KLUmatrixCommon = NULL;
  rc = SMPsolve(&mat, rhs, spare);
  klu->KLUmatrixCommon = saved_common;
  CHECK(rc == E_BADMATRIX);
  CHECK(rhs[0] == 3.0 && rhs[1] == 4.5 && rhs[2] == -6.25);

  // 3. Residual checking OFF, stale KLU_EMPTY_MATRIX on non-empty matrix
  //    (KLUmatrixN == 2) -> klu_solve returns 0; SMPsolve must still return
  //    E_BADMATRIX before touching RHS.
  rhs[0] = 11.0;
  rhs[1] = 12.0;
  rhs[2] = 13.0;
  klu->KLUmatrixCommon->status = KLU_EMPTY_MATRIX;
  rc = SMPsolve(&mat, rhs, spare);
  klu->KLUmatrixCommon->status = KLU_OK;
  CHECK(rc == E_BADMATRIX);
  CHECK(rhs[0] == 11.0 && rhs[1] == 12.0 && rhs[2] == 13.0);

  // 4. Restored healthy matrix solves accurately.
  rhs[0] = 0.0;
  rhs[1] = 30.0;
  rhs[2] = 20.0;
  CHECK(SMPsolve(&mat, rhs, spare) == 0);
  CHECK(fabs(rhs[1] - 1.0) < 1e-12);
  CHECK(fabs(rhs[2] - 1.0) < 1e-12);
  SMPdestroy(&mat);

  // 5. Empty matrix (KLUmatrixN == 0, KLU_EMPTY_MATRIX) still returns 0,
  //    matching SMPpreOrder/SMPreorder/SMPluFac and SPARSE, whereas invalid
  //    status on N == 0 returns E_BADMATRIX.
  {
    SMPmatrix empty_mat;
    double empty_rhs[1] = {5.0};
    double empty_spare[1] = {0.0};
    memset(&empty_mat, 0, sizeof(empty_mat));
    empty_mat.CKTkluMODE = CKTkluON;
    empty_mat.CKTkluMemGrowFactor = 1.2;
    CHECK(SMPnewMatrix(&empty_mat, 0) == 0);
    SMPconvertCOOtoCSC(&empty_mat);
    CHECK(SMPpreOrder(&empty_mat) == 0);
    CHECK(empty_mat.SMPkluMatrix->KLUmatrixN == 0);
    CHECK(empty_mat.SMPkluMatrix->KLUmatrixCommon->status == KLU_EMPTY_MATRIX);
    CHECK(SMPsolve(&empty_mat, empty_rhs, empty_spare) == 0);

    empty_rhs[0] = 5.0;
    empty_mat.SMPkluMatrix->KLUmatrixCommon->status = KLU_OK;
    CHECK(SMPsolve(&empty_mat, empty_rhs, empty_spare) == E_BADMATRIX);
    CHECK(empty_rhs[0] == 5.0);
    SMPdestroy(&empty_mat);
  }
  return 0;
}

int main(void) {
  if (TestLadderRungsAndImmediateTolRestore() != 0) return 1;
  if (TestOomDuringReplacementKeepsNumericAndReportsEnomem() != 0) return 1;
  if (TestSingularDuringReplacementFactorization() != 0) return 1;
  if (TestExhaustedLadderChecksResidual() != 0) return 1;
  if (TestScaledResidualOverflowAndUnderflowSafe() != 0) return 1;
  if (TestDiagnosticFailureAndZeroGrowthDistinct() != 0) return 1;
  if (TestErrMsgNotMutatedOrFreedAcrossCalls() != 0) return 1;
  if (TestRejectedKluSolveReturnsErrorBeforeWritingRhs() != 0) return 1;
  printf("ALL_KLU_RGROWTH_UNIT_TESTS_PASSED\n");
  return 0;
}
