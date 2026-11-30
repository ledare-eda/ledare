// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: Apache-2.0

/* Regression checks linked with the real @magic//:modules objects.
 * Original nodes are sinks to stop recursive simplification after the one
 * primitive under test.  No Res* function is replaced or copied here.
 */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Magic's headers require Tcl first, then geometry/tile/hash before database.
// clang-format off
#include "tcltk/tclmagic.h"
#include "utils/magic.h"
#include "utils/geometry.h"
#include "tiles/tile.h"
#include "utils/hash.h"
#include "database/database.h"
#include "utils/malloc.h"
#include "extract/extract.h"
#include "extract/extractInt.h"
#include "resis/resis.h"
// clang-format on

/* Main uses direct Tcl calls; modules uses USE_TCL_STUBS.  Invoke the
 * actual stub-library function, not the no-USE_TCL_STUBS macro, to initialize
 * the table that modules uses.  Tcl_CreateInterp needs no init.tcl here.
 */
#undef Tcl_InitStubs
extern const char* Tcl_InitStubs(Tcl_Interp*, const char*, int);

/* The overlay forces NDEBUG, so never use assert() in this test. */
#define CHECK(expr)                                              \
  do {                                                           \
    if (!(expr)) {                                               \
      fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #expr); \
      exit(1);                                                   \
    }                                                            \
  } while (0)

enum { kSpokeCount = 10 };
static resNode*
    original[kSpokeCount + 1]; /* O, A, B, ..., J; stable across rotations. */
static resResistor *spoke[kSpokeCount], *ab, *cd;

static int Degree(resNode* n) {
  int count = 0;
  for (resElement* e = n->rn_re; e; e = e->re_nextEl) {
    CHECK(++count < 100);
  }
  return count;
}

static int LiveResistors(void) {
  int count = 0;
  resResistor* previous = NULL;
  for (resResistor* r = ResResList; r; r = r->rr_nextResistor) {
    CHECK(++count < 100);
    CHECK(r->rr_lastResistor == previous);
    previous = r;
  }
  return count;
}

static void CheckGraph(void) {
  CHECK(ResNodeQueue == NULL);
  for (resNode* n = ResNodeList; n; n = n->rn_more) {
    CHECK(Degree(n) < 100);
    for (resElement* e = n->rn_re; e; e = e->re_nextEl) {
      resResistor* found = ResResList;
      while (found && found != e->re_thisEl) {
        found = found->rr_nextResistor;
      }
      CHECK(found != NULL);
      CHECK(found->rr_connection1 == n || found->rr_connection2 == n);
    }
  }
  for (resResistor* r = ResResList; r; r = r->rr_nextResistor) {
    int total = 0, first = 0, second = 0;
    CHECK(isfinite(r->rr_value) && r->rr_value >= 0);
    for (resNode* n = ResNodeList; n; n = n->rn_more) {
      for (resElement* e = n->rn_re; e; e = e->re_nextEl) {
        if (e->re_thisEl == r) {
          ++total;
          first += n == r->rr_connection1;
          second += n == r->rr_connection2;
        }
      }
    }
    CHECK(total == 2);
    CHECK(first == (r->rr_connection1 == r->rr_connection2 ? 2 : 1));
    CHECK(second == first);
  }
}

static void AttachLast(resNode* n, resResistor* r) {
  resElement** end = &n->rn_re;
  while (*end) {
    end = &(*end)->re_nextEl;
  }
  *end = callocMagic(1, sizeof **end);
  (*end)->re_thisEl = r;
}

static resResistor* NewEdge(resNode* a, resNode* b, float value, int reverse) {
  resResistor* r = callocMagic(1, sizeof *r);
  r->rr_connection1 = reverse ? b : a;
  r->rr_connection2 = reverse ? a : b;
  r->rr_value = value;
  r->rr_nextResistor = ResResList;
  if (ResResList) {
    ResResList->rr_lastResistor = r;
  }
  ResResList = r;
  AttachLast(a, r);
  AttachLast(b, r); /* A loop deliberately has two entries on the node. */
  return r;
}

static int IsOriginal(resNode* n) {
  for (int i = 0; i <= kSpokeCount; ++i) {
    if (original[i] == n) {
      return 1;
    }
  }
  return 0;
}

static void ResetGraph(void) {
  while (ResResList) {
    resResistor* next = ResResList->rr_nextResistor;
    freeMagic(ResResList);
    ResResList = next;
  }
  while (ResNodeList) {
    resNode* next = ResNodeList->rn_more;
    while (ResNodeList->rn_re) {
      resElement* e = ResNodeList->rn_re;
      ResNodeList->rn_re = e->re_nextEl;
      freeMagic(e);
    }
    if (!IsOriginal(ResNodeList)) {
      freeMagic(ResNodeList);
    }
    ResNodeList = next;
  }
  for (int i = kSpokeCount; i >= 0; --i) {
    memset(original[i], 0, sizeof *original[i]);
    InitializeResNode(original[i], 20 * i, 0, RES_NODE_SINK);
    original[i]->rn_status = RES_FINISHED; /* No RES_TRUE on neighbors. */
    original[i]->rn_more = ResNodeList;
    if (ResNodeList) {
      ResNodeList->rn_less = original[i];
    }
    ResNodeList = original[i];
  }
  ResNodeQueue = NULL;
  ResNodeAtOrigin = NULL;
  ResOptionsFlags = ResOpt_Simplify; /* Do not suppress production callbacks. */
}

static void MakeSpokes(int rotation, int reverse) {
  for (int j = 0; j < kSpokeCount; ++j) {
    int i = (j + rotation) % kSpokeCount;
    spoke[i] = NewEdge(original[0], original[i + 1], 300.0f * (i + 1),
                       reverse ^ (i & 1));
  }
  CHECK(Degree(original[0]) ==
        kSpokeCount); /* Explicit >=10 branch precondition. */
}

static void CheckClose(float actual, float expected) {
  CHECK(fabsf(actual - expected) < 1e-5f * fmaxf(1, fabsf(expected)));
}

static int Joins(resResistor* r, resNode* a, resNode* b) {
  return (r->rr_connection1 == a && r->rr_connection2 == b) ||
         (r->rr_connection1 == b && r->rr_connection2 == a);
}

static void CheckTriangleChoice(int rotation, int reverse) {
  ResetGraph();
  MakeSpokes(rotation, reverse);
  ab = NewEdge(original[1], original[2], 900, reverse);
  cd = NewEdge(original[3], original[4], 1800, !reverse);
  CheckGraph();
  resNode* old_head = ResNodeList;
  CHECK(ResTriangleCheck(original[0]) == TRIANGLE);
  resNode* star = ResNodeList;
  CHECK(star != old_head && star->rn_more == old_head);
  CHECK(Degree(star) == 3 && LiveResistors() == 12);
  int i = rotation == 0 ? 0 : 2;
  resResistor* bridge = rotation == 0 ? ab : cd;
  float x = 300.0f * (i + 1), y = 300.0f * (i + 2);
  float z = rotation == 0 ? 900.0f : 1800.0f;
  CHECK(Joins(spoke[i], original[0], star));
  CHECK(Joins(spoke[i + 1], original[i + 2], star));
  CHECK(Joins(bridge, original[i + 1], star));
  /* rr_value is float: upstream adds .5 without an integer conversion. */
  CheckClose(spoke[i]->rr_value, x * y / (x + y + z) + .5f);
  CheckClose(spoke[i + 1]->rr_value, y * z / (x + y + z) + .5f);
  CheckClose(bridge->rr_value, x * z / (x + y + z) + .5f);
  CHECK(Joins(rotation == 0 ? cd : ab, original[rotation == 0 ? 3 : 1],
              original[rotation == 0 ? 4 : 2]));
  for (int j = 0; j < kSpokeCount; ++j) {
    if (j != i && j != i + 1) {
      CHECK(Joins(spoke[j], original[0], original[j + 1]));
      CheckClose(spoke[j]->rr_value, 300.0f * (j + 1));
    }
  }
  CHECK(Degree(original[0]) == 9);
  CheckGraph();
}

static void CheckPendingLoop(void) {
  ResetGraph();
  /* The loop is first in A's adjacency list, twice, before O--A. */
  resResistor* loop = NewEdge(original[1], original[1], 75, 0);
  loop->rr_float.rr_area = 7;
  MakeSpokes(0, 0);
  CHECK(ResTriangleCheck(original[0]) == UNTOUCHED);
  CHECK(LiveResistors() == 11 && Degree(original[1]) == 3);
  CheckGraph();
  ab = NewEdge(original[1], original[2], 900, 0);
  CHECK(ResTriangleCheck(original[0]) == TRIANGLE);
  CHECK(Joins(loop, original[1], original[1]));
  CHECK(loop->rr_value == 75 && LiveResistors() == 12);
  CheckGraph();
  /* Its ordinary owner processing must subsequently eliminate the loop. */
  ResDoneWithNode(original[1]);
  CHECK(LiveResistors() == 11);
  CHECK(original[1]->rn_float.rn_area == 7);
  CheckGraph();
}

static void CheckParallelEdges(void) {
  ResetGraph();
  MakeSpokes(0, 0);
  spoke[0]->rr_float.rr_area = 3;
  resResistor* survivor = NewEdge(original[1], original[0], 600, 0);
  survivor->rr_float.rr_area = 7;
  CHECK(Degree(original[0]) == 11);
  CHECK(ResParallelCheck(original[0]) == PARALLEL);
  CHECK(LiveResistors() == 10 && Degree(original[0]) == 10);
  CHECK(Degree(original[1]) == 1);
  CHECK(Joins(survivor, original[0], original[1]));
  CheckClose(survivor->rr_value, 200);
  CHECK(survivor->rr_float.rr_area == 10);
  CheckGraph();
}

static void CheckPendingParallel(void) {
  ResetGraph();
  MakeSpokes(0, 0);
  resResistor* duplicate = NewEdge(original[0], original[1], 2100, 1);
  ab = NewEdge(original[1], original[2], 900, 0);
  CHECK(Degree(original[0]) == 11);
  CHECK(ResTriangleCheck(original[0]) == TRIANGLE);
  resNode* star = ResNodeList;
  /* First O--A entry supplies the triangle side; the later parallel
   * edge must neither replace it in the hash nor count as a third side.
   */
  CHECK(Joins(spoke[0], original[0], star));
  CHECK(Joins(spoke[1], original[2], star));
  CHECK(Joins(ab, original[1], star));
  CHECK(Joins(duplicate, original[0], original[1]));
  CHECK(duplicate->rr_value == 2100 && LiveResistors() == 12);
  CheckGraph();
}

/* Exercise the public linked-list sorter, including equal connection names,
 * source versus drain, tied X coordinates, and two gates.  Different records
 * with the same name deliberately appear as distinct ResExtNode objects.
 */
static void CheckDeviceOrder(void) {
  ResExtNode ga = {.name = "a"}, ga_copy = {.name = "a"};
  ResExtNode gb = {.name = "b"}, z = {.name = "z"}, z_copy = {.name = "z"};
  RDev d[7] = {
      {.gate = &ga, .drain = &z, .location = {20, 0}},
      {.gate = &ga, .source = &z, .location = {10, 20}},
      {.gate = &ga_copy, .drain = &z_copy, .location = {10, 10}},
      {.gate = &gb, .drain = &ga, .location = {0, 0}},
      {.location = {0, 0}},
      {.location = {2, 0}},
      {.location = {1, 0}},
  };
  int terminals[] = {SOURCE, DRAIN, SOURCE, SOURCE, SUBS, GATE, GATE};
  int expected[] = {2, 1, 0, 3, 4, 6, 5};
  devPtr p[7];
  /* 7^7 enumeration is unnecessary; every ordered pair is also tested alone.
   * The whole list is tested in each rotation in each direction.
   */
  for (int start = 0; start < 7; ++start) {
    for (int direction = -1; direction <= 1; direction += 2) {
      for (int i = 0; i < 7; ++i) {
        p[i].thisDev = &d[i];
        p[i].terminal = terminals[i];
        p[i].nextDev = NULL;
      }
      devPtr *head = NULL, **tail = &head;
      for (int j = 0; j < 7; ++j) {
        int i = (start + direction * j + 14) % 7;
        *tail = &p[i];
        tail = &p[i].nextDev;
      }
      ResSortByGate(&head);
      for (int j = 0; j < 7; ++j) {
        CHECK(head == &p[expected[j]]);
        head = head->nextDev;
      }
      CHECK(head == NULL);
    }
  }
  for (int a = 0; a < 7; ++a) {
    for (int b = a + 1; b < 7; ++b) {
      for (int reverse = 0; reverse < 2; ++reverse) {
        int lo = expected[a], hi = expected[b];
        devPtr* head = reverse ? &p[hi] : &p[lo];
        p[reverse ? hi : lo].nextDev = &p[reverse ? lo : hi];
        p[reverse ? lo : hi].nextDev = NULL;
        ResSortByGate(&head);
        CHECK(head == &p[lo] && head->nextDev == &p[hi] &&
              p[hi].nextDev == NULL);
      }
    }
  }
}

int main(int argc, char** argv) {
  (void)argc;
  Tcl_FindExecutable(argv[0]);
  magicinterp = Tcl_CreateInterp();
  CHECK(magicinterp != NULL);
  CHECK(Tcl_InitStubs(magicinterp, TCL_VERSION, 0) != NULL);
  consoleinterp = magicinterp;
  for (int i = 0; i <= kSpokeCount; ++i) {
    original[i] = callocMagic(1, sizeof *original[i]);
  }
  /* Same node addresses, two adjacency orders with opposite first triangle.
   * This is an adjacency-order contract, not permutation invariance.
   */
  CheckTriangleChoice(0, 0);
  CheckTriangleChoice(2, 0);
  CheckTriangleChoice(0, 1);
  CheckTriangleChoice(2, 1);
  CheckPendingLoop();
  CheckParallelEdges();
  CheckPendingParallel();
  CheckDeviceOrder();
  puts("real Magic triangle, loop, parallel, and device-order checks passed");
  return 0;
}
