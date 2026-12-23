<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: say order where it is meant

**Draft for review, 2026-12-23.** Nothing here is implemented. No Bazel target
was run for it. The counts are of the blocks' `.stk` files at `f6e728d45`.

A stick diagram has two problems with order. Where an order is meant, it is
often spread over many separate statements. Where none is meant, a wire's text
states one anyway. This proposal has three parts:

1. **Statements:** `left_to_right(a, b, c)` and `top_to_bottom(a, b, c)` replace
   `left_of(a, b)` and `above(a, b)`, and take a list.
2. **Joins:** a wire's plain list says only what is connected. `among(...)` and
   `in_order(...)` say where a column stands against contacts.
3. **The layout viewer** draws the whole list when one of its items is hovered.

Parts 1 and 3 should change no drawing. Part 2 may, so it starts with a trial.

This takes up "Bracketed joins" from the future work of
[explicit_references.md](done/explicit_references.md).

## Ordered statements

This is from
[fd_ota_top_to_bottom.stk](../../blocks/fd_ota/fd_ota_top_to_bottom.stk):

```python
# today
above(vss_pin_u, vss_pin_shu),
above(vss_pin_shu, vss_pin_g),
above(vss_pin_g, vss_pin_shl),
above(vss_pin_shl, vss_pin_l),

# proposed
top_to_bottom(vss_pin_u, vss_pin_shu, vss_pin_g, vss_pin_shl, vss_pin_l),
```

**The gain is certainty more than length.** Separate pairs may form a list, or
they may branch. A reader can only tell by comparing every name, without making
a mistake. A list can't branch.

The blocks almost never need a branch. Of the 17 groups that two or more
one-line pairs form today:

| The pairs form | Groups |
| -- | -- |
| A plain list | 15 |
| One list for each PDK, their pairs mixed together | 1 |
| A real branch, one track above two vias | 1 |

The mixed one becomes two lists that can be read on their own:

```python
top_to_bottom(cmfb_cl_u, cmfb_cl_pair, cmfb_cl_p, when = not gf180),
top_to_bottom(cmfb_cl_pair, cmfb_cl_cc, cmfb_cl_p, when = gf180),
```

### The rules

```
left_to_right(
    *items: Ref<Orderable> | ContactSet,
    layers: F<List[Layer]>? = None,
) -> Statement
top_to_bottom(
    *items: Ref<Orderable>,
    layers: F<List[Layer]>? = None,
) -> Statement
```

- **Items:** two or more, each once. `why` and `when` apply to the whole list.
- **Meaning:** each item stands before every later one. Any two of them are
  ordered as `left_of` or `above` orders two today: on each layer that both have
  metal on, or on those of them that `layers` names.
- **Contacts:** `left_to_right` takes a contact set where `left_of` does today,
  beside a column. Two sets may not be neighbours, and a list with a set takes
  no `layers`. The rows order two sets already.
- **No empty steps:** two neighbours must have such a layer in common, in a list
  of two as well. If they have none, nothing would hold one before the other,
  and the diagram is refused there, naming the two and the layers of each.
- **No split lists:** a list may not start with the item that another list ends
  with, where both have the same direction, `when` and `layers`. The two are one
  list, and the diagram is refused at the later one, naming both. If each has a
  `why`, the joined list's `why` gives both reasons.

The last two apply to diagrams only. A script's order without `layers` separates
every shape of its items, and a script may compute its orders in a loop.

**Why no empty steps.** Today `above(a, b)` between things with no common layer
is accepted and does nothing. A list with such a step would read as if it held
`b` between `a` and `c`, and `b` could land anywhere:

```python
# a, c: vias on m2 and m3.  b: a wire on m4 alone.
top_to_bottom(a, b, c),  # refused: a and b have no layer in common
top_to_bottom(a, c),  # what can be held
```

**Why no split lists.** Without this rule, `top_to_bottom(a, b)` and
`top_to_bottom(b, c)` would bring back the search for matching names. With it,
two lists that share an item either branch or hold under different conditions.

**The two rules never trap an author.** A joined list has the same neighbours as
its two parts, so if both parts are accepted, the whole is too. That is why the
check looks at neighbours. A check that `a` is held before `c` would not have
this property. If `b` is long in the list's direction, `a` can be before `b` on
m2 and `b` before `c` on m3, which says nothing of `a` and `c` on m4. The two
lists would have to be joined, and the joined list would be refused.

Such a list is accepted and made true: it orders `a` and `c` on m4 as well, as
it orders every pair. An author who doesn't want that names the `layers` of each
list, and lists with different `layers` stay apart.

The expansion already orders every two tracks of a frame that share a layer, and
not only neighbours. It once left out a pair that two others seemed to imply.
One of those two was never stated, and the lowering drew the pair reversed
([routing.md](../internal/decisions/routing.md#stick-diagrams)).

### Scripts

Scripts get the same two words. Of the 43 calls of `left_of` and `above` in the
blocks' scripts, 15 already pass more than two things. `name`, `own` and `label`
stay as they are.

`top_to_bottom()` is taken there today: it asks for the metal fill to be
mirrored across the middle row. No block's script calls it, only Ledare's own
tests, and its name doesn't mention fill. Rename it to `mirrored_fill()`, and
the option `frame(top_to_bottom = True)` to `mirrored_fill = True`. Both keep
their `axis`. The sign-off report already uses the word for this.

### What else has to follow

- **`above = [...]` on a row** keeps its name. It lists the tracks over the row
  and would no longer share a word with a statement.
- **Conflict messages** name the pair that can't hold as well as its list. For a
  list of five, the list alone would say less than `above(a, b)` does today.
- **The choices report** suggests an open order in the new words.
- **Old words are simply unknown.** There is no alias and no hint.

## Joins on a wire

A row has already placed its contacts. A column that joins the same wire still
needs a place across. The three forms differ in where the column `x` may stand:

```
                                C     C     C
contacts, x               =========================   anywhere
among(contacts, x)              =============         from the first contact to the last
in_order(contacts, x)                        ======   right of all of them
in_order(x, contacts)     ======                      left of all of them
```

The wire then runs as far as it must to reach the contacts and `x`.

| Meaning | Today | Proposed |
| -- | -- | -- |
| Anywhere | can't be written | `contacts, x` |
| Within the contacts | `[contacts, x]` | `among(contacts, x)` |
| On one side | `contacts, x` | `in_order(contacts, x)` |

### Why change it

- **Readers don't expect a plain list to state a side.** In a small test, 3 of
  10 fresh readers from five models read `wire("t", contacts(load), t_col)`
  correctly. The test was written before nets became references, and it didn't
  state the left-to-right rule. Readers of `[contacts(r), x]` were right 2 times
  in 5, and of `among(contacts(r), x)` 5 times in 5. `in_order` has not been
  tested.
- **Authors must state something they may not mean.** There is no way to say
  "connected, anywhere". A resize can then make the written side false, and the
  diagram is refused though its circuit is fine. The authors of a downstream SAR
  ADC recorded 19 builds in one round spent on this. The figure is from their
  own notes, read by an agent, and has not been checked against the builds.
- **Rails already work this way.** The order of a rail's joins says nothing, and
  where a column lands is the lowering's choice within what `columns` says
  ([stick_format.md](../stick_format.md#rails)). A plain wire would follow the
  same rule.

### The rules

```
wire(net, *joins: Join | Among | InOrder, ...)
among(*joins: Join) -> Among
in_order(*joins: Join | Among) -> InOrder
```

A strap takes the same three forms. `Among` and `InOrder` are not joins: they
take no label or `cuts`, and nothing else accepts them.

- **A plain list** says what is connected. The formatter writes contacts and
  gates first and then the columns in the order of `columns`, as on a rail, so
  that the text doesn't look like a claim about sides.
- **`among`** holds at least one contact or gate set and at least one column.
  Each column stands at or between the outermost contacts and gate vias in the
  group. This is what brackets mean today.
- **`in_order`** also holds at least one set and one column. A column in it
  stands right of every contact and gate via written before it and left of every
  one written after it. This is what a plain list means today, with the same
  refusal where the rows place them the other way.
- **Nesting:** `among` may stand inside `in_order`, as in
  `in_order(among(gate(tail), ibias), ibias_link)`. Nothing else nests.

**`columns` still counts.** Where it writes a column outside a row's ends, the
column stands outside that row's contacts on every wire that takes both, unless
the column is `unordered` against the row. The wire's own order says this today.
`columns` alone wouldn't always, as it binds a column only against a band that
the column reaches. A rough count finds about 60 of 350 such pairs where it
doesn't reach. With this rule those wires keep their drawings.

**A free end names its side.** `end()` is first or last in the list today, which
a plain list can no longer say. Write `end("left")` or `end("right")`. There are
70 in the blocks, 6 of them on a wire that also takes contacts.

### What it means for today's wires

| What the wire has today | Wires | Becomes |
| -- | -- | -- |
| No contacts together with a column | 248 | Unchanged |
| Sides that `columns` gives too | 269 | A plain list, with the same drawing |
| Brackets alone | 114 | `among`, or a plain list where that draws as well |
| A side that `columns` doesn't give | 80 | `in_order`, or a plain list where that draws as well |
| Brackets and sides together | 8 | Both of the above |

So about 200 of 719 wires depend on the trial. The folded cascode has 31 of the
86 wires that state a side of their own.

### The trial

The question is how often the freedom hurts. The lowering minimises area and
wire length. It doesn't know what a block's specs are sensitive to.

1. **Draw an open column.** Today a landing stands between two known points of
   its wire. An open one may also stand beyond the last contact, where the wire
   must grow to reach it. This looks possible in Stick's expansion alone, with a
   run between two free ends that all of its vias land within, as it already
   makes for some facing joins (`expansion/run.rs`). That is untested.
2. **Draw the folded cascode with plain lists** on both PDKs, in place of both
   its stated sides and its brackets. Compare area, solve work, DRC, LVS and the
   post-layout results with today's.
3. **Add back what is needed.** Put in `in_order` or `among` only where the
   result got worse, and count each.
4. **Replay the ADC's resizes** that were refused, and see whether they draw
   without an edit. One of the recorded cases was about brackets, not plain
   order, and its cause may be a side that `columns` states. This proposal
   wouldn't fix that. `unordered` might.

**If few come back,** adopt the rules above. As a starting point, take "few" to
be under a third of the 31 wires, with no spec result or solve limit worse.

**If many do,** the sides carry real intent and shouldn't be dropped silently.
Adopt the same words, but refuse a plain list that leaves a column's side open,
so that the author has to choose. The text would still stop claiming more than
it says, and no drawing would change.

## The layout viewer

Hovering a via, or the header of a column or a track, already draws its nearest
limit on each side. Where that limit is another free item, it is an amber arrow
such as `↓ vss_pin_g (order only)`. So the canvas shows one neighbour each way,
and a reader has to hover from item to item to follow the rest.

With lists, **hovering any item draws its whole list on the canvas:**

```
  1  vss_pin_u       amber
  ↓
  2  vss_pin_shu     amber
  ↓
 [3] vss_pin_g       white, under the pointer
  ↓
  4  vss_pin_shl     amber
  ↓
  5  vss_pin_l       amber
```

- **Numbers and arrows** join the items in the order written. The hovered item
  stays white and the others take the amber that "order only" has today.
- **The rest of the hover stays:** the hard limits and the region where the item
  may stand. Where the nearest limit is the item's neighbour in the list, the
  list's arrow takes the place of the limit's.
- **An item in several lists** shows each of them. That only happens where the
  order branches or the lists have different `layers`.
- **It works where the hover does:** in Logical and Proportional, and pinned by
  a click. Mask and Interface don't show a single via or column.

**The cost is moderate.** The expansion records each authored list beside the
graph, with the nodes that each item became, as it does for `meet` and
`exclude_fill`. The graph keeps its pairs, so the lowering and every drawing
stay as they are. An item's hover already carries its own overlays, arrows and
badges among them. What remains is to build the list's overlays, to keep their
labels apart where vias stand close, and the tests.

**Leave out the orders that nobody wrote as a list.** What `rows` and `columns`
imply, and what the solver chose, is a partial order. Drawing it as a list would
claim more than is true. Those keep today's nearest limits.

Whether this earns its cost is best judged on a real block. Try it on the
top-to-bottom FD OTA, which would have 44 lists, and drop it if the canvas gets
harder to read. The other two parts don't depend on it.

## Steps

1. **Ordered statements,** in diagrams and scripts, with the rename of
   `top_to_bottom()`. Every drawing should stay as it is.
2. **The viewer's hover,** after step 1.
3. **The trial,** on a branch. It doesn't depend on steps 1 and 2.
4. **The join forms,** by the trial's outcome, so that blocks migrate once.

Before step 4, repeat the reading test with the three forms side by side.

Steps 1 and 4 change the Stick guide, and step 1 the guide to procedural layouts
too. The decisions on brackets, on the written order as the graph's orders and
on `unordered` in [routing.md](../internal/decisions/routing.md#stick-diagrams)
change with step 4.

## Acceptance

- **Step 1:** each list expands to the orders that its pairs did, and to those
  of its other pairs. In the blocks that adds three orders, to the Miller OTA's
  one list over two columns. Each other list is of one column's vias, which its
  metal orders already. Refused, each at its place: one item, an item twice, two
  contact sets side by side, two neighbours with no layer in common, and a list
  that continues another. Accepted: a branch, and two lists that share an item
  under different `when` or `layers`. Every order in the blocks' diagrams has a
  common layer today. At least two of Ledare's own tests accept an order that
  has none, and change.
- **Step 2:** hovering each item of a list draws the same list with the same
  numbers in Logical and Proportional. An item in no list hovers as today. Try
  two lists that share an item, and a diagram with subcells.
- **Step 4:** the 269 wires whose sides `columns` gives draw as before. Fixtures
  cover each form on a wire and a strap, with contacts, gate vias, parts, a row
  of cells and a mirrored half.

## Open questions

1. **Is one leftover case acceptable?** If `b` is long and `a` and `c` have no
   layer in common, a list can hold both steps and still let `c` stand before
   `a`. The two can't touch, so no layout goes wrong, but the list reads as if
   it held them. I propose to accept this. The case is rare, and refusing it
   needs a rule about long items that is hard to explain.
2. **How do facing joins pair when a column is open?** Contacts of two rows that
   face each other may share a via, unless a column is written between them. An
   open column is written nowhere in particular. 24 wires have contacts of two
   rows and a column outside brackets. The trial has to settle this.
3. **Is `mirrored_fill()` clear enough?** Fill is mirrored left to right
   already. The word adds the other direction. In a subcell, its `axis` is also
   what `place_rows` aligns frames by, which the name doesn't say.

## Not chosen

- **`in_order(a, b)` as the statement.** Between things on different wires it
  doesn't say which direction it means, and the items don't settle it: two vias
  can be ordered either way. Inside a wire the direction is clear.
- **`left_of(contacts, x)` beside the wire** where a side is meant. It repeats
  the contacts and stands away from the wire that it is about.
- **Keeping `left_of` with a list form of `above` alone.** `left_of` is clear as
  it is, but the two would then look like different kinds of statement.
- **Ordering a list's neighbours alone.** A long item in the middle would leave
  the ones around it unordered on the layers that it lacks.
- **Renaming brackets to `among` and nothing else.** A plain list would still
  state a side that readers don't expect.
- **An entry for each list in the viewer's sidebar.** The Statements tab doesn't
  list authored orders today, but the question comes up while looking at an item
  in the drawing, and 44 more rows would bury the others.
- **Lists in the routing graph for the viewer's sake.** One item can stand for
  several vias on several layers, so a list isn't always one chain there.
