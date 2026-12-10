// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

// Direct unit test of klu_btf_mna_matching.patch's work limit: btf_maxtrans
// with a caller's `maxwork`, which no ngspice deck can set (KLU's default,
// `Common->maxwork = 0`, sets no limit).
//
// Both patterns are matched whole by the pre-match alone, with no augmenting
// path, so the work that a run counts is the pre-match's. For each pattern and
// each limit, the matching must be valid (each matched row and column once, on
// an entry of the pattern), and a run that doesn't report the limit reached
// (`work` != -1) must have stayed within it and found a maximum matching: a
// pre-match that spends the limit, during its setup or by its last pair, must
// say so. (Stock maxtrans can overshoot by one augmenting step without saying
// so, which these patterns, needing none, don't reach.) Without a limit, the
// shunted source's branch must swap with its node. Prints one line a case and
// exits 1 if any fails.

#include <stdio.h>
#include <stdlib.h>

#include "ngspice/config.h"
#include "ngspice/btf.h"

static int failures = 0;

static int has_entry(int i, int j, const int *ap, const int *ai) {
    for (int p = ap[j]; p < ap[j + 1]; p++) {
        if (ai[p] == i) {
            return 1;
        }
    }
    return 0;
}

// Runs btf_maxtrans on the n-by-n pattern and checks it at `maxwork`; returns
// the matching's size.
static int check(const char *name, int n, int *ap, int *ai, double maxwork, int rank) {
    int *match = malloc((size_t) n * sizeof(int));
    int *work_space = malloc((size_t) (5 * n) * sizeof(int));
    int *seen = calloc((size_t) n, sizeof(int));
    double work = 0;
    int matched = btf_maxtrans(n, n, ap, ai, maxwork, &work, match, work_space);
    int valid = 1, count = 0;
    for (int i = 0; i < n; i++) {
        if (match[i] < 0) {
            continue;
        }
        count++;
        if (match[i] >= n || seen[match[i]]++ || !has_entry(i, match[i], ap, ai)) {
            valid = 0;
        }
    }
    double limit = maxwork * ap[n];
    int ok = valid && count == matched;
    if (work != -1) {
        // a run that didn't report the limit kept within it, and is maximum
        ok = ok && (maxwork <= 0 || work <= limit) && matched == rank;
    }
    printf("%s maxwork %g: matched %d of rank %d, work %g%s\n", name, maxwork, matched, rank, work,
           ok ? "" : "  FAIL");
    if (!ok) {
        failures++;
    }
    free(seen);
    free(work_space);
    free(match);
    return matched;
}

int main(void) {
    // A grounded voltage source with a shunt resistor: node a (column 0) with
    // its diagonal, and the source's branch b (column 1) without one.
    int ap1[] = {0, 2, 3};
    int ai1[] = {0, 1, 0};
    double limits[] = {0, 0.25, 0.5, 1, 1.5, 2, 2.5, 3, 3.5, 4, 5, 8};
    for (size_t k = 0; k < sizeof limits / sizeof limits[0]; k++) {
        check("shunted source", 2, ap1, ai1, limits[k], 2);
    }
    {
        // without a limit, the source's branch swaps with its node
        int match[2], space[10];
        double work;
        btf_maxtrans(2, 2, ap1, ai1, 0, &work, match, space);
        if (!(match[0] == 1 && match[1] == 0)) {
            printf("shunted source: expected row 0 on column 1 and row 1 on column 0, got %d %d  FAIL\n",
                   match[0], match[1]);
            failures++;
        }
    }

    // Floating 0 V current probes between two shunted nodes, each probe's
    // branch with two twins: columns a_c = 2c, b_c = 2c+1, v_c = 2 cells + c.
    int cells = 50, n = 3 * cells;
    int *ap = malloc((size_t) (n + 1) * sizeof(int));
    int *ai = malloc((size_t) (2 * n) * sizeof(int));
    for (int c = 0; c <= n; c++) {
        ap[c] = 2 * c;
    }
    for (int c = 0; c < cells; c++) {
        int a = 2 * c, b = a + 1, v = 2 * cells + c;
        ai[2 * a] = a;
        ai[2 * a + 1] = v;
        ai[2 * b] = b;
        ai[2 * b + 1] = v;
        ai[2 * v] = a;
        ai[2 * v + 1] = b;
    }
    for (size_t k = 0; k < sizeof limits / sizeof limits[0]; k++) {
        check("probe array", n, ap, ai, limits[k], n);
    }
    free(ai);
    free(ap);

    printf(failures ? "FAILED\n" : "PASSED\n");
    return failures ? 1 : 0;
}
