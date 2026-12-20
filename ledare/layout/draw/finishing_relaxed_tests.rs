// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The making of a room's capacitors' bottom plates (`capacitor_bases`) and
//! its metal near the MIM plates (`plate_metal`), each held to a copy of the
//! reading of every shape that `room_of` made them by before.

use pdk_rust_proto::ledare::CapacitorLayout;
use relaxed_room::Plate;

use super::*;

/// `room_of`'s `capacitor_spacing` before its index, word for word: every
/// shape of each capacitor's bottom layer read against every top plate, and
/// each key found among those before it by reading them all.
fn old_capacitor_bases(
    capacitors: &[CapacitorLayout],
    shapes: &[Flat],
) -> Vec<((String, Rect), i64)> {
    let mut bases: Vec<((String, Rect), i64)> = Vec::new();
    for capacitor in capacitors {
        let plates: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == capacitor.plate)
            .map(|s| s.rect)
            .collect();
        for s in shapes {
            if s.layer == capacitor.bottom && plates.iter().any(|p| s.rect.overlaps(p)) {
                let key = (s.layer.clone(), s.rect);
                match bases.iter_mut().find(|(k, _)| *k == key) {
                    Some(held) => held.1 = held.1.max(capacitor.space_nm),
                    None => bases.push((key, capacitor.space_nm)),
                }
            }
        }
    }
    bases
}

/// `room_of`'s `grown_plates` before its index, word for word, with its
/// two refusals as `Ungrown`, which `room_of` words as it did: every shape
/// read against every grown reach, by its layer's name.
fn old_plate_metal(plates: &[Plate], shapes: &[Flat]) -> Result<Vec<Kept>, Ungrown> {
    let mut reaches: Vec<(String, Rect)> = Vec::new();
    for plate in plates {
        let mut seen: Vec<Rect> = Vec::new();
        for (_, reach) in &plate.parts {
            if seen.contains(reach) {
                continue;
            }
            seen.push(*reach);
            let grown = reach
                .checked_grown(plate.space, plate.space)
                .ok_or(Ungrown::Past64Bits)?
                .map_err(Ungrown::Empty)?;
            reaches.push((plate.layer.clone(), grown));
        }
    }
    let plate_metal: Vec<Kept> = shapes
        .iter()
        .filter(|s| {
            reaches
                .iter()
                .any(|(l, r)| s.layer == *l && s.rect.overlaps(r))
        })
        .map(kept)
        .collect();
    Ok(plate_metal)
}

fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// A shape of `layer` at `rect`, of `net`.
fn flat(layer: &str, rect: Rect, net: &str) -> Flat {
    Flat {
        layer: layer.to_string(),
        rect,
        net: net.to_string(),
        source: 0,
        relaxed_strip: false,
        scope: String::new(),
    }
}

/// A capacitor of top plates on `plate` over bottom plates on `bottom`,
/// whose bottom plates keep `space_nm`.
fn capacitor(plate: &str, bottom: &str, space_nm: i64) -> CapacitorLayout {
    CapacitorLayout {
        plate: plate.to_string(),
        bottom: bottom.to_string(),
        space_nm,
        ..Default::default()
    }
}

/// A plate of `layer` keeping `space`, of `parts`, each a part and its
/// reach.
fn plate(layer: &str, space: i64, parts: &[(Rect, Rect)]) -> Plate {
    Plate {
        layer: layer.to_string(),
        space,
        parts: parts.to_vec(),
    }
}

/// The readings that `counter` counted while `read` ran, with its answer.
fn counted<T>(
    counter: &'static std::thread::LocalKey<std::cell::Cell<usize>>,
    read: impl FnOnce() -> T,
) -> (T, usize) {
    let before = counter.with(std::cell::Cell::get);
    let found = read();
    (found, counter.with(std::cell::Cell::get) - before)
}

/// A deterministic stream of numbers, for the shapes, capacitors and plates
/// that a test generates.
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

    /// One of `items`.
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[usize::try_from(self.below(i64::try_from(items.len()).unwrap())).unwrap()]
    }

    /// A rectangle within `span` of sides up to `most`, some of them of no
    /// width or height and some running backwards.
    fn rect(&mut self, span: i64, most: i64) -> Rect {
        let side = |stream: &mut Stream| match stream.below(10) {
            0 => 0,
            1 => -1 - stream.below(300),
            _ => 1 + stream.below(most),
        };
        let (w, h) = (side(self), side(self));
        let (x0, y0) = (self.below(span), self.below(span));
        r(x0, y0, x0 + w, y0 + h)
    }

    /// `count` shapes on `layers`, some of them again, of a rectangle
    /// another has or of one of another layer's, and some of them relaxed
    /// strips.
    fn shapes(&mut self, count: i64, layers: &[&str], span: i64, most: i64) -> Vec<Flat> {
        let mut shapes: Vec<Flat> = Vec::new();
        for _ in 0..count {
            let layer = self.pick(layers);
            let net = self.pick(&["a", "b"]);
            let shape = match (self.below(6), shapes.len()) {
                (0, n) if n > 0 => {
                    let again =
                        &shapes[usize::try_from(self.below(i64::try_from(n).unwrap())).unwrap()];
                    flat(&again.layer.clone(), again.rect, net)
                }
                (1, n) if n > 0 => {
                    let again =
                        &shapes[usize::try_from(self.below(i64::try_from(n).unwrap())).unwrap()];
                    flat(layer, again.rect, net)
                }
                _ => flat(layer, self.rect(span, most), net),
            };
            let shape = Flat {
                relaxed_strip: self.below(4) == 0,
                ..shape
            };
            shapes.push(shape);
        }
        shapes
    }
}

#[test]
fn capacitor_bases_are_the_reading_of_every_shape() {
    let layers = ["capm", "capm2", "m4", "m3", "m5"];
    let mut stream = Stream(171);
    let mut found = 0;
    for _ in 0..300 {
        let mut capacitors: Vec<CapacitorLayout> = Vec::new();
        for _ in 0..stream.below(4) {
            let plate = stream.pick(&["capm", "capm2", "m5"]);
            let bottom = stream.pick(&["m4", "m3", "capm"]);
            let space = stream.pick(&[0, 600, 1200, 2000, -100]);
            capacitors.push(capacitor(plate, bottom, space));
        }
        let count = 1 + stream.below(60);
        let shapes = stream.shapes(count, &layers, 20_000, 6000);
        let old = old_capacitor_bases(&capacitors, &shapes);
        found += old.len();
        assert_eq!(
            capacitor_bases(&capacitors, &shapes),
            old,
            "{capacitors:?} {shapes:?}"
        );
    }
    assert!(found > 500, "{found}");
}

#[test]
fn capacitor_bases_at_the_edges() {
    let mim = capacitor("capm", "m4", 1200);
    let wider = capacitor("capm2", "m4", 2000);
    let narrower = capacitor("capm2", "m4", 600);
    let lower = capacitor("capm", "m3", 600);
    let top = flat("capm", r(1000, 1000, 2000, 2000), "t");
    let other = flat("capm2", r(1500, 1500, 3000, 3000), "t");
    let cases: Vec<(Vec<CapacitorLayout>, Vec<Flat>)> = vec![
        // A bottom plate under the top plates of two capacitors of
        // different spaces keeps the wider: the later's (mim, then wider),
        // the earlier's (wider, then mim), and the earlier's again where
        // the later's is narrower (mim, then narrower).
        (
            vec![mim.clone(), wider.clone()],
            vec![
                top.clone(),
                other.clone(),
                flat("m4", r(1200, 1200, 2800, 2800), "b"),
            ],
        ),
        (
            vec![wider.clone(), mim.clone()],
            vec![
                top.clone(),
                other.clone(),
                flat("m4", r(1200, 1200, 2800, 2800), "b"),
            ],
        ),
        (
            vec![mim.clone(), narrower.clone()],
            vec![
                top.clone(),
                other.clone(),
                flat("m4", r(1200, 1200, 2800, 2800), "b"),
            ],
        ),
        // One of two bottoms under the second capacitor's only, in the
        // order first found.
        (
            vec![mim.clone(), wider.clone()],
            vec![
                other.clone(),
                flat("m4", r(2500, 2500, 2900, 2900), "b"),
                top.clone(),
                flat("m4", r(1100, 1100, 1900, 1900), "b"),
            ],
        ),
        // The same rectangle on two bottom layers, kept apart, and a shape
        // drawn twice, kept once.
        (
            vec![mim.clone(), lower.clone()],
            vec![
                top.clone(),
                flat("m3", r(1200, 1200, 1800, 1800), "b"),
                flat("m4", r(1200, 1200, 1800, 1800), "b"),
                flat("m4", r(1200, 1200, 1800, 1800), "c"),
            ],
        ),
        // Bottoms at a top plate's edges and a nm past them, of no width,
        // and running backwards across it or within it.
        (
            vec![mim.clone()],
            vec![
                top.clone(),
                flat("m4", r(0, 1000, 1000, 2000), "b"),
                flat("m4", r(0, 1000, 1001, 2000), "b"),
                flat("m4", r(2000, 1000, 3000, 2000), "b"),
                flat("m4", r(1999, 1000, 3000, 2000), "b"),
                flat("m4", r(1000, 0, 2000, 1000), "b"),
                flat("m4", r(1000, 1999, 2000, 3000), "b"),
                flat("m4", r(1500, 1000, 1500, 2000), "b"),
                flat("m4", r(1500, 1500, 1500, 1500), "b"),
                flat("m4", r(2500, 2500, 500, 500), "b"),
                flat("m4", r(1800, 1800, 1200, 1200), "b"),
                flat("m4", r(1800, 900, 1200, 2100), "b"),
            ],
        ),
        // Top plates of no width and running backwards.
        (
            vec![mim.clone()],
            vec![
                flat("capm", r(1500, 1000, 1500, 2000), "t"),
                flat("capm", r(2500, 2500, 500, 500), "t"),
                flat("m4", r(1000, 1000, 2000, 2000), "b"),
                flat("m4", r(0, 0, 3000, 3000), "b"),
            ],
        ),
        // The whole of 64 bits.
        (
            vec![mim.clone(), wider.clone()],
            vec![
                flat("capm", r(i64::MIN, i64::MIN, i64::MAX, i64::MAX), "t"),
                flat("capm2", r(i64::MAX - 1, 0, i64::MAX, 1), "t"),
                flat("m4", r(i64::MIN, 0, i64::MIN + 1, 1), "b"),
                flat("m4", r(i64::MAX - 1, 0, i64::MAX, 1), "b"),
                flat("m4", r(i64::MAX, 0, i64::MIN, 1), "b"),
            ],
        ),
        // No capacitor, and a capacitor of no shapes.
        (
            vec![],
            vec![top.clone(), flat("m4", r(1200, 1200, 1800, 1800), "b")],
        ),
        (vec![mim.clone()], vec![]),
    ];
    for (capacitors, shapes) in &cases {
        assert_eq!(
            capacitor_bases(capacitors, shapes),
            old_capacitor_bases(capacitors, shapes),
            "{capacitors:?} {shapes:?}"
        );
    }
    let first = capacitor_bases(&cases[0].0, &cases[0].1);
    assert_eq!(
        first,
        vec![(("m4".to_string(), r(1200, 1200, 2800, 2800)), 2000)]
    );
    let narrowed = capacitor_bases(&cases[2].0, &cases[2].1);
    assert_eq!(
        narrowed,
        vec![(("m4".to_string(), r(1200, 1200, 2800, 2800)), 1200)]
    );
    assert_eq!(capacitor_bases(&cases[4].0, &cases[4].1).len(), 2);
    assert_eq!(capacitor_bases(&cases[5].0, &cases[5].1).len(), 7);
}

#[test]
fn plate_metal_is_the_reading_of_every_shape() {
    let layers = ["m4", "m3", "m5", "capm"];
    let mut stream = Stream(182);
    let (mut kept_some, mut refused, mut none) = (0, 0, 0);
    for _ in 0..400 {
        let mut plates: Vec<Plate> = Vec::new();
        for _ in 0..stream.below(5) {
            let layer = stream.pick(&["m4", "m4", "m3"]);
            let space = stream.pick(&[1200, 600, 0, -40, -1200]);
            let mut reaches: Vec<Rect> = Vec::new();
            let mut parts: Vec<(Rect, Rect)> = Vec::new();
            for _ in 0..1 + stream.below(4) {
                let reach = match (stream.below(3), reaches.len()) {
                    (0, n) if n > 0 => {
                        reaches[usize::try_from(stream.below(i64::try_from(n).unwrap())).unwrap()]
                    }
                    _ => stream.rect(20_000, 6000),
                };
                reaches.push(reach);
                parts.push((stream.rect(20_000, 3000), reach));
            }
            plates.push(plate(layer, space, &parts));
        }
        let count = stream.below(80);
        let shapes = stream.shapes(count, &layers, 22_000, 4000);
        let old = old_plate_metal(&plates, &shapes);
        match &old {
            Ok(metal) if metal.is_empty() => none += 1,
            Ok(_) => kept_some += 1,
            Err(_) => refused += 1,
        }
        assert_eq!(plate_metal(&plates, &shapes), old, "{plates:?} {shapes:?}");
    }
    assert!(
        kept_some >= 40 && refused >= 40 && none >= 20,
        "{kept_some} {refused} {none}"
    );
}

#[test]
fn plate_metal_at_the_edges() {
    let reach = r(1000, 1000, 2000, 2000);
    let part = r(1200, 1200, 1800, 1800);
    let m4 = |x0: i64, y0: i64, x1: i64, y1: i64| flat("m4", r(x0, y0, x1, y1), "a");
    let cases: Vec<(Vec<Plate>, Vec<Flat>)> = vec![
        // Shapes at the reach grown by 600 and a nm within it, each side,
        // of no width, running backwards across it, and of other layers.
        (
            vec![plate("m4", 600, &[(part, reach)])],
            vec![
                m4(0, 1000, 400, 2000),
                m4(0, 1000, 401, 2000),
                m4(2600, 1000, 3000, 2000),
                m4(2599, 1000, 3000, 2000),
                m4(1000, 0, 2000, 400),
                m4(1000, 2599, 2000, 3000),
                m4(1500, 1000, 1500, 2000),
                m4(3000, 3000, 0, 0),
                m4(1800, 1800, 1200, 1200),
                flat("m3", part, "a"),
                flat("capm", part, "a"),
            ],
        ),
        // A shape over two reaches, of two plates, kept once; a reach
        // twice in a plate; and a plate of m3 beside them.
        (
            vec![
                plate("m4", 600, &[(part, reach), (part, reach)]),
                plate("m4", 1200, &[(part, r(2500, 1000, 3500, 2000))]),
                plate("m3", 0, &[(part, reach)]),
            ],
            vec![
                m4(1900, 1500, 2700, 1600),
                flat("m3", r(1999, 1500, 2700, 1600), "a"),
                flat("m3", r(2000, 1500, 2700, 1600), "a"),
                m4(1900, 1500, 2700, 1600),
            ],
        ),
        // A space below 0 that leaves the reach, and one that empties it.
        (
            vec![plate("m4", -400, &[(part, reach)])],
            vec![m4(1300, 1300, 1400, 1400), m4(1300, 1300, 1401, 1401)],
        ),
        (
            vec![plate("m4", -500, &[(part, reach)])],
            vec![m4(1300, 1300, 1400, 1400)],
        ),
        // A reach that grows empty refuses, with or without its layer's
        // metal, after a plate that grows, and before one past 64 bits.
        (
            vec![
                plate("m4", 600, &[(part, reach)]),
                plate("m3", -600, &[(part, reach)]),
                plate("m4", 600, &[(part, r(i64::MAX - 10, 0, i64::MAX, 10))]),
            ],
            vec![m4(1300, 1300, 1400, 1400)],
        ),
        (
            vec![
                plate("m4", 600, &[(part, reach)]),
                plate("m4", 600, &[(part, r(i64::MAX - 10, 0, i64::MAX, 10))]),
                plate("m3", -600, &[(part, reach)]),
            ],
            vec![],
        ),
        // A plate's second reach refuses, its first not.
        (
            vec![plate(
                "m4",
                -500,
                &[(part, r(0, 0, 5000, 5000)), (part, reach)],
            )],
            vec![m4(1300, 1300, 1400, 1400)],
        ),
        // The whole of 64 bits, grown by nothing, and its ends.
        (
            vec![plate(
                "m4",
                0,
                &[(part, r(i64::MIN, i64::MIN, i64::MAX, i64::MAX))],
            )],
            vec![
                m4(i64::MIN, 0, i64::MIN + 1, 1),
                m4(i64::MAX - 1, 0, i64::MAX, 1),
                m4(i64::MAX, 0, i64::MIN, 1),
            ],
        ),
        (
            vec![plate("m4", 1, &[(part, r(i64::MIN, 0, 0, 1))])],
            vec![m4(0, 0, 1, 1)],
        ),
        // No plate.
        (vec![], vec![m4(1300, 1300, 1400, 1400)]),
    ];
    for (plates, shapes) in &cases {
        assert_eq!(
            plate_metal(plates, shapes),
            old_plate_metal(plates, shapes),
            "{plates:?} {shapes:?}"
        );
    }
    let at = |k: usize| plate_metal(&cases[k].0, &cases[k].1);
    let rects = |k: usize| {
        at(k)
            .unwrap()
            .into_iter()
            .map(|s| s.rect)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rects(0),
        [
            r(0, 1000, 401, 2000),
            r(2599, 1000, 3000, 2000),
            r(1000, 2599, 2000, 3000),
            r(1500, 1000, 1500, 2000),
            r(1800, 1800, 1200, 1200),
        ]
    );
    assert_eq!(at(1).unwrap().len(), 3);
    assert_eq!(rects(2), [r(1300, 1300, 1401, 1401)]);
    assert_eq!(
        at(3),
        Err(Ungrown::Empty(geometry::Empty(r(1500, 1500, 1500, 1500))))
    );
    assert_eq!(
        at(4),
        Err(Ungrown::Empty(geometry::Empty(r(1600, 1600, 1400, 1400))))
    );
    assert_eq!(at(5), Err(Ungrown::Past64Bits));
    assert_eq!(
        at(6),
        Err(Ungrown::Empty(geometry::Empty(r(1500, 1500, 1500, 1500))))
    );
    assert_eq!(at(7).unwrap().len(), 2);
    assert_eq!(at(8), Err(Ungrown::Past64Bits));
}

#[test]
fn a_bottom_plate_reads_the_top_plates_across_it() {
    // 400 top plates in a row, a bottom plate under each and a shape of
    // another layer beside each: a bottom plate reads its own top plate,
    // where the reading of every shape read all 400.
    let mut shapes: Vec<Flat> = Vec::new();
    for k in 0..400 {
        let x = 2000 * k;
        shapes.push(flat("capm", r(x, 0, x + 1000, 1000), "t"));
        shapes.push(flat("m4", r(x + 100, 100, x + 900, 900), "b"));
        shapes.push(flat("m3", r(x + 100, 100, x + 900, 900), "b"));
    }
    let capacitors = [capacitor("capm", "m4", 1200)];
    let (bases, read) = counted(&PLATES_READ, || capacitor_bases(&capacitors, &shapes));
    assert_eq!(bases, old_capacitor_bases(&capacitors, &shapes));
    assert_eq!(bases.len(), 400);
    assert_eq!(read, 400);
}

#[test]
fn a_shape_reads_the_reaches_of_its_layer_across_it() {
    // 400 plates of m4 in a row, each of a reach that grows by 600 nm, a
    // plate of m3 of two parts in one reach at the first, and four shapes
    // at each: one within, one from a nm past its grown reach to where the
    // next's starts, one of m3 and one of another layer. A shape of m4
    // reads the grown reach of its own column, one of m3 the reach of m3,
    // grown once, at the first column alone, and the other nothing, where
    // the reading of every shape read all 401.
    let mut plates: Vec<Plate> = Vec::new();
    let mut shapes: Vec<Flat> = Vec::new();
    for k in 0..400 {
        let x = 10_000 * k;
        let reach = r(x, 0, x + 1000, 1000);
        plates.push(plate("m4", 600, &[(reach, reach)]));
        shapes.push(flat("m4", r(x + 100, 100, x + 900, 900), "a"));
        shapes.push(flat("m4", r(x + 1601, 100, x + 9400, 900), "a"));
        shapes.push(flat("m3", r(x + 100, 100, x + 900, 900), "a"));
        shapes.push(flat("m5", r(x + 100, 100, x + 900, 900), "a"));
    }
    let first = r(0, 0, 1000, 1000);
    plates.push(plate(
        "m3",
        0,
        &[(first, first), (r(0, 0, 500, 500), first)],
    ));
    let (metal, read) = counted(&REACHES_READ, || plate_metal(&plates, &shapes));
    assert_eq!(metal, old_plate_metal(&plates, &shapes));
    assert_eq!(metal.as_ref().unwrap().len(), 401);
    assert_eq!(read, 801);
}

/// What `room_of` makes of `shapes` on a PDK of one MIM capacitor, of top
/// plates on capm over bottom plates on m4, whose decks grow its bottom
/// plate 500 nm about a top plate and keep `space_nm` from it, for a cell
/// named "cell" that places nothing.
fn room_on(space_nm: i64, shapes: &[Flat]) -> Result<Room, Stop> {
    use buffa_descriptor::DescriptorPool;
    use buffa_descriptor::generated::descriptor::{
        DescriptorProto, FileDescriptorProto, FileDescriptorSet,
    };
    use buffa_descriptor::reflect::DynamicMessage;
    use pdk_rust_proto::ledare::{Layer, LayoutRules, Pdk};

    let layer = |name: &str| Layer {
        name: name.to_string(),
        ..Default::default()
    };
    let pdk = Pdk {
        name: "p".to_string(),
        grid_nm: 5,
        layout: LayoutRules {
            layers: vec![layer("m4"), layer("capm")],
            capacitors: vec![CapacitorLayout {
                plate_reach_nm: 500,
                ..capacitor("capm", "m4", space_nm)
            }],
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let pool = DescriptorPool::new(FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("t.proto".into()),
            package: Some("t".into()),
            syntax: Some("proto3".into()),
            message_type: vec![DescriptorProto {
                name: Some("P".into()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("the parameters' descriptors");
    let inputs = draw_inputs::Inputs {
        source: draw_inputs::Source::Script("cell.stk.star".into()),
        part: None,
        message: "t.P".into(),
        parameters: DynamicMessage::new_by_name(std::sync::Arc::new(pool), "t.P")
            .expect("the parameters' message"),
        tech: tech::Tech::new(pdk).expect("it has layout rules"),
        package: Default::default(),
        bindings: None,
        children: child_cells::Children::new(Vec::new()),
        subcells: Vec::new(),
        declarations: Default::default(),
        statements: Default::default(),
    };
    let module = circuit_rust_proto::ledare::Module {
        name: "cell".to_string(),
        ..Default::default()
    };
    let mut drawing = draw_rows::Drawing::default();
    let finishing = Finishing {
        drawing: &mut drawing,
        inputs: &inputs,
        module: &module,
        name: "cell".to_string(),
        placed: Vec::new(),
        found: Vec::new(),
        at: "",
        elsewhere: HashMap::new(),
        areas: Vec::new(),
        junctions: None,
        stacks: Vec::new(),
        well_nets: Vec::new(),
        cells: Vec::new(),
        pad_passes: None,
        clearance_checks: 0,
        drawn_units: Vec::new(),
        plated: Vec::new(),
        checked_abutment: None,
        relaxed_origins: HashMap::new(),
    };
    let shared = Shared {
        pins: Vec::new(),
        abutting: Vec::new(),
        allowed: Vec::new(),
        checked_abutment: None,
        separations: Vec::new(),
        keep_off: Vec::new(),
        least: tech::LeastRows::default(),
        spaces: Vec::new(),
        checked_sites: Vec::new(),
    };
    finishing.room_of(&shared, r(-10_000, -10_000, 10_000, 10_000), shapes)
}

#[test]
fn a_room_refuses_a_reach_that_its_space_grows_past_64_bits_or_empties() {
    // A top plate over a bottom plate, the decks' reach about it 2,000 nm
    // square: a space of 600 nm keeps the bottom plate near it; one of
    // -1,000 nm empties the reach, the extension's ValueError naming what
    // it made; and a reach that ends 500 nm short of 64 bits, grown by
    // 600, passes them, Python's OverflowError in the cell's words.
    let at = |x0: i64| {
        vec![
            flat("capm", r(x0, 0, x0 + 1000, 1000), "t"),
            flat("m4", r(x0 - 100, -100, x0 + 1100, 1100), "b"),
        ]
    };
    let room = room_on(600, &at(0)).expect("a room");
    assert_eq!(room.plate_metal.len(), 1);
    assert_eq!(room.plate_metal[0].rect, r(-100, -100, 1100, 1100));
    assert_eq!(
        room.capacitor_bases.get("m4", &r(-100, -100, 1100, 1100)),
        Some(600)
    );
    match room_on(-1000, &at(0)) {
        Err(Stop::RaisedAs(class, words)) => {
            assert_eq!(class, "ValueError");
            assert_eq!(words, "empty rectangle (0.5, 0.5)-(0.5, 0.5) um");
        }
        other => panic!("not the ValueError: {other:?}"),
    }
    match room_on(600, &at(i64::MAX - 2000)) {
        Err(Stop::Failed(failure)) => {
            let Failure::Raised(raised) = &failure else {
                panic!("of no class: {failure:?}");
            };
            assert_eq!(raised.class, "OverflowError");
            assert_eq!(
                failure.said(),
                "cell: OverflowError: a coordinate past the 64 bits that a Rect or a \
                 Transform holds"
            );
        }
        other => panic!("not the OverflowError: {other:?}"),
    }
}

#[test]
fn foreign_cut_index_includes_poly_contacts_and_is_linear_on_shared_net() {
    use pdk_rust_proto::ledare::{Cut, Layer, LayoutRules, Pdk, Rule};

    let layer = |name: &str| Layer {
        name: name.to_string(),
        ..Default::default()
    };
    let pdk = Pdk {
        name: "p".to_string(),
        grid_nm: 5,
        layout: LayoutRules {
            layers: vec![
                layer("poly"),
                layer("contact"),
                layer("m1"),
                layer("via1"),
                layer("m2"),
            ],
            // `poly` is intentionally absent from `metals`, matching GF180MCU D.
            metals: vec!["m1".into(), "m2".into()],
            cuts: vec![
                Cut {
                    name: "contact".into(),
                    below: vec!["poly".into()],
                    above: "m1".into(),
                    end_pad_layers: vec!["poly".into()],
                    size_nm: 220,
                    ..Default::default()
                },
                Cut {
                    name: "via1".into(),
                    below: vec!["m1".into()],
                    above: "m2".into(),
                    end_pad_layers: vec!["m1".into(), "m2".into()],
                    size_nm: 260,
                    ..Default::default()
                },
            ],
            rules: vec![Rule {
                layer: "m1".into(),
                other: "via1".into(),
                enclosure_nm: Some(0),
                end_enclosure_nm: Some(60),
                ..Default::default()
            }],
            relaxed_enclosure_percent: Some(10),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let tech = tech::Tech::new(pdk).expect("tech");
    let generated = Source::GENERATED as i32;

    // 1. A foreign contact on `poly` is indexed for `EndPads` even though
    // `poly` is not in `layout.metals`, and is discovered by an own `poly`
    // shape at its far station (500 nm away, not overlapping the contact).
    let contact = Flat {
        source: generated,
        scope: "X1".into(),
        ..flat("contact", r(-110, -110, 110, 110), "g")
    };
    let mut index = ForeignCutIndex::build(
        &tech,
        relaxed_fill::Reading::EndPads,
        std::slice::from_ref(&contact),
        &Recorded::default(),
    )
    .expect("build EndPads index");
    let own_poly = flat("poly", r(-180, 200, 180, 1000), "g");
    let found = index.discover_all(&tech, &[own_poly]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].layer, "contact");
    assert_eq!(found[0].rect, contact.rect);

    // 2. Sparse shared-net array: 2,000 foreign via1 cuts on `vss` spaced 5 um
    // apart, queried by 200 own `m1` shapes spaced 50 um apart (400,000 pairs
    // naively). Spatial discovery returns the exact matches in O(own shapes).
    let foreign_cuts: Vec<Flat> = (0..2_000_i64)
        .map(|i| {
            let x = i * 5_000;
            Flat {
                source: generated,
                scope: format!("X{i}"),
                ..flat("via1", r(x - 130, -130, x + 130, 130), "vss")
            }
        })
        .collect();
    let own_shapes: Vec<Flat> = (0..200_i64)
        .map(|k| {
            let x = k * 50_000;
            flat("m1", r(x - 140, -140, x + 140, 140), "vss")
        })
        .collect();
    for reading in [
        relaxed_fill::Reading::Enclosures,
        relaxed_fill::Reading::EndPads,
    ] {
        let mut idx = ForeignCutIndex::build(&tech, reading, &foreign_cuts, &Recorded::default())
            .expect("build shared-net index");
        let (found, inspected) =
            counted(&FOREIGN_CUTS_READ, || idx.discover_all(&tech, &own_shapes));
        let expected: Vec<Rect> = (0..200_i64)
            .map(|k| {
                let x = k * 50_000;
                r(x - 130, -130, x + 130, 130)
            })
            .collect();
        let got: Vec<Rect> = found.iter().map(|c| c.rect).collect();
        assert_eq!(got, expected, "reading {reading:?}");
        assert!(
            inspected < 2_000,
            "expected O(own shapes) inspections for {reading:?}, got {inspected}"
        );
    }

    // 3. `affected` returns a foreign cut already enrolled via one conductor
    // (m2) when a later pad lands on its other conductor (m1).
    let shared_via = Flat {
        source: generated,
        scope: "X1".into(),
        ..flat("via1", r(-130, -130, 130, 130), "p")
    };
    let mut multi = ForeignCutIndex::build(
        &tech,
        relaxed_fill::Reading::EndPads,
        std::slice::from_ref(&shared_via),
        &Recorded::default(),
    )
    .expect("build multi-conductor index");
    let first = multi.discover_all(&tech, &[flat("m2", r(-190, -190, 190, 190), "p")]);
    assert_eq!(first.len(), 1);
    let second = multi.affected("p", "m1", &r(-700, -140, -500, 140));
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].rect, shared_via.rect);

    // 4. Dense foreign metal on a shared net:
    //    (a) 2,000 coincident/overlapping foreign metal shapes + foreign cuts
    //        must build the bridge tracker without quadratic pair scans.
    let mut dense_coincident: Vec<Flat> = Vec::with_capacity(2_002);
    dense_coincident.push(Flat {
        source: generated,
        scope: "X0".into(),
        ..flat("via1", r(-130, -130, 130, 130), "vss")
    });
    for i in 0..2_000_i64 {
        dense_coincident.push(Flat {
            source: Source::BLOCK as i32,
            scope: format!("X{i}"),
            ..flat("m1", r(-200, -200, 200, 200), "vss")
        });
    }
    // One second distinct foreign piece so the tracker builds its index.
    dense_coincident.push(Flat {
        source: Source::BLOCK as i32,
        scope: "X_far".into(),
        ..flat("m1", r(10_000, -200, 10_400, 200), "vss")
    });
    let mut coincident_idx = ForeignCutIndex::build(
        &tech,
        relaxed_fill::Reading::EndPads,
        &dense_coincident,
        &Recorded::default(),
    )
    .expect("build coincident bridge index");
    let (_, coincident_steps) = counted(&BRIDGE_STEPS, || {
        coincident_idx.discover_all(&tech, &[flat("m1", r(200, -140, 10_000, 140), "vss")])
    });
    assert!(
        coincident_steps < 100,
        "coincident foreign metal should deduplicate before component building, got {coincident_steps}"
    );

    //    (b) 2,000 disconnected foreign metal strips (each with a cut) touched
    //        by a single long own rail must deduplicate roots in O(N), not O(N^2).
    let n_strips = 2_000_i64;
    let mut dense_strips: Vec<Flat> = Vec::with_capacity((2 * n_strips) as usize);
    for i in 0..n_strips {
        let x = i * 2_000;
        dense_strips.push(Flat {
            source: generated,
            scope: format!("X{i}"),
            ..flat("via1", r(x - 130, 2_500 - 130, x + 130, 2_500 + 130), "vss")
        });
        dense_strips.push(Flat {
            source: Source::BLOCK as i32,
            scope: format!("X{i}"),
            ..flat("m1", r(x - 140, 0, x + 140, 2_700), "vss")
        });
    }
    let mut strips_idx = ForeignCutIndex::build(
        &tech,
        relaxed_fill::Reading::EndPads,
        &dense_strips,
        &Recorded::default(),
    )
    .expect("build disconnected-strips bridge index");
    let (bridged_cuts, bridge_steps) = counted(&BRIDGE_STEPS, || {
        strips_idx.discover_all(
            &tech,
            &[flat("m1", r(-140, -280, n_strips * 2_000, 0), "vss")],
        )
    });
    assert_eq!(
        bridged_cuts.len(),
        n_strips as usize,
        "own rail bridging all 2,000 foreign strips must enroll all 2,000 cuts"
    );
    assert!(
        bridge_steps < 200_000,
        "expected O(N log N) bridge steps for 2,000 disconnected strips, got {bridge_steps}"
    );

    //    (c) Chain of N - 1 separate parent bridges joining N = 2,000 disjoint
    //        foreign strips one at a time must emit each cut once in O(N) total
    //        cut-list work rather than Θ(N^2) repeated sort/clone.
    let chain_bridges: Vec<Flat> = (0..(n_strips - 1))
        .map(|i| {
            let x0 = i * 2_000 + 140;
            let x1 = (i + 1) * 2_000 - 140;
            flat("m1", r(x0, 0, x1, 280), "vss")
        })
        .collect();
    let mut chain_idx = ForeignCutIndex::build(
        &tech,
        relaxed_fill::Reading::EndPads,
        &dense_strips,
        &Recorded::default(),
    )
    .expect("build bridge-chain index");
    let (chain_cuts, chain_steps) = counted(&BRIDGE_STEPS, || {
        chain_idx.discover_all(&tech, &chain_bridges)
    });
    assert_eq!(
        chain_cuts.len(),
        n_strips as usize,
        "bridge chain joining 2,000 strips one by one must enroll all 2,000 cuts"
    );
    assert!(
        chain_steps < 200_000,
        "expected O(N log N) bridge + cut-list steps for 1,999-bridge chain, got {chain_steps}"
    );
}

#[test]
fn wire_end_pad_status_maps_every_pass_outcome() {
    let cases = [
        (true, "", "", "", EndPadStatus::END_PAD_DRAWN, ""),
        (
            true,
            "ignored when drawn",
            "ignored",
            "ignored",
            EndPadStatus::END_PAD_DRAWN,
            "",
        ),
        (
            false,
            relaxed_fill::COVERED,
            "",
            "",
            EndPadStatus::END_PAD_ALREADY_COVERED,
            "",
        ),
        (
            false,
            STATED_PADS,
            "tight pitch",
            "",
            EndPadStatus::END_PAD_STATED_NO_END_PADS,
            "tight pitch",
        ),
        (
            false,
            STATED_PADS,
            "",
            "",
            EndPadStatus::END_PAD_STATED_NO_END_PADS,
            "",
        ),
        (
            false,
            relaxed_pads::STATED_FILL,
            "",
            "notch stays",
            EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL,
            "notch stays",
        ),
        (
            false,
            relaxed_pads::STATED_FILL,
            "",
            "",
            EndPadStatus::END_PAD_BLOCKED,
            relaxed_pads::PARTNER_FILL_STATED,
        ),
        (
            false,
            "metal or cut spacing, or abutment",
            "",
            "",
            EndPadStatus::END_PAD_BLOCKED,
            "metal or cut spacing, or abutment",
        ),
        (
            false,
            "",
            "",
            "",
            EndPadStatus::END_PAD_STATUS_UNSPECIFIED,
            "",
        ),
    ];
    for (drawn, pass_why, pad_why, fill_why, want_status, want_why) in cases {
        let got = wire_end_pad_status(
            drawn,
            pass_why,
            || pad_why.to_string(),
            || fill_why.to_string(),
        );
        assert_eq!(
            got,
            (want_status, want_why.to_string()),
            "drawn={drawn} pass_why={pass_why:?} pad_why={pad_why:?} fill_why={fill_why:?}"
        );
    }
}
