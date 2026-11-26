//! The routing over resistors' shares, words and ranking on strips and
//! conductors made up for them, its arithmetic at the edges of 64 and 128
//! bits, and the work that many strips and conductors cost.
//! resistor_routing_test holds the rest, through the binding, on cells that
//! the layout draws.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn strip(item: &str, body: Rect, own: &[&str]) -> Strip {
    Strip {
        item: item.as_bytes().to_vec(),
        body,
        own: own.iter().map(|n| n.as_bytes().to_vec()).collect(),
    }
}

fn conductor(layer: &str, rect: Rect, net: &str) -> Conductor {
    Conductor {
        layer: layer.to_owned(),
        rect,
        net: net.as_bytes().to_vec(),
    }
}

fn layers() -> Vec<String> {
    ["diff", "tap", "poly", "li", "met1"]
        .map(str::to_owned)
        .to_vec()
}

fn words(found: &[Finding]) -> Vec<(String, String)> {
    found
        .iter()
        .map(|f| {
            (
                String::from_utf8(f.item.clone()).unwrap(),
                String::from_utf8(f.context.clone()).unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_strip_under_and_over_other_nets() {
    let strips = [
        strip("R1", rect(0, 0, 1000, 4000), &["a", "b"]),
        strip("R2", rect(5000, 0, 6000, 4000), &["c", "d"]),
    ];
    let conductors = [
        // Over R1, its own net's, which is no finding.
        conductor("met1", rect(0, 0, 1000, 4000), "a"),
        // Over a quarter of R1, two nets of met1 and li's.
        conductor("met1", rect(0, 0, 1000, 500), "x"),
        conductor("met1", rect(0, 500, 1000, 1000), "w"),
        conductor("li", rect(0, 0, 1000, 1000), "y"),
        // Under R1, a tenth, diffusion.
        conductor("diff", rect(0, 3600, 1000, 4000), "z"),
        // Under all of R2.
        conductor("li", rect(4000, -1000, 7000, 5000), "v"),
    ];
    let found = findings(&strips, &conductors, &layers()).unwrap();
    assert_eq!(
        words(&found),
        [
            (
                "R2".to_owned(),
                "100 % of a strip's body under li of v".to_owned()
            ),
            (
                "R1".to_owned(),
                "35 % of a strip's body under li of y and met1 of w, x and over diff of z"
                    .to_owned()
            ),
        ]
    );
    assert_eq!((found[1].x_um, found[1].y_um), (0.5, 2.0));
}

/// An item's worst strip, of two.
#[test]
fn an_items_worst_strip() {
    let strips = [
        strip("R1", rect(0, 0, 1000, 1000), &[]),
        strip("R1", rect(5000, 0, 6000, 1000), &[]),
    ];
    let conductors = [
        conductor("met1", rect(0, 0, 100, 1000), "x"),
        conductor("met1", rect(5000, 0, 5500, 1000), "x"),
    ];
    let found = findings(&strips, &conductors, &layers()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(words(&found)[0].1, "50 % of a strip's body under met1 of x");
}

/// A net that isn't UTF-8, Python's lone surrogate as "surrogatepass"
/// writes it, is a net as any other, in the words as its bytes.
#[test]
fn a_net_past_utf8() {
    let surrogate = vec![0xed, 0xa0, 0x80];
    let strips = [strip("R1", rect(0, 0, 1000, 1000), &[])];
    let conductors = [Conductor {
        layer: "met1".to_owned(),
        rect: rect(0, 0, 1000, 1000),
        net: surrogate.clone(),
    }];
    let found = findings(&strips, &conductors, &layers()).unwrap();
    assert!(found[0].context.ends_with(&surrogate));
}

/// A wire from the far left of 64 bits over half a strip: its width past
/// 64 bits is no matter, half the strip covered, as the base found it.
#[test]
fn a_wire_wider_than_64_bits() {
    let strips = [strip("R1", rect(0, 0, 100, 10), &["a", "b"])];
    let conductors = [conductor("met1", rect(i64::MIN, 0, 200, 5), "x")];
    let found = findings(&strips, &conductors, &layers()).unwrap();
    assert_eq!(words(&found)[0].1, "50 % of a strip's body under met1 of x");
}

/// A strip nearly as wide as the plane of 64 bits, covered whole: its
/// area passes 128 bits, which the Python's `union_area` refused.
#[test]
fn a_union_past_128_bits_is_refused() {
    let outer = rect(i64::MIN + 10, i64::MIN + 10, i64::MAX - 11, i64::MAX - 11);
    let strips = [strip("R1", outer, &["a", "b"])];
    let conductors = [conductor("met1", outer, "wire")];
    assert_eq!(
        findings(&strips, &conductors, &layers()),
        Err(AreaPast128Bits)
    );
}

/// A share of a body 2^62 nm square, the covered part `w` nm wide: Python
/// rounds 100 * w * 2^62 / 2^124 once, `100 * w`'s nearest float over
/// 2^62. About where it reads 10.15 %, the float of the covered area, times
/// 100, rounded twice, crosses a word apart; the share never does.
#[test]
fn a_share_is_rounded_once() {
    let span: i128 = 1 << 62;
    let middle = span * 1015 / 10_000;
    let mut twice_apart = false;
    for w in middle - 4096..=middle + 4096 {
        let (covered, area) = (w * span, (span * span) as u128);
        let exact = (100 * w) as f64 / span as f64;
        assert_eq!(share(covered, area), exact, "{w}");
        let twice = 100.0 * covered as f64 / area as f64;
        twice_apart |= share_words(twice) != share_words(exact);
    }
    assert!(twice_apart, "a width where rounding twice reads otherwise");
}

/// A thousand strips in a row, each crossed by a conductor of its own, and
/// a rail along them all: each strip reads the two that meet it, and the
/// sweep a few steps for each, where the Python held each strip to every
/// conductor, a million.
#[test]
fn each_strip_reads_the_conductors_near_it() {
    let n = 1000;
    let strips: Vec<Strip> = (0..n)
        .map(|i| {
            strip(
                &format!("R{i}"),
                rect(i * 200_000, 0, i * 200_000 + 1000, 4000),
                &[],
            )
        })
        .collect();
    let mut conductors: Vec<Conductor> = (0..n)
        .map(|i| conductor("met1", rect(i * 200_000, 0, i * 200_000 + 1000, 100), "x"))
        .collect();
    conductors.push(conductor("met1", rect(0, 3900, n * 200_000, 4000), "rail"));
    COUNT.with(|c| c.set(0));
    let found = findings(&strips, &conductors, &layers()).unwrap();
    assert_eq!(found.len(), n as usize);
    let read = COUNT.with(std::cell::Cell::get);
    assert!(read >= 2 * n as usize, "read {read}");
    assert!(read <= 60 * n as usize, "read {read}");
}

/// A thousand strips and a thousand long conductors beside them, none
/// meeting any: the sweep's steps a few for each, where an index that held
/// the long conductors apart read every one for each strip, a million.
#[test]
fn long_conductors_apart_cost_their_count() {
    let n = 1000;
    let strips: Vec<Strip> = (0..n)
        .map(|i| {
            strip(
                &format!("R{i}"),
                rect(i * 200_000, 0, i * 200_000 + 1000, 1000),
                &[],
            )
        })
        .collect();
    let conductors: Vec<Conductor> = (0..n)
        .map(|i| {
            conductor(
                "met1",
                rect(i * 200_000, 2000, i * 200_000 + 110_000, 3000),
                "other",
            )
        })
        .collect();
    COUNT.with(|c| c.set(0));
    assert_eq!(findings(&strips, &conductors, &layers()), Ok(vec![]));
    let read = COUNT.with(std::cell::Cell::get);
    assert!(read >= 4 * n as usize, "read {read}");
    assert!(read <= 60 * n as usize, "read {read}");
}

/// Two hundred strips in a row, each under two hundred conductors of its
/// own net, which cross them all: forty thousand pairs meet, and none is
/// kept, as the Python held one strip's at a time.
#[test]
fn own_nets_are_never_kept() {
    let n = 200;
    let strips: Vec<Strip> = (0..n)
        .map(|i| {
            strip(
                &format!("R{i}"),
                rect(i * 2000, 0, i * 2000 + 1000, 4000),
                &["a"],
            )
        })
        .collect();
    let conductors: Vec<Conductor> = (0..n)
        .map(|k| conductor("met1", rect(0, k * 20, n * 2000, k * 20 + 10), "a"))
        .collect();
    COUNT.with(|c| c.set(0));
    KEPT.with(|c| c.set(0));
    assert_eq!(findings(&strips, &conductors, &layers()), Ok(vec![]));
    assert!(COUNT.with(std::cell::Cell::get) >= (n * n) as usize);
    assert_eq!(KEPT.with(std::cell::Cell::get), 0);
}
