//! The redundant cuts' single cuts, their statements and their words, on
//! layers made up for them. redundant_cuts_fixtures_test holds the rest, on
//! cells that the layout draws.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn text(name: &str) -> Text {
    name.as_bytes().to_vec()
}

fn cut(path: &str, rect: Rect, net: &str) -> Cut {
    Cut {
        path: text(path),
        scope: Text::new(),
        rect,
        net: text(net),
        named: if path.is_empty() {
            text(net)
        } else {
            text(&format!("{path}/{net}"))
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
    assert_eq!(found[0].item, b"a: via");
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
        (Text::new(), Text::new()),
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
            Text::new(),
            Text::new(),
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
        (Text::new(), Text::new()),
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

/// A net that isn't UTF-8, Python's lone surrogate as "surrogatepass"
/// writes it, joins its shapes as any other, and names its item by its
/// bytes; one on a cut that lands on nothing is never read.
#[test]
fn a_net_past_utf8() {
    let surrogate = vec![0xed, 0xa0, 0x80];
    let mut odd = layer();
    for c in &mut odd.cuts {
        if c.net == b"a" {
            c.net = surrogate.clone();
            c.named = surrogate.clone();
        }
    }
    odd.lows[0].1[0].1 = surrogate.clone();
    odd.highs[0].1 = surrogate.clone();
    odd.cuts.push(Cut {
        net: surrogate.clone(),
        named: surrogate.clone(),
        ..cut("", rect(9000, 9000, 9100, 9100), "")
    });
    let (found, _) = findings(&[odd], &Statements::default());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].item, [surrogate, b": via".to_vec()].concat());
}
