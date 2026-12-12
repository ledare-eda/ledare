// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Pure helpers for the sign-off view's "On the layout" tab: resolving Rust's
// pointer-only `layout_groups` and `layout_unplaced` against `PageModel.parts`
// (no item duplication in JSON), counting placed items in a section,
// per-group 8-item truncation and roving-tabindex navigation, and translating
// `root._layoutView.focus(spec)`'s `{ shown, missing }` result into plain
// reader-facing words from `missing` alone (plus `shown` to tell whether a
// parent instance was highlighted).

import { holderOf } from "../../common/js/references.mjs";
import { INITIAL_ITEMS_SHOWN } from "./state.mjs";

// Resolves one section's pointer-based `LayoutGroupModel[]` against
// `PageModel.parts` into view groups referencing each `RowModel` and
// `ItemModel` directly. Each group carries a section-scoped `key` so a line
// appearing in both sections expands and collapses independently. Folded
// entries in "The rest" carry `folded: true`: openable multi-place folds carry
// `openable: true`, their union `focus`, and resolved `members` (one per
// distinct place, with `member_ids` where several items share a place);
// one-place folds carry `openable: false`, their representative's `focus`, and
// flat `member_ids` for "Show on the layout" lookup.
export function resolveLayoutGroups(parts, rawGroups, section = "") {
  const out = [];
  for (const grp of rawGroups || []) {
    const part = parts && parts[grp.part_index];
    const row = part && part.rows && part.rows[grp.row_index];
    if (!row) continue;
    const rowItems = Array.isArray(row.items) ? row.items : [];
    const items = [];
    const resolveLeaf = (
      it,
      itemIndex,
      layerTag,
      placeTag,
      foldId = null,
      { count = 1, countText = "", countTip = "", memberIds = null } = {},
    ) => {
      const whereText = it.where_text || "";
      const contextText =
        whereText && placeTag
          ? `${whereText} \u00b7 ${placeTag}`
          : whereText || placeTag;
      return {
        id: `${row.id}:${itemIndex}`,
        folded: false,
        openable: false,
        fold_id: foldId,
        row_id: row.id,
        item_index: itemIndex,
        item: it.item,
        quantity_label: it.quantity_label || "",
        layer_tag: layerTag,
        place_tag: placeTag,
        context_text: contextText,
        held: Boolean(it.held),
        share_text: it.held ? it.share_text : "",
        over: Boolean(it.over),
        accepted_flag: Boolean(it.accepted_flag),
        accepted_label: it.accepted_label || "",
        accepted_tip: it.accepted_tip || "",
        places_cap_short: it.places_cap_short || "",
        places_cap_text: it.places_cap_text || "",
        places_variant_short: it.places_variant_short || "",
        places_variant_text: it.places_variant_text || "",
        count,
        count_text: countText,
        count_tip: countTip,
        member_ids: memberIds,
        focus: it.focus,
      };
    };
    const validMemberIds = (indices) => {
      const ids = [];
      for (const idx of indices) {
        const mit = rowItems[idx];
        if (mit && mit.focus) ids.push(`${row.id}:${idx}`);
      }
      return ids;
    };
    for (const ref of grp.items || []) {
      const rep = rowItems[ref.item_index];
      if (!rep || !rep.focus) continue;
      const layerTag = ref.layer_tag || "";
      if (Array.isArray(ref.items) && ref.items.length > 0) {
        const foldId = `fold:${row.id}:${ref.item_index}`;
        const members = [];
        let foldItemCount = 0;
        for (const mref of ref.items) {
          const mit = rowItems[mref.item_index];
          if (!mit || !mit.focus) continue;
          const subMemberIds =
            Array.isArray(mref.members) && mref.members.length > 0
              ? validMemberIds(mref.members)
              : null;
          const subCount =
            subMemberIds && subMemberIds.length > 0 ? subMemberIds.length : 1;
          foldItemCount += subCount;
          members.push(
            resolveLeaf(
              mit,
              mref.item_index,
              layerTag,
              mref.place_tag || "",
              foldId,
              {
                count: subCount,
                countText: mref.count_text || "",
                countTip: mref.count_tip || "",
                memberIds:
                  subMemberIds && subMemberIds.length > 0 ? subMemberIds : null,
              },
            ),
          );
        }
        if (members.length === 0) continue;
        items.push({
          id: foldId,
          folded: true,
          openable: true,
          fold_id: null,
          row_id: row.id,
          item_index: ref.item_index,
          item: rep.item,
          quantity_label: rep.quantity_label || "",
          layer_tag: layerTag,
          place_tag: "",
          context_text: rep.where_text || "",
          held: Boolean(rep.held),
          share_text: rep.held ? rep.share_text : "",
          over: Boolean(rep.over),
          accepted_flag: Boolean(rep.accepted_flag),
          accepted_label: rep.accepted_label || "",
          accepted_tip: rep.accepted_tip || "",
          places_cap_short: rep.places_cap_short || "",
          places_cap_text: rep.places_cap_text || "",
          places_variant_short: rep.places_variant_short || "",
          places_variant_text: rep.places_variant_text || "",
          count: foldItemCount,
          count_text: ref.count_text || "",
          count_tip: ref.count_tip || "",
          open_label: ref.open_label || "",
          close_label: ref.close_label || "",
          focus: ref.union_focus || rep.focus,
          members,
          member_ids: null,
        });
      } else if (Array.isArray(ref.members) && ref.members.length > 0) {
        const foldId = `fold:${row.id}:${ref.item_index}`;
        const memberIds = validMemberIds(ref.members);
        if (memberIds.length === 0) continue;
        items.push({
          id: foldId,
          folded: true,
          openable: false,
          fold_id: null,
          row_id: row.id,
          item_index: ref.item_index,
          item: rep.item,
          quantity_label: rep.quantity_label || "",
          layer_tag: layerTag,
          place_tag: "",
          context_text: rep.where_text || "",
          held: Boolean(rep.held),
          share_text: rep.held ? rep.share_text : "",
          over: Boolean(rep.over),
          accepted_flag: Boolean(rep.accepted_flag),
          accepted_label: rep.accepted_label || "",
          accepted_tip: rep.accepted_tip || "",
          places_cap_short: rep.places_cap_short || "",
          places_cap_text: rep.places_cap_text || "",
          places_variant_short: rep.places_variant_short || "",
          places_variant_text: rep.places_variant_text || "",
          count: memberIds.length,
          count_text: ref.count_text || "",
          count_tip: ref.count_tip || "",
          open_label: "",
          close_label: "",
          focus: rep.focus,
          members: [],
          member_ids: memberIds,
        });
      } else {
        items.push(
          resolveLeaf(rep, ref.item_index, layerTag, ref.place_tag || ""),
        );
      }
    }
    if (items.length === 0) continue;
    out.push({
      key: section ? `${section}:${row.id}` : row.id,
      section,
      row_id: row.id,
      check: row.check,
      rating: row.rating,
      rate_class: row.rate_class,
      item_count: grp.item_count,
      shortfall_text: grp.shortfall_text || "",
      shortfall_class: grp.shortfall_class || "",
      summary_text: grp.summary_text || "",
      more_label: grp.more_label || "",
      less_label: grp.less_label || "",
      items,
    });
  }
  return out;
}

// Resolves Rust's pointer-based `PageModel.layout_groups` (`{ shortfalls,
// within }`) against `PageModel.parts`.
export function resolveLayoutSections(parts, rawLayoutGroups) {
  if (!rawLayoutGroups || typeof rawLayoutGroups !== "object") {
    return { shortfalls: [], within: [] };
  }
  return {
    shortfalls: resolveLayoutGroups(
      parts,
      rawLayoutGroups.shortfalls,
      "shortfalls",
    ),
    within: resolveLayoutGroups(parts, rawLayoutGroups.within, "within"),
  };
}

// Returns the groups currently visible across both sections: always the
// shortfalls section, followed by "The rest" when open.
export function visibleLayoutGroups(shortfalls, within, withinOpen) {
  const out = Array.isArray(shortfalls) ? shortfalls.slice() : [];
  if (withinOpen && Array.isArray(within)) {
    for (const grp of within) out.push(grp);
  }
  return out;
}

// Stable per-section expansion key for a group.
export function groupExpandKey(group) {
  return (group && (group.key || group.row_id)) || "";
}

// Resolves Rust's pointer-based `PageModel.layout_unplaced` against
// `PageModel.parts`.
export function resolveLayoutUnplaced(parts, rawUnplaced) {
  if (!rawUnplaced || !Array.isArray(rawUnplaced.lines)) return null;
  const lines = [];
  for (const entry of rawUnplaced.lines) {
    const part = parts && parts[entry.part_index];
    const row = part && part.rows && part.rows[entry.row_index];
    if (!row) continue;
    lines.push({
      row_id: row.id,
      check: row.check,
      count: entry.count,
    });
  }
  if (lines.length === 0) return null;
  return {
    heading: rawUnplaced.heading,
    lines,
  };
}

// Counts the placed items of all layout groups: every item, not every row, as
// a group's `item_count` (the model's) counts the items inside its folds.
export function countLayoutItems(groups) {
  let total = 0;
  for (const grp of groups || []) total += grp.item_count;
  return total;
}

// Returns the top-level entries currently shown for one group (first `limit`
// rows unless expanded).
export function visibleItemsOf(
  group,
  expandedGroups,
  limit = INITIAL_ITEMS_SHOWN,
) {
  const items = group && Array.isArray(group.items) ? group.items : [];
  if (
    (expandedGroups && expandedGroups[groupExpandKey(group)]) ||
    items.length <= limit
  ) {
    return items;
  }
  return items.slice(0, limit);
}

// Ordered list of entry ids currently visible in the layout tab's list
// (including place rows of open multi-place folded entries in place), for
// roving-tabindex keyboard motion.
export function orderedVisibleIds(
  groups,
  expandedGroups,
  limit = INITIAL_ITEMS_SHOWN,
  expandedFolds = null,
) {
  const ids = [];
  for (const grp of groups || []) {
    for (const it of visibleItemsOf(grp, expandedGroups, limit)) {
      ids.push(it.id);
      if (
        it.folded &&
        it.openable &&
        expandedFolds &&
        expandedFolds[it.id] &&
        Array.isArray(it.members)
      ) {
        for (const m of it.members) {
          ids.push(m.id);
        }
      }
    }
  }
  return ids;
}

// Looks up an entry by its stable id (`"<row_id>:<item_index>"` or
// `"fold:<row_id>:<item_index>"`), searching top-level entries, flat member ids
// of one-place folds, and opened place rows (and their merged member ids) of
// multi-place folds. Returns `{ group, item, pos, fold }` where `pos` is the
// top-level row index inside `group.items` and `fold` is the enclosing openable
// folded entry (or `null` for top-level entries, including one-place folds).
export function findLayoutItem(groups, id) {
  if (!id) return null;
  for (const group of groups || []) {
    const items = Array.isArray(group.items) ? group.items : [];
    for (let pos = 0; pos < items.length; pos++) {
      const entry = items[pos];
      if (!entry) continue;
      if (entry.id === id) {
        return { group, item: entry, pos, fold: null };
      }
      if (
        entry.folded &&
        !entry.openable &&
        Array.isArray(entry.member_ids) &&
        entry.member_ids.includes(id)
      ) {
        return { group, item: entry, pos, fold: null };
      }
      if (entry.folded && entry.openable && Array.isArray(entry.members)) {
        for (const m of entry.members) {
          if (
            m &&
            (m.id === id ||
              (Array.isArray(m.member_ids) && m.member_ids.includes(id)))
          ) {
            return { group, item: m, pos, fold: entry };
          }
        }
      }
    }
  }
  return null;
}

// Looks up an item entry across both sections, returning
// `{ section: "shortfalls" | "within", group, item, pos, fold }` or `null`.
export function findLayoutItemInSections(shortfalls, within, id) {
  const inShort = findLayoutItem(shortfalls, id);
  if (inShort) return { section: "shortfalls", ...inShort };
  const inWithin = findLayoutItem(within, id);
  if (inWithin) return { section: "within", ...inWithin };
  return null;
}

// Returns the entry id that owns `tabindex="0"` in the roving-tabindex list
// across the currently visible groups and open folds.
export function activeFindingTabId(
  groups,
  expandedGroups,
  findingFocus,
  limit = INITIAL_ITEMS_SHOWN,
  expandedFolds = null,
) {
  if (findingFocus) {
    const found = findLayoutItem(groups, findingFocus);
    if (
      found &&
      (found.pos < limit ||
        Boolean(
          expandedGroups && expandedGroups[groupExpandKey(found.group)],
        )) &&
      (!found.fold || Boolean(expandedFolds && expandedFolds[found.fold.id]))
    ) {
      return found.item.id;
    }
  }
  for (const grp of groups || []) {
    if (Array.isArray(grp.items) && grp.items.length > 0) {
      return grp.items[0].id;
    }
  }
  return null;
}

// Label for a group's truncation toggle, reading the model's precomputed
// wording (`"all 77 rows"` / `"first 8 rows"` when folded, `"all N"` /
// `"first 8"` when unfolded) with a fallback for bare group objects.
export function groupMoreLabel(group, expanded, limit = INITIAL_ITEMS_SHOWN) {
  if (expanded) {
    return (group && group.less_label) || `first ${limit}`;
  }
  if (group && group.more_label) return group.more_label;
  const items = group && Array.isArray(group.items) ? group.items : [];
  return `all ${items.length}`;
}

// Translates a focus result `{ shown, missing }` for a picked placed item into
// concise reader-facing text stating what the layout view could not highlight.
export function describeMissing(result, item) {
  if (!item || !item.focus) return "";
  if (!result || !result.missing) return "";

  const shown = result.shown || {};
  const missing = result.missing;
  const shownDevices = Array.isArray(shown.devices) ? shown.devices : [];
  const shownNets = Array.isArray(shown.nets) ? shown.nets : [];
  const missingDevices = Array.isArray(missing.devices) ? missing.devices : [];
  const missingNets = Array.isArray(missing.nets) ? missing.nets : [];
  const missingCells = Array.isArray(missing.cells) ? missing.cells : [];
  const missingBoxes = Array.isArray(missing.boxes) ? missing.boxes : [];
  const missingPoints = Array.isArray(missing.points) ? missing.points : [];
  const missingLayer =
    typeof missing.layer === "string" && missing.layer ? missing.layer : null;
  const shownLayer =
    typeof shown.layer === "string" && shown.layer ? shown.layer : null;

  const plural = Boolean(item.folded || item.count > 1);
  const poss = plural ? "their" : "its";
  const notes = [];

  if (missingDevices.length > 0) {
    const insideShown = new Map();
    const absent = [];
    for (const dev of missingDevices) {
      const top = holderOf(dev, "device");
      if (top !== null) {
        if (shownDevices.includes(top)) {
          if (!insideShown.has(top)) insideShown.set(top, []);
          insideShown.get(top).push(dev);
          continue;
        }
      }
      absent.push(dev);
    }
    for (const [top, list] of insideShown) {
      if (list.length === 1) {
        notes.push(
          plural
            ? `their device (${list[0]}) is inside ${top}: ${top} is shown`
            : `its device is inside ${top}: ${top} is shown`,
        );
      } else {
        notes.push(
          `${poss} devices (${list.join(", ")}) are inside ${top}: ${top} is shown`,
        );
      }
    }
    if (absent.length === 1) {
      notes.push(`device ${absent[0]} isn't in the layout`);
    } else if (absent.length > 1) {
      notes.push(`devices ${absent.join(", ")} aren't in the layout`);
    }
  }

  let layerExplained = false;
  if (missingNets.length > 0) {
    const childNets = [];
    const topNets = [];
    for (const net of missingNets) {
      if (holderOf(net, "net") !== null) childNets.push(net);
      else topNets.push(net);
    }
    if (childNets.length > 0) {
      const byTop = new Map();
      for (const net of childNets) {
        const top = holderOf(net, "net");
        if (!byTop.has(top)) byTop.set(top, []);
        byTop.get(top).push(net);
      }
      for (const [top, list] of byTop) {
        const suffix = shownDevices.includes(top)
          ? `: ${top} is shown`
          : ": child nets aren't addressable";
        if (list.length === 1) {
          notes.push(`${poss} net (${list[0]}) is inside ${top}${suffix}`);
        } else {
          notes.push(
            `${poss} nets (${list.join(", ")}) are inside ${top}${suffix}`,
          );
        }
      }
    }
    if (topNets.length > 0) {
      const layerName = missingLayer || shownLayer;
      if (layerName) {
        if (missingLayer) layerExplained = true;
        if (topNets.length === 1) {
          notes.push(
            plural || shownNets.length > 0
              ? `net ${topNets[0]} can't be highlighted on layer ${layerName}`
              : `its net can't be highlighted on layer ${layerName}`,
          );
        } else {
          notes.push(
            `${poss} nets (${topNets.join(", ")}) can't be highlighted on layer ${layerName}`,
          );
        }
      } else if (topNets.length === 1) {
        notes.push(`net ${topNets[0]} isn't in the layout`);
      } else {
        notes.push(`nets ${topNets.join(", ")} aren't in the layout`);
      }
    }
  }

  if (missingLayer && !layerExplained) {
    if (
      shownDevices.length > 0 &&
      shownNets.length === 0 &&
      missingNets.length === 0
    ) {
      notes.push(
        `layer ${missingLayer} doesn't filter devices (shown in full)`,
      );
    } else {
      notes.push(`layer ${missingLayer} can't be highlighted`);
    }
  }

  if (missingCells.length === 1) {
    notes.push(
      missingBoxes.length > 0
        ? `${poss} boxes in cell ${missingCells[0]} lie outside the layout`
        : `cell ${missingCells[0]} isn't placed in the layout`,
    );
  } else if (missingCells.length > 1) {
    notes.push(`cells ${missingCells.join(", ")} aren't placed in the layout`);
  }

  if (
    missingBoxes.length > 0 &&
    !(missingCells.length === 1 && (shown.boxes || 0) === 0)
  ) {
    notes.push(
      missingBoxes.length === 1
        ? "1 box lies outside the layout"
        : `${missingBoxes.length} boxes lie outside the layout`,
    );
  }

  if (missingPoints.length === 1) {
    notes.push(
      plural || (shown.points || 0) > 0
        ? "1 point lies outside the layout"
        : "its point lies outside the layout",
    );
  } else if (missingPoints.length > 1) {
    notes.push(`${missingPoints.length} points lie outside the layout`);
  }

  if (shown.truncated) {
    notes.push("more than 1024 cell placements (truncated)");
  }

  return notes.join("; ");
}
