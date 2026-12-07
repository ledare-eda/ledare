// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The redundant cuts' single cuts, their statements and their words, on
//! layers made up for them. redundant_cuts_fixtures_test holds the rest, on
//! cells that the layout draws.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn text(name: &str) -> String {
    name.to_owned()
}

fn cut(path: &str, rect: Rect, net: &str) -> Cut {
    Cut {
        path: text(path),
        scope: String::new(),
        rect,
        net: text(net),
        named: if path.is_empty() {
            text(net)
        } else {
            format!("{path}/{net}")
        },
    }
}

/// A via layer joining li below to met1 above: nets a and b each a strip of
/// both, a joined by one cut and b by two.
fn layer() -> Layer {
    Layer {
        name: "via".to_owned(),
        below: vec!["li".to_owned()],
        above: "met1".to_owned(),
        cuts: vec![
            cut("", rect(100, 100, 200, 200), "a"),
            cut("", rect(100, 1100, 200, 1200), "b"),
            cut("", rect(400, 1100, 500, 1200), "b"),
        ],
        lows: vec![(
            "li".to_owned(),
            vec![
                (rect(0, 0, 1000, 300), text("a")),
                (rect(0, 1000, 1000, 1300), text("b")),
            ],
        )],
        highs: vec![
            (rect(0, 0, 1000, 300), text("a")),
            (rect(0, 1000, 1000, 1300), text("b")),
        ],
    }
}

#[test]
fn a_connection_by_one_cut() {
    let (found, stated) = findings(&[layer()], &Statements::default());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item, "a: via");
    assert_eq!(
        found[0].context,
        "a connection by one via, between li and met1"
    );
    assert_eq!((found[0].x_um, found[0].y_um), (0.15, 0.15));
    assert!(stated.is_empty());
}

/// A net that its cell states keeps single cuts, and a via that a
/// statement names: answers, by item and reason.
#[test]
fn stated_single_cuts() {
    let mut statements = Statements::default();
    statements.stated.insert(
        (String::new(), String::new()),
        HashMap::from([(text("a"), text("a bias line"))]),
    );
    let (found, stated) = findings(&[layer()], &statements);
    assert!(found.is_empty());
    assert_eq!(
        stated,
        [Stated {
            item: text("a: via"),
            cuts: 1,
            why: text("a bias line"),
            at: vec![],
            singles: vec![rect(100, 100, 200, 200)],
        }]
    );
    let mut statements = Statements::default();
    statements.named.insert(
        (
            String::new(),
            String::new(),
            text("via"),
            rect(100, 100, 200, 200),
        ),
        (text("V1"), text("a kelvin tap")),
    );
    let (_, stated) = findings(&[layer()], &statements);
    assert_eq!(stated[0].at, [text("V1")]);
    assert_eq!(stated[0].why, text("a kelvin tap"));
}

/// A statement's single cuts, each in the top cell's frame, by their
/// bottom edge and then their left, whatever order the layer draws them
/// in.
#[test]
fn a_statement_s_cuts_by_their_bottom_and_left() {
    let mut three = layer();
    three
        .cuts
        .insert(0, cut("", rect(600, 5100, 700, 5200), "a"));
    three
        .cuts
        .insert(0, cut("", rect(100, 5100, 200, 5200), "a"));
    three.lows[0].1.push((rect(0, 5000, 300, 5300), text("a")));
    three.lows[0]
        .1
        .push((rect(500, 5000, 800, 5300), text("a")));
    three.highs.push((rect(0, 5000, 300, 5300), text("a")));
    three.highs.push((rect(500, 5000, 800, 5300), text("a")));
    let mut statements = Statements::default();
    statements.stated.insert(
        (String::new(), String::new()),
        HashMap::from([(text("a"), text("a bias line"))]),
    );
    let (_, stated) = findings(&[three], &statements);
    assert_eq!(stated.len(), 1);
    assert_eq!(stated[0].cuts, 3);
    assert_eq!(
        stated[0].singles,
        [
            rect(100, 100, 200, 200),
            rect(100, 5100, 200, 5200),
            rect(600, 5100, 700, 5200),
        ]
    );
}

/// Two single cuts of one item, the first from the bottom left, and a
/// layer that no cut of is drawn.
#[test]
fn connections_of_one_item_and_an_undrawn_layer() {
    let mut two = layer();
    two.cuts.push(cut("", rect(100, 5100, 200, 5200), "a"));
    two.lows[0].1.push((rect(0, 5000, 1000, 5300), text("a")));
    two.highs.push((rect(0, 5000, 1000, 5300), text("a")));
    let empty = Layer {
        name: "via2".to_owned(),
        below: vec!["met1".to_owned()],
        above: "met2".to_owned(),
        cuts: vec![],
        lows: vec![],
        highs: vec![],
    };
    let (found, _) = findings(&[two, empty], &Statements::default());
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].context,
        "2 connections by one via, between li and met1"
    );
    assert_eq!(found[0].y_um, 0.15);
}

/// A non-ASCII UTF-8 net joins its shapes as any other, and names its item;
/// one on a cut that lands on nothing is ignored.
#[test]
fn a_net_past_ascii() {
    let mut odd = layer();
    for c in &mut odd.cuts {
        if c.net == "a" {
            c.net = "α".to_owned();
            c.named = "α".to_owned();
        }
    }
    odd.lows[0].1[0].1 = "α".to_owned();
    odd.highs[0].1 = "α".to_owned();
    odd.cuts.push(cut("", rect(9000, 9000, 9100, 9100), "α"));
    let (found, _) = findings(&[odd], &Statements::default());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item, "α: via");
}

/// A cut that the rows drew by its size is accepted with a reason that
/// names what holds it; a statement whose nets cover it gives its reason
/// instead.
#[test]
fn a_cut_that_a_size_sets() {
    let key = (
        String::new(),
        String::new(),
        text("via"),
        rect(100, 100, 200, 200),
    );
    let mut statements = Statements::default();
    statements.sized.insert(
        key,
        Sized {
            device: text("MD3"),
            terminal: text("source"),
        },
    );
    let (found, stated) = findings(&[layer()], &statements);
    assert!(found.is_empty());
    assert_eq!(
        stated,
        [Stated {
            item: text("a: via"),
            cuts: 1,
            why: text("MD3's source holds one via at its width: widen it for a second"),
            at: vec![],
            singles: vec![rect(100, 100, 200, 200)],
        }]
    );
    statements.stated.insert(
        (String::new(), String::new()),
        HashMap::from([(text("a"), text("a bias line"))]),
    );
    let (_, stated) = findings(&[layer()], &statements);
    assert_eq!(stated[0].why, text("a bias line"));
}

/// The reason of each part that a size sets.
#[test]
fn a_size_s_reasons() {
    let reason = |device: &str, terminal: &str| {
        Sized {
            device: text(device),
            terminal: text(terminal),
        }
        .reason("mcon")
    };
    assert_eq!(
        reason("MD3", "drain"),
        "MD3's drain holds one mcon at its width: widen it for a second"
    );
    assert_eq!(
        reason("X1:MD3", "source"),
        "X1:MD3's source holds one mcon at its width: widen it for a second"
    );
    assert_eq!(
        reason("", "dummy"),
        "a dummy's region holds one mcon at its width, its row's end group's: widen that for \
         a second"
    );
    assert_eq!(
        reason("M1", "butted tap"),
        "M1's butted tap holds one mcon at its width: widen it for a second"
    );
    assert_eq!(
        reason("ground", "tap"),
        "tap row ground holds one mcon at its length: lengthen it for a second"
    );
    assert_eq!(
        reason("R1", "a"),
        "R1's head a holds one mcon at its width: widen it for a second"
    );
}

/// A finding names the routing's vias that drew its single cuts, where
/// the cell records them, each once and sorted, each with its drawing and
/// its net there, and counts those that no via drew by their drawing and
/// their net there; an accepted cut names none.
#[test]
fn a_finding_names_the_vias_that_drew_it() {
    // Top's net a, by its cut at the bottom and a via's, and X1's net d,
    // which top names a, by two that no via drew and a via's.
    let mut five = layer();
    for (y, path, net) in [(5100, "", "a"), (9100, "X1", "d"), (13100, "X1", "d")] {
        let mut drawn = cut(path, rect(100, y, 200, y + 100), net);
        drawn.named = text("a");
        five.cuts.push(drawn);
        five.lows[0]
            .1
            .push((rect(0, y - 100, 1000, y + 200), text("a")));
        five.highs
            .push((rect(0, y - 100, 1000, y + 200), text("a")));
    }
    let mut child = cut("X1", rect(100, 17100, 200, 17200), "d");
    child.named = text("a");
    five.cuts.push(child);
    five.lows[0]
        .1
        .push((rect(0, 17000, 1000, 17300), text("a")));
    five.highs.push((rect(0, 17000, 1000, 17300), text("a")));
    let via = |name: &str, block: &str, subcell: &str, net: &str| Via {
        name: text(name),
        block: text(block),
        subcell: text(subcell),
        net: text(net),
        ..Default::default()
    };
    let mut statements = Statements::default();
    for (path, at, drawn) in [
        (
            "X1",
            rect(100, 17100, 200, 17200),
            via("t_b.d/m1.2.via", "X1", "", "d"),
        ),
        (
            "",
            rect(100, 100, 200, 200),
            via("t_a.a/m1.1.via", "", "", "a"),
        ),
    ] {
        statements
            .vias
            .insert((text(path), String::new(), text("via"), at), drawn);
    }
    let (found, _) = findings(&[five.clone()], &statements);
    assert_eq!(
        found[0].vias,
        [
            via("t_a.a/m1.1.via", "", "", "a"),
            via("t_b.d/m1.2.via", "X1", "", "d")
        ]
    );
    let unnamed = |block: &str, net: &str, cuts: usize| Unnamed {
        block: text(block),
        subcell: String::new(),
        net: text(net),
        cuts,
        ..Default::default()
    };
    assert_eq!(
        found[0].unnamed,
        [unnamed("", "a", 1), unnamed("X1", "d", 2)]
    );
    let (found, _) = findings(&[layer()], &Statements::default());
    assert!(found[0].vias.is_empty());
    assert_eq!(found[0].unnamed, [unnamed("", "a", 1)]);
    for (path, net) in [("", "a"), ("X1", "d")] {
        statements.stated.insert(
            (text(path), String::new()),
            HashMap::from([(text(net), text("a bias line"))]),
        );
    }
    let (found, stated) = findings(&[five], &statements);
    assert!(found.is_empty());
    assert_eq!(stated[0].cuts, 5);
}

/// The vias of a net that statements already name where a statement of the
/// net whole would state it: a stick diagram's drawing's own, by their
/// names; a procedural layout's every drawing's of the block, by their `at`
/// entries, a subcell's path, `/` and the name; of no other block or net.
#[test]
fn the_stated_vias_are_those_of_the_net_s_reach() {
    let mut statements = Statements::default();
    for (block, scope, net, via) in [
        ("X1", "", "clk", "a"),
        ("X1", "first", "clk", "b"),
        ("X1", "first/inner", "clk", "c"),
        ("X1", "first", "d", "f"),
        ("X2", "", "clk", "e"),
    ] {
        statements
            .stated_vias
            .entry((text(block), text(scope), text(net)))
            .or_default()
            .insert(text(via));
    }
    assert_eq!(stated_at(&statements, "X1", "", "clk", false), ["a"]);
    assert_eq!(stated_at(&statements, "X1", "first", "clk", false), ["b"]);
    assert_eq!(
        stated_at(&statements, "X1", "second", "clk", true),
        ["a", "first/b", "first/inner/c"]
    );
    assert!(stated_at(&statements, "X3", "", "clk", true).is_empty());
}
