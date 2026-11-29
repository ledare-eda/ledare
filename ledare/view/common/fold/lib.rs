// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Stylesheet (`fold.css`) for collapsible `.inspector` disclosures, animated
//! height wrappers (`.fwrap`, `.dwrap`), and expanding-table-row disclosure
//! chevrons (`table.lines td.chev`), which views that use them
//! (`ledare/view/spec`, `ledare/view/signoff`) add to their shadow root after
//! the views' shared chrome (`view_common::html::CHROME_CSS`). Views that use
//! none of them (layout, schematic) leave it out so the chrome carries no
//! row-table or fold rules. Floating hover tooltips (`.tip`) live separately
//! in `view_common::html::TIP_CSS` (`tip.css`).

#![deny(missing_docs)]

/// Shared rules for disclosures, fold wrappers, and table-row chevrons,
/// together with fold timing tokens (`--lv-fold-duration`,
/// `--lv-fold-easing`).
pub const FOLD_CSS: &str = include_str!("fold.css");
