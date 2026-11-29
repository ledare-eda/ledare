// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Interactive HTML view of one process of a block's sign-off table
//! (`ledare.signoff.table.SignoffTable`), written by `<name>_<pdk>_signoff_view`.
//!
//! The view decodes the binary protobuf produced by `<name>_<pdk>_signoff_data`
//! and lays it out directly, linking no judging crate and applying no
//! per-family logic or prose parsing. It emits a Declarative Shadow DOM
//! fragment (`html::fragment`) with a readable static no-JS fallback and an
//! Alpine.js live view (`Lines` tab, plus `On the layout` when a layout view
//! fragment is supplied), wrapped in the shared standalone page (`html::page`)
//! when not invoked with `--fragment`.

#![deny(missing_docs)]

pub mod html;
pub mod model;

/// Command-line usage line for the `signoff_view` binary.
pub const USAGE: &str = "usage: signoff_view --table=<signoff_data.binpb> --pdk=<pdk> \
    --output=<page.html> [--layout=<gds_view_fragment.html>] [--fragment] \
    [--id=<id>] [--height=<px>] [--probe-group=<group>]";

/// Renders `table` for `pdk` into a standalone HTML page (or, when `fragment`
/// is true, a Shadow DOM fragment alone).
///
/// # Errors
///
/// Returns an error if `pdk` is not present in `table`, if a part or line has
/// an unsupported enum value, or if `options.id` is not a valid HTML/CSS id.
pub fn render(
    table: &signoff_table_rust_proto::ledare::signoff::table::SignoffTable,
    pdk: &str,
    options: &html::Options,
    fragment: bool,
) -> Result<String, String> {
    if let Some(id) = &options.id
        && !html::valid_id(id)
    {
        return Err(format!(
            "--id={id}: an id is a letter, then letters, digits, - and _"
        ));
    }
    let process = model::select_process(table, pdk)?;
    let page_model = model::build_with_layout(
        table,
        process,
        options.probe_group.as_deref(),
        options.layout.is_some(),
    )?;
    let id = match &options.id {
        Some(id) => id.clone(),
        None => {
            let bytes = buffa::Message::encode_to_vec(table);
            html::default_id(
                &page_model.block,
                pdk,
                &html::digest(&[
                    &bytes,
                    pdk.as_bytes(),
                    &options.height.unwrap_or(0).to_le_bytes(),
                    options.layout.as_deref().unwrap_or("").as_bytes(),
                ]),
            )
        }
    };
    let frag = html::fragment(&page_model, &id, options);
    if fragment {
        Ok(frag)
    } else {
        Ok(html::page(
            &format!("{} on {}: sign-off", page_model.block, page_model.pdk),
            &frag,
        ))
    }
}
