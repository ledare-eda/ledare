// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Pure state helpers for the sign-off view.

export const INITIAL_ITEMS_SHOWN = 8;

// Creates the initial UI state for a parsed `PageModel`.
export function initialState(data) {
  const firstTab =
    Array.isArray(data.tabs) && data.tabs.length > 0
      ? data.tabs[0].id
      : "lines";
  return {
    tab: firstTab,
    order: "table",
    legendOpen: false,
    open: null,
    focus: null,
    all: false,
    pick: null,
    placesAll: false,
    placesClosing: false,
    layoutVisited: firstTab === "layout",
    withinOpen: false,
    expandedGroups: {},
    expandedFolds: {},
    closingFolds: {},
    pickedFinding: null,
    findingFocus: null,
    pickedMissing: "",
  };
}

// Flattens all parts into heading and row entries in the chosen precomputed
// order (`"table"` or `"attention"`), so one `x-for` over `tbody` keeps each
// row paired with its detail row when switching orders.
export function tableEntries(parts, order) {
  const out = [];
  for (const part of parts || []) {
    out.push({
      key: `head:${part.basis}`,
      head: true,
      title: part.title,
      summary: part.summary,
    });
    const indices =
      order === "attention" ? part.attention_order : part.table_order;
    for (const idx of indices || []) {
      const row = part.rows[idx];
      if (!row) continue;
      out.push({
        key: `row:${row.id}`,
        head: false,
        row,
      });
    }
  }
  return out;
}

// Ordered list of row ids currently visible in the table, for keyboard motion.
export function orderedRowIds(parts, order) {
  const ids = [];
  for (const entry of tableEntries(parts, order)) {
    if (!entry.head) ids.push(entry.row.id);
  }
  return ids;
}
