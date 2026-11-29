// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

// Pure state helpers for the Parameters & Requirements view
// (`ledare/view/parameters`).

export const INITIAL_VIAS_SHOWN = 12;

// Creates the initial UI state for a parsed `PageModel`.
export function initialState(data) {
  const firstTab =
    Array.isArray(data.tabs) && data.tabs.length > 0
      ? data.tabs[0].id
      : "overview";
  return {
    tab: firstTab,
    open: null,
    allVias: {},
  };
}
