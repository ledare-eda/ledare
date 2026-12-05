// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the proof lacks of the spaces that objects declare (`declared`) is
//! what reading every object and every shape drawn before the routing
//! against every routing shape found, each pair asked in the same order,
//! and each pair that asks nothing is never read.

use std::cell::{Cell, RefCell};

use super::tests::request_testing;
use super::*;

/// What `declared` reads, each reading counted: an object's spaces on a
/// layer of the routing's (`spaces`), a pair of an object and a routing
/// shape (`objects`), an object made a shape on a layer (`held`), a pair
/// of a cell's shape and a routing shape that its row's bound holds apart
/// (`crossing`), a list made of the routing shapes that a bound holds a
/// layer of its cells' shapes from (`lists`), and a pair of a shape drawn
/// before and a routing shape of its GDS layer (`aliased`); of `facing`,
/// the rules' space asked between two layers (`spaces_between`); and the
/// words that say a shape of a pair that the proof holds apart
/// (`labels`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    pub spaces: usize,
    pub objects: usize,
    pub held: usize,
    pub crossing: usize,
    pub lists: usize,
    pub aliased: usize,
    pub spaces_between: usize,
    pub labels: usize,
}

thread_local! {
    static COUNTS: Cell<Counts> = Cell::new(Counts::default());
}

/// Counts one more reading, as `add` does.
pub(super) fn count(add: impl FnOnce(&mut Counts)) {
    COUNTS.with(|counts| {
        let mut c = counts.get();
        add(&mut c);
        counts.set(c);
    });
}

/// `Object::space_from` as it read its spaces for each shape: the
/// reference's.
fn space_from(o: &Object, layer: &str, net: &str) -> Option<i64> {
    if !o.net.is_empty()
        && o.net == net
        && let Some(&nm) = o.net_spaces.get(layer)
    {
        return Some(nm);
    }
    o.spaces.get(layer).copied()
}

/// [`declared`] as it read every object and every shape drawn before the
/// routing against every routing shape: the reference that it is held to.
#[allow(clippy::too_many_arguments)]
fn declared_reading_every_pair(
    tech: &Tech,
    footprints: &[Footprint],
    base: &[Footprint],
    owned: &[Option<String>],
    objects: &Ordered<String, Object>,
    object_joints: &Ordered<String, BTreeSet<String>>,
    at: At,
    one: One,
    apart: &mut Apart<'_>,
) -> Result<Vec<Lacked>, Failed> {
    let mut found = Vec::new();
    let lack = |found: &mut Vec<Lacked>, a: &Footprint, b: &Footprint, gap: i64| {
        found.extend(lacked(
            a,
            b,
            Lacking::Unseparated(Unseparated {
                first: a.owner.clone(),
                first_layer: a.layer.clone(),
                first_net: a.net.clone(),
                second: b.owner.clone(),
                second_layer: b.layer.clone(),
                second_net: b.net.clone(),
                by: By::None,
                gap,
                statement: String::new(),
                one_net: a.net == b.net,
            }),
        ));
    };
    for (name, o) in objects.iter() {
        if o.no_layers || o.spaces.iter().all(|(_, &nm)| nm <= 0) {
            continue;
        }
        for a in footprints {
            let Some(space) = space_from(o, &a.layer, &a.net) else {
                continue;
            };
            if space <= 0 || a.owner == *name {
                continue;
            }
            let mut b = placing::fixed(name, &Shape::new(&a.layer, o.rect, &o.net));
            if let Some(joints) = object_joints.get(name.as_str()) {
                b.joins = joints.clone();
            }
            if one(a, &b) {
                continue;
            }
            let r = at(a).map_err(Failed::Layout)?.rect;
            // Inside a bound, the cells' own shapes answer (`crosses`).
            if o.net.is_empty() && r.overlaps(&o.rect) {
                continue;
            }
            if !apart(a, &b, space, &r, &o.rect)? {
                lack(&mut found, a, &b, space);
            }
        }
    }
    // Each cell's shape of a row of cells, the shapes drawn before that its
    // row owns, against the routing's shapes at the seam's spaces between
    // their layers (`Object.crosses`); a routing metal that merges, as drawn,
    // with metal of its net and layer that overlaps the cell's shape, as a
    // landing's pad on a bottom plate's metal does under its top plate, is of
    // that metal, which encloses the shape, and keeps nothing from it.
    let drawn_base: Vec<Shape> = base
        .iter()
        .map(|b| at(b).map_err(Failed::Layout))
        .collect::<Result<_, Failed>>()?;
    let piece = pieces(&drawn_base);
    for (name, o) in objects.iter() {
        if o.crosses.is_empty() || o.row.is_empty() {
            continue;
        }
        for (j, b) in base.iter().enumerate() {
            if owned.get(j).and_then(|r| r.as_deref()) != Some(o.row.as_str()) {
                continue;
            }
            let s = drawn_base[j].rect;
            for a in footprints {
                let Some((_, _, nm)) = o
                    .crosses
                    .iter()
                    .find(|(l, other, _)| *l == b.layer && *other == a.layer)
                else {
                    continue;
                };
                if a.owner == *name || one(a, b) {
                    continue;
                }
                let r = at(a).map_err(Failed::Layout)?.rect;
                let encloses = tech.is_conductor(&a.layer)
                    && drawn_base.iter().enumerate().any(|(k, m)| {
                        m.layer == a.layer
                            && m.net == a.net
                            && m.rect.touches(&r)
                            && drawn_base
                                .iter()
                                .zip(&piece)
                                .any(|(n, p)| *p == piece[k] && n.rect.overlaps(&s))
                    });
                if encloses {
                    continue;
                }
                if !apart(a, b, *nm, &r, &s)? {
                    lack(&mut found, a, b, *nm);
                }
            }
        }
    }
    // The routing's metal and the shapes drawn before it, merged as drawn,
    // where the decks hold a stub of wide metal to the wide metal's space
    // (`spacing::wide_pieces`, `Layer.wide_stubs`), where the pair proof
    // takes each rectangle by its own width ([`check_separation`]) and holds
    // a shape wide both ways itself to its space. Held whole (gf180mcuD's
    // MT.2b), a narrow shape of a wide piece, as a short stub of a wide
    // plate, keeps the piece's wide space from each shape of its layer that
    // isn't of the piece, routed or drawn before, which the orders keep of
    // the routing's own pieces (`placing::PieceWidths`), proven as any
    // other. Held within a halo (sky130A's m1.3a, m2.3a, m3.3c, m4.5a), its
    // metal within the space of the wide shape keeps the space, which no
    // order keeps, as the orders read a footprint as one rectangle, which
    // the halo cuts: measured as drawn, as `finish` measures it
    // (`spacing::wide_stubs`).
    // Two shapes drawn before the routing are their cells' to keep apart,
    // but where the routing makes them a stub and other metal, which it
    // keeps as drawn too.
    let routed: Vec<Shape> = footprints
        .iter()
        .map(|f| at(f).map_err(Failed::Layout))
        .collect::<Result<_, Failed>>()?;
    let views: Vec<spacing::Shape> = routed
        .iter()
        .chain(&drawn_base)
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let wide = spacing::wide_pieces(tech, &views)?;
    if wide.iter().any(Option::is_some) {
        let all: Vec<&Footprint> = footprints.iter().chain(base).collect();
        let drawn_before = |i: usize, j: usize| i >= routed.len() && j >= routed.len();
        let mut kept: BTreeMap<(usize, usize), i64> = BTreeMap::new();
        for (i, p) in wide.iter().enumerate() {
            let Some(p) = p
                .as_ref()
                .filter(|p| !p.own && p.reading == WideStubs::Whole)
            else {
                continue;
            };
            for (j, other) in views.iter().enumerate() {
                if j == i
                    || other.layer != views[i].layer
                    || wide[j]
                        .as_ref()
                        .is_some_and(|q| q.piece == p.piece || q.own)
                    || drawn_before(i, j)
                {
                    continue;
                }
                let most = kept.entry((i.min(j), i.max(j))).or_insert(0);
                *most = (*most).max(p.space);
            }
        }
        for ((i, j), space) in kept {
            let (a, b) = (all[i], all[j]);
            if one(a, b) {
                continue;
            }
            if !apart(a, b, space, &views[i].rect, &views[j].rect)? {
                lack(&mut found, a, b, space);
            }
        }
        // Two shapes drawn before the routing that are a stub and other
        // metal only with it, as a routed plate makes a cell's narrow stub
        // of its net wide, are the routing's to keep: what they were before
        // it, as they stand, is their cells'.
        let n = routed.len();
        let before: BTreeSet<(usize, usize)> = spacing::wide_stubs(tech, &views[n..])?
            .into_iter()
            .map(|s| (s.stub + n, s.other + n))
            .collect();
        for stub in spacing::wide_stubs(tech, &views)? {
            let (i, j) = (stub.stub, stub.other);
            let made = drawn_before(i, j) && !before.contains(&(i, j));
            // Of two shapes drawn before the routing, `wide_stubs` found the
            // stub and the other in different pieces, which the decks space
            // whatever `one` takes of their owners, two shapes that no
            // object holds among them.
            if !made
                && (stub.reading != WideStubs::Halo
                    || drawn_before(i, j)
                    || wide[j].as_ref().is_some_and(|q| q.own)
                    || one(all[i], all[j]))
            {
                continue;
            }
            let (a, b) = if i < j {
                (all[i], all[j])
            } else {
                (all[j], all[i])
            };
            lack(&mut found, a, b, stub.space);
        }
    }
    for b in base {
        let Some(holder) = objects.get(b.owner.as_str()) else {
            continue;
        };
        for a in footprints {
            if a.layer == b.layer
                || !holder.layers.contains(&a.layer)
                || !same_gds(tech, &a.layer, &b.layer)
                || (a.net == b.net && one(a, b))
            {
                continue;
            }
            let gap = spacing::layer_space(tech, &a.layer, &a.layer)?
                .max(spacing::layer_space(tech, &b.layer, &b.layer)?);
            let (r, s) = (
                at(a).map_err(Failed::Layout)?.rect,
                at(b).map_err(Failed::Layout)?.rect,
            );
            if !apart(a, b, gap, &r, &s)? {
                lack(&mut found, a, b, gap);
            }
        }
    }
    Ok(found)
}

/// The rules of `pdk`, "sky130A" or "gf180mcuD".
fn tech(pdk: &str) -> Tech {
    Tech::new(request_testing::descriptor(pdk)).expect("the rules")
}

/// A deterministic stream of numbers, for the inputs that a test
/// generates.
struct Stream(u64);

impl Stream {
    /// The next number from 0 up to `n`, not `n`.
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % u64::try_from(n).unwrap()).unwrap()
    }

    /// One of `items`.
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// A footprint of `owner` fixed at `r`, joined to `joins`.
fn boxed(owner: &str, layer: &str, net: &str, r: Rect, joins: &[&str]) -> Footprint {
    let mut f = placing::fixed(owner, &Shape::new(layer, r, net));
    f.joins = joins.iter().map(|j| j.to_string()).collect();
    f
}

/// What `declared` is given.
#[derive(Clone, Default)]
struct Case {
    footprints: Vec<Footprint>,
    base: Vec<Footprint>,
    owned: Vec<Option<String>>,
    objects: Ordered<String, Object>,
    object_joints: Ordered<String, BTreeSet<String>>,
    /// The owners of the footprints that `at` can't place.
    unplaced: BTreeSet<String>,
    /// The call of `apart`, counted from 0, that fails, if any.
    failing: Option<usize>,
}

/// What a reading of `case` answered and asked: its answer, each footprint
/// in the order in which `at` was first asked of it, each pair that `one`
/// was asked of, and each that `apart` was asked of, with the gap.
#[derive(Debug, PartialEq)]
struct Read {
    answer: Result<Vec<Lacked>, Failed>,
    placed: Vec<String>,
    ones: Vec<(String, String, String)>,
    aparts: Vec<(String, String, i64, Rect, Rect)>,
    /// How many times `at` was asked.
    asked: usize,
}

/// Whether the proof takes `a` and `b` as one conductor, as a test says:
/// one pair in three, by their owners and layers, and where they share a
/// joint.
fn one_of(a: &Footprint, b: &Footprint) -> bool {
    let mut h: u64 = 1_469_598_103_934_665_603;
    for byte in [&a.owner, &b.owner, &a.layer, &b.layer]
        .iter()
        .flat_map(|s| s.bytes().chain([0]))
    {
        h = (h ^ u64::from(byte)).wrapping_mul(1_099_511_628_211);
    }
    h.is_multiple_of(3) || a.joins.iter().any(|j| b.joins.contains(j))
}

type Reading = fn(
    &Tech,
    &[Footprint],
    &[Footprint],
    &[Option<String>],
    &Ordered<String, Object>,
    &Ordered<String, BTreeSet<String>>,
    At,
    One,
    &mut Apart<'_>,
) -> Result<Vec<Lacked>, Failed>;

/// What `reading` answers and asks of `case` on `tech`.
fn read(reading: Reading, tech: &Tech, case: &Case) -> Read {
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into_iter().collect();
    let placed: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let asked = Cell::new(0);
    let at = |f: &Footprint| {
        asked.set(asked.get() + 1);
        let key = format!("{} {}", f.owner, f.layer);
        if !placed.borrow().contains(&key) {
            placed.borrow_mut().push(key);
        }
        if case.unplaced.contains(&f.owner) {
            return Err(format!("{} unplaced", f.owner));
        }
        f.shape(&coordinates)
    };
    let ones: RefCell<Vec<(String, String, String)>> = RefCell::new(Vec::new());
    let one = |a: &Footprint, b: &Footprint| {
        ones.borrow_mut()
            .push((a.owner.clone(), b.owner.clone(), b.layer.clone()));
        one_of(a, b)
    };
    let mut aparts = Vec::new();
    let mut apart = |a: &Footprint, b: &Footprint, gap: i64, r: &Rect, s: &Rect| {
        if case.failing == Some(aparts.len()) {
            return Err(Failed::Layout(format!("apart {}", aparts.len())));
        }
        aparts.push((a.owner.clone(), b.owner.clone(), gap, *r, *s));
        Ok(apart_drawn(r, s, gap))
    };
    let answer = reading(
        tech,
        &case.footprints,
        &case.base,
        &case.owned,
        &case.objects,
        &case.object_joints,
        &at,
        &one,
        &mut apart,
    );
    Read {
        answer,
        placed: placed.into_inner(),
        ones: ones.into_inner(),
        aparts,
        asked: asked.get(),
    }
}

/// `case` read by `declared` and by the reference, which must agree in
/// all but how many times `at` was asked; `declared`'s reading.
fn agree(tech: &Tech, case: &Case, what: &str) -> Read {
    let mut new = read(declared, tech, case);
    let old = read(declared_reading_every_pair, tech, case);
    assert!(new.asked <= old.asked, "{what}: at asked more");
    let asked = new.asked;
    new.asked = old.asked;
    assert_eq!(new, old, "{what}");
    new.asked = asked;
    new
}

/// A generated case on `tech`'s layers: footprints, objects of spaces by
/// layer and by net, rows of cells' bounds with the seam's spaces, and
/// shapes drawn before the routing, some on a layer of another's GDS
/// layer, each held by an object or by none.
fn generated(stream: &mut Stream, pdk: &str) -> Case {
    let layers: &[&str] = if pdk == "sky130A" {
        &[
            "m1", "m2", "m3", "via1", "via3", "capm_via", "poly", "resistor",
        ]
    } else {
        &["m1", "m2", "m3", "via1", "via2", "poly"]
    };
    let nets = ["a", "b", "c", ""];
    let rect = |stream: &mut Stream| -> Rect {
        let wide = match stream.below(8) {
            0 => 5_000,
            1 => 1,
            _ => 50 + i64::try_from(stream.below(800)).unwrap(),
        };
        let tall = 50 + i64::try_from(stream.below(800)).unwrap();
        let x0 = i64::try_from(stream.below(6_000)).unwrap() - 3_000;
        let y0 = i64::try_from(stream.below(6_000)).unwrap() - 3_000;
        Rect::new(x0, y0, x0 + wide, y0 + tall)
    };
    let mut case = Case::default();
    let n_objects = stream.below(14);
    for k in 0..n_objects {
        let name = format!("o{k}");
        let mut o = Object::of(rect(stream));
        o.net = stream.pick(&nets).to_string();
        o.no_layers = stream.below(10) == 0;
        for _ in 0..stream.below(4) {
            o.layers.push(stream.pick(layers).to_string());
        }
        for _ in 0..stream.below(4) {
            let nm = [-20, 0, 60, 150, 400, 1_000][stream.below(6)];
            o.spaces.insert(stream.pick(layers).to_string(), nm);
        }
        for _ in 0..stream.below(3) {
            let nm = [0, 30, 90, 500][stream.below(4)];
            o.net_spaces.insert(stream.pick(layers).to_string(), nm);
        }
        if stream.below(3) == 0 {
            o.row = ["r0", "r1"][stream.below(2)].to_string();
            for _ in 0..stream.below(6) {
                let nm = [0, 80, 200, 700][stream.below(4)];
                o.crosses.push((
                    stream.pick(layers).to_string(),
                    stream.pick(layers).to_string(),
                    nm,
                ));
            }
        }
        if stream.below(3) == 0 {
            case.object_joints.insert(
                name.clone(),
                ["j0", "j1"][..1 + stream.below(2)]
                    .iter()
                    .map(|j| j.to_string())
                    .collect(),
            );
        }
        case.objects.insert(name, o);
    }
    let joints = [&[][..], &["j0"][..], &["j1"][..]];
    for i in 0..stream.below(30) {
        // One in eight is an object's own.
        let owner = if n_objects > 0 && stream.below(8) == 0 {
            format!("o{}", stream.below(n_objects))
        } else {
            format!("f{i}")
        };
        let f = boxed(
            &owner,
            stream.pick(layers),
            stream.pick(&nets),
            rect(stream),
            joints[stream.below(3)],
        );
        case.footprints.push(f);
    }
    for i in 0..stream.below(30) {
        let owner = if n_objects > 0 && stream.below(6) > 0 {
            format!("o{}", stream.below(n_objects))
        } else {
            UNHELD.to_string()
        };
        let _ = i;
        case.base.push(boxed(
            &owner,
            stream.pick(layers),
            stream.pick(&nets),
            rect(stream),
            joints[stream.below(3)],
        ));
        case.owned
            .push([None, Some("r0"), Some("r1")][stream.below(3)].map(str::to_string));
    }
    // Now and then the owned rows end early, as `owned.get` reads them.
    if stream.below(6) == 0 {
        let keep = stream.below(case.owned.len() + 1);
        case.owned.truncate(keep);
    }
    case
}

#[test]
fn declared_lacks_what_reading_every_pair_lacked() {
    // Generated objects, rows of cells' bounds, shapes drawn before the
    // routing and routing shapes on both PDKs: each answer, each pair that
    // `one` and `apart` are asked of, in turn, and the shapes that `at` is
    // first asked of, in turn, are the reference's; and `at` is asked of
    // each routing shape no more than it was.
    let mut stream = Stream(17);
    let mut lacked = [0usize; 2];
    COUNTS.with(|c| c.set(Counts::default()));
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        for case_number in 0..400 {
            let case = generated(&mut stream, pdk);
            let found = agree(&tech, &case, &format!("{pdk} case {case_number}"));
            match found.answer {
                Ok(lacks) if !lacks.is_empty() => lacked[0] += 1,
                Ok(_) => {}
                Err(_) => lacked[1] += 1,
            }
        }
    }
    // The cases lack something, and read pairs of each kind.
    let counts = COUNTS.with(Cell::get);
    assert!(lacked[0] > 100 && lacked[1] == 0, "{lacked:?}");
    assert!(
        counts.held > 1_000 && counts.crossing > 1_000 && counts.aliased > 200,
        "{counts:?}"
    );
}

#[test]
fn a_failure_is_the_one_that_reading_every_pair_met_first() {
    // The same cases, with a routing shape that `at` can't place, or a
    // call of `apart` that fails: the same failure, after the same pairs.
    let mut stream = Stream(29);
    let mut failed = 0;
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        for case_number in 0..400 {
            let mut case = generated(&mut stream, pdk);
            if stream.below(2) == 0 && !case.footprints.is_empty() {
                let f = stream.below(case.footprints.len());
                case.unplaced.insert(case.footprints[f].owner.clone());
            } else {
                case.failing = Some(stream.below(12));
            }
            let found = agree(&tech, &case, &format!("{pdk} case {case_number}"));
            failed += usize::from(found.answer.is_err());
        }
    }
    assert!(failed > 200, "{failed}");
}

#[test]
fn an_objects_space_is_its_own_nets_where_it_gives_one() {
    // An object of net a on m1, 100 nm of its own, 30 from its own net, and
    // one of no net that gives 30 from a net of none: a shape of net a keeps
    // 30 from the first, one of b 100; a shape of no net keeps 100 from the
    // second, as `space_from` gives, never its net's.
    let tech = tech("sky130A");
    let mut case = Case::default();
    for (name, net) in [("na", "a"), ("none", "")] {
        let mut o = Object::of(Rect::new(0, 0, 100, 100));
        o.net = net.into();
        o.spaces.insert("m1".into(), 100);
        o.net_spaces.insert("m1".into(), 30);
        case.objects.insert(name.into(), o);
    }
    for (owner, net, x0) in [("fa", "a", 140), ("fb", "b", 140), ("f0", "", 150)] {
        case.footprints
            .push(boxed(owner, "m1", net, Rect::new(x0, 0, x0 + 50, 100), &[]));
    }
    let found = agree(&tech, &case, "spaces");
    let gaps: Vec<(String, String, i64)> = found
        .aparts
        .iter()
        .map(|(a, b, gap, _, _)| (a.clone(), b.clone(), *gap))
        .collect();
    let wanted = [
        ("fb", "na", 100),
        ("f0", "na", 100),
        ("fa", "none", 100),
        ("fb", "none", 100),
        ("f0", "none", 100),
    ];
    let ones: Vec<(String, String)> = found
        .ones
        .iter()
        .map(|(a, b, _)| (a.clone(), b.clone()))
        .collect();
    // Of fa and na, the proof took the two as one, or kept 30.
    assert!(ones.contains(&("fa".into(), "na".into())), "{ones:?}");
    for want in wanted {
        let want = (want.0.to_string(), want.1.to_string(), want.2);
        if !gaps.contains(&want) {
            // Only where the proof took the two as one.
            assert!(one_of(
                &case.footprints[["fa", "fb", "f0"]
                    .iter()
                    .position(|o| *o == want.0)
                    .unwrap()],
                &placing::fixed(&want.1, &Shape::new("m1", Rect::new(0, 0, 100, 100), ""))
            ));
        }
    }
}

#[test]
fn a_seams_space_is_the_first_that_its_bound_gives_the_two_layers() {
    // A row of cells' bound that gives m1 and m2 twice, 300 nm and then
    // 900, and m2 and m1 once: a cell's m1 shape keeps 300 nm from a
    // routing m2 shape, and from no routing m1 shape, as the first that the
    // bound lists.
    let tech = tech("sky130A");
    let mut case = Case::default();
    let mut bound = Object::of(Rect::new(-5_000, -5_000, 5_000, 5_000));
    bound.row = "r0".into();
    bound.crosses = vec![
        ("m1".into(), "m2".into(), 300),
        ("m2".into(), "m1".into(), 40),
        ("m1".into(), "m2".into(), 900),
    ];
    case.objects.insert("bound".into(), bound);
    case.base
        .push(boxed("bound", "m1", "a", Rect::new(0, 0, 100, 100), &[]));
    case.owned.push(Some("r0".into()));
    for (owner, layer) in [("w1", "m1"), ("w2", "m2"), ("w3", "m2")] {
        case.footprints
            .push(boxed(owner, layer, "b", Rect::new(200, 0, 300, 100), &[]));
    }
    let found = agree(&tech, &case, "seam");
    let gaps: Vec<(String, i64)> = found
        .aparts
        .iter()
        .map(|(a, _, gap, _, _)| (a.clone(), *gap))
        .collect();
    let mut wanted: Vec<(String, i64)> = Vec::new();
    for owner in ["w2", "w3"] {
        let f = case.footprints.iter().find(|f| f.owner == owner).unwrap();
        if !one_of(f, &case.base[0]) {
            wanted.push((owner.into(), 300));
        }
    }
    assert_eq!(gaps, wanted);
}

#[test]
fn a_cells_shape_keeps_its_gds_layers_space_where_its_holder_stands_for_the_routings() {
    // A top plate's cut, capm_via, on sky130A, held by an object that
    // stands for via3, of via3's GDS layer, and a poly shape held by one
    // that stands for resistor: a routing via3 keeps the larger of the two
    // layers' spaces from the cut, a routing resistor from the poly, but
    // not where the holder stands for neither, nor a routing via2.
    let tech = tech("sky130A");
    let mut case = Case::default();
    for (name, layers) in [
        ("plate", vec!["via3", "m3"]),
        ("gate", vec!["resistor"]),
        ("other", vec!["m4"]),
    ] {
        let mut o = Object::of(Rect::new(-1_000, -1_000, 1_000, 1_000));
        o.layers = layers.into_iter().map(String::from).collect();
        case.objects.insert(name.into(), o);
    }
    for (owner, layer) in [
        ("plate", "capm_via"),
        ("gate", "poly"),
        ("other", "capm_via"),
    ] {
        case.base
            .push(boxed(owner, layer, "a", Rect::new(0, 0, 100, 100), &[]));
        case.owned.push(None);
    }
    for (owner, layer) in [
        ("v", "via3"),
        ("r", "resistor"),
        ("v2", "via2"),
        ("m", "m3"),
    ] {
        case.footprints
            .push(boxed(owner, layer, "b", Rect::new(150, 0, 250, 100), &[]));
    }
    let found = agree(&tech, &case, "gds");
    let pairs: Vec<(String, String)> = found
        .aparts
        .iter()
        .map(|(a, b, _, _, _)| (a.clone(), b.clone()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("v".to_string(), "plate".to_string()),
            ("r".into(), "gate".into())
        ]
    );
}

#[test]
fn declared_reads_only_the_pairs_that_ask() {
    // 200 objects that keep 150 nm on m1, of a routing of 100 m1 shapes
    // among 2,000; a row of cells' bound, of 400 cells' shapes, 100 of them
    // on m1, which keeps m1 300 nm from the routing's m2, 50 shapes; and
    // 20 cuts of a top plate held by an object that stands for via3, of
    // the routing's 25 via3 shapes; and an object of the routing's net
    // that keeps 150 nm on via3 from other nets and 0 from its own. Each
    // object's spaces are read for each of the routing's 4 layers; each of
    // the 200 reads the 100 m1 shapes, each made a shape once, and the last
    // reads the 25 via3s and is made none, as each asks it nothing; the
    // bound makes its list for each of its cells' 2 layers once, and the
    // m1 cells' shapes read the 50 m2 shapes, the others none; and the cuts
    // the 25 via3s. Reading every pair read 402,000, 800,000 and 840,000 of
    // them. `at` is asked of each of the 2,000 routing shapes once, the
    // first time that a pair asks or else for the wide metal, and of each
    // of the 420 shapes drawn before once.
    let tech = tech("sky130A");
    let mut case = Case::default();
    let far = |i: usize, y: i64| {
        let x = i64::try_from(i).unwrap() * 1_000;
        Rect::new(x, y, x + 100, y + 100)
    };
    for k in 0..200 {
        let mut o = Object::of(Rect::new(0, -100_000, 100, -99_900));
        o.net = "o".into();
        o.spaces.insert("m1".into(), 150);
        o.layers.push("m1".into());
        case.objects.insert(format!("o{k}"), o);
    }
    let mut bound = Object::of(Rect::new(0, -200_000, 100, -199_900));
    bound.row = "r0".into();
    bound.crosses = vec![("m1".into(), "m2".into(), 300)];
    case.objects.insert("bound".into(), bound);
    let mut plate = Object::of(Rect::new(0, -300_000, 100, -299_900));
    plate.layers.push("via3".into());
    case.objects.insert("plate".into(), plate);
    let mut quiet = Object::of(Rect::new(0, -400_000, 100, -399_900));
    quiet.net = "w".into();
    quiet.spaces.insert("via3".into(), 150);
    quiet.net_spaces.insert("via3".into(), 0);
    case.objects.insert("quiet".into(), quiet);
    for i in 0..400 {
        let layer = if i % 4 == 0 { "m1" } else { "m3" };
        case.base
            .push(boxed("bound", layer, "c", far(i, 500_000), &[]));
        case.owned.push(Some("r0".into()));
    }
    for i in 0..20 {
        case.base
            .push(boxed("plate", "capm_via", "c", far(i, 600_000), &[]));
        case.owned.push(None);
    }
    for i in 0..2_000 {
        let layer = match i % 40 {
            0 | 20 => "m1",
            1 => "m2",
            2 if i % 80 == 2 => "via3",
            _ => "m4",
        };
        case.footprints
            .push(boxed(&format!("f{i}"), layer, "w", far(i, 0), &[]));
    }
    let on = |layer: &str| case.footprints.iter().filter(|f| f.layer == layer).count();
    assert_eq!((on("m1"), on("m2"), on("via3")), (100, 50, 25));
    COUNTS.with(|c| c.set(Counts::default()));
    let found = read(declared, &tech, &case);
    let counts = COUNTS.with(Cell::get);
    assert_eq!(
        counts,
        Counts {
            spaces: 201 * 4,
            objects: 200 * 100 + 25,
            held: 200,
            crossing: 100 * 50,
            lists: 2,
            aliased: 20 * 25,
            spaces_between: 0,
            labels: 0,
        }
    );
    assert!(found.answer.is_ok());
    assert_eq!(found.asked, 2_000 + 420);
}

/// [`facing`] as it asked the rules' space of each shape of the second:
/// the reference that it is held to.
fn facing_of_each_shape(
    tech: &Tech,
    first: &[Footprint],
    second: Option<&[Footprint]>,
) -> Result<Vec<(usize, usize)>, tech::Error> {
    let others = second.unwrap_or(first);
    let mut layers: BTreeSet<&str> = BTreeSet::new();
    layers.extend(first.iter().map(|f| f.layer.as_str()));
    layers.extend(others.iter().map(|f| f.layer.as_str()));
    let mut facing: HashMap<&str, Vec<usize>> = HashMap::new();
    for layer in layers {
        let mut found = Vec::new();
        for (i, f) in others.iter().enumerate() {
            if f.layer == layer || spacing::shapes_space(tech, layer, &f.layer)? != 0 {
                found.push(i);
            }
        }
        facing.insert(layer, found);
    }
    let mut pairs = Vec::new();
    for (i, a) in first.iter().enumerate() {
        let found = &facing[a.layer.as_str()];
        let start = if second.is_none() {
            found.partition_point(|&j| j <= i)
        } else {
            0
        };
        pairs.extend(found[start..].iter().map(|&j| (i, j)));
    }
    Ok(pairs)
}

#[test]
fn facing_pairs_the_shapes_that_asking_each_shape_paired() {
    // Generated shapes on both PDKs, of their metals, cuts, a top plate
    // and its cut, the layers of one GDS layer, and now and then a layer
    // that the rules lack, alone and against a second set: the pairs are
    // the reference's. The rules refuse only the space of a layer that
    // they lack from itself, which neither asks.
    let mut stream = Stream(41);
    let mut paired = 0;
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        let layers: &[&str] = if pdk == "sky130A" {
            &[
                "m1", "m2", "m3", "m4", "via3", "capm", "capm_via", "poly", "li", "mcon",
            ]
        } else {
            &[
                "m1", "m2", "m3", "m4", "via3", "via4", "capm", "poly", "contact",
            ]
        };
        for case_number in 0..300 {
            let shapes = |n: usize, stream: &mut Stream| -> Vec<Footprint> {
                (0..n)
                    .map(|i| {
                        let layer = if stream.below(40) == 0 {
                            "nothing"
                        } else {
                            stream.pick(layers)
                        };
                        boxed(&format!("s{i}"), layer, "a", Rect::new(0, 0, 10, 10), &[])
                    })
                    .collect()
            };
            let first = shapes(stream.below(12), &mut stream);
            let second = shapes(stream.below(30), &mut stream);
            for given in [None, Some(&second[..])] {
                let found = facing(&tech, &first, given);
                assert_eq!(
                    found,
                    facing_of_each_shape(&tech, &first, given),
                    "{pdk} case {case_number}"
                );
                paired += found.map_or(0, |pairs| pairs.len());
            }
        }
    }
    assert!(paired > 5_000, "{paired}");
}

#[test]
fn facing_asks_the_rules_once_of_each_two_layers() {
    // 3 routing shapes, on m1, m2 and via1, against 3,000 drawn before
    // them, on m1, m2, m3, via1 and capm_via: the rules' space is asked of
    // each of the 5 layers of the pairs against each other of the 5 of the
    // shapes drawn before, 20 times, where it was asked 12,000 times, for
    // each of the 2,400 shapes of another layer than each.
    let tech = tech("sky130A");
    let layers = ["m1", "m2", "m3", "via1", "capm_via"];
    let first: Vec<Footprint> = layers[..2]
        .iter()
        .chain(&["via1"])
        .map(|&layer| boxed(layer, layer, "a", Rect::new(0, 0, 10, 10), &[]))
        .collect();
    let second: Vec<Footprint> = (0..3_000)
        .map(|i| {
            boxed(
                &format!("b{i}"),
                layers[i % 5],
                "b",
                Rect::new(0, 0, 10, 10),
                &[],
            )
        })
        .collect();
    COUNTS.with(|c| c.set(Counts::default()));
    let found = facing(&tech, &first, Some(&second));
    assert_eq!(COUNTS.with(Cell::get).spaces_between, 20);
    assert_eq!(found, facing_of_each_shape(&tech, &first, Some(&second)));
}

#[test]
fn a_pairs_words_are_made_only_where_a_width_is_refused() {
    // Two nets' shapes on sky130A's m2, 140 nm apart, and two of one net
    // with a gap that no fill closes: the proof says nothing of them that
    // it makes words for; of a shape 2^63 nm wide, it says the one that
    // the rules can't take.
    let tech = tech("sky130A");
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into_iter().collect();
    let at = |f: &Footprint| f.shape(&coordinates);
    let a = boxed("a", "m2", "x", Rect::new(0, 0, 500, 500), &[]);
    let b = boxed("b", "m2", "y", Rect::new(640, 0, 900, 500), &[]);
    let c = boxed("c", "m2", "x", Rect::new(560, 0, 900, 500), &[]);
    let both = [a.clone(), c.clone()];
    let metal = Metal::new(&both, &[], &at);
    let mut constraints = Constraints::new(tech.grid(), &[], metric::Native);
    COUNTS.with(|counts| counts.set(Counts::default()));
    let found = check_separation(&tech, &mut constraints, &a, &b, &at, &Separation::default());
    assert!(found.is_ok_and(|lacks| lacks.is_empty()));
    let found = unfilled(&tech, &a, &c, &at, &metal);
    assert!(found.is_ok_and(|lacks| !lacks.is_empty()));
    assert_eq!(COUNTS.with(Cell::get).labels, 0);
    let big = boxed("big", "m2", "x", Rect::new(i64::MIN, i64::MIN, 0, 0), &[]);
    let near = boxed("near", "m2", "y", Rect::new(200, 0, 700, 500), &[]);
    let found = check_separation(
        &tech,
        &mut constraints,
        &big,
        &near,
        &at,
        &Separation::default(),
    );
    assert!(matches!(found, Err(Failed::Layout(_))));
    assert_eq!(COUNTS.with(Cell::get).labels, 1);
}

#[test]
fn a_refused_width_names_its_shape_first_or_second() {
    // A shape 2^63 nm wide on sky130A's m2, a nm past the 64 bits in which
    // the rules take a width, beside another net's and its own net's, as
    // the first of the pair and as the second: the refusal names the wide
    // one, with its place among the two.
    let tech = tech("sky130A");
    let coordinates: placing::Coordinates = [("$zero".to_string(), 0)].into_iter().collect();
    let at = |f: &Footprint| f.shape(&coordinates);
    let big = boxed("big", "m2", "x", Rect::new(i64::MIN, i64::MIN, 0, 0), &[]);
    let near = boxed("near", "m2", "y", Rect::new(200, 0, 700, 500), &[]);
    let own = boxed("own", "m2", "x", Rect::new(200, 0, 700, 500), &[]);
    let width = i128::from(i64::MAX) + 1;
    let said = |first: &str, second: &str, f: &Footprint| {
        Err(Failed::Layout(format!(
            "the proof of {first} and {second}: {}'s m2 {}: {width} nm wide, past the 64 \
             bits in which the rules take a width",
            f.owner,
            at(f).expect("a shape").rect
        )))
    };
    let mut constraints = Constraints::new(tech.grid(), &[], metric::Native);
    for (a, b) in [(&big, &near), (&near, &big)] {
        let found = check_separation(&tech, &mut constraints, a, b, &at, &Separation::default());
        assert_eq!(
            found,
            said(&a.owner, &b.owner, &big),
            "{} {}",
            a.owner,
            b.owner
        );
    }
    for (a, b) in [(&big, &own), (&own, &big)] {
        let both = [a.clone(), b.clone()];
        let metal = Metal::new(&both, &[], &at);
        let found = unfilled(&tech, a, b, &at, &metal);
        assert_eq!(
            found,
            said(&a.owner, &b.owner, &big),
            "{} {}",
            a.owner,
            b.owner
        );
    }
}
