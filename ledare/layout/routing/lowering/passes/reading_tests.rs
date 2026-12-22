// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What one lowering reads of its graph, with fields derived below, of
//! the same request on both PDKs: two rows, a tap row's rail continued to
//! the cell's edge, a landing on a track, a width and a spacing with its
//! least spaces, and native area asked of two pins, the one met and the
//! other not asked; what moves with its rows; and its refusals, the first
//! that it meets: a pin's native area unmet, the graph's straight runs in a
//! cycle, a landing on no via, off its track's layer or on no run, a width
//! of an odd number of grid steps and a spacing of no net; a segment from a
//! pin to the via at it, which meets its point once; the rails' heights
//! said only where widths are stated; and an export's parts, a rail's pin
//! and the segment that continues it read, and refused where a member is
//! no rail's, continues none, is missing from the graph, is on another
//! net, comes twice, or leaves a gap, or where no pin of the rail is among
//! them, its members are of two rails of its net, or it takes its run.

use lowering_rust_proto::ledare::lowering;

#[path = "../testing/request_testing.rs"]
mod request_testing;

use request_testing::graph::pin::NativeArea;
use request_testing::graph::segment::Direction::{RIGHT, UP};
use request_testing::{junction, pin, request, rich, segment, via};

use super::*;

fn pairs<'a, V: std::fmt::Display + 'a>(items: impl Iterator<Item = (&'a String, V)>) -> String {
    items
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn keys<V>(map: &Ordered<String, V>) -> String {
    map.iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn shape_text(s: &Shape) -> String {
    let r = &s.rect;
    format!(
        "{} {} ({}, {}, {}, {})",
        s.layer, s.net, r.x0, r.y0, r.x1, r.y1
    )
}

fn names(segments: &[Segment]) -> String {
    segments
        .iter()
        .map(|s| s.name.as_str())
        .collect::<Vec<_>>()
        .join(",")
}

/// What `read` and `rows_held` give of `m`, as text.
fn read_text(m: &lowering::Request) -> String {
    let req = request(m);
    let tech = Tech::new(req.rules.clone()).expect("rules");
    let found = read(&req, &req.graph, &req.pins, req.objects.as_ref(), &tech)
        .and_then(|r| rows_held(&req, &r.graph, &req.pins, &r.objects, true).map(|h| (r, h)));
    let (r, h) = match found {
        Ok(found) => found,
        Err(Error::Layout(text)) => return format!("refused LayoutError: {text}"),
        Err(Error::RunCycle) => {
            return format!(
                "refused ConstraintError: {}",
                conflicts::Held::RunCycle.text("")
            );
        }
        Err(Error::Rules(error)) => return format!("rules: {error}"),
    };
    let track = |t: &Track| {
        let run = t.run.as_deref().map_or_else(|| "-".to_string(), names);
        format!("{run} {} {}", t.ends.0, t.ends.1)
    };
    [
        format!("names {}", r.names.join(" ")),
        format!("nodes {}", keys(&r.nodes)),
        format!("alias {}", pairs(r.alias.iter())),
        format!("nets {}", pairs(r.nets.iter())),
        format!("landings {}", keys(&r.landings)),
        format!(
            "continued {}",
            pairs(r.continued.iter().map(|(s, v)| (s, v.join(","))))
        ),
        format!(
            "segments {}",
            pairs(r.graph.segments.iter().map(|s| (&s.name, s.width)))
        ),
        format!("objects {}", keys(&r.objects)),
        format!(
            "stated {}",
            r.stated.iter().cloned().collect::<Vec<_>>().join(" ")
        ),
        format!(
            "widened_by {}",
            r.widened_by
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!(
            "runs {}",
            r.runs
                .iter()
                .map(|run| names(run))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!(
            "tracks {}",
            r.tracks
                .iter()
                .map(|(n, t)| format!("{n}={}", track(t)))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!(
            "joined {}",
            r.joined
                .iter()
                .map(|((a, b), layers)| format!(
                    "{a}+{b}={}",
                    layers.iter().cloned().collect::<Vec<_>>().join(",")
                ))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!(
            "rails {}",
            r.rails.iter().cloned().collect::<Vec<_>>().join(" ")
        ),
        format!(
            "incident {}",
            r.incident
                .iter()
                .map(|(k, v)| format!("{k}={}", names(v)))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!(
            "native_area {}",
            r.native_area
                .iter()
                .map(|(n, l)| format!("{n}/{l}"))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        format!(
            "kept {}",
            r.kept
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!(
            "asked {}",
            r.spaced
                .entries()
                .map(|((nets, layer), l)| format!(
                    "{}/{layer}={} by {}",
                    nets.join("+"),
                    l.distance,
                    l.by
                ))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!("drawn {}", pairs(r.spaced.drawn.iter())),
        format!(
            "least {}",
            r.spaced
                .least
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!("rows_at {}", pairs(h.rows_at.iter())),
        format!("pin_rows {}", pairs(h.pin_rows.iter())),
        format!("object_rows {}", pairs(h.object_rows.iter())),
        format!("pin_frames {}", pairs(h.pin_frames.iter())),
        format!("object_frames {}", pairs(h.object_frames.iter())),
        format!(
            "shape_rows {}",
            h.shape_rows
                .iter()
                .map(|(s, v)| format!("{}={v}", shape_text(s)))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!(
            "shape_frames {}",
            h.shape_frames
                .iter()
                .map(|(s, v)| format!("{}={v}", shape_text(s)))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!("row_names {}", h.row_names.join(" ")),
        format!("free_rows {}", h.free_rows.join(" ")),
    ]
    .join("\n")
}

type Edit = fn(&mut lowering::Request);

fn graph(m: &mut lowering::Request) -> &mut request_testing::graph::Graph {
    m.graph.get_or_insert_default()
}

fn cases() -> Vec<(&'static str, &'static str, Edit)> {
    vec![
        ("rich sky130A", "sky130A", |_| {}),
        ("rich gf180mcuD", "gf180mcuD", |_| {}),
        ("native area unmet", "sky130A", |m| {
            graph(m).nodes.push(pin("pc", "pb", NativeArea::REQUIRED))
        }),
        ("native area not contained", "sky130A", |m| {
            if let Some(Kind::Pin(pa)) = &mut graph(m).nodes[0].kind {
                pa.native_area = buffa::EnumValue::from(NativeArea::AUTO);
            }
            let shapes = &mut m.placed.get_or_insert_default().shapes;
            let at = shapes.len() - 2;
            shapes[at].rect.get_or_insert_default().x1 = -1100;
        }),
        ("a run cycle", "sky130A", |m| {
            let g = graph(m);
            g.nodes.push(junction("p", "m2", false));
            g.nodes.push(junction("q", "m2", false));
            g.segments.push(segment("h", "m2", "u", "p", UP, 0, false));
            g.segments
                .push(segment("y1", "m2", "p", "q", RIGHT, 0, false));
            g.segments
                .push(segment("y2", "m2", "q", "p", RIGHT, 0, false));
        }),
        ("a landing on no via", "sky130A", |m| {
            graph(m)
                .nodes
                .push(via("M", "m2", "m3", None, Some(("v", "pa"))))
        }),
        ("a landing off its track's layer", "sky130A", |m| {
            graph(m)
                .nodes
                .push(via("M", "m3", "m4", None, Some(("u", "v"))))
        }),
        ("a landing on no run", "sky130A", |m| {
            graph(m)
                .nodes
                .push(via("M", "m1", "m2", None, Some(("u", "v"))))
        }),
        ("an odd width", "sky130A", |m| graph(m).widths[0].nm = 405),
        ("a spacing of no net", "sky130A", |m| {
            graph(m).spacings[0].b = vec!["nothing".into()]
        }),
        ("a segment from a pin to its via", "sky130A", |m| {
            graph(m)
                .segments
                .push(segment("s", "m1", "pa", "v", UP, 0, false))
        }),
        ("no widths", "sky130A", |m| graph(m).widths.clear()),
        ("an export of a rail's pieces and its pin", "sky130A", |m| {
            export_parts(m, "vss", "c", &["r"])
        }),
        (
            "an export of a straight run's segments in turn",
            "sky130A",
            |m| export_parts(m, "x", "w", &["z"]),
        ),
        ("an export of two straight runs' segments", "sky130A", |m| {
            export_parts(m, "x", "w", &["t"])
        }),
        (
            "an export of a straight run's segments with one between",
            "sky130A",
            |m| {
                split_wire(m);
                export_parts(m, "x", "w", &["z2"])
            },
        ),
        ("an export's part that is no rail's", "sky130A", |m| {
            export_parts(m, "vss", "c", &["r", "pa"])
        }),
        ("an export's part that continues no rail", "sky130A", |m| {
            export_parts(m, "vss", "c", &["r", "z"])
        }),
        ("an export's part that the graph lacks", "sky130A", |m| {
            export_parts(m, "vss", "c", &["r", "nothing"])
        }),
        ("an export's parts on another net", "sky130A", |m| {
            export_parts(m, "x", "c", &["r"])
        }),
        ("an export's part twice", "sky130A", |m| {
            export_parts(m, "vss", "c", &["r", "c"])
        }),
        ("an export's parts with a member missing", "sky130A", |m| {
            split_continuation(m);
            export_parts(m, "vss", "c2", &["r"])
        }),
        (
            "an export's parts with no pin of the rail",
            "sky130A",
            |m| {
                split_continuation(m);
                export_parts(m, "vss", "c", &["c2"])
            },
        ),
        (
            "an export's parts of two rails of its net",
            "sky130A",
            |m| {
                second_rail(m);
                export_parts(m, "vss", "c", &["r", "r2"])
            },
        ),
        ("an export's parts with its run", "sky130A", |m| {
            export_parts(m, "vss", "c", &["r"]);
            graph(m).exports.last_mut().expect("the export").run = true;
        }),
        (
            "an export's parts with its run, a pin first",
            "sky130A",
            |m| {
                export_parts(m, "vss", "r", &["c"]);
                graph(m).exports.last_mut().expect("the export").run = true;
            },
        ),
    ]
}

/// `m`'s upper row with a rail of its own, `upper.rail`, of vss on m1 as
/// `tap.rail` is, a pin of the request, and r2, a pin of it.
fn second_rail(m: &mut lowering::Request) {
    use placed_rust_proto::ledare::rows as placed;
    let at = request_testing::rect(-1000, 2000, 1000, 2340);
    let rail = request_testing::shape("m1", "vss", at.clone());
    let rows = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    let upper = rows
        .rows
        .iter_mut()
        .find(|r| r.name == "upper")
        .expect("the upper row");
    upper.rail = buffa::MessageField::some(placed::Contact {
        name: "upper.rail".into(),
        shape: buffa::MessageField::some(rail.clone()),
        region: buffa::MessageField::some(at),
        kind: buffa::EnumValue::from(placed::contact::Kind::RAIL),
        ..Default::default()
    });
    m.pins
        .push(request_testing::request_pin("upper.rail", rail));
    graph(m)
        .nodes
        .push(pin("r2", "upper.rail", NativeArea::OFF));
}

/// `m`'s graph exporting `segment` with `parts` as one pin of `net`.
fn export_parts(m: &mut lowering::Request, net: &str, segment: &str, parts: &[&str]) {
    graph(m).exports.push(request_testing::graph::Export {
        net: net.into(),
        segment: segment.into(),
        parts: parts.iter().map(|p| p.to_string()).collect(),
        ..Default::default()
    });
}

/// `m`'s continuation of the rail, c, from r to the edge, in two: c from r
/// to a junction, m, and c2 on from there to the edge, both continuing it.
/// z split at a junction n of its own into z, from u to n, and z2, from n
/// to k: x's straight run w, z, z2, three segments in turn.
fn split_wire(m: &mut lowering::Request) {
    let g = graph(m);
    g.nodes.push(junction("n", "m2", false));
    let z = g.segments.iter_mut().find(|s| s.name == "z").expect("z");
    z.end = "n".into();
    g.segments
        .push(segment("z2", "m2", "n", "k", RIGHT, 0, false));
}

fn split_continuation(m: &mut lowering::Request) {
    let g = graph(m);
    g.nodes.push(junction("m", "m1", false));
    let c = g.segments.iter_mut().find(|s| s.name == "c").expect("c");
    c.end = "m".into();
    g.segments
        .push(segment("c2", "m1", "m", "e", RIGHT, 0, true));
}

/// Graph bindings and refusals, derived case by case.
// Derive the shared fields from rich()'s graph and native shapes:
// Names=nodes pa,pb,v,u,r,e,L,j,k, then segments w,c,t,z, then objects
// row.upper,R1.a. Pins self-alias; vias at pins alias v=pa,u=pb; other
// points alias themselves. Components: c connects r,e on vss; w,z and
// L's landing plus t connect all others on x. Nets are reported in the
// component traversal's sorted order. L is the only landing, r the
// only native rail pin. c continues tap.rail on m1; its height is
// -230-(-570)=340. Width wide sets every x wire w,t,z to 400; c stays
// 340. stated sorts t,w,z, while widened_by follows segment order w,t,z,
// then native.tap.rail. Runs concatenate collinear w,z; c and t each
// form a run. L is on the w,z track from v to u; these three pairwise
// joins all share m2. Incidence follows endpoints after aliases: pa:w,
// pb:w,z, r:c, e:c, L:t, j:t, k:z. Extra s from pa to v meets pa
// only once after aliasing, not twice, and forms its own run.
// Native area: pa's 400x2000 window is contained in same-net m1
// [-1300,-700]x[-900,1300], area 600*2200=1320000 nm^2. This meets
// SKY130 m1 area=83000 and GF180 m1 area=144400. pb has no covering
// rectangle and is AUTO, not REQUIRED, so only pa/m1 is returned.
// Spacing apart multiplies each upper metal's least space by 2:
// SKY130 m2..m5 = 2*(140,300,300,1600)=(280,600,600,3200);
// GF180 = 2*(280,280,280,460)=(560,560,560,920). Labels name apart.
// GF180 relaxed spaces add 10 percent rounded up to 5 nm:
// 230+25=255, 280+30=310 (m2,m3,m4), 460+50=510; SKY130 has none.
// kept retains only the graph's spacing statement, least only its
// allow_min_space statement (the unrelated no_widening is excluded).
// Rows stay at upper=120,tap=-400; only rail pin r fits tap's envelope,
// only object row.upper anchors upper. pa/pb span outside both; R1.a's
// y=0..400 fits neither. No frames or shape owners are declared. Names
// are upper,tap; with gaps free only upper moves (bottom tap stays).
// Each successful variant below changes only the stated fields; each
// refusal follows its named rule before any later stage can run.
const EXPECTED: &[(&str, &str)] = &[
    // All fields derive from the graph, windows and SKY130 figures above.
    (
        "rich sky130A",
        "names pa pb v u r e L j k w c t z row.upper R1.a\nnodes pa pb v u r e L j k\nalias pa=pa pb=pb v=pa u=pb r=r e=e L=L j=j k=k\nnets L=x j=x k=x pa=x pb=x u=x v=x e=vss r=vss\nlandings L\ncontinued c=tap.rail\nsegments w=400 c=340 t=400 z=400\nobjects row.upper R1.a\nstated t w z\nwidened_by w=0.4 um wide by width wide; t=0.4 um wide by width wide; z=0.4 um wide by width wide; native.tap.rail=0.34 um tall\nruns w,z; c; t\ntracks L=w,z v u\njoined u+v=m2; L+v=m2; L+u=m2\nrails r\nincident pa=w; pb=w,z; r=c; e=c; L=t; j=t; k=z\nnative_area pa/m1\nkept spacing(\"vss\", \"x\", times=2)\nasked vss+x/m2=280 by spacing apart; vss+x/m3=600 by spacing apart; vss+x/m4=600 by spacing apart; vss+x/m5=3200 by spacing apart\ndrawn \nleast allow_min_space(nets=(\"x\", \"vss\"), layers=\"m3\", why='the least')\nrows_at $row.upper=120 $row.tap=-400\npin_rows r=$row.tap\nobject_rows row.upper=$row.upper\npin_frames \nobject_frames \nshape_rows \nshape_frames \nrow_names $row.upper $row.tap\nfree_rows $row.upper",
    ),
    // Same graph and coordinates; substitute the GF180 spaces and areas above.
    (
        "rich gf180mcuD",
        "names pa pb v u r e L j k w c t z row.upper R1.a\nnodes pa pb v u r e L j k\nalias pa=pa pb=pb v=pa u=pb r=r e=e L=L j=j k=k\nnets L=x j=x k=x pa=x pb=x u=x v=x e=vss r=vss\nlandings L\ncontinued c=tap.rail\nsegments w=400 c=340 t=400 z=400\nobjects row.upper R1.a\nstated t w z\nwidened_by w=0.4 um wide by width wide; t=0.4 um wide by width wide; z=0.4 um wide by width wide; native.tap.rail=0.34 um tall\nruns w,z; c; t\ntracks L=w,z v u\njoined u+v=m2; L+v=m2; L+u=m2\nrails r\nincident pa=w; pb=w,z; r=c; e=c; L=t; j=t; k=z\nnative_area pa/m1\nkept spacing(\"vss\", \"x\", times=2)\nasked vss+x/m2=560 by spacing apart; vss+x/m3=560 by spacing apart; vss+x/m4=560 by spacing apart; vss+x/m5=920 by spacing apart\ndrawn m1=255 m2=310 m3=310 m4=310 m5=510\nleast allow_min_space(nets=(\"x\", \"vss\"), layers=\"m3\", why='the least')\nrows_at $row.upper=120 $row.tap=-400\npin_rows r=$row.tap\nobject_rows row.upper=$row.upper\npin_frames \nobject_frames \nshape_rows \nshape_frames \nrow_names $row.upper $row.tap\nfree_rows $row.upper",
    ),
    // pc sources pb, whose window has no containing rectangle, but requests
    // REQUIRED: reject pc.
    (
        "native area unmet",
        "refused LayoutError: pc: native area needs a containing same-net metal rectangle meeting minimum area",
    ),
    // pa becomes AUTO; changing native metal x1 to -1100 excludes window x1=-800,
    // so native_area becomes empty, other fields stay.
    (
        "native area not contained",
        "names pa pb v u r e L j k w c t z row.upper R1.a\nnodes pa pb v u r e L j k\nalias pa=pa pb=pb v=pa u=pb r=r e=e L=L j=j k=k\nnets L=x j=x k=x pa=x pb=x u=x v=x e=vss r=vss\nlandings L\ncontinued c=tap.rail\nsegments w=400 c=340 t=400 z=400\nobjects row.upper R1.a\nstated t w z\nwidened_by w=0.4 um wide by width wide; t=0.4 um wide by width wide; z=0.4 um wide by width wide; native.tap.rail=0.34 um tall\nruns w,z; c; t\ntracks L=w,z v u\njoined u+v=m2; L+v=m2; L+u=m2\nrails r\nincident pa=w; pb=w,z; r=c; e=c; L=t; j=t; k=z\nnative_area \nkept spacing(\"vss\", \"x\", times=2)\nasked vss+x/m2=280 by spacing apart; vss+x/m3=600 by spacing apart; vss+x/m4=600 by spacing apart; vss+x/m5=3200 by spacing apart\ndrawn \nleast allow_min_space(nets=(\"x\", \"vss\"), layers=\"m3\", why='the least')\nrows_at $row.upper=120 $row.tap=-400\npin_rows r=$row.tap\nobject_rows row.upper=$row.upper\npin_frames \nobject_frames \nshape_rows \nshape_frames \nrow_names $row.upper $row.tap\nfree_rows $row.upper",
    ),
    // The UP h followed by RIGHT y1,y2 makes a directed straight-run cycle
    // p->q->p; reject before binding tracks.
    (
        "a run cycle",
        "refused ConstraintError: contradictory geometry: directed straight-run cycle",
    ),
    // M lands between v and pa: pa is not a via.
    (
        "a landing on no via",
        "refused LayoutError: M: a landing stands on a track between two of its vias, at no pin or junction",
    ),
    // M bottom m3 cannot run on the u endpoint that stops at m2.
    (
        "a landing off its track's layer",
        "refused LayoutError: M: lands on a track of m3, which u doesn't reach",
    ),
    // u,v both reach m1, but their only connecting straight run w,z is m2; refuse
    // missing m1 run.
    (
        "a landing on no run",
        "refused LayoutError: M: lands on a track of m1 from u to v, but no straight run of m1 joins them",
    ),
    // 405/5=81 odd grid steps, so centred wire edges cannot both lie on grid.
    (
        "an odd width",
        "refused LayoutError: width wide: 0.405 um is an odd number of sky130A's 5 nm grid steps, which a wire centred on its points can't be",
    ),
    // nothing is absent from the graph, supplied pins and placed nets.
    (
        "a spacing of no net",
        "refused LayoutError: spacing apart: nothing is no net of the graph, its pins or what is drawn before it",
    ),
    // Append s width=0 on m1, a separate run; alias v=pa collapses both ends into
    // one incident entry pa=w,s.
    (
        "a segment from a pin to its via",
        "names pa pb v u r e L j k w c t z s row.upper R1.a\nnodes pa pb v u r e L j k\nalias pa=pa pb=pb v=pa u=pb r=r e=e L=L j=j k=k\nnets L=x j=x k=x pa=x pb=x u=x v=x e=vss r=vss\nlandings L\ncontinued c=tap.rail\nsegments w=400 c=340 t=400 z=400 s=0\nobjects row.upper R1.a\nstated t w z\nwidened_by w=0.4 um wide by width wide; t=0.4 um wide by width wide; z=0.4 um wide by width wide; native.tap.rail=0.34 um tall\nruns w,z; c; t; s\ntracks L=w,z v u\njoined u+v=m2; L+v=m2; L+u=m2\nrails r\nincident pa=w,s; pb=w,z; r=c; e=c; L=t; j=t; k=z\nnative_area pa/m1\nkept spacing(\"vss\", \"x\", times=2)\nasked vss+x/m2=280 by spacing apart; vss+x/m3=600 by spacing apart; vss+x/m4=600 by spacing apart; vss+x/m5=3200 by spacing apart\ndrawn \nleast allow_min_space(nets=(\"x\", \"vss\"), layers=\"m3\", why='the least')\nrows_at $row.upper=120 $row.tap=-400\npin_rows r=$row.tap\nobject_rows row.upper=$row.upper\npin_frames \nobject_frames \nshape_rows \nshape_frames \nrow_names $row.upper $row.tap\nfree_rows $row.upper",
    ),
    // Clearing widths leaves w,t,z at unspecified 0; c still continues the 340 nm
    // rail. stated and widened_by are empty, including the native rail note, which
    // is emitted only while reading widths.
    (
        "no widths",
        "names pa pb v u r e L j k w c t z row.upper R1.a\nnodes pa pb v u r e L j k\nalias pa=pa pb=pb v=pa u=pb r=r e=e L=L j=j k=k\nnets L=x j=x k=x pa=x pb=x u=x v=x e=vss r=vss\nlandings L\ncontinued c=tap.rail\nsegments w=0 c=340 t=0 z=0\nobjects row.upper R1.a\nstated \nwidened_by \nruns w,z; c; t\ntracks L=w,z v u\njoined u+v=m2; L+v=m2; L+u=m2\nrails r\nincident pa=w; pb=w,z; r=c; e=c; L=t; j=t; k=z\nnative_area pa/m1\nkept spacing(\"vss\", \"x\", times=2)\nasked vss+x/m2=280 by spacing apart; vss+x/m3=600 by spacing apart; vss+x/m4=600 by spacing apart; vss+x/m5=3200 by spacing apart\ndrawn \nleast allow_min_space(nets=(\"x\", \"vss\"), layers=\"m3\", why='the least')\nrows_at $row.upper=120 $row.tap=-400\npin_rows r=$row.tap\nobject_rows row.upper=$row.upper\npin_frames \nobject_frames \nshape_rows \nshape_frames \nrow_names $row.upper $row.tap\nfree_rows $row.upper",
    ),
    // A rail's pin and the segment that continues it: read as before, the
    // export no field of the reading's.
    (
        "an export of a rail's pieces and its pin",
        "names pa pb v u r e L j k w c t z row.upper R1.a\nnodes pa pb v u r e L j k\nalias pa=pa pb=pb v=pa u=pb r=r e=e L=L j=j k=k\nnets L=x j=x k=x pa=x pb=x u=x v=x e=vss r=vss\nlandings L\ncontinued c=tap.rail\nsegments w=400 c=340 t=400 z=400\nobjects row.upper R1.a\nstated t w z\nwidened_by w=0.4 um wide by width wide; t=0.4 um wide by width wide; z=0.4 um wide by width wide; native.tap.rail=0.34 um tall\nruns w,z; c; t\ntracks L=w,z v u\njoined u+v=m2; L+v=m2; L+u=m2\nrails r\nincident pa=w; pb=w,z; r=c; e=c; L=t; j=t; k=z\nnative_area pa/m1\nkept spacing(\"vss\", \"x\", times=2)\nasked vss+x/m2=280 by spacing apart; vss+x/m3=600 by spacing apart; vss+x/m4=600 by spacing apart; vss+x/m5=3200 by spacing apart\ndrawn \nleast allow_min_space(nets=(\"x\", \"vss\"), layers=\"m3\", why='the least')\nrows_at $row.upper=120 $row.tap=-400\npin_rows r=$row.tap\nobject_rows row.upper=$row.upper\npin_frames \nobject_frames \nshape_rows \nshape_frames \nrow_names $row.upper $row.tap\nfree_rows $row.upper",
    ),
    // Two segments of x's one straight run, w and z, in turn: one pin, read
    // as before, the export no field of the reading's.
    (
        "an export of a straight run's segments in turn",
        "names pa pb v u r e L j k w c t z row.upper R1.a\nnodes pa pb v u r e L j k\nalias pa=pa pb=pb v=pa u=pb r=r e=e L=L j=j k=k\nnets L=x j=x k=x pa=x pb=x u=x v=x e=vss r=vss\nlandings L\ncontinued c=tap.rail\nsegments w=400 c=340 t=400 z=400\nobjects row.upper R1.a\nstated t w z\nwidened_by w=0.4 um wide by width wide; t=0.4 um wide by width wide; z=0.4 um wide by width wide; native.tap.rail=0.34 um tall\nruns w,z; c; t\ntracks L=w,z v u\njoined u+v=m2; L+v=m2; L+u=m2\nrails r\nincident pa=w; pb=w,z; r=c; e=c; L=t; j=t; k=z\nnative_area pa/m1\nkept spacing(\"vss\", \"x\", times=2)\nasked vss+x/m2=280 by spacing apart; vss+x/m3=600 by spacing apart; vss+x/m4=600 by spacing apart; vss+x/m5=3200 by spacing apart\ndrawn \nleast allow_min_space(nets=(\"x\", \"vss\"), layers=\"m3\", why='the least')\nrows_at $row.upper=120 $row.tap=-400\npin_rows r=$row.tap\nobject_rows row.upper=$row.upper\npin_frames \nobject_frames \nshape_rows \nshape_frames \nrow_names $row.upper $row.tap\nfree_rows $row.upper",
    ),
    // t is a straight run of its own: w's and t's would be two rectangles.
    (
        "an export of two straight runs' segments",
        "refused LayoutError: the export of x at w with t: t isn't of w's straight run; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // w and z2 of x's straight run w, z, z2, without z between them: two
    // rectangles, with a gap where z would stand.
    (
        "an export of a straight run's segments with one between",
        "refused LayoutError: the export of x at w with z2: they aren't segments of their straight run in turn, with none between; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // pa is a pin of x's window, no rail's.
    (
        "an export's part that is no rail's",
        "refused LayoutError: the export of vss at c with r, pa: pa is a pin of pa, which is no rail; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // z is a plain wire.
    (
        "an export's part that continues no rail",
        "refused LayoutError: the export of vss at c with r, z: z continues no rail; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // nothing is no node or segment.
    (
        "an export's part that the graph lacks",
        "refused LayoutError: the export of vss at c with r, nothing: nothing is no pin or segment of the graph; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // The rail's metal is vss's, the export x's.
    (
        "an export's parts on another net",
        "refused LayoutError: the export of x at c with r: c is on vss; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // c is the export's segment and among its parts.
    (
        "an export's part twice",
        "refused LayoutError: the export of vss at c with r, c: c comes twice; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // c2 continues the rail from c's end, but c isn't among the members: a
    // gap would stand between the rail and c2.
    (
        "an export's parts with a member missing",
        "refused LayoutError: the export of vss at c2 with r: c2 runs on from m, the end of no other member; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // c and c2 run on from the rail, which no member stands for.
    (
        "an export's parts with no pin of the rail",
        "refused LayoutError: the export of vss at c with c2: no pin of its rail is among them; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // r2 is a pin of the upper row's rail, also vss's: two rails, two
    // rectangles.
    (
        "an export's parts of two rails of its net",
        "refused LayoutError: the export of vss at c with r, r2: r2 is of upper.rail, but c of tap.rail; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // `run` would take in c's straight run, which the parts don't list.
    (
        "an export's parts with its run",
        "refused LayoutError: the export of vss at c with r: it takes c's whole straight run too, which its parts don't name; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
    // A pin first has no run to take, which the drawing would refuse after
    // the solve.
    (
        "an export's parts with its run, a pin first",
        "refused LayoutError: the export of vss at r with c: it takes r's whole straight run too, which its parts don't name; an export's parts are pins of one rail and segments that continue it, each from a pin of the rail or from the end of another member, or segments of one straight run in turn, which make one rectangle",
    ),
];

#[test]
fn reading_binds_graph_nodes_tracks_and_native_geometry() {
    let cases = cases();
    assert_eq!(cases.len(), EXPECTED.len());
    for ((name, pdk, edit), (expected_name, expected)) in cases.into_iter().zip(EXPECTED) {
        assert_eq!(name, *expected_name);
        let mut m = rich(pdk);
        edit(&mut m);
        assert_eq!(read_text(&m), *expected, "{name}");
    }
}

/// The common graph's wire w, from v to u, on past u to the junction j,
/// `stub`, each segment allowing its wire past its ends as `start` and
/// `end` give, by name.
fn overhung(pdk: &str, start: &[&str], end: &[&str]) -> lowering::Request {
    let mut m = request_testing::first(pdk);
    let g = graph(&mut m);
    g.nodes.push(junction("j", "m2", false));
    g.segments
        .push(segment("stub", "m2", "u", "j", RIGHT, 0, false));
    for s in &mut g.segments {
        s.start_overhang = start.contains(&s.name.as_str());
        s.end_overhang = end.contains(&s.name.as_str());
    }
    m
}

#[test]
fn a_wire_stands_past_its_end_only_at_a_free_end_of_its_run() {
    let words = |why: &str| {
        format!(
            "refused LayoutError: {}: a wire stands past its end only at a free end of its \
             straight run, a via or a junction that ends no other segment of m2 and that nothing \
             else holds; {}",
            why.split_once(' ').expect("a segment and why").0,
            why.split_once(' ').expect("a segment and why").1
        )
    };
    // At j, which ends stub alone: read, as it is without.
    let base = read_text(&overhung("sky130A", &[], &[]));
    assert!(!base.starts_with("refused"), "{base}");
    let found = read_text(&overhung("sky130A", &[], &["stub"]));
    assert!(!found.starts_with("refused"), "{found}");
    // Turned, its start is j: the wire stands past j as well.
    let mut m = overhung("sky130A", &[], &[]);
    let stub = graph(&mut m).segments.last_mut().expect("stub");
    (stub.start, stub.end) = ("j".into(), "u".into());
    stub.direction = buffa::EnumValue::from(request_testing::graph::segment::Direction::LEFT);
    stub.start_overhang = true;
    let found = read_text(&m);
    assert!(!found.starts_with("refused"), "{found}");
    for (start, end, refused) in [
        (&["w"][..], &[][..], "w pa is a pin, where v stands"),
        (&[][..], &["w"][..], "w its run goes on past u"),
        (&["stub"][..], &[][..], "stub its run goes on past u"),
    ] {
        assert_eq!(read_text(&overhung("sky130A", start, end)), words(refused));
    }
    // Where another segment of m2 meets j, a turn, or j is the cell's edge.
    let mut m = overhung("sky130A", &[], &["stub"]);
    let g = graph(&mut m);
    g.nodes.push(junction("k", "m2", false));
    g.segments.push(segment("up", "m2", "j", "k", UP, 0, false));
    assert_eq!(read_text(&m), words("stub 2 segments of m2 meet at j"));
    let mut m = overhung("sky130A", &[], &["stub"]);
    let g = graph(&mut m);
    g.nodes.pop();
    g.nodes.push(request_testing::boundary(
        "j",
        "m2",
        request_testing::graph::boundary::Side::RIGHT,
    ));
    assert_eq!(
        read_text(&m),
        words("stub j is a boundary, at the cell's edge")
    );
    // An unknown access-envelope reference alongside an eligible overhang must
    // pass reading without panicking in overhang validation (access validation
    // refuses it downstream).
    let mut m = overhung("sky130A", &[], &["stub"]);
    graph(&mut m)
        .accesses
        .push(request_testing::graph::NativeAccess {
            name: "acc".into(),
            pin: "pa".into(),
            landing: "v".into(),
            side: buffa::EnumValue::from(request_testing::graph::native_access::Side::UP),
            envelope: vec!["missing".into()],
            ..Default::default()
        });
    let out = read_text(&m);
    assert!(!out.starts_with("refused"), "{out}");
}

#[test]
fn terminal_pins_collects_unmatched_terminals_only() {
    use placed_rust_proto::ledare::rows as placed;
    let mut m = request_testing::first("gf180mcuD");
    let cell_pin_rect = request_testing::rect(0, 5000, 2500, 15000);
    let matched_row_rect = request_testing::rect(4000, 5000, 6500, 15000);
    let matched_drawn_rect = request_testing::rect(8000, 5000, 10500, 15000);
    let rail_pin_rect = request_testing::rect(0, 16000, 10500, 17000);
    let cell_pin_shape = request_testing::shape("m3", "x", cell_pin_rect.clone());
    let matched_row_shape = request_testing::shape("m3", "x", matched_row_rect.clone());
    let matched_drawn_shape = request_testing::shape("m3", "x", matched_drawn_rect.clone());
    let rail_pin_shape = request_testing::shape("m3", "x", rail_pin_rect.clone());
    let native = m
        .placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default();
    native.rows.push(placed::Row {
        name: "cells".into(),
        envelope: buffa::MessageField::some(request_testing::rect(0, 5000, 10500, 17000)),
        contacts: vec![
            placed::Contact {
                name: "cells.X1.col".into(),
                shape: buffa::MessageField::some(cell_pin_shape.clone()),
                region: buffa::MessageField::some(cell_pin_rect),
                kind: placed::contact::Kind::TERMINAL.into(),
                matched: false,
                ..Default::default()
            },
            placed::Contact {
                name: "cells.X1.matched".into(),
                shape: buffa::MessageField::some(matched_row_shape.clone()),
                region: buffa::MessageField::some(matched_row_rect),
                kind: placed::contact::Kind::TERMINAL.into(),
                matched: true,
                ..Default::default()
            },
            placed::Contact {
                name: "cells.X1.drawn_matched".into(),
                shape: buffa::MessageField::some(matched_drawn_shape.clone()),
                region: buffa::MessageField::some(matched_drawn_rect),
                kind: placed::contact::Kind::TERMINAL.into(),
                matched: false,
                ..Default::default()
            },
            placed::Contact {
                name: "cells.X1.rail".into(),
                shape: buffa::MessageField::some(rail_pin_shape.clone()),
                region: buffa::MessageField::some(rail_pin_rect),
                kind: placed::contact::Kind::RAIL.into(),
                matched: false,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    if native.rows.len() > 1 {
        native.least.push(0);
        native.stated.push(placed::Gap {
            gap: Some(placed::__buffa::oneof::gap::Gap::Nm(0)),
            ..Default::default()
        });
    }
    for (name, shape) in [
        ("cells.X1.col", &cell_pin_shape),
        ("cells.X1.matched", &matched_row_shape),
        ("cells.X1.drawn_matched", &matched_drawn_shape),
        ("cells.X1.rail", &rail_pin_shape),
    ] {
        native
            .pins
            .push(request_testing::request_pin(name, shape.clone()));
        m.pins
            .push(request_testing::request_pin(name, shape.clone()));
    }
    m.placed
        .get_or_insert_default()
        .matched_terminals
        .push(matched_drawn_shape);
    let g = graph(&mut m);
    for (node, source) in [
        ("p_col", "cells.X1.col"),
        ("p_matched", "cells.X1.matched"),
        ("p_drawn_matched", "cells.X1.drawn_matched"),
        ("p_rail", "cells.X1.rail"),
    ] {
        g.nodes.push(pin(node, source, NativeArea::OFF));
    }
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("rules");
    let found = read(&req, &req.graph, &req.pins, req.objects.as_ref(), &tech).expect("read");
    assert_eq!(found.terminal_pins, BTreeSet::from(["p_col".to_string()]));
    assert!(found.rails.contains("p_rail"));
    assert!(!found.rails.contains("p_col"));
}

#[test]
fn export_parts_accepts_via_aliased_split_and_reversed_rail_continuations() {
    use request_testing::graph::segment::Direction::LEFT;

    for reversed_tail in [false, true] {
        let mut m = rich("sky130A");
        let g = graph(&mut m);
        // Convert rail pin `r` to explicit `Pin.continues = true`, split `c` at
        // junction `m`, place `lift = via("m1", "m2", at = m)`, and start `c2`
        // at `lift` (either forward or reversed).
        for n in &mut g.nodes {
            if let Some(Kind::Pin(p)) = &mut n.kind
                && p.name == "r"
            {
                p.continues = true;
            }
        }
        g.nodes.push(junction("m", "m1", false));
        g.nodes.push(via("lift", "m1", "m2", Some("m"), None));
        let c = g.segments.iter_mut().find(|s| s.name == "c").expect("c");
        c.end = "m".into();
        c.continues = false;
        if reversed_tail {
            g.segments
                .push(segment("c2", "m1", "e", "lift", LEFT, 0, false));
        } else {
            g.segments
                .push(segment("c2", "m1", "lift", "e", RIGHT, 0, false));
        }
        export_parts(&mut m, "vss", "r", &["c", "c2"]);
        let out = read_text(&m);
        assert!(
            !out.starts_with("refused"),
            "reversed_tail={reversed_tail}: {out}"
        );

        // Omitting the middle segment `c` must still be refused as a gap even
        // when `c2` starts at via alias `lift`.
        graph(&mut m).exports.clear();
        export_parts(&mut m, "vss", "c2", &["r"]);
        let gap = read_text(&m);
        assert!(
            gap.starts_with("refused LayoutError:"),
            "reversed_tail={reversed_tail} missing middle segment must fail: {gap}"
        );
    }
}

#[test]
fn export_parts_shared_bridge_is_independent_of_terminal_declaration_order() {
    use placed_rust_proto::ledare::rows as placed;

    for (left_first, mixed_legacy) in [(true, false), (false, false), (true, true)] {
        let mut m = rich("sky130A");
        // Place a second aligned vss tap rail (`upper.rail`) on the right of
        // `tap.rail` at the exact same y-interval so one m1 bridge segment
        // continues both rails.
        let at = request_testing::rect(2000, 0, 4000, 340);
        let rail = request_testing::shape("m1", "vss", at.clone());
        let rows = m
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default();
        let upper = rows
            .rows
            .iter_mut()
            .find(|r| r.name == "upper")
            .expect("upper row");
        upper.rail = buffa::MessageField::some(placed::Contact {
            name: "upper.rail".into(),
            shape: buffa::MessageField::some(rail.clone()),
            region: buffa::MessageField::some(at),
            kind: buffa::EnumValue::from(placed::contact::Kind::RAIL),
            ..Default::default()
        });
        m.pins
            .push(request_testing::request_pin("upper.rail", rail));

        let g = graph(&mut m);
        // Remove the existing `r` pin and unused `e` boundary so we can insert
        // `r` and `r2` in explicit declaration order (`left_first = true` vs `false`).
        g.nodes.retain(|n| {
            !matches!(
                &n.kind,
                Some(Kind::Pin(p)) if p.name == "r"
            ) && !matches!(
                &n.kind,
                Some(Kind::Boundary(b)) if b.name == "e"
            )
        });
        let mut left_pin = pin("r", "tap.rail", NativeArea::OFF);
        if let Some(Kind::Pin(p)) = &mut left_pin.kind {
            p.continues = !mixed_legacy;
        }
        let mut right_pin = pin("r2", "upper.rail", NativeArea::OFF);
        if let Some(Kind::Pin(p)) = &mut right_pin.kind {
            p.continues = true;
        }
        if left_first {
            g.nodes.push(left_pin);
            g.nodes.push(right_pin);
        } else {
            g.nodes.push(right_pin);
            g.nodes.push(left_pin);
        }
        let c = g.segments.iter_mut().find(|s| s.name == "c").expect("c");
        c.start = "r".into();
        c.end = "r2".into();
        c.direction = buffa::EnumValue::from(RIGHT);
        c.continues = mixed_legacy;

        // Exporting the shared bridge together with the right rail's pin must
        // succeed regardless of terminal declaration order or member order.
        for (first, part) in [("c", "r2"), ("r2", "c"), ("c", "r")] {
            graph(&mut m).exports.clear();
            export_parts(&mut m, "vss", first, &[part]);
            let out = read_text(&m);
            assert!(
                !out.starts_with("refused"),
                "left_first={left_first} mixed_legacy={mixed_legacy} ({first}, {part}): {out}"
            );
        }

        // Naming both distinct rails in one export must still be refused.
        graph(&mut m).exports.clear();
        export_parts(&mut m, "vss", "c", &["r", "r2"]);
        let both = read_text(&m);
        assert!(
            both.starts_with("refused LayoutError:"),
            "left_first={left_first} mixed_legacy={mixed_legacy} two rails must fail: {both}"
        );
    }
}
