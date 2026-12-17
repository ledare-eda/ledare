// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tap contacts' check of a finished cell: the contacts of each
//! region's taps against the channels in it, in the sign-off report's
//! findings (docs/proposals/done/signoff.md, "Guidelines with a figure").
//! The sign-off program runs it on a cell's fingers and taps (signoff/cells,
//! `Cells::tap_contacts`); its tests of cells read this package's fixtures
//! (tap_contacts_fixtures_test.rs; proposals/done/layout_in_rust.md, step 15j).
//!
//! GF180MCU LU.7 sets the tap contact area above 3 % of the channel area,
//! measured at the intersection of poly and diffusion. The check holds it
//! in each region, as decided 2026-10-30: each group of touching n-wells uses
//! its well taps' contacts against its channels, and the substrate uses its
//! taps' contacts against the channels outside n-wells, as the current that
//! a region's channels generate is collected by its own taps. It reads the
//! cell flat, as the tap distance does, so that every tap counts: the rows'
//! tap rows and resistors' taps, its own and its children's. A region and a
//! tap's contacts are the crate `taps`' (`Drawing`, `Distances::region`); a
//! channel is a finger's, every poly over diffusion, a dummy's too, as the
//! guideline's words count them.
//!
//! An item is a region: "substrate", or an n-well by the first of the
//! devices in it in the natural order of names, as the tap distance names a
//! device ("n-well of M7", "n-well of XC/M3"), and of those alike in it
//! ("M1", "M01") by name, where the Python took a set's first; where two
//! n-wells' first device is one, by its place among them too ("n-well of M7
//! (2 of 2)"). Its value is the contacts' area as a percentage of the
//! channels', against the figure's, which they must exceed (`at_least`):
//! so its ratio is the figure's to the value, above 1 where it falls short,
//! and infinite for a region with channels and no tap. Each region that
//! falls short is a finding, worst first, or, where none does, the one that
//! comes nearest; or, where the figure is Ledare's estimate, every region,
//! worst first, so that its test can hold each to a block's own figure in
//! the estimate's place. The descriptor's answer says what it holds a region
//! to: its figure; a hazard that a deck answers is DRC's, and one that is
//! unchecked the report lists without a finding. Sizes are held as Python's
//! ints were, and written as its floats were.

use std::collections::{BTreeSet, HashMap, HashSet};

use geometry::{Rect, Transform};
use num_bigint::BigUint;
use num_traits::Zero;
use report_rust_proto::ledare::{
    CellTransform, FindingPart, SignoffFinding, TapContactsPart, finding_part,
};
use signoff_exact::{divided, to_f64};
use signoff_items::natural;
use signoff_rust_proto::ledare::__buffa::oneof::tap_contacts::Answer;
use signoff_rust_proto::ledare::TapContacts;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "tap_contacts";

/// How the item of the substrate reads, and how an n-well's begins.
pub const SUBSTRATE: &str = signoff_checks::item_keys::TAP_SUBSTRATE;
pub const N_WELL: &str = signoff_checks::item_keys::TAP_N_WELL_PREFIX;

/// A finger as the check reads it: the path of the instances that place
/// its cell, as `Cell.flat` joins them, its device, its channel, and the
/// region that its channel is in, as the cell's `Distances.region` reads
/// it, none for the substrate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finger {
    pub path: String,
    pub device: String,
    pub channel: Rect,
    pub region: Option<usize>,
}

/// Direct (level-1) instance metadata for holder-frame atom attribution in
/// [`findings_with_provenance`].
#[derive(Clone, Debug)]
pub struct HolderInstance {
    pub name: String,
    pub inverse: Option<Transform>,
    pub transform: CellTransform,
}

/// Optional per-finger, per-contact, and per-n-well-region holder attribution
/// passed by `signoff_cells::Cells::tap_contacts`.
#[derive(Clone, Debug, Default)]
pub struct Provenance {
    /// Parallel to `fingers`: `Some((inst_idx, local_device))` when the finger
    /// lies inside direct instance `inst_idx`, else `None`.
    pub fingers: Vec<Option<(usize, String)>>,
    /// Parallel to `contacts`: direct instance owning the tap contact (and its
    /// underlying tap/implant), or `None`.
    pub contacts: Vec<Option<usize>>,
    /// For each n-well region key `members[0]`, the single direct instance
    /// owning every n-well polygon in that region, or `None` if mixed/parent.
    pub wells: HashMap<usize, Option<usize>>,
    /// Direct instances indexed by `inst_idx`.
    pub instances: Vec<HolderInstance>,
    /// Each direct instance's own n-well rectangles (in top-cell frame), used
    /// to preserve standalone region numbering (`"(2 of 2)"`) when a sibling
    /// n-well of the same child was merged with parent or other-child geometry.
    pub child_wells: HashMap<usize, Vec<Rect>>,
}

/// What a region holds: its taps' contacts and its channels, in nm^2, its
/// devices by their items, the extent of its channels, and holder-attribution
/// data for its `TapContactsPart`.
/// Its areas are sums of rectangles' exact areas, as Python's ints add
/// them, past any fixed width.
#[derive(Clone, Debug, Default)]
struct Region {
    contacts: u64,
    contact_area: BigUint,
    channel_area: BigUint,
    devices: BTreeSet<String>,
    extent: Option<Rect>,
    contact_rects: Vec<Rect>,
    channel_rects: Vec<Rect>,
    local_devices: BTreeSet<String>,
    holder: Option<Option<usize>>,
}

fn merge_holder(slot: &mut Option<Option<usize>>, next: Option<usize>) {
    match slot {
        None => *slot = Some(next),
        Some(prev) if *prev != next => *slot = Some(None),
        Some(_) => {}
    }
}

fn proto_rect(r: &Rect) -> cell_rust_proto::ledare::Rect {
    cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

fn area(r: &Rect) -> BigUint {
    BigUint::from(r.wide_area())
}

/// The tap contacts' findings of the fingers `fingers` of a finished cell,
/// whose taps the crate `taps` reads as `drawing`: each region whose taps'
/// contacts fall short of the PDK's figure against its channels, at it too,
/// worst first, or, where none does, the one that comes nearest, or, with
/// `every`, every region; none where the PDK doesn't answer the hazard by
/// its figure, or the cell has no transistor.
pub fn findings(
    fingers: &[Finger],
    contacts: &[(Rect, Option<usize>)],
    hazard: &TapContacts,
    every: bool,
) -> Vec<SignoffFinding> {
    findings_with_provenance(fingers, contacts, &Provenance::default(), hazard, every)
}

/// As [`findings`], attaching holder-frame atoms and exact area components
/// using `provenance`.
pub fn findings_with_provenance(
    fingers: &[Finger],
    contacts: &[(Rect, Option<usize>)],
    provenance: &Provenance,
    hazard: &TapContacts,
    every: bool,
) -> Vec<SignoffFinding> {
    let Some(Answer::Limits(limits)) = &hazard.answer else {
        return Vec::new();
    };
    if fingers.is_empty() {
        return Vec::new();
    }
    // The regions in the order that the Python's dict made them: its
    // contacts', then its fingers'.
    let mut order: Vec<Option<usize>> = Vec::new();
    let mut regions: HashMap<Option<usize>, Region> = HashMap::new();
    let mut region = |key: Option<usize>, order: &mut Vec<Option<usize>>| -> Option<usize> {
        if let std::collections::hash_map::Entry::Vacant(vacant) = regions.entry(key) {
            order.push(key);
            let mut r = Region::default();
            if let Some(well_key) = key {
                r.holder = Some(provenance.wells.get(&well_key).copied().flatten());
            }
            vacant.insert(r);
        }
        key
    };
    let mut keyed = Vec::new();
    for (idx, (contact, key)) in contacts.iter().enumerate() {
        let contact_holder = provenance.contacts.get(idx).copied().flatten();
        keyed.push((
            region(*key, &mut order),
            None,
            contact,
            contact_holder,
            None,
        ));
    }
    for (idx, finger) in fingers.iter().enumerate() {
        let finger_prov = provenance.fingers.get(idx).and_then(|p| p.as_ref());
        let finger_holder = finger_prov.map(|(inst, _)| *inst);
        let local_dev = finger_prov.map(|(_, dev)| dev.as_str());
        keyed.push((
            region(finger.region, &mut order),
            Some(finger),
            &finger.channel,
            finger_holder,
            local_dev,
        ));
    }
    for (key, finger, rect, item_holder, local_dev) in keyed {
        let held = regions.get_mut(&key).expect("each key's region is made");
        merge_holder(&mut held.holder, item_holder);
        match finger {
            None => {
                held.contacts += 1;
                held.contact_area += area(rect);
                held.contact_rects.push(*rect);
            }
            Some(finger) => {
                held.channel_area += area(rect);
                held.channel_rects.push(*rect);
                let flat = signoff_items::flat_device(&finger.path, &finger.device);
                held.local_devices
                    .insert(local_dev.map_or_else(|| flat.clone(), str::to_owned));
                held.devices.insert(flat);
                held.extent = Some(match held.extent {
                    None => *rect,
                    Some(e) => Rect {
                        x0: e.x0.min(rect.x0),
                        y0: e.y0.min(rect.y0),
                        x1: e.x1.max(rect.x1),
                        y1: e.y1.max(rect.y1),
                    },
                });
            }
        }
    }
    let held: Vec<(Option<usize>, &Region)> = order
        .iter()
        .map(|key| (*key, &regions[key]))
        .filter(|(_, region)| !region.channel_area.is_zero())
        .collect();
    let names = names(&held);
    // Resolve effective holder (falling back to parent if inverse transform
    // overflows 64 bits) and holder-frame contact/channel geometry per region.
    let mut resolved: HashMap<Option<usize>, ResolvedRegion> = HashMap::new();
    for &(key, region) in &held {
        let candidate = region
            .holder
            .flatten()
            .filter(|&i| i < provenance.instances.len());
        let transformed = candidate.and_then(|inst_idx| {
            let inv = provenance.instances[inst_idx].inverse?;
            let contacts: Option<Vec<Rect>> = region
                .contact_rects
                .iter()
                .map(|r| inv.checked_rect(r))
                .collect();
            let contacts = contacts?;
            let mut local_extent: Option<Rect> = None;
            for ch in &region.channel_rects {
                let t = inv.checked_rect(ch)?;
                local_extent = Some(match local_extent {
                    None => t,
                    Some(e) => Rect {
                        x0: e.x0.min(t.x0),
                        y0: e.y0.min(t.y0),
                        x1: e.x1.max(t.x1),
                        y1: e.y1.max(t.y1),
                    },
                });
            }
            Some((inst_idx, contacts, local_extent))
        });
        let (inst, mut contact_rects, local_extent) = match transformed {
            Some((inst_idx, contacts, extent)) => (Some(inst_idx), contacts, extent),
            None => (None, region.contact_rects.clone(), region.extent),
        };
        contact_rects.sort_by_key(|r| (r.y0, r.x0, r.y1, r.x1));
        resolved.insert(
            key,
            ResolvedRegion {
                inst,
                contacts: contact_rects,
                local_extent,
            },
        );
    }
    // Compute holder-frame item names per holder instance using holder-frame
    // device names and extents so disambiguation ("(1 of 2)") matches the
    // child's standalone report even under rotation, mirroring, or when a
    // sibling n-well of the same child was merged with parent/other-child wells.
    type RegionEntry<'a> = (Option<usize>, &'a BTreeSet<String>, Option<Rect>);
    let mut local_names: HashMap<Option<usize>, String> = HashMap::new();
    let mut by_inst: HashMap<usize, Vec<RegionEntry<'_>>> = HashMap::new();
    for &(key, region) in &held {
        let r = &resolved[&key];
        match r.inst {
            None => {
                local_names.insert(key, names[&key].clone());
            }
            Some(inst_idx) => {
                by_inst.entry(inst_idx).or_default().push((
                    key,
                    &region.local_devices,
                    r.local_extent,
                ));
            }
        }
    }
    let mut needs_standalone: HashSet<usize> = HashSet::new();
    for (finger, prov) in fingers.iter().zip(&provenance.fingers) {
        if let Some((inst_idx, _)) = prov
            && finger.region.is_some()
            && resolved
                .get(&finger.region)
                .is_none_or(|r| r.inst != Some(*inst_idx))
        {
            needs_standalone.insert(*inst_idx);
        }
    }
    for (&inst_idx, entries) in &by_inst {
        if needs_standalone.contains(&inst_idx)
            && let Some(wells) = provenance.child_wells.get(&inst_idx)
            && let Some(inv) = provenance.instances[inst_idx].inverse
        {
            let standalone = standalone_well_names(
                wells,
                inst_idx,
                inv,
                fingers,
                &provenance.fingers,
                &resolved,
            );
            for &(key, _, _) in entries {
                if let Some(item) = standalone.get(&key) {
                    local_names.insert(key, item.clone());
                } else {
                    local_names.insert(key, names[&key].clone());
                }
            }
        } else {
            for (key, item) in names_of(entries) {
                local_names.insert(key, item);
            }
        }
    }
    let figure = limits.at_least_fraction;
    let mut measured: Vec<SignoffFinding> = held
        .iter()
        .map(|(key, region)| {
            let r = &resolved[key];
            let part = match r.inst {
                Some(inst_idx) => {
                    let holder = &provenance.instances[inst_idx];
                    FindingPart {
                        instance: holder.name.clone(),
                        local_item: local_names[key].clone(),
                        transform: buffa::MessageField::some(holder.transform.clone()),
                        detail: Some(finding_part::Detail::TapContacts(Box::new(
                            TapContactsPart {
                                devices: region.local_devices.iter().cloned().collect(),
                                contacts: r.contacts.iter().map(proto_rect).collect(),
                                tap_contact_area_nm2: region.contact_area.to_string(),
                                channel_area_nm2: region.channel_area.to_string(),
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    }
                }
                None => FindingPart {
                    instance: String::new(),
                    local_item: local_names[key].clone(),
                    detail: Some(finding_part::Detail::TapContacts(Box::new(
                        TapContactsPart {
                            devices: region.devices.iter().cloned().collect(),
                            contacts: r.contacts.iter().map(proto_rect).collect(),
                            tap_contact_area_nm2: region.contact_area.to_string(),
                            channel_area_nm2: region.channel_area.to_string(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
            };
            finding(&names[key], *key, region, part, figure, hazard)
        })
        .collect();
    measured.sort_by(|a, b| {
        (-a.ratio)
            .partial_cmp(&-b.ratio)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.item.cmp(&b.item))
    });
    if every {
        return measured;
    }
    let falling: Vec<SignoffFinding> = measured
        .iter()
        .filter(|f| f.ratio >= 1.0)
        .cloned()
        .collect();
    if falling.is_empty() {
        measured.truncate(1);
        measured
    } else {
        falling
    }
}

struct ResolvedRegion {
    inst: Option<usize>,
    contacts: Vec<Rect>,
    local_extent: Option<Rect>,
}

/// Reconstructs standalone n-well region item names (`"n-well of M1 (2 of 2)"`)
/// for direct instance `inst_idx` using only `inst_idx`'s own n-wells and
/// fingers, then maps each wholly-held parent region key of `inst_idx` to its
/// standalone item name.
fn standalone_well_names(
    wells: &[Rect],
    inst_idx: usize,
    inv: Transform,
    fingers: &[Finger],
    finger_prov: &[Option<(usize, String)>],
    resolved: &HashMap<Option<usize>, ResolvedRegion>,
) -> HashMap<Option<usize>, String> {
    let groups = geometry::regions(wells);
    let mut well_group: Vec<usize> = vec![0; wells.len()];
    for group in &groups {
        for &w in group {
            well_group[w] = group[0];
        }
    }
    let mut devices_by_sr: HashMap<usize, BTreeSet<String>> = HashMap::new();
    let mut extent_by_sr: HashMap<usize, Rect> = HashMap::new();
    let mut parent_to_sr: HashMap<Option<usize>, usize> = HashMap::new();
    for (finger, prov) in fingers.iter().zip(finger_prov) {
        let Some((f_inst, local_dev)) = prov else {
            continue;
        };
        if *f_inst != inst_idx {
            continue;
        }
        let Some(w_idx) = wells.iter().position(|w| w.holds_middle(&finger.channel)) else {
            continue;
        };
        let sr = well_group[w_idx];
        let Some(local_ch) = inv.checked_rect(&finger.channel) else {
            continue;
        };
        devices_by_sr
            .entry(sr)
            .or_default()
            .insert(local_dev.clone());
        extent_by_sr
            .entry(sr)
            .and_modify(|e| {
                *e = Rect {
                    x0: e.x0.min(local_ch.x0),
                    y0: e.y0.min(local_ch.y0),
                    x1: e.x1.max(local_ch.x1),
                    y1: e.y1.max(local_ch.y1),
                };
            })
            .or_insert(local_ch);
        if finger.region.is_some()
            && resolved
                .get(&finger.region)
                .is_some_and(|r| r.inst == Some(inst_idx))
        {
            parent_to_sr.insert(finger.region, sr);
        }
    }
    let entries: Vec<(Option<usize>, &BTreeSet<String>, Option<Rect>)> = devices_by_sr
        .iter()
        .map(|(&sr, devs)| (Some(sr), devs, extent_by_sr.get(&sr).copied()))
        .collect();
    let sr_names = names_of(&entries);
    parent_to_sr
        .into_iter()
        .filter_map(|(parent_key, sr)| Some((parent_key, sr_names.get(&Some(sr))?.clone())))
        .collect()
}

/// Each region's item: the substrate's, and each n-well's by the first of
/// its devices in the natural order, and of those alike in it by name;
/// where several n-wells' first device is one, each also by its place
/// among them from the bottom left, "n-well of M7 (2 of 2)", so that no two
/// regions are one item.
fn names(regions: &[(Option<usize>, &Region)]) -> HashMap<Option<usize>, String> {
    let entries: Vec<(Option<usize>, &BTreeSet<String>, Option<Rect>)> = regions
        .iter()
        .map(|&(key, region)| (key, &region.devices, region.extent))
        .collect();
    names_of(&entries)
}

type RegionExtent = (Option<usize>, Option<Rect>);

fn names_of(
    regions: &[(Option<usize>, &BTreeSet<String>, Option<Rect>)],
) -> HashMap<Option<usize>, String> {
    let mut names = HashMap::new();
    let mut by_first: HashMap<&str, Vec<RegionExtent>> = HashMap::new();
    for &(key, devices, extent) in regions {
        if key.is_none() {
            names.insert(key, SUBSTRATE.to_owned());
            continue;
        }
        // The first by the natural order, and of those alike in it, by name.
        let mut first: Option<(Vec<signoff_items::NamePart>, &String)> = None;
        for device in devices {
            let key = natural(device);
            if first.as_ref().is_none_or(|(least, _)| key < *least) {
                first = Some((key, device));
            }
        }
        let (_, first) = first.expect("a region with channels has a device");
        by_first
            .entry(first.as_str())
            .or_default()
            .push((key, extent));
    }
    for (first, mut keys) in by_first {
        keys.sort_by_key(|&(_, extent)| {
            let extent = extent.expect("a region with channels has an extent");
            (extent.y0, extent.x0)
        });
        let count = keys.len();
        for (k, (key, _)) in keys.into_iter().enumerate() {
            let ordinal = (count > 1).then_some((k + 1, count));
            names.insert(
                key,
                signoff_checks::item_keys::format_tap_n_well(first, ordinal),
            );
        }
    }
    names
}

/// The finding of `region`, `item`, the substrate where `key` is none,
/// against `figure`, a fraction of its channels' area.
fn finding(
    item: &str,
    key: Option<usize>,
    region: &Region,
    part: FindingPart,
    figure: f64,
    hazard: &TapContacts,
) -> SignoffFinding {
    let fraction = divided(&region.contact_area, &region.channel_area);
    let plural = if region.contacts == 1 { "" } else { "s" };
    let mut finding = SignoffFinding {
        hazard: HAZARD.to_owned(),
        item: item.to_owned(),
        value: fraction * 100.0,
        limit: figure * 100.0,
        ratio: if fraction != 0.0 {
            figure / fraction
        } else {
            f64::INFINITY
        },
        unit: "%".to_owned(),
        at_least: true,
        source: hazard.source.clone(),
        guideline: hazard.guideline,
        context: format!(
            "{} contact{plural} of {} um^2 on its taps, against {} um^2 of channels",
            region.contacts,
            python_format::format_general(to_f64(&region.contact_area) / 1e6, 4),
            python_format::format_general(to_f64(&region.channel_area) / 1e6, 4),
        ),
        parts: vec![part],
        ..Default::default()
    };
    if key.is_some() {
        let extent = region.extent.expect("a region with channels has an extent");
        finding.x_um = Some(python_format::true_divide_wide(
            i128::from(extent.x0) + i128::from(extent.x1),
            2000,
        ));
        finding.y_um = Some(python_format::true_divide_wide(
            i128::from(extent.y0) + i128::from(extent.y1),
            2000,
        ));
    }
    finding
}

#[cfg(test)]
#[path = "tap_contacts_tests.rs"]
mod tests;
