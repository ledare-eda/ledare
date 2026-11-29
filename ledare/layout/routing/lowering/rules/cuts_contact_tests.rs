// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Contact windows, obstacles, matched metal and shields on small inputs.

use super::*;

#[test]
fn contact_windows_fill_by_pitch_or_keep_the_original_cut_by_a_named_rule() {
    // Each group names the reason for its expectation; these are fit/count
    // assertions, rather than tables of every output footprint.
    #[rustfmt::skip]
    let groups: &[(&[&str], usize, &str)] = &[
        (&[
                "one fits",
                "another net's metal",
                "another net's native metal",
                "a landing on no native metal",
                "a landing on another net's native metal",
                "a landing on native metal that it misses",
            ], 1,
            "the original pad holds one, and no eligible native/same-net conductor extends it",),
        (&[
                "two along a track",
                "two along a column",
                "at a point",
                "native metal below and above",
                "a landing on native metal of its net",
                "a cut drawn before far off",
                "a pad as its wire and a wire beside",
                "shields that the cuts keep",
            ], 5,
            "2000 minus two 85 nm ends leaves 1830: 200+4*400 fits, 200+5*400 does not",),
        (&[
                "a row on gf180mcuD",
                "a matched figure that snaps to none",
                "a matched figure of another cut",
                "a matched figure below alone",
                "a matched via",
                "a matched figure below 0",
                "a matched via joined to its net's metal",
                "a matched via whose gap to its net's metal is covered",
                "a matched via on a track as wide as the figure asks, off its line",
            ], 6,
            "3000 minus two 60 nm ends leaves 2880: 260+5*520 fits, 260+6*520 does not",),
        (&["a matched via on a track along y as wide as the figure asks, off its line"], 7,
            "the vertical track runs -1000..3000: 4000-120 holds seven 260 nm cuts at pitch 520",),
        (&["an array on gf180mcuD"], 25,
            "3000-120=2880 each way: nominal five activates array space; 260+4*620 fits, six do not",),
        (&["a cut drawn before"], 3,
            "old cut at 400 excludes new origins above 0: [-915,0] holds three at pitch 400",),
        (&["a via of two cuts on its layer"], 2,
            "a chosen two-cut room is already realized and must stay two",),
        (&["a via of no cut on its first layer"], 0,
            "a stack without its first cut has nothing on that layer to replace",),
        (&["a contact at a pitch below 0 with no room"], 1,
            "neither orientation holds a cut, so placement is skipped before a pitch is used",),
        (&["a matched via that its net's metal would join narrowly"], 1,
            "the 120 nm facing overlap is narrower than m2's 280 nm width; no legal join closes it",),
    ];
    for &(names, count, reason) in groups {
        for name in names {
            let c = named_input(name);
            let out = c.draw().expect(name);
            let layer = if c.tech.pdk().name == "gf180mcuD" {
                "via1"
            } else {
                "via2"
            };
            assert_eq!(c.cuts(&out, "v", layer).len(), count, "{name}: {reason}");
            if count <= 2 {
                // Ineligible, unfillable, missing-first-cut and already
                // realized contacts are exact field copies, not new cuts.
                assert_eq!(out, c.footprints, "{name}: original drawing stays");
                continue;
            }
            let (xs, ys) = match *name {
                "a via of two cuts on its layer" => (vec![0, 400], vec![0]),
                "a via of no cut on its first layer" => (vec![], vec![]),
                "two along a column" => (vec![0], centred_origins(-915, 715, 400, 0)),
                "at a point" => {
                    // Point (1000,2000) translates the window to x=0..2000.
                    // Origin bounds [85,1715] centre five cuts at 100+400*i;
                    // y=2000-100=1900 is fixed by both conductors' heights.
                    (centred_origins(85, 1715, 400, 900), vec![2000 - 100])
                }
                "an array on gf180mcuD" => {
                    let axis = centred_origins(60, 3000 - 60 - 260, 620, 1000);
                    (axis.clone(), axis)
                }
                "a matched via on a track along y as wide as the figure asks, off its line" => {
                    // The 380 nm width fixes x=900+60. The 4000 nm
                    // length gives seven at 520, centred between its ends.
                    (
                        vec![900 + 60],
                        centred_origins(-1000 + 60, 3000 - 60 - 260, 520, 0),
                    )
                }
                "a cut drawn before" => {
                    // The old cut starts at 400, hence x+200+200<=400.
                    // Keep the centred five-place lattice's legal prefix.
                    (
                        centred_origins(-915, 715, 400, 0)
                            .into_iter()
                            .filter(|x| *x <= 0)
                            .collect(),
                        vec![0],
                    )
                }
                "a matched via on a track as wide as the figure asks, off its line" => {
                    // m2's 380 nm height fixes y=-100+60, despite the
                    // original cut being at zero; equality does not recenter it.
                    (
                        centred_origins(60, 3000 - 60 - 260, 520, 1000),
                        vec![-100 + 60],
                    )
                }
                _ if count == 6 => (centred_origins(60, 3000 - 60 - 260, 520, 1000), vec![0]),
                _ if count == 5 => (
                    centred_origins(-1000 + 85, 1000 - 85 - 200, 400, 0),
                    vec![0],
                ),
                _ => {
                    assert_eq!(
                        c.cuts(&out, "v", layer),
                        c.cuts(&c.footprints, "v", layer),
                        "{name}: original cut stays"
                    );
                    continue;
                }
            };
            assert_lattice(&c, &out, "v", layer, &xs, &ys);
            // All non-cut inputs survive field for field, including the point's
            // coordinate variables, net, joins and provenance fields.
            for f in c.footprints.iter().filter(|f| f.layer != layer) {
                assert!(out.contains(f), "{name}: unchanged input {f:?}");
            }
        }
    }
}

/// Maximal pitch sequence within inclusive, grid-aligned origin bounds.
/// Half the unused span centres it; an odd number of grid steps rounds
/// toward the original cut, as required for reflected windows.
fn centred_origins(lo: i64, hi: i64, pitch: i64, origin: i64) -> Vec<i64> {
    let steps = (hi - lo) / pitch;
    let slack = hi - lo - steps * pitch;
    let start = lo
        + (slack / 2).div_euclid(5) * 5
        + if slack % 10 != 0 && 2 * origin > lo + hi {
            5
        } else {
            0
        };
    (0..=steps).map(|i| start + i * pitch).collect()
}

fn assert_lattice(
    c: &ContactInput,
    out: &[Footprint],
    owner: &str,
    layer: &str,
    xs: &[i64],
    ys: &[i64],
) {
    let size = c
        .tech
        .pdk()
        .layout
        .cuts
        .iter()
        .find(|r| r.name == layer)
        .expect("cut rule")
        .size_nm;
    let expected: Vec<Rect> = xs
        .iter()
        .flat_map(|&x| ys.iter().map(move |&y| Rect::new(x, y, x + size, y + size)))
        .collect();
    assert_eq!(c.cuts(out, owner, layer), expected, "{owner} {layer}");
}

#[test]
fn shared_windows_hold_each_vias_partition_and_each_independent_fit() {
    for name in [
        "two vias that share a track",
        "two vias that share a column",
        "two vias that share a square diagonally",
        "two vias that share a square nearer across",
        "the halfway line off the grid",
        "the halfway line off the grid at a track's end",
    ] {
        let c = named_input(name);
        let out = c.draw().expect(name);
        // Midpoint zero, less half the 200 nm space: left origins end
        // at -100-200=-300, right origins start at 100. At midpoint
        // -2.5, snap outward: left <=-305, right >=100. Ends inset 85;
        // a square's other axis is enclosed by max(40,65)=65.
        let off_grid = name.starts_with("the halfway");
        let left_hi = if off_grid { -305 } else { -300 };
        let right_hi = if name.ends_with("track's end") {
            1995
        } else {
            2000
        } - 85
            - 200;
        let left = centred_origins(-2000 + 85, left_hi, 400, if off_grid { -605 } else { -600 });
        let right = centred_origins(100, right_hi, 400, 400);
        let across = if name.contains("square") {
            centred_origins(-2000 + 65, 2000 - 65 - 200, 400, -600)
        } else {
            vec![0]
        };
        // Equal diagonal distances partition on x; the nearer-across case
        // has the larger separation on y and therefore partitions there.
        let vertical = name.contains("column") || name.contains("nearer across");
        for (owner, axis) in [("u", &left), ("v", &right)] {
            let (xs, ys) = if vertical {
                (&across, axis)
            } else {
                (axis, &across)
            };
            assert_lattice(&c, &out, owner, "via2", xs, ys);
        }
    }
    let c = named_input("three vias on a track");
    let out = c.draw().expect("three partitions");
    // Centres -1100,100,1100 give midpoints -500,600. Subtract half
    // the space and the cut size on left sides; add half-space on right.
    for (owner, lo, hi, origin) in [
        ("u", -3000 + 85, -500 - 100 - 200, -1200),
        ("v", -500 + 100, 600 - 100 - 200, 0),
        ("x", 600 + 100, 3000 - 85 - 200, 1000),
    ] {
        assert_lattice(
            &c,
            &out,
            owner,
            "via2",
            &centred_origins(lo, hi, 400, origin),
            &[0],
        );
    }
    for name in [
        "two vias of two nets",
        "two vias that share only their shape below",
        "two vias of two cut layers near",
    ] {
        let c = named_input(name);
        let out = c.draw().expect(name);
        // Sharing only one conductor cannot partition the other. Each
        // full pair fills its own intersection: m3 ends inset 65 when
        // m2 spans both halves, otherwise m2's 85 controls via2.
        let partial = name.contains("only");
        let mixed = name.contains("layers");
        let split = if mixed { 50 } else { 0 };
        let inner_end = if partial { 65 } else { 85 };
        assert_lattice(
            &c,
            &out,
            "u",
            "via2",
            &centred_origins(-2000 + 85, split - inner_end - 200, 400, -600),
            &[0],
        );
        let (layer, lo, hi, pitch) = if mixed {
            ("via1", -50 + 85, 2000 - 85 - 150, 320)
        } else {
            ("via2", 100 + inner_end, 2000 - 85 - 200, 400)
        };
        assert_lattice(
            &c,
            &out,
            "v",
            layer,
            &centred_origins(lo, hi, pitch, 400),
            &[0],
        );
    }
    for name in [
        "another via's cut near",
        "a stack's first cut",
        "a cut drawn before past the shapes",
        "a cut drawn before that would break a symmetry",
    ] {
        let c = named_input(name);
        let out = c.draw().expect(name);
        let (layer, xs, y) = match name {
            "another via's cut near" => {
                // The upper via is one pad wide and 600 nm above this
                // five-cut row; it keeps its original, without clipping it.
                assert_eq!(
                    c.cuts(&out, "u", "via2"),
                    c.cuts(&c.footprints, "u", "via2")
                );
                ("via2", centred_origins(-915, 715, 400, 0), 0)
            }
            "a stack's first cut" => (
                "via1",
                centred_origins(-1000 + 85, 1000 - 85 - 150, 320, 0),
                0,
            ),
            "a cut drawn before past the shapes" => {
                // Origin room [-2915,2100] holds five at pitch 1200,
                // not six. In particular, the old cut outside the metal
                // still imposes x+200+1000<=3300 on every new cut.
                let cuts = c.cuts(&out, "v", "via2");
                assert_eq!(
                    cuts.len(),
                    usize::try_from(1 + (2100 - (-3000 + 85)) / 1200).expect("count")
                );
                for cut in cuts {
                    assert!(cut.x0 >= -3000 + 85 && cut.x1 + 1000 <= 3300);
                    assert_eq!(cut.y0, 0);
                }
                continue;
            }
            _ => {
                // Remote old cut lies beyond a pitch-grown window. Its
                // exclusion must not break this centred three-cut row:
                // x room [-690,490], y room [-330,130]. Only one row fits.
                (
                    "via2",
                    centred_origins(-775 + 85, 775 - 85 - 200, 400, -100),
                    -100,
                )
            }
        };
        assert_lattice(&c, &out, "v", layer, &xs, &[y]);
    }
}

#[test]
fn existing_shield_findings_allow_fill_and_shield_fallback_keeps_remote_contacts() {
    for name in [
        "two vias of which the shields lose one",
        "a via whose cuts the shields shrink",
        "a column that the shields' check finds before",
        "vias that the shields need none of",
    ] {
        let c = named_input(name);
        let out = c.draw().expect(name);
        match name {
            "a column that the shields' check finds before" => {
                // m2: [915+85,2085-85-200]=[1000,1800]; m3 agrees.
                // Three 200 nm cuts at pitch 400 fit exactly. Their column
                // is already reported before filling, so it must not veto them.
                assert_lattice(
                    &c,
                    &out,
                    "v",
                    "via2",
                    &[50],
                    &centred_origins(1000, 1800, 400, 1000),
                );
                let before = c.shield_problems(&c.footprints);
                assert_eq!(before.len(), 1);
                assert_eq!(c.shield_problems(&out), before);
            }
            "two vias of which the shields lose one" => {
                // Two vertical places [1000,1400] fit each pad. Only v
                // stands under the shield; u at x=2050 keeps both.
                assert_eq!(
                    c.cuts(&out, "v", "via2"),
                    c.cuts(&c.footprints, "v", "via2")
                );
                assert_lattice(&c, &out, "u", "via2", &[2050], &[1000, 1000 + 400]);
            }
            "a via whose cuts the shields shrink" => {
                // Removing the vertical column's furthest place leaves
                // one: restore the original, without trying a horizontal fill.
                assert_eq!(out, c.footprints);
            }
            _ => {
                // v and u each add a t finding and together one s finding;
                // removing either changes its span but leaves both kinds.
                // Neither alone repairs it, so all lose their furthest cuts.
                for owner in ["v", "u"] {
                    assert_eq!(
                        c.cuts(&out, owner, "via2"),
                        c.cuts(&c.footprints, owner, "via2")
                    );
                }
                // w's 1300 nm bar starts with three at x=4150,4550,4950.
                // The same fallback drops 4950, furthest from original 4100.
                let mut xs = centred_origins(4000 + 85, 5300 - 85 - 200, 400, 4100);
                xs.pop();
                assert_lattice(&c, &out, "w", "via2", &xs, &[1000]);
            }
        }
        assert!(
            c.shield_problems(&out)
                .iter()
                .all(|p| c.shield_problems(&c.footprints).contains(p))
        );
    }
}

#[test]
fn matched_arrays_shrink_by_distance_for_wide_space_and_join_their_own_net() {
    for name in [
        "a matched via near another net's metal",
        "a matched via near another net's routed metal",
        "a matched via beside another net's wide metal",
        "a matched via near another net's metal under the drawn space",
        "a matched via whose figure passes its enclosure along the track",
        "two matched vias of one net near each other",
    ] {
        let c = named_input(name);
        let out = c.draw().expect(name);
        // Six initial cuts at 70+520*i. The last cut's metal reaches
        // 70+5*520+260+60=2990. Obstacles at 3200 (280 required),
        // 3280 (300 wide-space), or 3285 (310 drawn-space) reject it.
        // Drop only that furthest place; do not recenter the remaining five.
        let mut xs = centred_origins(60, 3000 - 60 - 260, 520, 1000);
        if name == "a matched via whose figure passes its enclosure along the track" {
            // Figure 200 controls both ends, hence five centred cuts.
            xs = centred_origins(200, 3000 - 200 - 260, 520, 1000);
        } else if name != "two matched vias of one net near each other" {
            xs.pop();
        }
        assert_lattice(&c, &out, "v", "via1", &xs, &[0]);
        if name == "two matched vias of one net near each other" {
            assert_lattice(&c, &out, "u", "via1", &xs, &[630]);
        }
    }
    for same_net in [false, true] {
        let c = named_input(if same_net {
            "a wide matched via near its net's narrow metal"
        } else {
            "a wide matched via beside another net's narrow metal"
        });
        let out = c.draw().expect("wide contact");
        // 20260-2*60-260=19880 origin span. At array pitch 620,
        // 32 intervals fit, centred at origins 80+620*i, i=0..32.
        let axis = centred_origins(60, 20260 - 60 - 260, 620, 10000);
        let mut expected = Vec::new();
        for &x in &axis {
            for &y in &axis {
                // Other-net clearance needs x+260+60<=20530-300.
                // The nearest forbidden point is (19920,10000), distance
                // 16*620 from the original: discard that shell and all
                // farther shells together. Own-net metal joins instead.
                if same_net || (x - 10000).pow(2) + (y - 10000).pow(2) < (16_i64 * 620).pow(2) {
                    expected.push(Rect::new(x, y, x + 260, y + 260));
                }
            }
        }
        assert_eq!(c.cuts(&out, "v", "via1"), expected);
    }
}

#[test]
fn mirror_images_keep_the_count_that_each_of_them_keeps() {
    // Six cuts at 70+520*i alone; b's m2 at 3200 takes v's furthest, as in
    // "a matched via near another net's metal".
    let six = centred_origins(60, 3000 - 60 - 260, 520, 1000);
    let five = six[..5].to_vec();
    // The cuts' left edges mirrored about x = -0.5 um, 260 nm cuts.
    let mirrored = |xs: &[i64]| -> Vec<i64> {
        let mut found: Vec<i64> = xs.iter().map(|&x| -1000 - x - 260).collect();
        found.sort_unstable();
        found
    };
    let c = named_input("matched mirror images beside unlike metal");
    let out = c.draw().expect("a group of three");
    // u, v's image about x = -0.5 um, loses the image of v's furthest cut,
    // and w, u's image about y = -0.5 um by another correspondence, too.
    assert_lattice(&c, &out, "v", "via1", &five, &[0]);
    assert_lattice(&c, &out, "u", "via1", &mirrored(&five), &[0]);
    assert_lattice(&c, &out, "w", "via1", &mirrored(&five), &[-1260]);
    // Unpaired, each keeps what it keeps alone.
    let mut alone = c;
    alone.graph.correspondences.clear();
    let out = alone.draw().expect("three alone");
    assert_lattice(&alone, &out, "v", "via1", &five, &[0]);
    assert_lattice(&alone, &out, "u", "via1", &mirrored(&six), &[0]);
    assert_lattice(&alone, &out, "w", "via1", &mirrored(&six), &[-1260]);

    // Where one keeps its one cut, so does its image, as each would alone
    // that kept one: v, whose matched metal stands too near x's, which keep
    // one cut each; and u, an access's landing on no native metal.
    for (name, layer) in [
        (
            "matched mirror images, one beside another net's matched via",
            "via1",
        ),
        ("mirror images, one a landing on no native metal", "via2"),
    ] {
        let c = named_input(name);
        let out = c.draw().expect(name);
        for via in ["v", "u"] {
            assert_eq!(
                c.cuts(&out, via, layer),
                c.cuts(&c.footprints, via, layer),
                "{name}: {via} keeps its one cut"
            );
        }
        let mut alone = c;
        alone.graph.correspondences.clear();
        let out = alone.draw().expect(name);
        if layer == "via1" {
            assert_eq!(
                alone.cuts(&out, "v", layer),
                alone.cuts(&alone.footprints, "v", layer)
            );
            assert_lattice(&alone, &out, "u", layer, &mirrored(&six), &[0]);
        } else {
            // 2000 minus two 85 nm ends leaves 1830: 200+4*400 fits.
            let xs = centred_origins(-1000 + 85, 1000 - 85 - 200, 400, 0);
            assert_lattice(&alone, &out, "v", layer, &xs, &[0]);
            assert_eq!(
                alone.cuts(&out, "u", layer),
                alone.cuts(&alone.footprints, "u", layer)
            );
        }
    }
}

#[test]
fn mirror_images_thin_together_through_each_step_that_drops_cuts() {
    // The metal that `contact_cuts` adds for `owner` on `layer`.
    let added = |c: &ContactInput, out: &[Footprint], owner: &str, layer: &str| -> Vec<Rect> {
        out.iter()
            .filter(|f| f.owner == owner && f.layer == layer && !c.footprints.contains(f))
            .map(|f| f.shape(&c.coordinates).expect("metal").rect)
            .collect()
    };
    // `rects` mirrored about x = `about`, sorted as the cuts are.
    let mirrored = |rects: &[Rect], about: i64| -> Vec<Rect> {
        let mut found: Vec<Rect> = rects
            .iter()
            .map(|r| Rect::new(2 * about - r.x1, r.y0, 2 * about - r.x0, r.y1))
            .collect();
        found.sort();
        found
    };
    let row = |xs: &[i64], y: i64| -> Vec<Rect> {
        xs.iter()
            .map(|&x| Rect::new(x, y, x + 260, y + 260))
            .collect()
    };

    // A cascade: v's five cuts at 80+520*i stand about its one cut, its two
    // furthest as far, so that thinning it to u's and w's four leaves it
    // three; u's and w's, from one end, then lose their furthest one each.
    let c = named_input("mirror images whose furthest cuts tie");
    let out = c.draw().expect("a cascade");
    let five = centred_origins(60, 2500 - 60 - 260, 520, 1120);
    let four = centred_origins(60, 2000 - 60 - 260, 520, 90);
    assert_eq!((five.len(), four.len()), (5, 4));
    let u_cuts = row(&four[..3], 2000);
    assert_eq!(c.cuts(&out, "v", "via1"), row(&five[1..4], 0));
    assert_eq!(c.cuts(&out, "u", "via1"), u_cuts);
    assert_eq!(c.cuts(&out, "w", "via1"), mirrored(&u_cuts, -500));
    // The matched metal around what each keeps, by the figure, 60 nm on m2,
    // w's u's image.
    assert_eq!(
        added(&c, &out, "v", "m2"),
        [Rect::new(five[1] - 60, -60, five[3] + 260 + 60, 320)]
    );
    let u_metal = [Rect::new(four[0] - 60, 1940, four[2] + 260 + 60, 2320)];
    assert_eq!(added(&c, &out, "u", "m2"), u_metal);
    assert_eq!(added(&c, &out, "w", "m2"), mirrored(&u_metal, -500));
    let mut alone = c;
    alone.graph.correspondences.clear();
    let out = alone.draw().expect("the cascade's vias alone");
    for (via, count) in [("v", 5), ("u", 4), ("w", 4)] {
        assert_eq!(alone.cuts(&out, via, "via1").len(), count, "{via} alone");
    }

    // The shields: v's metal reaches under b between g's shields until v
    // keeps three cuts, as in "matched vias that the shields shrink beside
    // one alone"; u, its image about x = -5 um, beside nothing, keeps three
    // too, the images of v's, with the images of its metal.
    let c = named_input_with(
        "matched vias that the shields shrink beside one alone",
        "pair across x v u",
    );
    let out = c.draw().expect("the shields");
    let v_cuts: Vec<Rect> = [-520, 0, 520]
        .iter()
        .map(|&y| Rect::new(-130, y - 130, 130, y + 130))
        .collect();
    assert_eq!(c.cuts(&out, "v", "via1"), v_cuts);
    assert_eq!(c.cuts(&out, "u", "via1"), mirrored(&v_cuts, -5000));
    for layer in ["m1", "m2"] {
        let v_metal = added(&c, &out, "v", layer);
        assert_eq!(v_metal, [Rect::new(-250, -770, 250, 770)], "{layer}");
        assert_eq!(added(&c, &out, "u", layer), mirrored(&v_metal, -5000));
    }
    assert!(c.shield_problems(&out).is_empty());

    // Where v keeps its one cut, by a clash with x's cuts or by a join of
    // its metal narrower than m2's width, its image keeps its one cut and
    // no metal; unpaired, it fills as alone.
    for (name, more, layer, alone_xs) in [
        (
            "two vias that clash",
            "via t m2 m3 c
             fp t via2 c 5500 0 5700 200
             fp z m2 c 4000 -40 6050 240
             fp z m3 c 4000 -65 6050 265
             pair across x v t",
            "via2",
            centred_origins(4000 + 85, 6050 - 85 - 200, 400, 5500),
        ),
        (
            "a matched via that its net's metal would join narrowly",
            "via t m1 m2 c
             fp t via1 c -2260 0 -2000 260
             fp t m1 c -4000 -60 -1000 320
             fp t m2 c -4000 -60 -1000 320
             around t via1 m2 60
             pair across x v t",
            "via1",
            centred_origins(-4000 + 60, -1000 - 60 - 260, 520, -2260),
        ),
    ] {
        let c = named_input_with(name, more);
        let out = c.draw().expect(name);
        for via in ["v", "t"] {
            assert_eq!(
                c.cuts(&out, via, layer),
                c.cuts(&c.footprints, via, layer),
                "{name}: {via} keeps its one cut"
            );
            for metal in ["m1", "m2"] {
                assert!(added(&c, &out, via, metal).is_empty(), "{name}: {via}");
            }
        }
        let mut alone = c;
        alone.graph.correspondences.clear();
        let out = alone.draw().expect(name);
        assert_lattice(&alone, &out, "t", layer, &alone_xs, &[0]);
    }
}

#[test]
fn matched_metal_draws_legal_joins_and_omits_covered_or_narrow_joins() {
    for name in [
        "a matched via joined to its net's metal",
        "two matched vias of one net near each other",
        "a matched via whose gap to its net's metal is covered",
        "a matched via that its net's metal would join narrowly",
        "a wide matched via near its net's narrow metal",
    ] {
        let c = named_input(name);
        let out = c.draw().expect(name);
        let joins = c.cuts(&out, "$matched_join", "m2");
        let expected = match name {
            // The bounding six-cut pad ends at 2670+260+60=2990;
            // its 380 nm height legally bridges to native metal at 3100.
            "a matched via joined to its net's metal" => vec![Rect::new(2990, -60, 3100, 320)],
            // Two enclosing pads end/start at y=320/570. Join across
            // their common x extent, both 70-60 .. 2670+260+60.
            "two matched vias of one net near each other" => vec![Rect::new(10, 320, 2990, 570)],
            // The 33x33 pad ends at 19920+260+60=20240; the 290 nm
            // same-net gap is below the wide space 300 and must join.
            "a wide matched via near its net's narrow metal" => {
                vec![Rect::new(20240, 20, 20530, 20240)]
            }
            // Native metal already covers the gap in one case. In the
            // other the overlap is 320-200=120<280, forcing fallback.
            _ => vec![],
        };
        assert_eq!(joins, expected, "{name}");
        if name.contains("narrowly") {
            assert_eq!(out, c.footprints, "no added metal on fallback");
        }
    }
}

#[test]
fn contact_refusals_name_off_grid_geometry_nonpositive_pitch_and_unrepresentable_width() {
    for name in [
        "a shape off the grid",
        "a cut off the grid",
        "a cut drawn before off the grid",
        "a narrow contact at a pitch below 0",
        "a contact at a pitch below 0 that its shapes just hold",
        "a contact at a pitch below 0 that its shapes just don't hold",
        "a wide contact at a pitch below 0",
        "a matched via beside another net's metal wider than 64 bits",
    ] {
        let c = named_input(name);
        let Err(Error::Layout(text)) = c.draw() else {
            panic!("{name}: must refuse");
        };
        if name.contains("off the grid") {
            // 1003, 203, or 401 has a nonzero remainder on a 5 nm grid.
            assert!(text.contains("off the 5 nm grid"), "{text}");
        } else if name.contains("pitch") {
            // size 200 plus space -1000/-360/-365 is not positive.
            assert!(
                text.contains("pitch") && text.contains("isn't positive"),
                "{text}"
            );
        } else {
            // The obstacle spans 0-i64::MIN=2^63 nm, which a width cannot hold.
            assert!(
                text.contains(&(i128::from(i64::MAX) + 1).to_string()),
                "{text}"
            );
        }
    }
}

#[test]
fn contact_obstacles_clashes_joins_and_shields_keep_their_geometric_contracts() {
    for (name, lines) in cases(CONTACT_CASES) {
        let c = contact_input(&lines);
        let out = match c.draw() {
            Ok(out) => out,
            Err(_) => {
                // These malformed inputs have dedicated refusal assertions.
                assert!(
                    name.contains("off the grid")
                        || name.contains("pitch below 0")
                        || name.contains("wider than 64 bits")
                );
                continue;
            }
        };
        let drawn = c.shapes(&out);
        let rules = &c.tech.pdk().layout.cuts;
        let conductors = c.tech.conductors();
        for f in c
            .footprints
            .iter()
            .filter(|f| conductors.contains(&f.layer.as_str()))
        {
            assert!(out.contains(f), "{name}: conductor remains fixed");
        }
        // A filled cut copies all fields except its coordinates. Each
        // conductor must contain one legal enclosure orientation; unrelated
        // metal cannot supply it. Single-cut fallback need not fit a window.
        for f in out
            .iter()
            .filter(|f| rules.iter().any(|r| r.name == f.layer) && !c.footprints.contains(f))
        {
            let original = c
                .footprints
                .iter()
                .find(|o| o.owner == f.owner && o.layer == f.layer)
                .expect("original cut");
            let mut copy = f.clone();
            copy.x0 = original.x0.clone();
            copy.y0 = original.y0.clone();
            copy.x1 = original.x1.clone();
            copy.y1 = original.y1.clone();
            assert_eq!(&copy, original, "{name}: cut fields");
            let rule = rules.iter().find(|r| r.name == f.layer).expect("cut rule");
            let cut = f.shape(&c.coordinates).expect("cut").rect;
            for layer in [&rule.below[0], &rule.above] {
                let enclosure = c.tech.enclosure(layer, &f.layer).expect("enclosure");
                assert!(
                    [
                        (enclosure.sides, enclosure.ends),
                        (enclosure.ends, enclosure.sides)
                    ]
                    .iter()
                    .any(|&(x, y)| {
                        let needed = cut.grown(x, y).expect("enclosed cut");
                        c.base.iter().chain(&drawn).any(|s| {
                            s.layer == *layer && s.net == f.net && s.rect.contains(&needed)
                        })
                    }),
                    "{name}: {layer} must enclose {cut:?}"
                );
            }
        }
        let mut expected_added = Vec::new();
        for (owner, by_cut) in c.around.iter() {
            for (layer, figure) in by_cut
                .iter()
                .filter(|(cut, _)| {
                    cut == if c.tech.pdk().name == "gf180mcuD" {
                        "via1"
                    } else {
                        "via2"
                    }
                })
                .flat_map(|(_, figures)| figures)
            {
                // Snap a stated figure up to the 5 nm grid. Its added
                // rectangle is the bounding box of filled AND original
                // cuts, grown by that figure, even below zero. Zero makes
                // no addition and an unrelated cut's figure never applies.
                let figure = -(-figure).div_euclid(5) * 5;
                if figure == 0 {
                    continue;
                }
                let cuts = c.cuts(&out, owner, "via1");
                let added: Vec<Rect> = out
                    .iter()
                    .filter(|f| f.owner == *owner && f.layer == *layer && !c.footprints.contains(f))
                    .map(|f| f.shape(&c.coordinates).expect("metal").rect)
                    .collect();
                if cuts.len() > 1 {
                    let all: Vec<Rect> = cuts
                        .into_iter()
                        .chain(c.cuts(&c.footprints, owner, "via1"))
                        .collect();
                    let bounds = Rect::new(
                        all.iter().map(|r| r.x0).min().unwrap(),
                        all.iter().map(|r| r.y0).min().unwrap(),
                        all.iter().map(|r| r.x1).max().unwrap(),
                        all.iter().map(|r| r.y1).max().unwrap(),
                    );
                    let pad = bounds.grown(figure, figure).expect("matched metal");
                    assert_eq!(added, [pad], "{name}: {owner} {layer}");
                    expected_added.push((owner.clone(), layer.clone(), pad));
                } else {
                    assert!(added.is_empty(), "{name}: fallback adds no matched metal");
                }
            }
        }
        let mut actual_added: Vec<_> = out
            .iter()
            .filter(|f| {
                conductors.contains(&f.layer.as_str())
                    && f.owner != "$matched_join"
                    && !c.footprints.contains(f)
            })
            .map(|f| {
                (
                    f.owner.clone(),
                    f.layer.clone(),
                    f.shape(&c.coordinates).expect("metal").rect,
                )
            })
            .collect();
        actual_added.sort();
        expected_added.sort();
        assert_eq!(
            actual_added, expected_added,
            "{name}: only applicable nonzero figures add pads"
        );
        // Cut size/grid and edge spacing follow directly from the descriptor.
        // Coincident original vias keep their originals; this pass cannot move them.
        let cuts: Vec<&Shape> = drawn
            .iter()
            .filter(|s| rules.iter().any(|r| r.name == s.layer))
            .collect();
        for (i, a) in cuts.iter().enumerate() {
            let rule = rules.iter().find(|r| r.name == a.layer).expect("cut");
            assert_eq!(
                (a.rect.width(), a.rect.height()),
                (rule.size_nm, rule.size_nm)
            );
            for v in [a.rect.x0, a.rect.y0, a.rect.x1, a.rect.y1] {
                assert_eq!(v.rem_euclid(c.tech.grid()), 0);
            }
            let separated = |b: &Rect| {
                a.rect.x1 + rule.space_nm <= b.x0
                    || b.x1 + rule.space_nm <= a.rect.x0
                    || a.rect.y1 + rule.space_nm <= b.y0
                    || b.y1 + rule.space_nm <= a.rect.y0
            };
            for b in c.base.iter().filter(|s| s.layer == a.layer) {
                assert!(separated(&b.rect), "{name}: old cut");
            }
            for b in cuts[i + 1..].iter().filter(|b| b.layer == a.layer) {
                if name != "two vias at one place" {
                    assert!(separated(&b.rect), "{name}: new cut");
                }
            }
        }
        if !c.shields.is_empty() {
            let before = c.shield_problems(&c.footprints);
            assert!(
                c.shield_problems(&out).iter().all(|p| before.contains(p)),
                "{name}"
            );
        }
        if matches!(
            name.as_str(),
            "a via whose cuts the shields lose"
                | "two vias that the shields lose both of"
                | "two vias that clash"
                | "two vias at one place"
                | "two vias of two nets on the same rectangles"
                | "two nets' matched vias near each other"
        ) {
            // Candidate fills clash or break the metal/shield window: neither
            // contact wins priority, and both retain their original first cut.
            for node in &c.graph.nodes {
                if let Some(Kind::Via(v)) = &node.kind {
                    let layer = if v.bottom == "m1" { "via1" } else { "via2" };
                    assert_eq!(
                        c.cuts(&out, &v.name, layer),
                        c.cuts(&c.footprints, &v.name, layer)
                    );
                }
            }
        }
        if name.starts_with("two vias that share")
            || name.starts_with("the halfway line")
            || matches!(
                name.as_str(),
                "three vias on a track"
                    | "two vias of two nets"
                    | "two vias of two cut layers near"
                    | "another via's cut near"
                    | "a cut drawn before past the shapes"
                    | "a cut drawn before that would break a symmetry"
            )
        {
            // Each partition/window is at least two pitches long; obstacles
            // leave two legal places, so these must add to the original cuts.
            let original = c
                .shapes(&c.footprints)
                .iter()
                .filter(|s| rules.iter().any(|r| r.name == s.layer))
                .count();
            assert!(cuts.len() > original, "{name}: room for a second cut");
        }
        if name == "a stack's first cut" {
            // Only the first cut is filled; upper cuts stay field copies.
            assert_eq!(
                c.cuts(&out, "v", "via2"),
                c.cuts(&c.footprints, "v", "via2")
            );
            assert!(c.cuts(&out, "v", "via1").len() > 1);
        }
        // Check physical clearance independently of the contact's space
        // helper. GF180's m2 rule is 280, or 300 when either rectangle is
        // >=10005 nm both ways (M2.2b). The drawn-space input asks 310.
        // Thus the wide obstacle at x=3280 rejects a pad ending at 2990:
        // 3280-2990=290<300, despite being legal at ordinary spacing.
        for f in out
            .iter()
            .filter(|f| conductors.contains(&f.layer.as_str()) && !c.footprints.contains(f))
        {
            let a = f.shape(&c.coordinates).expect("added metal");
            let rule = c
                .tech
                .pdk()
                .layout
                .layers
                .iter()
                .find(|r| r.name == a.layer)
                .expect("metal rule");
            for b in c
                .base
                .iter()
                .chain(&drawn)
                .filter(|b| b.layer == a.layer && b.net != a.net)
            {
                let wide = rule.wide_width_nm > 0
                    && [a.rect, b.rect]
                        .iter()
                        .any(|r| r.width().min(r.height()) >= rule.wide_width_nm);
                let required = rule
                    .min_space_nm
                    .max(if wide { rule.wide_space_nm } else { 0 })
                    .max(if c.spaced.is_some() { 310 } else { 0 });
                let dx = (b.rect.x0 - a.rect.x1).max(a.rect.x0 - b.rect.x1);
                let dy = (b.rect.y0 - a.rect.y1).max(a.rect.y0 - b.rect.y1);
                assert!(
                    dx.max(dy) >= required,
                    "{name}: {} nm < {required} nm",
                    dx.max(dy)
                );
            }
        }
    }
}

pub(super) const CONTACT_CASES: &str = r#"# Small contact inputs. On sky130A unless a case says
# otherwise: via2, 200 nm, 200 apart, enclosed by m2 by 40 on its sides and
# 85 at its ends and by m3 by 65; via1, 150 nm, 170 apart, by m1 and m2 by
# 55 and 85; a 5 nm grid.

== one fits
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265

== two along a track
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== two along a column
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265
fp w m2 a -65 -1000 265 1000
fp w m3 a -65 -1000 265 1000

== an array on gf180mcuD
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 1000 1260 1260
fp v m1 a 0 0 3000 3000
fp v m2 a 0 0 3000 3000

== a row on gf180mcuD
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320

== at a point
via v m2 m3 a
point v 1000 2000
fp v via2 a -100 -100 100 100 v
fp v m2 a -1000 -140 1000 140 v
fp v m3 a -1000 -165 1000 165 v
fp x m2 b -1000 500 1000 780 v

== a via of two cuts on its layer
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v via2 a 400 0 600 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a via of no cut on its first layer
via v m2 m4 a
fp v via3 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
fp w m4 a -1000 -65 1000 265

== a stack's first cut
via v m1 m3 a
fp v via1 a 0 0 150 150
fp v via2 a 0 0 200 200
fp w m1 a -1000 -55 1000 205
fp w m2 a -1000 -55 1000 255
fp w m3 a -1000 -65 1000 265

== another net's metal
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265
fp w m2 b -1000 -40 1000 240
fp w m3 b -1000 -65 1000 265

== native metal below and above
via v m2 m3 a
fp v via2 a 0 0 200 200
base m2 a -1000 -40 1000 240
base m3 a -1000 -65 1000 265

== a landing on no native metal
via v m2 m3 a
access v
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a landing on another net's native metal
via v m2 m3 a
access v
fp v via2 a 0 0 200 200
base m2 b -1000 -40 1000 240
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a landing on native metal of its net
via v m2 m3 a
access v
fp v via2 a 0 0 200 200
base m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a landing on native metal that it misses
via v m2 m3 a
access v
fp v via2 a 0 0 200 200
base m2 a 200 -40 1000 240
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== two vias that share a track
via u m2 m3 a
via v m2 m3 a
fp u via2 a -600 0 -400 200
fp v via2 a 400 0 600 200
fp w m2 a -2000 -40 2000 240
fp w m3 a -2000 -65 2000 265

== two vias that share a column
via u m2 m3 a
via v m2 m3 a
fp u via2 a 0 -600 200 -400
fp v via2 a 0 400 200 600
fp w m2 a -65 -2000 265 2000
fp w m3 a -65 -2000 265 2000

== two vias that share a square diagonally
via u m2 m3 a
via v m2 m3 a
fp u via2 a -600 -600 -400 -400
fp v via2 a 400 400 600 600
fp w m2 a -2000 -2000 2000 2000
fp w m3 a -2000 -2000 2000 2000

== two vias that share a square nearer across
via u m2 m3 a
via v m2 m3 a
fp u via2 a -300 -700 -100 -500
fp v via2 a 100 500 300 700
fp w m2 a -2000 -2000 2000 2000
fp w m3 a -2000 -2000 2000 2000

== the halfway line off the grid
via u m2 m3 a
via v m2 m3 a
fp u via2 a -605 0 -405 200
fp v via2 a 400 0 600 200
fp w m2 a -2000 -40 2000 240
fp w m3 a -2000 -65 2000 265

== three vias on a track
via u m2 m3 a
via v m2 m3 a
via x m2 m3 a
fp u via2 a -1200 0 -1000 200
fp v via2 a 0 0 200 200
fp x via2 a 1000 0 1200 200
fp w m2 a -3000 -40 3000 240
fp w m3 a -3000 -65 3000 265

== two vias of two nets
via u m2 m3 a
via v m2 m3 b
fp u via2 a -600 0 -400 200
fp v via2 b 400 0 600 200
fp w m2 a -2000 -40 0 240
fp w m3 a -2000 -65 0 265
fp x m2 b 100 -40 2000 240
fp x m3 b 100 -65 2000 265

== two vias that share only their shape below
via u m2 m3 a
via v m2 m3 a
fp u via2 a -600 0 -400 200
fp v via2 a 400 0 600 200
fp w m2 a -2000 -40 2000 240
fp w m3 a -2000 -65 0 265
fp x m3 a 100 -65 2000 265

== two vias that clash
via u m2 m3 a
via v m2 m3 b
fp u via2 a -500 0 -300 200
fp v via2 b 300 0 500 200
fp w m2 a -2000 -40 50 240
fp w m3 a -2000 -65 50 265
fp x m2 b -50 -40 2000 240
fp x m3 b -50 -65 2000 265

== two vias of two cut layers near
via u m2 m3 a
via v m1 m2 b
fp u via2 a -500 0 -300 200
fp v via1 b 300 0 450 150
fp w m2 a -2000 -40 50 240
fp w m3 a -2000 -65 50 265
fp x m1 b -50 -55 2000 205
fp x m2 b -50 -55 2000 205

== a cut drawn before
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
base via2 b 400 0 600 200

== a cut drawn before far off
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
base via2 b 400 5000 600 5200

== another via's cut near
via v m2 m3 a
via u m2 m3 a
fp v via2 a 0 0 200 200
fp u via2 a 0 600 200 800
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
fp y m2 a -65 560 265 840
fp y m3 a -65 535 265 865

== a shape off the grid
via v m2 m3 a
fp v via2 a 0 0 200 200
base m2 a -1003 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a matched figure that snaps to none
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
around v via1 m1 -3
around v via1 m2 -4

== a matched figure of another cut
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
around v via2 m2 60

== two vias at one place
via u m2 m3 a
via v m2 m3 a
fp u via2 a 0 0 200 200
fp v via2 a 0 0 200 200
fp w m2 a -2000 -40 2000 240
fp w m3 a -2000 -65 2000 265

== a cut off the grid
cut via2 size_nm 203
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265

== a cut drawn before off the grid
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
base via2 b 401 0 601 200

== a pad as its wire and a wire beside
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -1000 -40 1000 240
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
fp x m3 a -1000 500 1000 830

== shields that the cuts keep
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
base m3 s 3000 0 3300 5000
base m3 g 2600 0 2900 5000
base m3 g 3400 0 3700 5000
shield s g

# A pad of m3 no taller than a via's pads there alone, 750 nm, holds two
# cuts of via2 one above the other, which make it a column of o's under s's
# column on m4.
== a via whose cuts the shields lose
via v m2 m3 o
fp v via2 o 50 1000 250 1200
fp v m2 o 10 915 290 1685
fp v m3 o -15 935 315 1665
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g

== two vias of which the shields lose one
via v m2 m3 o
via u m2 m3 o
fp v via2 o 50 1000 250 1200
fp v m2 o 10 915 290 1685
fp v m3 o -15 935 315 1665
fp u via2 o 2050 1000 2250 1200
fp u m2 o 2010 915 2290 1685
fp u m3 o 1985 935 2315 1665
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g

== two vias that the shields lose both of
via v m2 m3 o
via u m2 m3 o
fp v via2 o 50 1000 250 1200
fp v m2 o 10 915 290 1685
fp v m3 o -15 935 315 1665
fp u via2 o 50 3000 250 3200
fp u m2 o 10 2915 290 3685
fp u m3 o -15 2935 315 3665
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g

== a via whose cuts the shields shrink
via v m2 m3 o
fp v via2 o 50 1000 250 1200
fp v m2 o 10 915 290 1705
fp v m2 o -35 960 735 1240
fp v m3 o -15 935 315 1685
fp v m3 o -15 935 715 1265
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g

== a column that the shields' check finds before
via v m2 m3 o
fp v via2 o 50 1000 250 1200
fp v m2 o 10 915 290 2085
fp v m3 o -15 935 315 2065
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g

# At a pitch below 0: refused where it leaves nothing of the shapes that the
# cut lands on grown by it, 330 nm tall here, where Rect raised a bare
# ValueError, and where cut_room would place cuts; and the via's one cut
# kept where no range holds a cut, whatever the pitch.
== a narrow contact at a pitch below 0
cut via2 space_nm -1000
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265

== a contact at a pitch below 0 that its shapes just hold
cut via2 space_nm -360
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265

== a contact at a pitch below 0 that its shapes just don't hold
cut via2 space_nm -365
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265

== a wide contact at a pitch below 0
cut via2 space_nm -1000
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -1000 1000 1000
fp w m3 a -1000 -1000 1000 1000

== a contact at a pitch below 0 with no room
cut via2 space_nm -360
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -1000 -40 1000 240
fp v m3 a 0 0 200 200
fp w m3 a 0 -1000 200 1000

# v's and u's cuts make columns of t on m3, each a problem of t's shield of
# its own, both under s's column on m4, one problem of s's: without v, s's
# names u's span alone, one problem fewer but not a subset of those added,
# and so without u, so neither is needed, and every via loses its furthest
# cuts, w's too, which adds none and keeps two of three.
== vias that the shields need none of
via v m2 m3 t
via u m2 m3 t
via w m2 m3 o
fp v via2 t 50 1000 250 1200
fp v m2 t 10 915 290 1685
fp v m3 t -15 935 315 1665
fp u via2 t 50 3000 250 3200
fp u m2 t 10 2915 290 3685
fp u m3 t -15 2935 315 3665
fp w via2 o 4100 1000 4300 1200
fp w m2 o 4000 960 5300 1240
fp w m3 o 4000 935 5300 1265
base m4 s 0 0 300 5000
base m4 g -400 0 -100 5000
base m4 g 400 0 700 5000
shield s g
shield t g

== another net's native metal
via v m2 m3 a
fp v via2 a 0 0 200 200
fp v m2 a -85 -40 285 240
fp v m3 a -65 -65 265 265
base m2 b -1000 -40 1000 240
base m3 b -1000 -65 1000 265

# With via2 1 um apart, a cut drawn before 300 nm past the shapes' end, more
# than a cut's size but within its size and the space, keeps the cuts 1 um
# from it.
== a cut drawn before past the shapes
cut via2 space_nm 1000
via v m2 m3 a
fp v via2 a 0 0 200 200
fp w m2 a -3000 -40 3000 240
fp w m3 a -3000 -65 3000 265
base via2 b 3300 0 3500 200

# A matched device's first cut, as `_on_line` puts its cuts on its one
# cut's line: its figure below alone, which the figure of the conductor above
# doesn't stand for, and both.
== a matched figure below alone
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
around v via1 m1 60
around v via1 m2 -3

== a matched via
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
around v via1 m2 60

# A cut drawn before beyond the shapes grown by a size and the space, which
# the via's cuts leave out: it would break the symmetry of the shapes about
# the one cut, which cut_room keeps in the fill.
== a cut drawn before that would break a symmetry
via v m2 m3 a
fp v via2 a -100 -100 100 100
fp w m2 a -775 -370 775 370
fp w m3 a -810 -405 810 405
base via2 b -2405 1210 -2205 1410

# Two nets' shapes on the same rectangles, a short that contact_cuts doesn't
# judge: their vias share no shape, as a shape is its net's, so each fills
# the whole track, and their cuts clash.
== two vias of two nets on the same rectangles
via u m2 m3 a
via v m2 m3 b
fp u via2 a -600 0 -400 200
fp v via2 b 400 0 600 200
fp w m2 a -2000 -40 2000 240
fp w m3 a -2000 -65 2000 265
fp x m2 b -2000 -40 2000 240
fp x m3 b -2000 -65 2000 265

# The line halfway between u's and v's cuts, less half the space, off the
# grid, rounded away from the line to it: v's cuts from x = 0.1 um, which
# its track's end makes the slack of their array two grid steps.
== the halfway line off the grid at a track's end
via u m2 m3 a
via v m2 m3 a
fp u via2 a -605 0 -405 200
fp v via2 a 400 0 600 200
fp w m2 a -2000 -40 1995 240
fp w m3 a -2000 -65 1995 265

== a matched figure below 0
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
around v via1 m1 -60
around v via1 m2 -60

# A matched via's metal (8b): another net's m2 nearer than the space, which
# its furthest cuts leave; two nets' matched metal near each other, which
# both keep one cut; another net's m2 wider than 64 bits both ways, whose
# width the rules can't take; its net's m2 that a join closes up to, and
# one that it would join across less than m2's width, which keeps one cut.
== a matched via near another net's metal
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
base m2 b 3200 -60 3500 320
around v via1 m2 60

== two nets' matched vias near each other
pdk gf180mcuD
via v m1 m2 a
via u m1 m2 b
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -10 3000 270
fp u via1 b 1000 630 1260 890
fp u m1 b 0 570 3000 950
fp u m2 b 0 620 3000 900
around v via1 m2 60
around u via1 m2 60

== a matched via beside another net's metal wider than 64 bits
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
base m2 c -9223372036854775808 -9223372036854775808 0 0
around v via1 m2 60

== a matched via joined to its net's metal
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
base m2 a 3100 -60 3600 320
around v via1 m2 60

== a matched via that its net's metal would join narrowly
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
base m2 a 3100 200 3600 700
around v via1 m2 60

# The matched via's metal, more (8b's mutations): a track as wide as the
# cut and the figure each side but off its line; a figure past the layer's
# enclosure along the track; another net's routed metal near; two matched
# vias of one net near each other; its net's metal that covers the gap to
# another of its shapes already; and a wide matched metal beside wide metal
# of another net.
== a matched via on a track as wide as the figure asks, off its line
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -100 3000 280
around v via1 m2 60

== a matched via whose figure passes its enclosure along the track
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -200 3000 460
fp v m2 a 0 -200 3000 460
around v via1 m2 200

== a matched via near another net's routed metal
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
fp w m2 b 3200 -60 3500 320
around v via1 m2 60

== two matched vias of one net near each other
pdk gf180mcuD
via v m1 m2 a
via u m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -10 3000 270
fp u via1 a 1000 630 1260 890
fp u m1 a 0 570 3000 950
fp u m2 a 0 620 3000 900
around v via1 m2 60
around u via1 m2 60

== a matched via whose gap to its net's metal is covered
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
base m2 a 3100 -60 3600 320
base m2 a 2900 -60 3200 320
around v via1 m2 60

== a matched via beside another net's wide metal
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
base m2 b 3280 -15000 25000 15000
around v via1 m2 60

== a wide matched via beside another net's narrow metal
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 10000 10000 10260 10260
fp v m1 a 0 0 20260 20260
fp v m2 a 0 0 20260 20260
base m2 b 20530 0 20800 20260
around v via1 m2 60

== a wide matched via near its net's narrow metal
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 10000 10000 10260 10260
fp v m1 a 0 0 20260 20260
fp v m2 a 0 0 20260 20260
base m2 a 20530 0 20800 20260
around v via1 m2 60

# A matched via on a track along y as wide as the cut and the figure each
# side, off its line; and one near another net's metal at more than m2's
# space but less than the drawn space, which the drawing keeps.
== a matched via on a track along y as wide as the figure asks, off its line
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 900 -1000 1280 3000
fp v m2 a 900 -1000 1280 3000
around v via1 m2 60

== a matched via near another net's metal under the drawn space
pdk gf180mcuD
via v m1 m2 a
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
base m2 b 3285 -60 3500 320
around v via1 m2 60
drawn

# Two matched vias of a on tracks along y: v below b's m3 between g's
# shields, its matched metal, as long as its column of cuts, reaching under
# them until the shields' check shrinks it, twice, to 3 cuts; and u far from
# them, whose 7 the check needs none of.
== matched vias that the shields shrink beside one alone
pdk gf180mcuD
via v m1 m2 a
via u m1 m2 a
fp v via1 a -130 -130 130 130
fp v m1 a -250 -250 250 250
fp v m2 a -250 -250 250 250
fp trackv m2 a -140 -2000 140 2000
fp u via1 a -10130 -130 -9870 130
fp u m1 a -10250 -250 -9750 250
fp u m2 a -10250 -250 -9750 250
fp tracku m2 a -10140 -2000 -9860 2000
base m1 a -250 -2000 250 2000
base m1 a -10250 -2000 -9750 2000
base m3 g -1000 1000 150 4000
base m3 g 1030 1000 2020 4000
base m3 b 450 1000 730 4000
around v via1 m1 120
around v via1 m2 120
around u via1 m1 120
around u via1 m2 120
shield b g

# Mirror images that correspondences pair, a group of three, beside unlike
# metal: v, as "a matched via near another net's metal", whose track's end
# stands 200 nm from b's m2; u, its image about x = -0.5 um; and w, u's
# image about y = -0.5 um, both beside nothing.
== matched mirror images beside unlike metal
pdk gf180mcuD
via v m1 m2 a
via u m1 m2 c
via w m1 m2 d
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -60 3000 320
fp u via1 c -2260 0 -2000 260
fp u m1 c -4000 -60 -1000 320
fp u m2 c -4000 -60 -1000 320
fp w via1 d -2260 -1260 -2000 -1000
fp w m1 d -4000 -1320 -1000 -940
fp w m2 d -4000 -1320 -1000 -940
base m2 b 3200 -60 3500 320
around v via1 m2 60
around u via1 m2 60
around w via1 m2 60
pair across x v u
pair down y u w

# Mirror images of which one keeps its one cut: v, as in "two nets' matched
# vias near each other", whose metal and x's stand nearer than m2's space;
# and u, its image about x = -0.5 um, beside nothing.
== matched mirror images, one beside another net's matched via
pdk gf180mcuD
via v m1 m2 a
via x m1 m2 b
via u m1 m2 c
fp v via1 a 1000 0 1260 260
fp v m1 a 0 -60 3000 320
fp v m2 a 0 -10 3000 270
fp x via1 b 1000 630 1260 890
fp x m1 b 0 570 3000 950
fp x m2 b 0 620 3000 900
fp u via1 c -2260 0 -2000 260
fp u m1 c -4000 -60 -1000 320
fp u m2 c -4000 -10 -1000 270
around v via1 m2 60
around x via1 m2 60
around u via1 m2 60
pair across x v u

# Mirror images of which one, an access's landing, lands on no native metal
# and keeps its one cut: v, as "a landing on native metal of its net", and
# u, its image about x = -1.5 um, whose m2 is the routing's alone.
== mirror images, one a landing on no native metal
via v m2 m3 a
via u m2 m3 a
access v
access u
fp v via2 a 0 0 200 200
base m2 a -1000 -40 1000 240
fp w m3 a -1000 -65 1000 265
fp u via2 a -3200 0 -3000 200
fp y m2 a -4000 -40 -2000 240
fp y m3 a -4000 -65 -2000 265
pair across x v u

# A cascade of a group of three: v, whose one cut stands at the middle of
# the five that its 2.5 um track holds, its two furthest as far; u, whose one
# cut stands at an end of the four of its 2 um track; and w, u's image about
# x = -0.5 um. The IR pairs v with u, though their shapes differ: the fill
# reads the pairs, not the shapes.
== mirror images whose furthest cuts tie
pdk gf180mcuD
via v m1 m2 a
via u m1 m2 b
via w m1 m2 c
fp v via1 a 1120 0 1380 260
fp v m1 a 0 -60 2500 320
fp v m2 a 0 -60 2500 320
fp u via1 b 90 2000 350 2260
fp u m1 b 0 1940 2000 2320
fp u m2 b 0 1940 2000 2320
fp w via1 c -1350 2000 -1090 2260
fp w m1 c -3000 1940 -1000 2320
fp w m2 c -3000 1940 -1000 2320
around v via1 m2 60
around u via1 m2 60
around w via1 m2 60
pair link x v u
pair across x u w
"#;
