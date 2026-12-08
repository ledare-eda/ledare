// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The seam's spaces hold every spacing rule audited of both PDKs' decks
//! between layers that can face across a seam, each at its figure, and the
//! extras name layers of their descriptors.

use super::*;
use crate::fixtures::tech;

/// An audited rule: its PDK, its name, its two layers, its figure in nm
/// and its markers ([`AUDITED`]).
type Audited = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    i64,
    &'static [&'static str],
);

/// The audited rules: each a PDK, a rule, the two layers whose shapes it
/// measures, reduced to one operand where it measures an intersection, its
/// figure in nm, and the layers one of which either side must draw for it
/// to hold (decisions/routing.md, "At a seam between two cells, each pair
/// of their shapes keeps the largest space ...", lists them and those set
/// aside). The figures are the decks', not the descriptor's.
const AUDITED: &[Audited] = &[
    ("sky130A", "nwell.2a", "nwell", "nwell", 1270, &[]),
    ("sky130A", "difftap.3", "diff", "diff", 270, &[]),
    ("sky130A", "difftap.3", "tap", "tap", 270, &[]),
    ("sky130A", "difftap.3", "diff", "tap", 270, &[]),
    ("sky130A", "difftap.7", "diff", "tap", 130, &[]),
    ("sky130A", "difftap.9", "nwell", "diff", 340, &[]),
    ("sky130A", "difftap.11", "nwell", "tap", 130, &[]),
    ("sky130A", "poly.2", "poly", "poly", 210, &[]),
    ("sky130A", "poly.4", "poly", "diff", 75, &[]),
    ("sky130A", "poly.5", "poly", "tap", 55, &[]),
    ("sky130A", "poly.6", "poly", "tap", 300, &[]),
    ("sky130A", "poly.9", "poly", "poly", 480, &["polyres"]),
    ("sky130A", "poly.9", "poly", "diff", 480, &["polyres"]),
    ("sky130A", "poly.9", "poly", "tap", 480, &["polyres"]),
    ("sky130A", "rpm.2", "rpm", "rpm", 840, &[]),
    ("sky130A", "rpm.6", "rpm", "nplus", 200, &[]),
    ("sky130A", "rpm.7", "rpm", "poly", 200, &[]),
    ("sky130A", "varac.4", "contact", "poly", 250, &[]),
    ("sky130A", "varac.6", "tap", "diff", 270, &[]),
    ("sky130A", "varac.6", "tap", "tap", 270, &[]),
    ("sky130A", "n/psd.2", "nplus", "nplus", 380, &[]),
    ("sky130A", "n/psd.2", "pplus", "pplus", 380, &[]),
    ("sky130A", "n/psd.7", "nplus", "diff", 130, &[]),
    ("sky130A", "n/psd.7", "nplus", "tap", 130, &[]),
    ("sky130A", "n/psd.7", "pplus", "diff", 130, &[]),
    ("sky130A", "n/psd.7", "pplus", "tap", 130, &[]),
    ("sky130A", "npc.2", "npc", "npc", 270, &[]),
    ("sky130A", "npc.4", "npc", "poly", 90, &[]),
    ("sky130A", "licon.2", "contact", "contact", 170, &[]),
    ("sky130A", "licon.2b", "contact", "contact", 350, &[]),
    ("sky130A", "licon.2c", "contact", "contact", 510, &[]),
    ("sky130A", "licon.2d", "contact", "contact", 510, &[]),
    ("sky130A", "licon.5b", "contact", "tap", 60, &[]),
    ("sky130A", "licon.9", "contact", "pplus", 110, &[]),
    ("sky130A", "licon.10", "contact", "poly", 250, &[]),
    ("sky130A", "licon.11", "contact", "poly", 55, &[]),
    ("sky130A", "licon.13", "npc", "contact", 90, &[]),
    ("sky130A", "licon.14", "contact", "diff", 190, &[]),
    ("sky130A", "licon.14", "contact", "tap", 190, &[]),
    ("sky130A", "ct.2", "mcon", "mcon", 190, &[]),
    ("sky130A", "li.3", "li", "li", 170, &[]),
    ("sky130A", "capm.2a", "capm", "capm", 840, &[]),
    ("sky130A", "capm.2b", "m3", "m3", 1200, &["capm"]),
    ("sky130A", "capm.2b_a", "m3", "m3", 1200, &["capm"]),
    ("sky130A", "capm.5", "capm", "via3", 140, &[]),
    ("sky130A", "capm.11", "capm", "m3", 500, &[]),
    ("sky130A", "capm.8", "capm", "via2", 140, &[]),
    ("sky130A", "poly.9", "polyres", "poly", 480, &[]),
    ("sky130A", "m1.2", "m1", "m1", 140, &[]),
    ("sky130A", "m1.3a", "m1", "m1", 280, &[]),
    ("sky130A", "m1.3b", "m1", "m1", 280, &[]),
    ("sky130A", "via.2", "via1", "via1", 170, &[]),
    ("sky130A", "m2.2", "m2", "m2", 140, &[]),
    ("sky130A", "m2.3a", "m2", "m2", 280, &[]),
    ("sky130A", "m2.3b", "m2", "m2", 280, &[]),
    ("sky130A", "via2.2", "via2", "via2", 200, &[]),
    ("sky130A", "m3.2", "m3", "m3", 300, &[]),
    ("sky130A", "m3.3c", "m3", "m3", 400, &[]),
    ("sky130A", "m3.3d", "m3", "m3", 400, &[]),
    ("sky130A", "via3.2", "via3", "via3", 200, &[]),
    ("sky130A", "m4.2", "m4", "m4", 300, &[]),
    ("sky130A", "m4.5a", "m4", "m4", 400, &[]),
    ("sky130A", "m4.5b", "m4", "m4", 400, &[]),
    ("sky130A", "m5.2", "m5", "m5", 1600, &[]),
    ("sky130A", "via4.2", "via4", "via4", 800, &[]),
    ("sky130A", "FOMCDSP", "diff", "diff", 270, &[]),
    ("sky130A", "FOMCDSP", "tap", "tap", 270, &[]),
    ("sky130A", "FOMCDSP", "diff", "tap", 270, &[]),
    ("sky130A", "NWMCDSP", "nwell", "nwell", 1270, &[]),
    ("sky130A", "RPMCDSP", "rpm", "rpm", 840, &[]),
    ("sky130A", "P1G", "poly", "poly", 210, &[]),
    ("sky130A", "P1MCDSP", "poly", "poly", 140, &[]),
    ("sky130A", "NPCMCDSP", "npc", "npc", 270, &[]),
    ("sky130A", "PSDMCDSP", "pplus", "pplus", 380, &[]),
    ("sky130A", "NSDMCDSP", "nplus", "nplus", 380, &[]),
    ("sky130A", "LICM1SLCDSP", "contact", "contact", 170, &[]),
    ("sky130A", "LI1MCDSP", "li", "li", 170, &[]),
    ("sky130A", "CTM1CDSP", "mcon", "mcon", 190, &[]),
    ("sky130A", "MM1CDSP", "m1", "m1", 140, &[]),
    ("sky130A", "VIMCDSP", "via1", "via1", 170, &[]),
    ("sky130A", "CAPMCDSP", "capm", "capm", 840, &[]),
    ("sky130A", "MM2CDSP", "m2", "m2", 140, &[]),
    ("sky130A", "VIM2CDSP", "via2", "via2", 200, &[]),
    ("sky130A", "MM3CDSP", "m3", "m3", 300, &[]),
    ("sky130A", "VIM3CDSP", "via3", "via3", 200, &[]),
    ("sky130A", "MM4CDSP", "m4", "m4", 300, &[]),
    ("sky130A", "VIM4CDSP", "via4", "via4", 800, &[]),
    ("sky130A", "MM5CDSP", "m5", "m5", 1600, &[]),
    ("sky130A", "PFDSE", "poly", "diff", 65, &[]),
    ("sky130A", "PFTSE", "poly", "tap", 5, &[]),
    ("sky130A", "NPNWLU", "nwell", "diff", 230, &[]),
    ("sky130A", "NPNWLU", "nwell", "tap", 230, &[]),
    ("sky130A", "NWPTS", "nwell", "nwell", 835, &[]),
    ("sky130A", "DPTS", "diff", "diff", 230, &[]),
    ("sky130A", "DPTS", "tap", "tap", 230, &[]),
    ("sky130A", "PNPTS", "nwell", "diff", 150, &[]),
    ("gf180mcuD", "NW.2a", "nwell", "nwell", 600, &[]),
    ("gf180mcuD", "NW.2b", "nwell", "nwell", 1400, &[]),
    ("gf180mcuD", "DF.3a", "diff", "diff", 280, &[]),
    ("gf180mcuD", "DF.3a", "tap", "tap", 280, &[]),
    ("gf180mcuD", "DF.3a", "diff", "tap", 280, &[]),
    ("gf180mcuD", "DF.16", "nwell", "diff", 430, &[]),
    ("gf180mcuD", "DF.16", "nwell", "tap", 430, &[]),
    ("gf180mcuD", "DF.17", "nwell", "diff", 120, &[]),
    ("gf180mcuD", "DF.17", "nwell", "tap", 120, &[]),
    ("gf180mcuD", "PL.3a", "poly", "poly", 240, &[]),
    ("gf180mcuD", "PL.5a", "poly", "diff", 100, &[]),
    ("gf180mcuD", "PL.5a", "poly", "tap", 100, &[]),
    ("gf180mcuD", "PL.5b", "poly", "diff", 100, &[]),
    ("gf180mcuD", "NP.2", "nplus", "nplus", 400, &[]),
    ("gf180mcuD", "NP.3a", "nplus", "diff", 160, &[]),
    ("gf180mcuD", "NP.3a", "nplus", "tap", 160, &[]),
    ("gf180mcuD", "NP.3c", "nplus", "diff", 160, &[]),
    ("gf180mcuD", "NP.3c", "nplus", "tap", 160, &[]),
    ("gf180mcuD", "NP.4a", "nplus", "poly", 320, &[]),
    ("gf180mcuD", "NP.4b", "nplus", "poly", 220, &[]),
    ("gf180mcuD", "NP.7", "nplus", "sab", 180, &[]),
    ("gf180mcuD", "PP.2", "pplus", "pplus", 400, &[]),
    ("gf180mcuD", "PP.3a", "pplus", "diff", 160, &[]),
    ("gf180mcuD", "PP.3a", "pplus", "tap", 160, &[]),
    ("gf180mcuD", "PP.3c", "pplus", "diff", 160, &[]),
    ("gf180mcuD", "PP.3c", "pplus", "tap", 160, &[]),
    ("gf180mcuD", "PP.4a", "pplus", "poly", 320, &[]),
    ("gf180mcuD", "PP.4b", "pplus", "poly", 220, &[]),
    ("gf180mcuD", "PP.7", "pplus", "sab", 180, &[]),
    ("gf180mcuD", "SB.2", "sab", "sab", 420, &[]),
    ("gf180mcuD", "SB.3", "sab", "diff", 220, &[]),
    ("gf180mcuD", "SB.3", "sab", "tap", 220, &[]),
    ("gf180mcuD", "SB.4", "sab", "contact", 150, &[]),
    ("gf180mcuD", "SB.5a", "sab", "poly", 300, &[]),
    ("gf180mcuD", "SB.5b", "sab", "poly", 280, &[]),
    ("gf180mcuD", "SB.14a", "sab", "sab", 560, &[]),
    ("gf180mcuD", "SB.14b", "sab", "poly", 560, &[]),
    ("gf180mcuD", "SB.15a", "sab", "nplus", 180, &[]),
    ("gf180mcuD", "SB.15a", "sab", "pplus", 180, &[]),
    ("gf180mcuD", "SB.15b", "sab", "nplus", 320, &[]),
    ("gf180mcuD", "SB.15b", "sab", "pplus", 320, &[]),
    ("gf180mcuD", "CO.2a", "contact", "contact", 250, &[]),
    ("gf180mcuD", "CO.2b", "contact", "contact", 280, &[]),
    ("gf180mcuD", "CO.7", "contact", "poly", 150, &[]),
    ("gf180mcuD", "CO.8", "contact", "diff", 170, &[]),
    ("gf180mcuD", "CO.8", "contact", "tap", 170, &[]),
    ("gf180mcuD", "Mn.2a", "m1", "m1", 230, &[]),
    ("gf180mcuD", "Mn.2b", "m1", "m1", 300, &[]),
    ("gf180mcuD", "Mn.2a", "m2", "m2", 280, &[]),
    ("gf180mcuD", "Mn.2b", "m2", "m2", 300, &[]),
    ("gf180mcuD", "Mn.2a", "m3", "m3", 280, &[]),
    ("gf180mcuD", "Mn.2b", "m3", "m3", 300, &[]),
    ("gf180mcuD", "Mn.2a", "m4", "m4", 280, &[]),
    ("gf180mcuD", "Mn.2b", "m4", "m4", 300, &[]),
    ("gf180mcuD", "Vn.2a", "via1", "via1", 260, &[]),
    ("gf180mcuD", "Vn.2b", "via1", "via1", 360, &[]),
    ("gf180mcuD", "Vn.2a", "via2", "via2", 260, &[]),
    ("gf180mcuD", "Vn.2b", "via2", "via2", 360, &[]),
    ("gf180mcuD", "Vn.2a", "via3", "via3", 260, &[]),
    ("gf180mcuD", "Vn.2b", "via3", "via3", 360, &[]),
    ("gf180mcuD", "Vn.2a", "via4", "via4", 260, &[]),
    ("gf180mcuD", "Vn.2b", "via4", "via4", 360, &[]),
    ("gf180mcuD", "MT.2a", "m5", "m5", 460, &[]),
    ("gf180mcuD", "MT.2b", "m5", "m5", 600, &[]),
    ("gf180mcuD", "PRES.2", "poly", "poly", 400, &["res_mk"]),
    ("gf180mcuD", "PRES.3", "poly", "diff", 600, &["res_mk"]),
    ("gf180mcuD", "PRES.3", "poly", "tap", 600, &["res_mk"]),
    ("gf180mcuD", "PRES.4", "poly", "poly", 600, &["res_mk"]),
    ("gf180mcuD", "PRES.7", "contact", "sab", 220, &[]),
    ("gf180mcuD", "LRES.2", "poly", "poly", 400, &["res_mk"]),
    ("gf180mcuD", "LRES.3", "poly", "diff", 600, &["res_mk"]),
    ("gf180mcuD", "LRES.3", "poly", "tap", 600, &["res_mk"]),
    ("gf180mcuD", "LRES.4", "poly", "poly", 600, &["res_mk"]),
    ("gf180mcuD", "LRES.7", "contact", "sab", 220, &[]),
    ("gf180mcuD", "HRES.1", "hres", "hres", 400, &[]),
    ("gf180mcuD", "HRES.3", "poly", "poly", 400, &["hres"]),
    ("gf180mcuD", "HRES.5", "hres", "poly", 300, &[]),
    ("gf180mcuD", "HRES.6", "hres", "diff", 300, &[]),
    ("gf180mcuD", "HRES.6", "hres", "tap", 300, &[]),
    ("gf180mcuD", "HRES.8", "contact", "sab", 220, &[]),
    ("gf180mcuD", "MIMTM.1", "m4", "m4", 1200, &["capm"]),
    ("gf180mcuD", "MIMTM.5", "capm", "via4", 400, &[]),
    ("gf180mcuD", "MIMTM.6", "capm", "capm", 600, &[]),
    ("gf180mcuD", "MIMTM.9", "via4", "via4", 500, &["capm"]),
    ("gf180mcuD", "DE.4", "ndmy", "ndmy", 20000, &[]),
    ("gf180mcuD", "LPW.2b", "lvpwell", "lvpwell", 860, &[]),
    ("gf180mcuD", "PRES.9b", "res_mk", "res_mk", 20000, &[]),
    ("gf180mcuD", "LRES.9b", "res_mk", "res_mk", 20000, &[]),
    ("gf180mcuD", "HRES.12b", "res_mk", "res_mk", 20000, &[]),
    ("gf180mcuD", "PP.5d", "nwell", "pplus", 430, &[]),
    ("gf180mcuD", "NP.11", "nwell", "diff", 430, &[]),
    ("gf180mcuD", "NP.11", "nwell", "tap", 430, &[]),
    ("gf180mcuD", "PP.11", "nwell", "diff", 430, &[]),
    ("gf180mcuD", "PP.11", "nwell", "tap", 430, &[]),
    ("gf180mcuD", "PRES.3", "res_mk", "poly", 600, &[]),
    ("gf180mcuD", "PRES.4", "res_mk", "poly", 600, &[]),
    ("gf180mcuD", "LRES.3", "res_mk", "poly", 600, &[]),
    ("gf180mcuD", "LRES.4", "res_mk", "poly", 600, &[]),
    ("gf180mcuD", "PRES.3", "sab", "poly", 600, &[]),
    ("gf180mcuD", "PRES.4", "sab", "poly", 600, &[]),
    ("gf180mcuD", "LRES.3", "sab", "poly", 600, &[]),
    ("gf180mcuD", "LRES.4", "sab", "poly", 600, &[]),
    ("gf180mcuD", "HRES.3", "hres", "poly", 400, &[]),
];

#[test]
fn the_seam_keeps_every_audited_rule_s_space() {
    for (pdk, rule, layer, other, figure, when) in AUDITED {
        let tech = tech(pdk);
        // A MIM capacitor's bottom plate's space from other metal of its
        // layer, which the seam holds of the plate's metal by its shapes
        // (`plates`): its plate's metal under the top plate, and another
        // cell's metal of the layer beside it, edge to edge, moved apart.
        let plate = tech
            .pdk()
            .layout
            .capacitors
            .iter()
            .find(|c| c.bottom == *layer && layer == other && when.contains(&c.plate.as_str()));
        if let Some(c) = plate {
            let first = [
                Shape::new(&c.plate, Rect::new(0, 0, 4000, 4000), "t"),
                Shape::new(layer, Rect::new(-1000, -1000, 5000, 5000), "b"),
            ];
            let second = [Shape::new(layer, Rect::new(5000, 0, 5500, 4000), "n")];
            let found = apart(
                &tech,
                LeastRows::default(),
                &first,
                &second,
                false,
                &|_, _| false,
            )
            .expect("a space");
            assert!(
                found >= *figure,
                "{pdk} {rule}: {layer} keeps {found} nm, under {figure}"
            );
            continue;
        }
        let mut present: BTreeSet<&str> = [*layer, *other].into();
        present.extend(when.iter().copied());
        for (a, b) in [(layer, other), (other, layer)] {
            let found = space(&tech, LeastRows::default(), a, b, &present).expect("a space");
            assert!(
                found >= *figure,
                "{pdk} {rule}: {a} to {b} keeps {found} nm, under {figure}"
            );
        }
    }
}

#[test]
fn a_rule_of_a_marker_holds_where_a_side_draws_it_and_the_marker_keeps_off() {
    // poly.9 keeps a poly resistor's poly 0.48 um from other poly, where
    // a side draws the resistor's marker; else poly.2's 0.21.
    let sky = tech("sky130A");
    let least = LeastRows::default();
    let plain: BTreeSet<&str> = ["poly"].into();
    let marked: BTreeSet<&str> = ["poly", "polyres"].into();
    assert_eq!(space(&sky, least, "poly", "poly", &plain), Ok(210));
    assert_eq!(space(&sky, least, "poly", "poly", &marked), Ok(480));
    // A resistor's body is poly to the decks, its own name aside.
    assert_eq!(space(&sky, least, "resistor", "poly", &marked), Ok(480));
    // A MIM capacitor's bottom plate keeps 1.2 um from other metal of its
    // layer (capm.2b_a; MIMTM.1), which the seam holds of the plate's metal
    // by its shapes, a piece of metal that holds a shape under a top plate
    // (`plates`), and of no other metal of the layer, though its side draws
    // the top plate: m3's wide space between their layers either way.
    let m3: BTreeSet<&str> = ["m3"].into();
    let capm: BTreeSet<&str> = ["m3", "capm"].into();
    assert_eq!(space(&sky, least, "m3", "m3", &m3), Ok(400));
    assert_eq!(space(&sky, least, "m3", "m3", &capm), Ok(400));
    let gf = tech("gf180mcuD");
    for (tech, metal) in [(&sky, "m3"), (&gf, "m4")] {
        let plate = |joined: bool| {
            let mut shapes = vec![
                Shape::new("capm", Rect::new(0, 0, 4000, 4000), "t"),
                Shape::new(metal, Rect::new(-1000, -1000, 5000, 5000), "b"),
                Shape::new(metal, Rect::new(5600, 0, 6000, 4000), "c"),
            ];
            if joined {
                shapes.push(Shape::new(metal, Rect::new(5000, 1000, 5600, 1500), "b"));
            }
            shapes
        };
        let other = [Shape::new(metal, Rect::new(6000, 0, 6400, 4000), "n")];
        let apart = |first: &[Shape]| apart(tech, least, first, &other, false, &|_, _| false);
        // The other cell's metal edge to edge with the first's own strip,
        // which joins no plate: 400 nm on sky130A, gf180mcuD's m4 its own.
        let narrow = space(tech, least, metal, metal, &capm).expect("a space");
        assert_eq!(apart(&plate(false)), Ok(narrow), "{metal}");
        // The strip joined to the plate's metal: of the plate, 1.2 um.
        assert_eq!(apart(&plate(true)), Ok(1200), "{metal}");
    }
    // A marker that makes resistor poly of what it touches keeps the other
    // cell's poly the resistor's space, though no poly of its own cell
    // stands there: poly.9's 0.48 um from poly.res, PRES.4's 0.6 um from
    // RES_MK; and large RES_MK keeps 20 um from RES_MK whatever its size.
    let marker: BTreeSet<&str> = ["polyres", "poly"].into();
    assert_eq!(space(&sky, least, "polyres", "poly", &marker), Ok(480));
    let mk: BTreeSet<&str> = ["res_mk", "poly"].into();
    assert_eq!(space(&gf, least, "res_mk", "poly", &mk), Ok(600));
    assert_eq!(space(&gf, least, "res_mk", "res_mk", &mk), Ok(20000));
    // capm.8: via2 0.14 um from a top plate, beside m3's own bound.
    let via2: BTreeSet<&str> = ["capm", "via2"].into();
    assert_eq!(space(&sky, least, "capm", "via2", &via2), Ok(140));
    // gf180mcuD's diff and tap are one layer, COMP, to its decks: DF.16's
    // 0.43 um from nwell holds for a tap as for diff.
    let comp: BTreeSet<&str> = ["nwell", "tap"].into();
    assert_eq!(space(&gf, least, "nwell", "tap", &comp), Ok(430));
}

#[test]
fn every_extra_names_its_descriptor_s_layers_and_its_rules() {
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        let names: BTreeSet<&str> = tech
            .pdk()
            .layout
            .layers
            .iter()
            .map(|l| l.name.as_str())
            .collect();
        let seam_spaces = &tech.pdk().layout.seam_spaces;
        assert!(!seam_spaces.is_empty(), "{pdk}: expected seam_spaces");
        for e in seam_spaces {
            for layer in [e.layer.as_str(), e.other.as_str()]
                .into_iter()
                .chain(e.when.iter().map(String::as_str))
            {
                assert!(names.contains(layer), "{pdk}: {e:?} names no layer {layer}");
            }
            assert!(!e.rules.is_empty() && e.space_nm > 0, "{pdk}: {e:?}");
            // Each is needed: the descriptor's other figures alone keep less.
            let present: BTreeSet<&str> = e.when.iter().map(String::as_str).collect();
            let mut without = tech.pdk().clone();
            without.layout.get_or_insert_default().seam_spaces.clear();
            let bare = Tech::new(without).expect("the descriptor");
            let found =
                space(&bare, LeastRows::default(), &e.layer, &e.other, &present).expect("a space");
            assert!(found < e.space_nm, "{pdk}: {e:?} adds nothing to {found}");
        }
        // And each cites rules that the audit read.
        let audited: BTreeSet<&str> = AUDITED
            .iter()
            .filter(|row| row.0 == pdk)
            .map(|row| row.1)
            .collect();
        for e in seam_spaces {
            for rule in &e.rules {
                assert!(
                    audited.contains(rule.as_str()),
                    "{pdk}: {rule} isn't among the audited"
                );
            }
        }
    }
}

/// [`apart`] as it read every pair of shapes near the seam, by their
/// layers' names: the reference that the search across is held to.
fn apart_every_pair(
    tech: &Tech,
    least: LeastRows,
    first: &[Shape],
    second: &[Shape],
    up: bool,
    joined: &dyn Fn(usize, usize) -> bool,
) -> Result<i64> {
    let spaces = spaces(tech, least, first, second)?;
    let (first_plates, second_plates) = (plates(tech, first), plates(tech, second));
    let plate = |i: usize, a: &Shape, j: usize, b: &Shape| -> i64 {
        if a.layer == b.layer {
            first_plates[i].max(second_plates[j])
        } else {
            0
        }
    };
    let w = i128::from;
    let along = |r: &Rect| {
        if up {
            (w(r.y0), w(r.y1))
        } else {
            (w(r.x0), w(r.x1))
        }
    };
    let across = |r: &Rect| {
        if up {
            (w(r.x0), w(r.x1))
        } else {
            (w(r.y0), w(r.y1))
        }
    };
    let most = w(spaces
        .values()
        .chain(&first_plates)
        .chain(&second_plates)
        .copied()
        .max()
        .unwrap_or(0));
    let (Some(edge), Some(start)) = (
        first.iter().map(|s| along(&s.rect).1).max(),
        second.iter().map(|s| along(&s.rect).0).min(),
    ) else {
        return Ok(0);
    };
    let mut need: i128 = 0;
    for (i, a) in first.iter().enumerate() {
        if along(&a.rect).1 + most <= start {
            continue;
        }
        for (j, b) in second.iter().enumerate() {
            if along(&b.rect).0 >= edge + most {
                continue;
            }
            let s = w(spaces[&(a.layer.as_str(), b.layer.as_str())].max(plate(i, a, j, b)));
            if s == 0 || joined(i, j) {
                continue;
            }
            let ((a0, a1), (b0, b1)) = (across(&a.rect), across(&b.rect));
            if b0 < a1 + s && a0 < b1 + s {
                need = need.max(along(&a.rect).1 + s - along(&b.rect).0);
            }
        }
    }
    let what = if up {
        "a row clear of the shapes below it"
    } else {
        "a cell clear of the shapes before it"
    };
    crate::stacking::reached(need, what)
}

/// A deterministic stream of numbers, for the shapes that a test
/// generates.
struct Stream(u64);

impl Stream {
    /// The next number from 0 up to `n`, not `n`.
    fn below(&mut self, n: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((self.0 >> 33) % u64::try_from(n).unwrap()).unwrap()
    }
}

#[test]
fn the_search_across_asks_what_reading_every_pair_asks() {
    // Two sides of shapes on each PDK's layers, its capacitors' plates and
    // fill exclusion among them, narrow and as wide as a row, near the
    // seam and far from it, either way, some of them joined: each asks for
    // the move that reading every pair asked for.
    for pdk in ["gf180mcuD", "sky130A"] {
        let tech = tech(pdk);
        let layout = &tech.pdk().layout;
        let mut layers: Vec<String> = layout
            .layers
            .iter()
            .filter(|l| tech.is_metal(&l.name) || tech.is_cut(&l.name))
            .map(|l| l.name.clone())
            .collect();
        for c in &layout.capacitors {
            layers.push(c.plate.clone());
            layers.push(c.bottom.clone());
        }
        if !layout.fill_exclusion.is_empty() {
            layers.push(layout.fill_exclusion.clone());
        }
        for extra in ["poly", "diff", "tap", "nwell", "nplus", "pplus"] {
            if tech.layer(extra).is_ok() {
                layers.push(extra.to_string());
            }
        }
        let mut stream = Stream(11);
        let mut asked = 0;
        for case in 0..300 {
            let side = |stream: &mut Stream, from: i64| -> Vec<Shape> {
                (0..stream.below(40))
                    .map(|_| {
                        let layer = &layers[usize::try_from(
                            stream.below(i64::try_from(layers.len()).unwrap()),
                        )
                        .unwrap()];
                        let wide = match stream.below(5) {
                            0 => 5 * (1 + stream.below(100)),
                            1 => 5 * (1 + stream.below(20_000)),
                            _ => 5 * (1 + stream.below(1_000)),
                        };
                        let tall = 5 * (1 + stream.below(800));
                        let x0 = 5 * (stream.below(8_000) - 4_000);
                        let y0 = from + 5 * stream.below(1_500);
                        Shape::new(layer, Rect::new(x0, y0, x0 + wide, y0 + tall), "n")
                    })
                    .collect()
            };
            let first = side(&mut stream, -7_500);
            // The second side's shapes from 10 um below the first's top to
            // as far above it.
            let from = 5 * stream.below(4_000) - 10_000;
            let second = side(&mut stream, from);
            let seed = usize::try_from(stream.below(5)).unwrap();
            let joined =
                move |i: usize, j: usize| seed > 0 && (i * 31 + j * 17 + seed).is_multiple_of(7);
            for up in [true, false] {
                let (first, second) = if up {
                    (first.clone(), second.clone())
                } else {
                    let turned = |shapes: &[Shape]| -> Vec<Shape> {
                        shapes
                            .iter()
                            .map(|s| {
                                let r = s.rect;
                                Shape::new(&s.layer, Rect::new(r.y0, r.x0, r.y1, r.x1), &s.net)
                            })
                            .collect()
                    };
                    (turned(&first), turned(&second))
                };
                let found = apart(&tech, LeastRows::default(), &first, &second, up, &joined);
                let every =
                    apart_every_pair(&tech, LeastRows::default(), &first, &second, up, &joined);
                assert_eq!(found, every, "{pdk} case {case} up {up}");
                asked += usize::from(matches!(found, Ok(n) if n > 0));
            }
        }
        assert!(asked > 200, "{pdk}: {asked} asked for a move");
    }
}

#[test]
fn the_search_across_asks_what_reading_every_pair_asks_at_the_edges() {
    // Rows one above the other, each case's move as both ask it: at m1's
    // space exactly and a nm nearer, up and across; a shape whose ends run
    // backwards across, below and above; shapes across the whole of 64
    // bits; and a move past the placement's reach, which both refuse.
    // Side by side, each case turned, the same.
    let tech = tech("sky130A");
    let least = LeastRows::default();
    let s = space(&tech, least, "m1", "m1", &["m1"].into()).expect("m1's space");
    let m1 = |x0: i64, y0: i64, x1: i64, y1: i64| Shape::new("m1", Rect::new(x0, y0, x1, y1), "n");
    let reach = crate::stacking::REACH;
    let lower = m1(0, 0, 500, 500);
    // Each case's shapes below and above, and the move asked up, or none
    // where it is refused.
    let cases: Vec<(Vec<Shape>, Vec<Shape>, Option<i64>)> = vec![
        // Up: the space apart, and a nm nearer.
        (
            vec![lower.clone()],
            vec![m1(0, 500 + s, 500, 1000 + s)],
            Some(0),
        ),
        (
            vec![lower.clone()],
            vec![m1(0, 499 + s, 500, 1000 + s)],
            Some(1),
        ),
        // Across: the space apart, which faces nothing, and a nm nearer.
        (
            vec![lower.clone()],
            vec![m1(500 + s, 500, 900 + s, 1000)],
            Some(0),
        ),
        (
            vec![lower.clone()],
            vec![m1(499 + s, 500, 900 + s, 1000)],
            Some(s),
        ),
        // Ends across that run backwards, above and below.
        (vec![lower.clone()], vec![m1(400, 500, 100, 1000)], Some(s)),
        (
            vec![m1(500, 0, 0, 500)],
            vec![m1(100, 500, 400, 1000)],
            Some(if 100 < s { s } else { 0 }),
        ),
        // Across the whole of 64 bits, either way.
        (
            vec![m1(i64::MIN, 0, i64::MAX, 500)],
            vec![
                m1(i64::MIN, 500, i64::MIN + 10, 1000),
                m1(i64::MAX - 10, 500, i64::MAX, 1000),
            ],
            Some(s),
        ),
        (
            vec![
                m1(i64::MIN, 0, i64::MIN + 10, 500),
                m1(i64::MAX - 10, 0, i64::MAX, 500),
            ],
            vec![m1(i64::MIN, 500, i64::MAX, 1000)],
            Some(s),
        ),
        // A move past the reach.
        (
            vec![m1(0, reach, 500, reach + 500)],
            vec![m1(0, -reach, 500, 0)],
            None,
        ),
    ];
    let turned = |shapes: &[Shape]| -> Vec<Shape> {
        shapes
            .iter()
            .map(|s| {
                let r = s.rect;
                Shape::new(&s.layer, Rect::new(r.y0, r.x0, r.y1, r.x1), &s.net)
            })
            .collect()
    };
    let none = |_: usize, _: usize| false;
    for (k, (first, second, asked)) in cases.iter().enumerate() {
        for up in [true, false] {
            let (first, second) = if up {
                (first.clone(), second.clone())
            } else {
                (turned(first), turned(second))
            };
            let found = apart(&tech, least, &first, &second, up, &none);
            let every = apart_every_pair(&tech, least, &first, &second, up, &none);
            assert_eq!(found, every, "case {k} up {up}");
            assert_eq!(found.ok(), *asked, "case {k} up {up}");
        }
    }
}

#[test]
fn the_seam_keeps_gf180_6v_audited_figures_when_dualgate_is_present() {
    use pdk_rust_proto::ledare::{
        GdsLayer, Layer, MarkerLayer, MarkerSpace, MosClassLayout, MosMarker, Rule,
    };
    let tech = crate::fixtures::varied("gf180mcuD", |pdk| {
        let layout = pdk.layout.get_or_insert_default();
        layout.layers.push(Layer {
            name: "dualgate".to_string(),
            gds: Some(GdsLayer {
                layer: 55,
                datatype: 0,
                ..Default::default()
            })
            .into(),
            min_width_nm: 700,
            min_space_nm: 440,
            ..Default::default()
        });
        layout.mos_markers.push(MosMarker {
            layer: "dualgate".to_string(),
            diffusion_enclosure_nm: 240,
            poly_enclosure_nm: 400,
            outside: ["diff", "tap", "poly", "nwell"]
                .into_iter()
                .map(|l| MarkerSpace {
                    layer: l.to_string(),
                    space_nm: 240,
                    ..Default::default()
                })
                .collect(),
            layers: vec![
                MarkerLayer {
                    name: "diff".to_string(),
                    min_width_nm: 300,
                    min_space_nm: 360,
                    ..Default::default()
                },
                MarkerLayer {
                    name: "tap".to_string(),
                    min_width_nm: 300,
                    min_space_nm: 360,
                    ..Default::default()
                },
                MarkerLayer {
                    name: "nwell".to_string(),
                    min_space_nm: 1700,
                    ..Default::default()
                },
            ],
            rules: vec![
                Rule {
                    layer: "poly".to_string(),
                    other: "diff".to_string(),
                    space_nm: Some(300),
                    ..Default::default()
                },
                Rule {
                    layer: "poly".to_string(),
                    other: "tap".to_string(),
                    space_nm: Some(300),
                    ..Default::default()
                },
                Rule {
                    layer: "diff".to_string(),
                    other: "tap".to_string(),
                    space_nm: Some(360),
                    ..Default::default()
                },
                Rule {
                    layer: "nwell".to_string(),
                    other: "diff".to_string(),
                    enclosure_nm: Some(600),
                    space_nm: Some(600),
                    ..Default::default()
                },
                Rule {
                    layer: "nwell".to_string(),
                    other: "tap".to_string(),
                    enclosure_nm: Some(160),
                    space_nm: Some(160),
                    ..Default::default()
                },
            ],
            uncontacted_nm: 400,
            own_wells: true,
            ..Default::default()
        });
        layout.mos_classes.push(MosClassLayout {
            device_class: "thick_oxide".to_string(),
            markers: vec!["dualgate".to_string()],
            ..Default::default()
        });
    });

    // Audited 6 V rules on gf180mcuD with `dualgate` present (COMP aliases diff & tap,
    // so nwell-to-tap takes 600 nm at a seam where facing distinguishes 160 from 600).
    let with_dg: BTreeSet<&str> = ["dualgate"].into();
    let without: BTreeSet<&str> = BTreeSet::new();
    let cases_with_dg: &[(&str, &str, &str, i64)] = &[
        ("NW.2b_MV", "nwell", "nwell", 1700),
        ("DF.3a_MV", "diff", "diff", 360),
        ("DF.3a_MV", "tap", "tap", 360),
        ("DF.3a_MV", "diff", "tap", 360),
        ("DF.16_MV", "nwell", "diff", 600),
        ("DF.16_MV (COMP alias)", "nwell", "tap", 600),
        ("PL.5a_MV", "poly", "diff", 300),
        ("PL.5a_MV", "poly", "tap", 300),
        ("DV.2", "dualgate", "dualgate", 440),
        ("DV.3", "dualgate", "diff", 240),
        ("DV.3", "dualgate", "tap", 240),
        ("outside poly", "dualgate", "poly", 240),
        ("outside nwell", "dualgate", "nwell", 240),
        ("no metal space", "dualgate", "m1", 0),
    ];
    for &(rule, a, b, expected) in cases_with_dg {
        assert_eq!(
            space(&tech, LeastRows::default(), a, b, &with_dg),
            Ok(expected),
            "{rule}: ({a}, {b}) with dualgate"
        );
        assert_eq!(
            space(&tech, LeastRows::default(), b, a, &with_dg),
            Ok(expected),
            "{rule}: ({b}, {a}) with dualgate"
        );
    }
    // Without dualgate present, base 3.3 V figures hold.
    assert_eq!(
        space(&tech, LeastRows::default(), "nwell", "nwell", &without),
        Ok(1400)
    );
    assert_eq!(
        space(&tech, LeastRows::default(), "diff", "diff", &without),
        Ok(280)
    );
    assert_eq!(
        space(&tech, LeastRows::default(), "nwell", "diff", &without),
        Ok(430)
    );
    assert_eq!(
        space(&tech, LeastRows::default(), "poly", "diff", &without),
        Ok(100)
    );
}
