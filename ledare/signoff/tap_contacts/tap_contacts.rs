//! The tap contacts' check of a finished cell: the contacts of each
//! region's taps against the channels in it, in the sign-off report's
//! findings (docs/proposals/done/signoff.md, "Guidelines with a figure").
//! The sign-off program runs it on a cell's fingers and taps (signoff/cells,
//! `Cells::tap_contacts`); its tests of cells read this package's fixtures
//! (tap_contacts_fixtures_test.rs; proposals/layout_in_rust.md, step 15j).
//!
//! GF180MCU's LU.7 asks that the "total equivalent contact area to the
//! channel area generating substrate current (Poly2 intersecting COMP)" be
//! more than 3 %. The check holds it in each region, as the user decided on
//! 2026-10-30: each n-well, the n-wells that touch among it, its well taps'
//! contacts against the channels in it, and the substrate, its substrate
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
//! device ("n-well of M7", "n-well of XC:M3"), and of those alike in it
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

use std::collections::{BTreeSet, HashMap};

use geometry::Rect;
use num_bigint::BigUint;
use num_traits::Zero;
use report_rust_proto::ledare::SignoffFinding;
use signoff_exact::{divided, to_f64};
use signoff_items::{Digits, NotAnInt, natural};
use signoff_rust_proto::ledare::__buffa::oneof::tap_contacts::Answer;
use signoff_rust_proto::ledare::TapContacts;

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "tap_contacts";

/// How the item of the substrate reads, and how an n-well's begins.
pub const SUBSTRATE: &str = "substrate";
pub const N_WELL: &str = "n-well of ";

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

/// What a region holds: its taps' contacts and its channels, in nm^2, its
/// devices by their items, and the extent of its channels.
/// Its areas are sums of rectangles' exact areas, as Python's ints add
/// them, past any fixed width.
#[derive(Clone, Debug, Default)]
struct Region {
    contacts: u64,
    contact_area: BigUint,
    channel_area: BigUint,
    devices: BTreeSet<String>,
    extent: Option<Rect>,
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
    digits: &impl Digits,
) -> Result<Vec<SignoffFinding>, NotAnInt> {
    let Some(Answer::Limits(limits)) = &hazard.answer else {
        return Ok(Vec::new());
    };
    if fingers.is_empty() {
        return Ok(Vec::new());
    }
    // The regions in the order that the Python's dict made them: its
    // contacts', then its fingers'.
    let mut order: Vec<Option<usize>> = Vec::new();
    let mut regions: HashMap<Option<usize>, Region> = HashMap::new();
    let mut region = |key: Option<usize>, order: &mut Vec<Option<usize>>| -> Option<usize> {
        if let std::collections::hash_map::Entry::Vacant(vacant) = regions.entry(key) {
            order.push(key);
            vacant.insert(Region::default());
        }
        key
    };
    let mut keyed = Vec::new();
    for (contact, key) in contacts {
        keyed.push((region(*key, &mut order), None, contact));
    }
    for finger in fingers {
        keyed.push((
            region(finger.region, &mut order),
            Some(finger),
            &finger.channel,
        ));
    }
    for (key, finger, rect) in keyed {
        let held = regions.get_mut(&key).expect("each key's region is made");
        match finger {
            None => {
                held.contacts += 1;
                held.contact_area += area(rect);
            }
            Some(finger) => {
                held.channel_area += area(rect);
                held.devices
                    .insert(signoff_items::flat_device(&finger.path, &finger.device));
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
    let names = names(&held, digits)?;
    let figure = limits.at_least_fraction;
    let mut measured: Vec<SignoffFinding> = held
        .iter()
        .map(|(key, region)| finding(&names[key], *key, region, figure, hazard))
        .collect();
    measured.sort_by(|a, b| {
        (-a.ratio)
            .partial_cmp(&-b.ratio)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.item.cmp(&b.item))
    });
    if every {
        return Ok(measured);
    }
    let falling: Vec<SignoffFinding> = measured
        .iter()
        .filter(|f| f.ratio >= 1.0)
        .cloned()
        .collect();
    if falling.is_empty() {
        measured.truncate(1);
        Ok(measured)
    } else {
        Ok(falling)
    }
}

/// Each region's item: the substrate's, and each n-well's by the first of
/// its devices in the natural order, and of those alike in it by name;
/// where several n-wells' first device is one, each also by its place
/// among them from the bottom left, "n-well of M7 (2 of 2)", so that no two
/// regions are one item.
fn names(
    regions: &[(Option<usize>, &Region)],
    digits: &impl Digits,
) -> Result<HashMap<Option<usize>, String>, NotAnInt> {
    let mut names = HashMap::new();
    let mut by_first: HashMap<&str, Vec<(Option<usize>, &Region)>> = HashMap::new();
    for &(key, region) in regions {
        if key.is_none() {
            names.insert(key, SUBSTRATE.to_owned());
            continue;
        }
        // The first by the natural order, as Python's `min` keyed each
        // device, the first part that its `int` refuses raised; and of
        // those alike in it, by name.
        let mut first: Option<(Vec<signoff_items::NamePart>, &String)> = None;
        for device in &region.devices {
            let key = natural(device, digits)?;
            if first.as_ref().is_none_or(|(least, _)| key < *least) {
                first = Some((key, device));
            }
        }
        let (_, first) = first.expect("a region with channels has a device");
        by_first
            .entry(first.as_str())
            .or_default()
            .push((key, region));
    }
    for (first, mut keys) in by_first {
        keys.sort_by_key(|(_, region)| {
            let extent = region.extent.expect("a region with channels has an extent");
            (extent.y0, extent.x0)
        });
        let count = keys.len();
        for (k, (key, _)) in keys.into_iter().enumerate() {
            let suffix = if count > 1 {
                format!(" ({} of {count})", k + 1)
            } else {
                String::new()
            };
            names.insert(key, format!("{N_WELL}{first}{suffix}"));
        }
    }
    Ok(names)
}

/// The finding of `region`, `item`, the substrate where `key` is none,
/// against `figure`, a fraction of its channels' area.
fn finding(
    item: &str,
    key: Option<usize>,
    region: &Region,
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
