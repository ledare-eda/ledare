// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What holds of every reduction, tried on random circuits: its devices,
//! schematic nets, taps and wire-to-wire capacitance stay, its elements are
//! positive, no name, card order or passive orientation decides anything, an
//! exact exchange of two halves stays exact, and halves within 1 ppm of each
//! other are reduced alike. A failure names the seed of its circuit.

use super::*;
use circuit_cards_testing::cards as parse;
use circuit_rust_proto::ledare::{
    Device, Intent, MatchGroup, Mosfet, Netlist, Polarity, Port, Sensitive, SymmetryPair, port,
};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11
    }
    fn n(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn p(&mut self, percent: usize) -> bool {
        self.n(100) < percent
    }
    fn unit(&mut self) -> f64 {
        (self.next() % 1_000_000) as f64 / 1e6
    }
}

type Node = (usize, usize);
#[derive(Clone)]
struct Raw {
    kind: char,
    nodes: Vec<Node>,
    tail: String,
    owner: Option<usize>,
}
#[derive(Clone)]
struct Dev {
    nets: [usize; 4],
    fingers: i32,
    pmos: bool,
}
#[derive(Clone, Default)]
struct Circuit {
    sizes: Vec<usize>,
    ports: Vec<(usize, i32)>,
    devs: Vec<Dev>,
    cards: Vec<Raw>,
    observed: BTreeSet<Node>,
    matches: Vec<(usize, usize)>,
    sensitive: Vec<usize>,
    pairs: Vec<(usize, usize)>,
}

struct Names {
    net: Vec<String>,
    node: Vec<Vec<usize>>,
    dev: Vec<String>,
    card: Vec<String>,
}
fn shuffle(r: &mut Rng, n: usize) -> Vec<usize> {
    let mut v: Vec<_> = (0..n).collect();
    for i in (1..n).rev() {
        v.swap(i, r.n(i + 1));
    }
    v
}
impl Names {
    fn new(c: &Circuit, r: &mut Rng) -> Self {
        let p = shuffle(r, c.sizes.len());
        let q = shuffle(r, c.devs.len());
        let k = shuffle(r, c.cards.len());
        Self {
            net: p.iter().map(|i| format!("w{i:02}")).collect(),
            node: c.sizes.iter().map(|&n| shuffle(r, n)).collect(),
            dev: q.iter().map(|i| format!("M{i:02}")).collect(),
            card: k.iter().map(|i| format!("{i}")).collect(),
        }
    }
    fn at(&self, (w, i): Node) -> String {
        if i == 0 {
            self.net[w].clone()
        } else {
            format!("{}.t{}", self.net[w], self.node[w][i])
        }
    }
}

struct Input {
    schematic: Package,
    module: Module,
    fingers: BTreeMap<String, String>,
    observed: BTreeSet<String>,
}

fn build(c: &Circuit, m: &Names, order: &[usize], flip: bool) -> Input {
    let ports: Vec<_> = c
        .ports
        .iter()
        .map(|&(w, role)| Port {
            name: m.net[w].clone(),
            role: match role {
                1 => port::Role::SUPPLY,
                2 => port::Role::GROUND,
                _ => port::Role::SIGNAL,
            }
            .into(),
            ..Default::default()
        })
        .collect();
    let devices = c
        .devs
        .iter()
        .enumerate()
        .map(|(i, d)| Device {
            name: m.dev[i].clone(),
            kind: Some(device::Kind::from(Mosfet {
                d: m.net[d.nets[0]].clone(),
                g: m.net[d.nets[1]].clone(),
                s: m.net[d.nets[2]].clone(),
                b: m.net[d.nets[3]].clone(),
                cell: "fet".into(),
                polarity: if d.pmos {
                    Polarity::PMOS
                } else {
                    Polarity::NMOS
                }
                .into(),
                finger_width_nm: 1000,
                length_nm: 150,
                fingers: d.fingers,
                multiplier: 1,
                ..Default::default()
            })),
            ..Default::default()
        })
        .collect();
    let mut intents = vec![];
    for &(a, b) in &c.matches {
        intents.push(Intent {
            kind: Some(intent::Kind::from(MatchGroup {
                members: vec![m.dev[a].clone(), m.dev[b].clone()],
                electrical: vec![match_group::Electrical::WIRING_DROP_MATCH.into()],
                ..Default::default()
            })),
            ..Default::default()
        });
    }
    for &w in &c.sensitive {
        intents.push(Intent {
            kind: Some(intent::Kind::from(Sensitive {
                net: m.net[w].clone(),
                ..Default::default()
            })),
            ..Default::default()
        });
    }
    for &(a, b) in &c.pairs {
        intents.push(Intent {
            kind: Some(intent::Kind::from(SymmetryPair {
                a: m.dev[a].clone(),
                b: m.dev[b].clone(),
                ..Default::default()
            })),
            ..Default::default()
        });
    }
    let schematic = Package {
        top: "top".into(),
        modules: vec![Module {
            name: "top".into(),
            ports: ports.clone(),
            body: Some(module::Body::from(Netlist {
                devices,
                nets: m.net.clone(),
                intents,
                ..Default::default()
            })),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut text = String::new();
    let mut fingers = BTreeMap::new();
    for &i in order {
        let raw = &c.cards[i];
        let name = format!("{}{}", raw.kind, m.card[i]);
        let mut nodes: Vec<_> = raw.nodes.iter().map(|&n| m.at(n)).collect();
        if flip && raw.kind != 'X' {
            nodes.reverse();
        }
        text.push_str(&format!("{name} {} {}\n", nodes.join(" "), raw.tail));
        if let Some(d) = raw.owner {
            fingers.insert(name, m.dev[d].clone());
        }
    }
    Input {
        schematic,
        module: Module {
            name: "top".into(),
            ports,
            body: Some(module::Body::from(parse(text.trim_end()))),
            ..Default::default()
        },
        fingers,
        observed: c.observed.iter().map(|&n| m.at(n)).collect(),
    }
}

// Rename back into indices. Taps z keep their serial.
type Edge = (char, Vec<String>, String);
fn canonical(cards: &Cards, m: &Names, sigma: Option<&dyn Fn(Node) -> Node>) -> Vec<Edge> {
    let mut back = BTreeMap::new();
    for w in 0..m.net.len() {
        for i in 0..m.node[w].len() {
            let to = sigma.map_or((w, i), |f| f((w, i)));
            back.insert(m.at((w, i)), format!("{}:{}", to.0, to.1));
        }
    }
    let mut out: Vec<_> = cards
        .cards
        .iter()
        .map(|c| {
            let mut nets: Vec<_> = circuit_cards::nets(c)
                .iter()
                .map(|n| {
                    back.get(n).cloned().unwrap_or_else(|| {
                        let (root, z) = n.rsplit_once(".z").expect("new node");
                        let (w, _) = back[root].split_once(':').unwrap();
                        format!("{w}:z{z}")
                    })
                })
                .collect();
            match c.element.as_ref().unwrap() {
                Element::Device(d) => {
                    let p: Vec<_> = d.parameters.iter().map(|p| p.value.clone()).collect();
                    ('X', nets, format!("{} {}", d.cell, p.join(",")))
                }
                Element::Resistor(r) => {
                    nets.sort();
                    ('R', nets, r.value.clone())
                }
                Element::Capacitor(r) => {
                    nets.sort();
                    ('C', nets, r.value.clone())
                }
            }
        })
        .collect();
    out.sort();
    out
}

fn models(x: &Input) -> Vec<(String, Cards)> {
    let s = Source {
        schematic: &x.schematic,
        fingers: &x.fingers,
        observed: &x.observed,
    };
    let mut out = vec![];
    for (name, r) in [
        ("sizing", s.sizing(&x.module)),
        ("logic", s.sizing_with_logic(&x.module)),
        ("aggressive", s.aggressive(&x.module, Preserve::Taps)),
        ("held", s.aggressive(&x.module, Preserve::Wires)),
    ] {
        let r = r.unwrap_or_else(|e| panic!("{name}: {e}"));
        out.push((format!("{name} {:?}", r.selection), r.cards));
    }
    for guard in [Guard::None, Guard::Matched] {
        for method in [Method::Distributed, Method::Interior] {
            out.push((
                format!("{method:?} {guard:?}"),
                s.model(&x.module, method, guard).unwrap(),
            ));
        }
    }
    let plan = s.plan(&x.module, Guard::Matched).unwrap();
    out.push((
        "sparse".into(),
        sparse::extend(&s, &plan, plan.cards).unwrap(),
    ));
    if let Some(c) = logic::local(&s, &plan, Preserve::Taps) {
        out.push(("local".into(), c));
    }
    if let Some(c) = logic::trial(&s, &plan) {
        out.push(("trial".into(), c));
    }
    out
}

fn invariants(x: &Input, out: &Cards, label: &str) {
    let input = circuit_cards::body(&x.module).unwrap();
    let roots = net_names::flat_nets(&x.schematic).unwrap();
    let before = circuit_cards::nodes(&x.module, input);
    let after = circuit_cards::nodes(&x.module, out);
    for n in &roots {
        assert!(
            !before.contains(n) || after.contains(n),
            "{label}: lost {n}"
        );
    }
    for n in &x.observed {
        assert!(after.contains(n), "{label}: lost tap {n}");
    }
    let devs = |c: &Cards| {
        c.cards
            .iter()
            .filter(|c| matches!(c.element, Some(Element::Device(_))))
            .cloned()
            .collect::<Vec<_>>()
    };
    let (a, b) = (devs(input), devs(out));
    assert_eq!(a.len(), b.len(), "{label}");
    for (mut a, mut b) in a.into_iter().zip(b) {
        for c in [&mut a, &mut b] {
            let Some(Element::Device(d)) = &mut c.element else {
                unreachable!()
            };
            for n in &mut d.nets {
                *n = net_names::net(n, &roots);
            }
        }
        assert_eq!(a, b, "{label}");
    }
    let mut names = BTreeSet::new();
    let total = |c: &Cards, fresh: bool| {
        let mut t = BTreeMap::<_, f64>::new();
        for c in &c.cards {
            let v = match c.element.as_ref().unwrap() {
                Element::Device(_) => continue,
                Element::Resistor(r) => {
                    let v = circuit_cards::number(&r.value, 0).unwrap();
                    assert!(v >= magic_netlist::LEAST_OHMS && v.is_finite(), "{label}");
                    let (a, b) = (
                        net_names::net(&r.nets[0], &roots),
                        net_names::net(&r.nets[1], &roots),
                    );
                    assert_eq!(a, b, "{label}: resistor joins two nets");
                    continue;
                }
                Element::Capacitor(r) => {
                    let v = circuit_cards::number(&r.value, 0).unwrap();
                    assert!(
                        v > 0. || (v == 0. && !fresh) || input.cards.contains(c),
                        "{label}"
                    );
                    let a = net_names::net(&r.nets[0], &roots);
                    let b = net_names::net(&r.nets[1], &roots);
                    if a == b {
                        continue;
                    }
                    ((a.clone().min(b.clone()), a.max(b)), v)
                }
            };
            *t.entry(v.0).or_default() += v.1;
        }
        t
    };
    let (t, u) = (total(input, false), total(out, true));
    for (k, v) in &t {
        let w = u.get(k).copied().unwrap_or(0.);
        assert!((v - w).abs() <= 1e-9 * v, "{label}: {k:?} {v} {w}");
    }
    assert!(u.keys().all(|k| t.contains_key(k)), "{label}");
    for c in &out.cards {
        assert!(names.insert(c.name.to_ascii_lowercase()), "{label}");
    }
}

fn ohm(r: &mut Rng, style: usize) -> f64 {
    match style {
        0 => 2.,
        1 => [0.5, 1., 2., 5.][r.n(4)],
        2 => [1., 2., 20.][r.n(3)] * (1. + 2e-6 * (r.unit() - 0.5)),
        _ => 0.01 + 40. * r.unit().powi(3),
    }
}
fn farad(r: &mut Rng, style: usize) -> f64 {
    if r.p(8) {
        return 0.;
    }
    match style {
        0 => 0.1,
        1 => [0.01, 0.1, 1.][r.n(3)],
        2 => [0.01, 0.1, 1.][r.n(3)] * (1. + 2e-6 * (r.unit() - 0.5)),
        _ => 3. * r.unit().powi(4),
    }
}
fn passive(kind: char, a: Node, b: Node, v: f64) -> Raw {
    let unit = if kind == 'C' { "f" } else { "" };
    Raw {
        kind,
        nodes: vec![a, b],
        tail: format!("{v:.9}{unit}"),
        owner: None,
    }
}

// Random mesh from an existing root. Returns indices of the new nodes.
fn mesh(c: &mut Circuit, r: &mut Rng, w: usize, count: usize, style: usize) -> Vec<usize> {
    let shape = r.n(4);
    let hub = r.p(50);
    let mut mine = vec![0];
    if count == 0 {
        return mine;
    }
    for _ in 0..count {
        let i = c.sizes[w];
        c.sizes[w] += 1;
        let from = match shape {
            0 => {
                if hub && mine.len() > 1 {
                    mine[1]
                } else {
                    0
                }
            }
            1 => *mine.last().unwrap(),
            2 => mine[r.n(mine.len())],
            _ => mine[mine.len() / 2],
        };
        let v = ohm(r, style);
        c.cards.push(passive('R', (w, from), (w, i), v));
        if r.p(4) {
            c.cards.push(passive('R', (w, from), (w, i), v));
        }
        mine.push(i);
    }
    if r.p(50) {
        for _ in 0..r.n(count + 1) {
            let (a, b) = (mine[r.n(mine.len())], mine[r.n(mine.len())]);
            if a != b {
                let v = ohm(r, style);
                c.cards.push(passive('R', (w, a), (w, b), v));
            }
        }
    }
    mine
}

fn random(r: &mut Rng, logic: bool) -> Circuit {
    let mut c = Circuit::default();
    let nets = 3 + r.n(5);
    c.sizes = vec![1; nets];
    c.ports = vec![(0, 1), (1, 2)];
    if r.p(50) {
        c.ports.push((2, 0));
    }
    let style = r.n(4);
    let big = if r.p(40) { 90 } else { 14 };
    for w in 0..nets {
        if !r.p(12) {
            let n = r.n(big);
            mesh(&mut c, r, w, n, style);
        }
    }
    let signal = |r: &mut Rng| 2 + r.n(nets - 2);
    let count = 1 + r.n(4);
    for _ in 0..count {
        let (g, d) = (signal(r), signal(r));
        let most = if r.p(30) { 40 } else { 6 };
        let fingers = 1 + r.n(most) as i32;
        if logic {
            for pmos in [true, false] {
                let rail = usize::from(!pmos);
                c.devs.push(Dev {
                    nets: [d, g, rail, rail],
                    fingers,
                    pmos,
                });
            }
        } else {
            let s = if r.p(15) { d } else { r.n(nets) };
            let b = if r.p(15) { s } else { 1 };
            c.devs.push(Dev {
                nets: [d, g, s, b],
                fingers,
                pmos: r.p(50),
            });
        }
    }
    for (i, d) in c.devs.clone().iter().enumerate() {
        for _ in 0..d.fingers {
            let mut nets = d.nets;
            if r.p(50) {
                nets.swap(0, 2);
            }
            let nodes = nets.map(|w| (w, r.n(c.sizes[w]))).to_vec();
            c.cards.push(Raw {
                kind: 'X',
                nodes,
                tail: format!(
                    "fet w=1 l=0.15 sa={} sb=0.4 ad={}",
                    [0.2, 0.4][r.n(2)],
                    [1, 2][r.n(2)]
                ),
                owner: Some(i),
            });
        }
    }
    if !logic && r.p(30) {
        for _ in 0..1 + r.n(3) {
            let nodes = [r.n(nets), 1, r.n(nets), 1]
                .map(|w| (w, r.n(c.sizes[w])))
                .to_vec();
            c.cards.push(Raw {
                kind: 'X',
                nodes,
                tail: "fet w=1".into(),
                owner: None,
            });
        }
    }
    for w in 0..nets {
        for i in 0..c.sizes[w] {
            for _ in 0..r.n(3) {
                let to = r.n(nets);
                let j = r.n(c.sizes[to]);
                if (to, j) != (w, i) {
                    let v = farad(r, style);
                    c.cards.push(passive('C', (w, i), (to, j), v));
                }
            }
        }
    }
    for w in 0..nets {
        let n = c.sizes[w];
        if r.p(15) {
            c.observed.insert((w, r.n(n)));
        } else if r.p(6) {
            c.observed.extend((0..n).map(|i| (w, i)));
        }
    }
    // A net's root appears even without a card, only if it's on a card or port.
    let used: BTreeSet<_> = c.cards.iter().flat_map(|r| r.nodes.clone()).collect();
    let ports: BTreeSet<_> = c.ports.iter().map(|p| (p.0, 0)).collect();
    c.observed.retain(|n| used.contains(n) || ports.contains(n));
    if !logic && c.devs.len() > 1 {
        if r.p(40) {
            c.matches.push((0, 1));
        }
        if r.p(40) {
            c.sensitive.push(c.devs[0].nets[1]);
            c.sensitive.push(c.devs[1].nets[1]);
        }
    }
    c
}

/// The circuits of each test, few for its time. The reducer held on 6,000 of
/// each when these tests were written.
const SEEDS: std::ops::Range<u64> = 1..31;

/// That circuits were reduced by each kind of model that `labels` hold a word
/// of, so that a test's circuits try them all.
fn tried(labels: &BTreeSet<String>, kinds: &[&str]) {
    for kind in kinds {
        assert!(
            labels.iter().any(|label| label.contains(kind)),
            "no circuit was reduced by {kind}: {labels:?}"
        );
    }
}

#[test]
fn a_renamed_and_reordered_circuit_gives_the_renamed_model() {
    let mut reduced = BTreeSet::new();
    for seed in SEEDS {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        for _ in 0..4 {
            r.next();
        }
        let c = random(&mut r, seed % 3 == 0);
        let m1 = Names::new(&c, &mut r);
        let m2 = Names::new(&c, &mut r);
        let straight: Vec<_> = (0..c.cards.len()).collect();
        let shuffled = shuffle(&mut r, c.cards.len());
        let x = build(&c, &m1, &straight, false);
        let y = build(&c, &m2, &shuffled, true);
        let (a, b) = (models(&x), models(&y));
        for (label, cards) in &a {
            if cards != circuit_cards::body(&x.module).unwrap() {
                reduced.insert(label.clone());
            }
            invariants(&x, cards, &format!("seed {seed} {label}"));
        }
        assert_eq!(a.len(), b.len(), "seed {seed}");
        for ((l, p), (k, q)) in a.iter().zip(&b) {
            assert_eq!(l, k, "seed {seed}");
            assert!(
                canonical(p, &m1, None) == canonical(q, &m2, None),
                "seed {seed} {l}"
            );
        }
    }
    tried(&reduced, &["Matched", "Hybrid", "trial", "Local", "Sparse"]);
}

// Two copies that share net 0 and 1. Even an exact exchange of the two
// halves must commute with every model.
fn doubled(r: &mut Rng) -> (Circuit, BTreeMap<Node, Node>) {
    let half = random(r, false);
    let nets = half.sizes.len();
    let mut c = Circuit {
        ports: half.ports.iter().filter(|p| p.0 < 2).copied().collect(),
        ..Default::default()
    };
    // Nets: 0, 1 shared. Copy k of net w >= 2 is 2 + (w-2)*2 + k.
    let net = |w: usize, k: usize| if w < 2 { w } else { 2 * w - 2 + k };
    c.sizes = vec![0; 2 * nets - 2];
    for w in 0..nets {
        if w < 2 {
            c.sizes[w] = 2 * half.sizes[w] - 1;
        } else {
            c.sizes[net(w, 0)] = half.sizes[w];
            c.sizes[net(w, 1)] = half.sizes[w];
        }
    }
    let at = |(w, i): Node, k: usize| {
        if w < 2 {
            (w, if i == 0 { 0 } else { 2 * i - 1 + k })
        } else {
            (net(w, k), i)
        }
    };
    let mut sigma = BTreeMap::new();
    for (w, &n) in half.sizes.iter().enumerate() {
        for i in 0..n {
            sigma.insert(at((w, i), 0), at((w, i), 1));
            sigma.insert(at((w, i), 1), at((w, i), 0));
        }
    }
    for k in 0..2 {
        for d in &half.devs {
            c.devs.push(Dev {
                nets: d.nets.map(|w| net(w, k)),
                ..d.clone()
            });
        }
        for raw in &half.cards {
            let mut copy = raw.clone();
            copy.nodes = raw.nodes.iter().map(|&n| at(n, k)).collect();
            copy.owner = raw.owner.map(|o| o + k * half.devs.len());
            c.cards.push(copy);
        }
        for &n in &half.observed {
            c.observed.insert(at(n, k));
        }
    }
    if r.p(50) {
        c.matches.push((0, half.devs.len()));
    }
    if r.p(50) {
        for i in 0..half.devs.len() {
            c.pairs.push((i, i + half.devs.len()));
        }
    }
    (c, sigma)
}

#[test]
fn exchangeable_halves_stay_exchangeable() {
    let mut reduced = BTreeSet::new();
    for seed in SEEDS {
        let mut r = Rng(seed.wrapping_mul(0xD134_2543_DE82_EF95) | 1);
        for _ in 0..4 {
            r.next();
        }
        let (c, sigma) = doubled(&mut r);
        let m = Names::new(&c, &mut r);
        let order = shuffle(&mut r, c.cards.len());
        let x = build(&c, &m, &order, false);
        let a = models(&x);
        let turn = |n: Node| sigma[&n];
        for (label, cards) in &a {
            if cards != circuit_cards::body(&x.module).unwrap() {
                reduced.insert(label.clone());
            }
            invariants(&x, cards, &format!("seed {seed} {label}"));
            assert!(
                canonical(cards, &m, None) == canonical(cards, &m, Some(&turn)),
                "seed {seed} {label}"
            );
        }
    }
    tried(&reduced, &["Matched", "Hybrid", "Local", "Sparse"]);
}

// One copy's resistors move by up to 1 ppm. The two sides must keep the
// same number of nodes, resistors and coupling cards on each wire.
#[test]
fn nearly_equal_halves_are_reduced_alike() {
    let mut reduced = BTreeSet::new();
    for seed in SEEDS {
        let mut r = Rng(seed.wrapping_mul(0xA076_1D64_78BD_642F) | 1);
        for _ in 0..4 {
            r.next();
        }
        let (mut c, _) = doubled(&mut r);
        let half = c.cards.len() / 2;
        for raw in &mut c.cards[half..] {
            if raw.kind == 'R' {
                let v: f64 = raw.tail.parse().unwrap();
                raw.tail = format!("{:.12}", v * (1. + 2e-6 * (r.unit() - 0.5)));
            }
        }
        let m = Names::new(&c, &mut r);
        let order = shuffle(&mut r, c.cards.len());
        let x = build(&c, &m, &order, false);
        let a = models(&x);
        let side = |w: usize| if w < 2 { (w, 0) } else { (w / 2 + 1, w % 2) };
        for (label, cards) in &a {
            if cards != circuit_cards::body(&x.module).unwrap() {
                reduced.insert(label.clone());
            }
            invariants(&x, cards, &format!("seed {seed} {label}"));
            let wire = |s: &str| s.split_once(':').unwrap().0.parse::<usize>().unwrap();
            let mut nodes = [BTreeSet::new(), BTreeSet::new()];
            let mut count = [BTreeMap::new(), BTreeMap::new()];
            for (kind, nets, _) in canonical(cards, &m, None) {
                for n in &nets {
                    let (w, k) = side(wire(n));
                    if w >= 2 {
                        nodes[k].insert((w, n.clone()));
                    }
                }
                if kind == 'R' {
                    let (w, k) = side(wire(&nets[0]));
                    if w >= 2 {
                        *count[k].entry(w).or_insert(0) += 1;
                    }
                }
            }
            let size = |s: &BTreeSet<(usize, String)>| {
                let mut t = BTreeMap::new();
                for (w, _) in s {
                    *t.entry(*w).or_insert(0) += 1;
                }
                t
            };
            assert_eq!(size(&nodes[0]), size(&nodes[1]), "seed {seed} {label}");
            assert_eq!(count[0], count[1], "seed {seed} {label}");
        }
    }
    tried(&reduced, &["Matched", "Hybrid", "Local", "Sparse"]);
}

#[test]
fn an_arrays_model_keeps_the_invariants_and_depends_on_no_name() {
    use circuit_rust_proto::ledare::PdkCapacitor;
    let mut reduced = 0;
    for seed in SEEDS {
        let mut r = Rng(seed.wrapping_mul(0xE703_7ED1_A0B4_28DB) | 1);
        for _ in 0..4 {
            r.next();
        }
        let mut c = Circuit::default();
        let nets = 2 + r.n(4);
        c.sizes = vec![1; nets];
        c.ports = (0..nets).map(|i| (i, 0)).collect();
        for w in 0..nets {
            let n = 30 + r.n(100);
            let style = 1 + r.n(3);
            mesh(&mut c, &mut r, w, n, style);
        }
        let caps: Vec<_> = (1..nets).map(|w| (w, 1 + r.n(6) as i32)).collect();
        for (i, &(w, n)) in caps.iter().enumerate() {
            for _ in 0..n {
                let nodes = vec![(0, r.n(c.sizes[0])), (w, r.n(c.sizes[w]))];
                c.cards.push(Raw {
                    kind: 'X',
                    nodes,
                    tail: "mim w=2 l=3".into(),
                    owner: Some(i),
                });
            }
        }
        for w in 0..nets {
            for i in 0..c.sizes[w] {
                let to = r.n(nets);
                let v = farad(&mut r, 3);
                let j = r.n(c.sizes[to]);
                if (to, j) != (w, i) {
                    c.cards.push(passive('C', (w, i), (to, j), v));
                }
            }
        }
        c.devs = caps
            .iter()
            .map(|_| Dev {
                nets: [0; 4],
                fingers: 1,
                pmos: false,
            })
            .collect();
        let run = |m: &Names, order: &[usize], flip: bool| {
            let mut x = build(&c, m, order, flip);
            let Some(module::Body::Netlist(b)) = &mut x.schematic.modules[0].body else {
                unreachable!()
            };
            b.devices = caps
                .iter()
                .enumerate()
                .map(|(i, &(w, n))| Device {
                    name: m.dev[i].clone(),
                    kind: Some(device::Kind::from(PdkCapacitor {
                        a: m.net[0].clone(),
                        b: m.net[w].clone(),
                        cell: "mim".into(),
                        device_class: "mim".into(),
                        width_nm: 2000,
                        length_nm: 3000,
                        multiplier: n,
                        ..Default::default()
                    })),
                    ..Default::default()
                })
                .collect();
            let units = std::mem::take(&mut x.fingers);
            let classes = BTreeMap::from([(
                "mim".to_owned(),
                plates::Class {
                    cell: "mim".into(),
                    extracted_cell: String::new(),
                    density: 1e-3,
                },
            )]);
            let out = Source {
                schematic: &x.schematic,
                fingers: &x.fingers,
                observed: &x.observed,
            }
            .plates(&x.module, &units, &classes)
            .unwrap()
            .map(|p| p.cards);
            if let Some(cards) = &out {
                invariants(&x, cards, &format!("plates {seed}"));
            }
            out.map(|cards| canonical(&cards, m, None))
        };
        let m1 = Names::new(&c, &mut r);
        let m2 = Names::new(&c, &mut r);
        let straight: Vec<_> = (0..c.cards.len()).collect();
        let shuffled = shuffle(&mut r, c.cards.len());
        let a = run(&m1, &straight, false);
        reduced += usize::from(a.is_some());
        assert_eq!(a, run(&m2, &shuffled, true), "seed {seed}");
    }
    assert!(reduced > 0);
}
