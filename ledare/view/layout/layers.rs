//! Layer resolution for the routing view: maps Ledare's logical layer names
//! (`"nwell"`, `"diff"`, `"poly"`, `"m1"`, `"via1"`, `"m2"`, `"capm"`, …)
//! through the PDK descriptor's `LayoutRules.layers` and KLayout's `.lyp`
//! (via [`gds_view`]) so the routing view renders with each PDK's authentic
//! KLayout colours, stipples, frames and draw order while naming no PDK in
//! code.

use std::collections::{BTreeMap, BTreeSet};

use gds_view::PdkLayers;
use gds_view::data::{self, Fill, Layer, Look};
use gds_view::lyp::LayerProperties;

/// Resolved layer palette for a routing scene.
#[derive(Debug, Clone)]
pub struct Palette {
    /// KLayout layers in draw order (bottom to top), ready for JSON output.
    pub look: Look,
    /// Map from Ledare logical layer name (e.g. `"m1"`, `"diff"`, `"poly"`)
    /// to the index in `look.layers` that draws shapes on that layer.
    pub by_name: BTreeMap<String, usize>,
    /// Ledare logical name(s) represented by each layer index (for clean
    /// display beside the `.lyp` name).
    pub logical_names: Vec<String>,
}

/// Canonical bottom-to-top stacking priority for logical layers when no `.lyp`
/// order distinguishes them (or for fallback layers without `.lyp`).
fn stack_rank(name: &str) -> (u8, String) {
    let rank = match name {
        "nwell" | "pwell" | "dnwell" => 10,
        "nplus" | "pplus" | "nsdm" | "psdm" => 15,
        "diff" | "tap" => 20,
        "poly" | "resistor" => 30,
        "npc" | "rpm" => 35,
        "contact" | "licon" => 40,
        "li" => 45,
        "mcon" => 48,
        "m1" => 50,
        "via1" => 55,
        "m2" => 60,
        "via2" => 65,
        "m3" => 70,
        "via3" => 75,
        "m4" => 80,
        "capm" | "cap2m" => 84,
        "capm_via" => 86,
        "via4" => 88,
        "m5" => 90,
        "via5" => 95,
        "m6" => 100,
        _ => 110,
    };
    (rank, name.to_owned())
}

/// Builds a [`Palette`] covering `used_names` (Ledare logical layer names)
/// using `pdk` (which maps names to GDS layer/datatype) and `properties`
/// (KLayout's `.lyp`), when given.
///
/// # Errors
///
/// Returns an error if a matched `.lyp` entry references an unknown stipple or
/// line style.
pub fn resolve(
    used_names: &BTreeSet<String>,
    pdk: Option<&PdkLayers>,
    properties: Option<&LayerProperties>,
) -> Result<Palette, String> {
    // Collect unique GDS keys referenced by the used logical layers.
    let mut keys_set: BTreeSet<(i32, i32)> = BTreeSet::new();
    let mut name_to_key: BTreeMap<String, (i32, i32)> = BTreeMap::new();
    let mut unmapped: Vec<String> = Vec::new();

    for name in used_names {
        if let Some(key) = pdk.and_then(|p| p.named.get(name)).copied() {
            keys_set.insert(key);
            name_to_key.insert(name.clone(), key);
        } else {
            unmapped.push(name.clone());
        }
    }

    let sources: Vec<(i32, i32)> = keys_set.iter().copied().collect();
    let mut look =
        data::look(&sources, properties).map_err(|error| format!("layer look: {error}"))?;
    if let Some(pdk) = pdk {
        data::show_layers(&mut look.layers, &pdk.pins, &pdk.fill_marks);
    }

    // Ensure every active routing/device layer starts visible unless it is a
    // fill mark or subtle implant (implants stay toggleable, visible by
    // default only when explicitly used).
    for layer in &mut look.layers {
        let is_fill_mark =
            pdk.is_some_and(|p| layer.listed.is_some_and(|key| p.fill_marks.contains(&key)));
        if !is_fill_mark {
            layer.visible = true;
        }
    }

    // Map each source index to the top-most KLayout layer entry that draws it.
    let mut source_to_layer_idx: BTreeMap<(i32, i32), usize> = BTreeMap::new();
    for (idx, layer) in look.layers.iter().enumerate() {
        for &src_idx in &layer.sources {
            if let Some(&key) = sources.get(src_idx) {
                source_to_layer_idx.insert(key, idx);
            }
        }
    }

    // Track logical names attached to each entry in `look.layers`.
    let mut grouped_names: Vec<Vec<String>> = vec![Vec::new(); look.layers.len()];
    let mut by_name: BTreeMap<String, usize> = BTreeMap::new();

    for (name, key) in &name_to_key {
        if let Some(&idx) = source_to_layer_idx.get(key) {
            by_name.insert(name.clone(), idx);
            grouped_names[idx].push(name.clone());
        }
    }

    // Add fallback synthetic layers for any logical layer not present in the
    // PDK descriptor (e.g., unit tests without a PDK descriptor, or schematic
    // cell outline pseudo-layer).
    unmapped.sort_by_key(|name| stack_rank(name));
    for name in unmapped {
        let idx = look.layers.len();
        let (fill, frame, stipple) = fallback_style(&name);
        look.layers.push(Layer {
            layer: i32::try_from(idx + 1).unwrap_or(1),
            datatype: 0,
            sources: vec![idx],
            listed: None,
            name: name.clone(),
            fill: fill.to_owned(),
            frame: frame.to_owned(),
            visible: true,
            stipple,
            width: 1,
            dash: String::new(),
            transparent: false,
            xfill: false,
            offset: 0,
            group: None,
        });
        by_name.insert(name.clone(), idx);
        grouped_names.push(vec![name]);
    }

    // Build readable display names combining logical name with `.lyp` label
    // where they differ (e.g., `m2 (met2.drawing)` or `diff`).
    let mut logical_names = Vec::with_capacity(look.layers.len());
    for (idx, layer) in look.layers.iter_mut().enumerate() {
        let names = &grouped_names[idx];
        let joined = names.join("/");
        if !joined.is_empty() && !layer.name.to_ascii_lowercase().starts_with(&joined) {
            // Keep the `.lyp` name concise beside Ledare's logical name.
            let lyp_short = layer.name.split(" - ").next().unwrap_or(&layer.name).trim();
            if lyp_short.eq_ignore_ascii_case(&joined) {
                layer.name = joined.clone();
            } else {
                layer.name = format!("{joined} ({lyp_short})");
            }
        }
        logical_names.push(if joined.is_empty() {
            layer.name.clone()
        } else {
            joined
        });
    }

    Ok(Palette {
        look,
        by_name,
        logical_names,
    })
}

/// Deterministic fallback colour palette used when no `.lyp` or PDK descriptor
/// is supplied (e.g. standalone unit tests).
fn fallback_style(name: &str) -> (&'static str, &'static str, Fill) {
    match name {
        "nwell" | "pwell" => ("#4b7a4b", "#77b377", Fill::Translucent),
        "diff" | "tap" => ("#3ea853", "#6de084", Fill::Translucent),
        "poly" => ("#d94646", "#ff7070", Fill::Translucent),
        "resistor" => ("#c47a2b", "#f0a651", Fill::Translucent),
        "contact" | "licon" | "mcon" => ("#c9b836", "#f5e663", Fill::Translucent),
        "li" => ("#9b59b6", "#c98be8", Fill::Translucent),
        "m1" => ("#3b82f6", "#7cb2ff", Fill::Translucent),
        "via1" => ("#f59e0b", "#fcd34d", Fill::Translucent),
        "m2" => ("#ec4899", "#f9a8d4", Fill::Translucent),
        "via2" => ("#10b981", "#6ee7b7", Fill::Translucent),
        "m3" => ("#a855f7", "#d8b4fe", Fill::Translucent),
        "via3" => ("#06b6d4", "#67e8f9", Fill::Translucent),
        "m4" => ("#f97316", "#fdba74", Fill::Translucent),
        "capm" | "cap2m" => ("#14b8a6", "#5eead4", Fill::Translucent),
        "m5" => ("#eab308", "#fde047", Fill::Translucent),
        "cell" => ("#64748b", "#94a3b8", Fill::Hollow),
        _ => ("#8b949e", "#c9d1d9", Fill::Translucent),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use gds_view::{PdkLayers, lyp};

    use super::resolve;

    #[test]
    fn fallback_palette_orders_layers_from_bottom_to_top() {
        let used: BTreeSet<String> = ["m2", "diff", "m1", "poly", "nwell"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let palette = resolve(&used, None, None).expect("fallback palette");
        let names: Vec<&str> = palette
            .look
            .layers
            .iter()
            .map(|l| l.name.as_str())
            .collect();
        assert_eq!(names, ["nwell", "diff", "poly", "m1", "m2"]);
        for name in &names {
            let idx = palette.by_name[*name];
            assert_eq!(palette.logical_names[idx], *name);
            assert!(palette.look.layers[idx].visible);
        }
    }

    #[test]
    fn pdk_and_lyp_layers_keep_fill_marks_hidden_and_show_active_layers() {
        let props = lyp::read(
            "<layer-properties>\
             <properties><name>met1.drawing</name><fill-color>#0000ff</fill-color><visible>false</visible><source>68/20@1</source></properties>\
             <properties><name>fill_mark</name><fill-color>#888888</fill-color><visible>true</visible><source>99/0@1</source></properties>\
             </layer-properties>",
        )
        .unwrap();
        let pdk = PdkLayers {
            named: BTreeMap::from([("m1".to_owned(), (68, 20)), ("fill".to_owned(), (99, 0))]),
            fill_marks: BTreeSet::from([(99, 0)]),
            ..PdkLayers::default()
        };
        let used: BTreeSet<String> = ["m1", "fill"].into_iter().map(str::to_owned).collect();
        let palette = resolve(&used, Some(&pdk), Some(&props)).expect("pdk palette");
        let m1_idx = palette.by_name["m1"];
        let fill_idx = palette.by_name["fill"];
        assert!(palette.look.layers[m1_idx].visible);
        assert_eq!(palette.look.layers[m1_idx].name, "m1 (met1.drawing)");
        assert!(!palette.look.layers[fill_idx].visible);
    }
}
