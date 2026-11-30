// SPDX-FileCopyrightText: Lumiary AB
// SPDX-FileCopyrightText: 1990 Regents of the University of California
// SPDX-License-Identifier: BSD-3-Clause

// The cards of a deck as ngspice's own reader reads them, each with the lines
// that it was made of, as cards.proto's Cards (see README.md, "The card
// reader"):
//
//   cards [--ngbehavior=<mode>] [--file=<path>]... [--kind=<prefix>]...
//       <deck> <output>
//
// It reads <deck> as ngspice reads a file that a deck includes, or a library
// that a deck loads sections of: inp_read at a call depth of 1, which reads
// each include where its line stands, strips end-of-line comments and joins
// continuation lines, and leaves each `.lib` reference a card, which ngspice
// expands only in a deck's own reading, at depth 0. Then, as inp_readall does
// before it rewrites a deck, utf8_syntax_check, which fails on text that isn't
// UTF-8, and inp_check_syntax, which makes a comment of each card that begins
// with ";" or one of "=[]?()&%$\"!:,\f". None of the rewrites that follow in
// inp_readall run, and no card that no circuit uses is dropped. Reading at
// depth 0 differs only in what a deck adds (`.global gnd`, a last `.end`) and
// in expanding `.lib` references.
//
// Every card is written, comments too, unless options choose some: with
// --file, the cards that hold a line of one of those files, as the deck names
// them; with --kind, the cards whose text begins with one of the prefixes,
// case aside. Each card's lines are those that keep_lines.patch hands over
// (INP_KEEP_LINES, inp_keep_line), each with its file and its number there,
// and a card tells whether it is one of the two comments that ngspice puts
// around an include's cards, which the patch marks.
//
// <mode> sets ngspice's compatibility, as `set ngbehavior=<mode>` does in a
// `.spiceinit`, which this reads none of. ngspice's errors end it as they end
// ngspice, with their message and a nonzero status. It writes to <output>
// rather than to stdout, where ngspice prints in places.
//
// It includes inpcom.c, rather than linking it, to call its static reading
// steps, and reads struct card: both are internal to ngspice, so every release
// needs this rebuilt and its test run (README.md, "Bumping the version"). It
// links the rest of libngspice, whose own inpcom object the linker leaves out,
// as this file defines every symbol of it: were libngspice linked whole
// (alwayslink, or a whole archive), that object's symbols would be defined
// twice, and the link would fail.
//
// Its own names follow Google's C++ style guide, as far as C takes it;
// ngspice's, and those of the two functions that keep_lines.patch declares,
// stay ngspice's.
//
// main's start of ngspice's front end (ivars, the cp_in, cp_out and cp_err
// streams, SIMinit and cp_program) is excerpted from ngspice 47's src/main.c,
// Copyright 1990 Regents of the University of California, All rights
// reserved; under ngspice's Modified BSD licence, as
// third_party/licenses/README.md says. Changed: its other steps left out, and
// SIMinit's failure returned as a status rather than shutting down.

#define INP_KEEP_LINES
#include "frontend/inpcom.c"
#include "misc/ivars.h"
#include "ngspice/iferrmsg.h"

extern IFfrontEnd nutmeginfo;
extern int SIMinit(IFfrontEnd* frontEnd, IFsimulator** simulator);

// Protobuf's wire format of cards.proto's three messages: each field is its
// number times 8 plus its wire type, a varint, or bytes or a message, which
// its length precedes as a varint. A field at its default, an empty text or a
// number of 0, is left out, as protobuf's encoders leave it.
enum {
  kVarint = 0,
  kLengthDelimited = 2,
  // Cards.
  kCardsCards = 1,
  // Card.
  kCardText = 1,
  kCardLines = 2,
  kCardInclude = 3,
  // Line.
  kLineFile = 1,
  kLineNumber = 2,
  kLineText = 3,
};

// The slots of the kept lines' table, at first.
static const size_t kFirstTableSize = 1 << 16;
// Fibonacci hashing's multiplier, 2^64 over the golden ratio.
static const uint64_t kHashMultiplier = 0x9E3779B97F4A7C15ull;

// Returns the bytes that `value` takes as a varint.
static size_t VarintSize(uint64_t value) {
  size_t size = 1;
  for (; value >= 0x80; value >>= 7) size++;
  return size;
}

static void PutVarint(FILE* out, uint64_t value) {
  for (; value >= 0x80; value >>= 7) putc((int)((value & 0x7f) | 0x80), out);
  putc((int)value, out);
}

static void PutKey(FILE* out, unsigned field, unsigned wire_type) {
  PutVarint(out, field << 3 | wire_type);
}

// Returns the bytes that `text` takes as a field of its own, none where it is
// empty.
static size_t BytesSize(const char* text) {
  size_t length = text ? strlen(text) : 0;
  return length ? 1 + VarintSize(length) + length : 0;
}

static void PutBytes(FILE* out, unsigned field, const char* text) {
  size_t length = text ? strlen(text) : 0;
  if (!length) return;
  PutKey(out, field, kLengthDelimited);
  PutVarint(out, length);
  fwrite(text, 1, length, out);
}

// The files that --file names, or none.
static char** named_files;
static int named_file_count;

// Returns whether `file` is one that --file names, or any file where it names
// none.
static bool IsNamed(const char* file) {
  if (named_file_count == 0) return true;
  for (int i = 0; i < named_file_count; i++) {
    if (file && strcmp(file, named_files[i]) == 0) return true;
  }
  return false;
}

// The lines that keep_lines.patch hands over, of each card that ngspice joined
// lines to, in order, as blocks of their own rather than as cards, which take a
// few times their text's size. A table by the card's address finds them:
// ngspice frees no card that it joins lines to. Of the cards of an included
// file that hold no line of a file that --file names, those of all but the
// last that holds lines are dropped, once the file's cards are in the deck, as
// no line joins them later; so that a reading of a library, with every file
// that its sections include, keeps those of the library's own cards alone.
typedef struct KeptLine KeptLine;
struct KeptLine {
  KeptLine* next;
  const char* file;
  int number;
  char text[];
};

typedef struct KeptLines {
  const struct card* card;
  KeptLine* first;
  KeptLine* last;
  // Whether a line of a file that --file names is among them.
  bool named;
  // Whether they were dropped.
  bool dropped;
} KeptLines;

static KeptLines* kept_table;
static size_t table_size;
static size_t table_used;

static size_t TableSlot(const struct card* card) {
  return (size_t)(((uintptr_t)card >> 3) * kHashMultiplier >> 20);
}

// Returns the kept lines of `card`, which `add` adds to the table where it
// holds none, and NULL where it holds none and `add` doesn't.
static KeptLines* KeptLinesOf(const struct card* card, bool add) {
  if (add && 2 * (table_used + 1) > table_size) {
    KeptLines* was = kept_table;
    size_t had = table_size;
    table_size = had ? 2 * had : kFirstTableSize;
    kept_table = TMALLOC(KeptLines, table_size);
    table_used = 0;
    for (size_t i = 0; i < had; i++) {
      if (was[i].card) *KeptLinesOf(was[i].card, true) = was[i];
    }
    tfree(was);
  }
  for (size_t i = table_size ? TableSlot(card) & (table_size - 1) : 0;
       table_size; i = (i + 1) & (table_size - 1)) {
    if (kept_table[i].card == card) return &kept_table[i];
    if (!kept_table[i].card) {
      if (!add) return NULL;
      kept_table[i].card = card;
      table_used++;
      return &kept_table[i];
    }
  }
  return NULL;
}

// Keeps `line`, which ngspice joins to `card`, after the lines of `card` that
// it keeps already; `card` itself, as its first, unless it keeps lines of it
// already. Named and declared by keep_lines.patch, which calls it.
static void inp_keep_line(const struct card* card, const struct card* line) {
  KeptLines* lines = KeptLinesOf(card, true);
  if (lines->dropped) {
    fprintf(stderr,
            "cards: a line joined to a card whose lines were dropped, line %d "
            "of %s\n",
            line->linenum_orig, line->linesource);
    exit(1);
  }
  if (line == card && lines->first) return;
  size_t length = strlen(line->line);
  KeptLine* kept = tmalloc(sizeof *kept + length + 1);
  kept->file = line->linesource;
  kept->number = line->linenum_orig;
  memcpy(kept->text, line->line, length + 1);
  if (lines->last) {
    lines->last->next = kept;
  } else {
    lines->first = kept;
  }
  lines->last = kept;
  lines->named |= IsNamed(line->linesource);
}

// Drops the kept lines of the cards of an included file, from `first` to
// `last`, that hold no line of a named file, but for the last of those that
// hold lines. Named and declared by keep_lines.patch, which calls it.
static void inp_keep_lines_included(const struct card* first,
                                    const struct card* last) {
  if (named_file_count == 0) return;
  KeptLines* latest = NULL;
  for (const struct card* card = first; card; card = card->nextcard) {
    KeptLines* lines = KeptLinesOf(card, false);
    if (lines && !lines->dropped) {
      if (latest && !latest->named) {
        for (KeptLine *kept = latest->first, *next; kept; kept = next) {
          next = kept->next;
          tfree(kept);
        }
        latest->first = latest->last = NULL;
        latest->dropped = true;
      }
      latest = lines;
    }
    if (card == last) break;
  }
}

// A line of a card, its file, its number and its text: one that is kept, or
// the card's own, and the next that is kept.
typedef struct CardLine {
  const char* file;
  int number;
  const char* text;
  const KeptLine* next;
} CardLine;

// Sets `line` to the first line of `card`, and returns true.
static bool FirstLine(const struct card* card, CardLine* line) {
  KeptLines* lines = KeptLinesOf(card, false);
  if (lines && lines->dropped) {
    fprintf(stderr, "cards: a card whose lines were dropped, line %d of %s\n",
            card->linenum_orig, card->linesource);
    exit(1);
  }
  if (!lines) {
    *line = (CardLine){card->linesource, card->linenum_orig, card->line, NULL};
    return true;
  }
  const KeptLine* kept = lines->first;
  *line = (CardLine){kept->file, kept->number, kept->text, kept->next};
  return true;
}

// Sets `line` to the next line of its card, and returns whether it has one.
static bool NextLine(CardLine* line) {
  const KeptLine* kept = line->next;
  if (!kept) return false;
  *line = (CardLine){kept->file, kept->number, kept->text, kept->next};
  return true;
}

// Returns the bytes that `line` takes as a Line.
static size_t LineSize(const CardLine* line) {
  size_t size = BytesSize(line->file) + BytesSize(line->text);
  if (line->number > 0) size += 1 + VarintSize((uint64_t)line->number);
  return size;
}

// Returns whether `card` is one of the comments that ngspice puts around an
// included file's cards, which keep_lines.patch marks.
static bool IsIncludeMark(const struct card* card) { return card->compmod < 0; }

// Returns the bytes that `card` takes as a Card.
static size_t CardSize(const struct card* card) {
  size_t size = BytesSize(card->line) + (IsIncludeMark(card) ? 2 : 0);
  CardLine line;
  for (bool more = FirstLine(card, &line); more; more = NextLine(&line)) {
    size_t length = LineSize(&line);
    size += 1 + VarintSize(length) + length;
  }
  return size;
}

static void PutCard(FILE* out, const struct card* card) {
  PutBytes(out, kCardText, card->line);
  CardLine line;
  for (bool more = FirstLine(card, &line); more; more = NextLine(&line)) {
    PutKey(out, kCardLines, kLengthDelimited);
    PutVarint(out, LineSize(&line));
    PutBytes(out, kLineFile, line.file);
    if (line.number > 0) {
      PutKey(out, kLineNumber, kVarint);
      PutVarint(out, (uint64_t)line.number);
    }
    PutBytes(out, kLineText, line.text);
  }
  if (IsIncludeMark(card)) {
    PutKey(out, kCardInclude, kVarint);
    PutVarint(out, 1);
  }
}

// Returns whether `card` is one that the options choose: with --file, one that
// holds a line of a file that it names, and with --kind, one whose text begins
// with one of `kinds`, the prefixes.
static bool IsChosen(const struct card* card, char** kinds, int kind_count) {
  bool found = named_file_count == 0;
  if (!found) {
    KeptLines* lines = KeptLinesOf(card, false);
    found = lines ? lines->named : IsNamed(card->linesource);
  }
  if (!found) return false;
  for (int i = 0; i < kind_count; i++) {
    if (ciprefix(kinds[i], card->line)) return true;
  }
  return kind_count == 0;
}

int main(int argc, char** argv) {
  const char* behaviour = NULL;
  const char* deck_path = NULL;
  const char* output_path = NULL;
  char** kinds = TMALLOC(char*, argc);
  int kind_count = 0;
  int extra = 0;
  named_files = TMALLOC(char*, argc);
  for (int i = 1; i < argc; i++) {
    if (strncmp(argv[i], "--ngbehavior=", 13) == 0) {
      behaviour = argv[i] + 13;
    } else if (strncmp(argv[i], "--file=", 7) == 0) {
      named_files[named_file_count++] = argv[i] + 7;
    } else if (strncmp(argv[i], "--kind=", 7) == 0 && argv[i][7]) {
      kinds[kind_count++] = argv[i] + 7;
    } else if (!deck_path) {
      deck_path = argv[i];
    } else if (!output_path) {
      output_path = argv[i];
    } else {
      extra++;
    }
  }
  if (!output_path || extra) {
    fprintf(stderr,
            "usage: cards [--ngbehavior=<mode>] [--file=<path>]... "
            "[--kind=<prefix>]... <deck> <output>\n");
    return 2;
  }

  // As ngspice's main starts its front end, before it reads any file.
  ivars(argv[0]);
  cp_in = stdin;
  cp_out = stdout;
  cp_err = stderr;
  if (SIMinit(&nutmeginfo, &ft_sim) != OK) return 1;
  cp_program = ft_sim->simulator;
  if (behaviour) cp_vset("ngbehavior", CP_STRING, behaviour);

  FILE* deck_file = fopen(deck_path, "r");
  if (!deck_file) {
    perror(deck_path);
    return 1;
  }
  char* directory = ngdirname(deck_path);
  set_compat_mode();
  struct card* deck =
      inp_read(deck_file, 1, directory, deck_path, false, false).cc;
  fclose(deck_file);
  if (deck && deck->nextcard) {
    utf8_syntax_check(deck->nextcard);
    inp_check_syntax(deck->nextcard);
  }

  FILE* out = fopen(output_path, "wb");
  if (!out) {
    perror(output_path);
    return 1;
  }
  for (const struct card* card = deck; card; card = card->nextcard) {
    if (IsChosen(card, kinds, kind_count)) {
      PutKey(out, kCardsCards, kLengthDelimited);
      PutVarint(out, CardSize(card));
      PutCard(out, card);
    }
  }
  int failed = ferror(out);
  failed |= fclose(out);
  if (failed) {
    perror(output_path);
    return 1;
  }
  return 0;
}
