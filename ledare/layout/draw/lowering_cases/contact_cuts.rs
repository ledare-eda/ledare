//! The requests of native_access_test.py's `ContactCutsTest` and
//! `CutChoicesTest`: a contact's via lowered at a native access's head
//! (`_head`), and a via at a pin of m1 joined by a wire on m2 to a pin far
//! to its right (`_at_pin`), on a layout of no rows of segment_cases.py's
//! bend's block on each PDK, as `apply_lowering` lowered them. Each layout
//! is drawn as the test drew it into its cell (rows_cases' `bare` and
//! `Placed::draw`), and its statements checked as `Layout.state` checks
//! them on a layout of no rows (the statements' own `stating`), refused in
//! their words; each request is lowered.py's `request_of` of the layout's
//! snapshot, as the lowering's cases of no rows build it (lowering_cases'
//! `no_rows::request_on`): its statements, every shape drawn so far, the
//! graph and the pins that the test gave. What the tests measure of the
//! layout, they measure of the drawing applied to it (rows_cases'
//! `Placed::apply`). A crate of its own beside rows_cases, whose helpers
//! it uses: a test's library, which no action's program links.

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::Shape;
use geometry::Rect;
use graph_rust_proto::ledare::routing as graph;
pub use lowering::cut_choice::Way;
use lowering_cases::no_rows::{request_on, segment_block, top};
use lowering_cases::request_testing::{pin, rect, request_pin, segment, shape, via};
use lowering_cases::{first, result_of};
use lowering_rust_proto::ledare::lowering;
use rows_cases::{Placed, bare};
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{CutChoices, Statement, TwoCuts, cut_choices, two_cuts};
use tech::Tech;

/// The processes, in the Python's order.
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// The net that every case draws.
pub const NET: &str = "link";

const CONTACT: &str = "ledare.layout.routing.native_access_test.ContactCutsTest.";
const CHOICES: &str = "ledare.layout.routing.native_access_test.CutChoicesTest.";

/// `a` over `b` taken up to a whole number, as Python's `-(-a // b)`.
fn ceil(a: i64, b: i64) -> i64 {
    -(-a).div_euclid(b)
}

/// A layout of no rows of the bend's block on a PDK, as a test's
/// `Layout(fixture.block, pdk)` was, what it drew into its cell, and the
/// statements stated on it, in their order, as they were given.
pub struct Layout {
    pub pdk: &'static str,
    pub placed: Placed,
    pub stated: Vec<Statement>,
}

impl Layout {
    pub fn new(pdk: &'static str) -> Layout {
        Layout {
            pdk,
            placed: bare(segment_block(pdk, "bend"), pdk),
            stated: Vec::new(),
        }
    }

    pub fn tech(&self) -> &Tech {
        &self.placed.inputs.tech
    }

    /// A rectangle of `net`'s `layer` drawn as the block's own
    /// (`layout.cell.add`, of `cell_pb2.Shape.BLOCK`).
    pub fn add(&mut self, layer: &str, net: &str, at: Rect) {
        self.placed.draw(layer, net, message(at));
    }

    /// `call` stated on the layout, as `Layout.state` states them: checked
    /// by the statements' own check (`stating`) on a layout of no rows and
    /// no lowering, against those stated before; refused in its words, the
    /// layout as it was.
    pub fn state(&mut self, call: Vec<Statement>) -> Result<(), String> {
        let inputs = &self.placed.inputs;
        let module = top(inputs.package.clone());
        let cell = &self.placed.drawing.cell;
        let layout = statements::Layout {
            package: &inputs.package,
            module: &module,
            tech: &inputs.tech,
            frozen: false,
            rows: None,
            bare: cell.shapes.is_empty() && cell.placements.is_empty(),
            lowerings: 0,
            cut: false,
        };
        let read = |messages: &[Statement]| -> Vec<statements::Stated> {
            messages
                .iter()
                .map(|m| statements::from_message(m).expect("a statement of the test's"))
                .collect()
        };
        let before = read(&self.stated);
        let count = before.len();
        match statements::stating(&layout, before, read(&call)) {
            Ok(Ok(now)) => {
                assert_eq!(now.len(), count + call.len(), "each statement new");
                self.stated.extend(call);
                Ok(())
            }
            Ok(Err(words)) => Err(words),
            Err(raised) => panic!("the statements' check raised: {raised:?}"),
        }
    }

    /// The first request of `graph` on the layout at `pins`, in their
    /// order, as lowered.py's `request_of` built it of the layout's
    /// snapshot.
    pub fn request(&self, graph: graph::Graph, pins: &[(&str, Shape)]) -> lowering::Request {
        request_on(
            self.pdk,
            top(self.placed.inputs.package.clone()),
            self.stated.clone(),
            self.placed.drawing.cell.shapes.clone(),
            graph,
            pins.iter()
                .map(|(name, s)| request_pin(name, s.clone()))
                .collect(),
            None,
        )
    }
}

fn message(at: Rect) -> cell_rust_proto::ledare::Rect {
    rect(at.x0, at.y0, at.x1, at.y1)
}

fn of_net(layer: &str, at: Rect) -> Shape {
    shape(layer, NET, message(at))
}

/// The via from m1 up to m2 on `tech`: its name, its cuts' size and their
/// space.
pub struct Via1 {
    pub name: String,
    pub size: i64,
    pub space: i64,
}

pub fn via1(tech: &Tech) -> Via1 {
    let cut = &tech.pdk().layout.cuts[tech.cut_between("m1", "m2").expect("via1")];
    Via1 {
        name: cut.name.clone(),
        size: cut.size_nm,
        space: cut.space_nm,
    }
}

/// A statement of `kind`.
fn statement(kind: Stated) -> Statement {
    Statement {
        kind: Some(kind),
        ..Default::default()
    }
}

/// `two_cuts(via, along=...)`: `via`'s two cuts along x, else y.
pub fn two(via: &str, along_x: bool) -> Statement {
    let along = if along_x {
        two_cuts::Axis::X
    } else {
        two_cuts::Axis::Y
    };
    statement(Stated::TwoCuts(Box::new(TwoCuts {
        at: vec![via.into()],
        along: along.into(),
        ..Default::default()
    })))
}

/// `cut_choices(mode)`: the solve's mode, heuristic or else auto.
pub fn mode(heuristic: bool) -> Statement {
    let mode = if heuristic {
        cut_choices::Mode::HEURISTIC
    } else {
        cut_choices::Mode::AUTO
    };
    statement(Stated::CutChoices(Box::new(CutChoices {
        mode: mode.into(),
        ..Default::default()
    })))
}

/// `single_cuts(NET, at=..., why=why)`: `NET` kept at one cut, at the vias
/// `at`, or at all of its own.
pub fn single(at: &[&str], why: &str) -> Statement {
    statement(Stated::SingleCuts(Box::new(
        parameters_rust_proto::ledare::SingleCuts {
            nets: vec![NET.into()],
            why: Some(why.into()),
            at: at.iter().map(|&a| a.into()).collect(),
            ..Default::default()
        },
    )))
}

/// The pin's shape of `_at_pin`: upright, level or square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinShape {
    Upright,
    Level,
    Square,
}

pub const PIN_SHAPES: [PinShape; 3] = [PinShape::Upright, PinShape::Level, PinShape::Square];

/// A via, v, from m1 up to m2 at the pin `pin` of m1 at the origin,
/// upright or level, as wide as one via1's pad across and three two via1s'
/// pads long, or square, as wide as one via1's pad either way, which a wire
/// on m2, v-far, joins to the pin `far` far to its right (`_at_pin`): the
/// layout, the pin drawn into its cell and `stated` stated on it, and the
/// request; or the words that refused the statements.
pub fn at_pin(
    pdk: &'static str,
    shape: PinShape,
    stated: Vec<Statement>,
) -> Result<(Layout, lowering::Request), String> {
    let mut layout = Layout::new(pdk);
    let tech = layout.tech();
    let grid = tech.grid();
    let via1 = via1(tech);
    let m1 = tech.enclosure("m1", &via1.name).expect("m1's enclosure");
    let m2 = tech.enclosure("m2", &via1.name).expect("m2's enclosure");
    // A pad's enclosure of its cut, as the pin's window holds it, the PDK's
    // figure for a matched device's cuts at least.
    let matched = tech
        .matched_enclosure("m1", &via1.name)
        .and_then(|e| tech.snap_up(e))
        .expect("m1's matched enclosure");
    let enclosure = m1.sides.max(m1.ends).max(matched);
    let across = ceil(via1.size + 2 * enclosure, 2 * grid) * 2 * grid;
    let along = 3 * (2 * via1.size + via1.space + 2 * enclosure);
    let along = ceil(along, 2 * grid) * 2 * grid;
    let (w, h) = match shape {
        PinShape::Upright => (across, along),
        PinShape::Level => (along, across),
        PinShape::Square => (across, across),
    };
    let width = tech.width("m2").expect("m2's width");
    let wide = ceil(width.max(via1.size + 2 * m2.sides), 2 * grid) * 2 * grid;
    let far = 4 * along;
    let at = Rect::centered(0, 0, w, h).expect("the pin");
    let pins = [
        ("pin", of_net("m1", at)),
        (
            "far",
            of_net("m2", Rect::centered(far, 0, wide, wide).expect("far")),
        ),
    ];
    layout.add("m1", NET, at);
    if !stated.is_empty() {
        layout.state(stated)?;
    }
    let graph = graph::Graph {
        nodes: vec![
            pin("pin", "pin", graph::pin::NativeArea::OFF),
            via("v", "m1", "m2", Some("pin"), None),
            pin("far", "far", graph::pin::NativeArea::OFF),
        ],
        segments: vec![segment(
            "v-far",
            "m2",
            "v",
            "far",
            graph::segment::Direction::RIGHT,
            wide,
            false,
        )],
        ..Default::default()
    };
    let request = layout.request(graph, &pins);
    Ok((layout, request))
}

/// How long a head holds `count` via1s in a row, their spaces and m1's
/// enclosure of their sides at its ends (`_room`).
pub fn room(tech: &Tech, count: i64) -> i64 {
    let via1 = via1(tech);
    let sides = tech
        .enclosure("m1", &via1.name)
        .expect("m1's enclosure")
        .sides;
    count * via1.size + (count - 1) * via1.space + 2 * sides
}

/// What a head's case draws besides the default (`_head`'s keywords).
#[derive(Clone, Debug, Default)]
pub struct HeadOptions {
    /// Another via1 of the net on the head at this x, drawn before.
    pub other: Option<i64>,
    /// The graph's nodes, segments and accesses in reverse.
    pub reverse: bool,
    /// The net stated to keep single cuts.
    pub single: bool,
    /// A correspondence that mirrors x about the first and last native
    /// pins' middle, pairing these nodes.
    pub mirrored: Option<Vec<(&'static str, &'static str)>>,
}

/// A head's case (`_head`): the layout, the request, and what its test
/// reads besides what the lowering drew.
pub struct Head {
    pub layout: Layout,
    pub request: lowering::Request,
    pub via1: Via1,
    pub head: Rect,
    /// The other via1 drawn before the lowering.
    pub other: Option<Rect>,
    /// The mcons drawn under the head, on sky130A.
    pub native_cuts: Vec<Rect>,
}

/// A gate's head of m1 `length` long, centred on x = 0, and as tall as a
/// track of m2 along it that encloses a via1 across and m1's enclosure of
/// a via1's ends either side, on sky130A over li and a row of mcons, as
/// the rows draw a head; an access up from it at each of `xs` to a landing
/// on the track, which runs through the landings to either side, beyond
/// the head (`_head`).
pub fn head(pdk: &'static str, length: i64, xs: &[i64], options: &HeadOptions) -> Head {
    let mut layout = Layout::new(pdk);
    let tech = layout.tech();
    let grid = tech.grid();
    let via1 = via1(tech);
    let m1 = tech.enclosure("m1", &via1.name).expect("m1's enclosure");
    let m2 = tech.enclosure("m2", &via1.name).expect("m2's enclosure");
    let half = ceil(tech.width("m1").expect("m1's width"), 2 * grid) * grid;
    let width = tech.width("m2").expect("m2's width");
    let wide = ceil(width.max(via1.size + 2 * m2.sides), 2 * grid) * 2 * grid;
    let height = ceil(wide + 2 * m1.ends, 2 * grid) * 2 * grid;
    let x0 = -length.div_euclid(2 * grid) * grid;
    let at = Rect::new(x0, 0, x0 + length, height);
    let y = height.div_euclid(2);
    let li = tech.conductors().first() == Some(&"li");
    let mcon = li.then(|| {
        let cut = &tech.pdk().layout.cuts[tech.cut_between("li", "m1").expect("mcon")];
        let inset = tech
            .enclosure("m1", &cut.name)
            .expect("m1's enclosure")
            .ends;
        let region = at.grown(-inset, -inset).expect("the head's inside");
        devices::primitives::cuts(tech, &cut.name, &region, NET, None).expect("the mcons")
    });
    if options.single {
        layout
            .state(vec![single(&[], "the test's subject is the cuts' room")])
            .expect("single cuts stated");
    }
    let mut native_cuts = Vec::new();
    if let Some(cuts) = mcon {
        layout.add("li", NET, at);
        for c in cuts {
            layout.add(&c.layer, &c.net, c.rect);
            native_cuts.push(c.rect);
        }
    }
    layout.add("m1", NET, at);
    let other = options.other.map(|x| {
        let placed = Rect::centered(x, y, via1.size, via1.size).expect("the other via1");
        layout.add(&via1.name, NET, placed);
        placed
    });
    let far = xs.iter().map(|x| x.abs()).max().expect("an access") + length;
    let mut pins = vec![
        (
            "west".to_string(),
            of_net("m2", Rect::centered(-far, y, wide, wide).expect("west")),
        ),
        (
            "east".to_string(),
            of_net("m2", Rect::centered(far, y, wide, wide).expect("east")),
        ),
    ];
    let mut nodes = vec![
        pin("west", "west", graph::pin::NativeArea::OFF),
        pin("east", "east", graph::pin::NativeArea::OFF),
    ];
    let mut segments = Vec::new();
    let mut accesses = Vec::new();
    for (i, x) in xs.iter().enumerate() {
        let (native, landing) = (format!("native{i}"), format!("landing{i}"));
        pins.push((
            native.clone(),
            of_net("m1", Rect::new(x - half, 0, x + half, height)),
        ));
        nodes.push(pin(&native, &native, graph::pin::NativeArea::REQUIRED));
        nodes.push(via(&landing, "m1", "m2", None, None));
        segments.push(segment(
            &format!("escape{i}"),
            "m1",
            &native,
            &landing,
            graph::segment::Direction::UP,
            0,
            false,
        ));
        accesses.push(graph::NativeAccess {
            name: format!("access{i}"),
            pin: native.clone(),
            landing: landing.clone(),
            side: graph::native_access::Side::UP.into(),
            ..Default::default()
        });
    }
    let mut ends = vec!["west".to_string()];
    ends.extend((0..xs.len()).map(|i| format!("landing{i}")));
    ends.push("east".into());
    for pair in ends.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        segments.push(segment(
            &format!("{a}-{b}"),
            "m2",
            b,
            a,
            graph::segment::Direction::LEFT,
            wide,
            false,
        ));
    }
    if options.reverse {
        nodes.reverse();
        segments.reverse();
        accesses.reverse();
    }
    let correspondences = options
        .mirrored
        .iter()
        .map(|pairs| graph::Correspondence {
            name: "mirror".into(),
            pairs: pairs.iter().map(|&(a, b)| pair(a, b)).collect(),
            about: MessageField::some(pair("native0", &format!("native{}", xs.len() - 1))),
            transform: graph::correspondence::Transform::MIRROR_X.into(),
            ..Default::default()
        })
        .collect();
    let graph = graph::Graph {
        nodes,
        segments,
        accesses,
        correspondences,
        ..Default::default()
    };
    let named: Vec<(&str, Shape)> = pins.iter().map(|(n, s)| (n.as_str(), s.clone())).collect();
    let request = layout.request(graph, &named);
    Head {
        layout,
        request,
        via1,
        head: at,
        other,
        native_cuts,
    }
}

fn pair(first: &str, second: &str) -> graph::Pair {
    graph::Pair {
        first: first.into(),
        second: second.into(),
        ..Default::default()
    }
}

/// The pitch of via1s on `tech`, a cut and its space.
pub fn pitch(tech: &Tech) -> i64 {
    let via1 = via1(tech);
    via1.size + via1.space
}

/// The two gates' heads on `pdk` (test_two_gates_accesses_on_one_head_share_it_by_no_order):
/// 14 pitches long, accesses at two pitches either side, another via1 three
/// pitches past the right one; and the same in reverse.
pub fn two_gates(pdk: &'static str) -> [Head; 2] {
    let tech = Tech::new(lowering_cases::request_testing::descriptor(pdk)).expect("the rules");
    let pitch = pitch(&tech);
    let at = 2 * pitch;
    [false, true].map(|reverse| {
        head(
            pdk,
            14 * pitch,
            &[-at, at],
            &HeadOptions {
                other: Some(at + 3 * pitch),
                reverse,
                ..Default::default()
            },
        )
    })
}

/// The mirrored heads on `pdk` (test_mirror_images_take_mirrored_cuts):
/// accesses at two pitches either side of a head 14 pitches long, paired by
/// the correspondence with the track's ends, and with the track's ends
/// alone.
pub fn mirrors(pdk: &'static str) -> [Head; 2] {
    let tech = Tech::new(lowering_cases::request_testing::descriptor(pdk)).expect("the rules");
    let pitch = pitch(&tech);
    let at = 2 * pitch;
    [
        vec![("west", "east"), ("landing0", "landing1")],
        vec![("west", "east")],
    ]
    .map(|pairs| {
        head(
            pdk,
            14 * pitch,
            &[-at, at],
            &HeadOptions {
                mirrored: Some(pairs),
                ..Default::default()
            },
        )
    })
}

/// The ways that the lowerings applied to `layout` took of each via's
/// cuts, by via (`_ways`): each lowering's choices, as the drawing holds
/// them, their ways the lowering's own (lowering_cases' `ways`, of
/// `Choices::ways`), by via's name; each lowering's in turn, a later one's
/// over an earlier's and a via new to it after the rest, as the Python's
/// dict took them (`found.update(choices.ways())`).
pub fn ways(layout: &Layout) -> Vec<(String, Way)> {
    let mut found: Vec<(String, Way)> = Vec::new();
    for bytes in &layout.placed.drawing.choices {
        let choices = lowering::Choices::decode_from_slice(bytes).expect("the choices");
        for (via, way) in lowering_cases::ways(&choices) {
            match found.iter_mut().find(|(v, _)| *v == via) {
                Some(entry) => entry.1 = way,
                None => found.push((via, way)),
            }
        }
    }
    found
}

/// The ways that `derived`'s lowerings took, each but one cut stated as
/// two along it, in their order (test_the_stated_ways_draw_what_the_solve_chose's
/// `pinned_by`).
pub fn pinned_by(derived: &Layout) -> Vec<Statement> {
    ways(derived)
        .into_iter()
        .filter(|(_, way)| *way != Way::ONE_CUT)
        .map(|(via, way)| two(&via, way == Way::X))
        .collect()
}

/// The derived and pinned requests of test_the_stated_ways_draw_what_the_solve_chose
/// on `pdk` for `shape`: the via's ways as the derived request's solve
/// chose them, the drawing applied, stated.
pub fn stated_ways(pdk: &'static str, shape: PinShape) -> [lowering::Request; 2] {
    let (mut derived, request) = at_pin(pdk, shape, Vec::new()).expect("nothing stated");
    derived.placed.apply(&result_of(&first(request.clone())));
    let (_, pinned) = at_pin(pdk, shape, pinned_by(&derived)).expect("the ways stated");
    [request, pinned]
}

/// Each case here by its Python test's id, with its requests in their
/// order. test_the_stated_ways_draw_what_the_solve_chose runs the
/// lowering's program to state what its first request's solve chose.
pub fn cases() -> Vec<(String, Vec<lowering::LoweringRequest>)> {
    let firsts = |requests: Vec<lowering::Request>| requests.into_iter().map(first).collect();
    let tech =
        |pdk: &str| Tech::new(lowering_cases::request_testing::descriptor(pdk)).expect("the rules");
    let pin_request = |pdk: &'static str, shape: PinShape, stated: Vec<Statement>| {
        at_pin(pdk, shape, stated).expect("stated").1
    };
    let mut all = Vec::new();
    all.push((
        format!("{CONTACT}test_a_head_with_room_for_two_under_a_track_along_it_holds_two"),
        firsts(
            PDKS.iter()
                .map(|&pdk| head(pdk, room(&tech(pdk), 2), &[0], &HeadOptions::default()).request)
                .collect(),
        ),
    ));
    all.push((
        format!("{CONTACT}test_a_head_a_grid_step_short_of_two_holds_two_past_it"),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| {
                    let t = tech(pdk);
                    let length = room(&t, 2) - t.grid();
                    [false, true].map(|single| {
                        let options = HeadOptions {
                            single,
                            ..Default::default()
                        };
                        head(pdk, length, &[0], &options).request
                    })
                })
                .collect(),
        ),
    ));
    all.push((
        format!("{CONTACT}test_two_gates_accesses_on_one_head_share_it_by_no_order"),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| two_gates(pdk).map(|h| h.request))
                .collect(),
        ),
    ));
    all.push((
        format!("{CHOICES}test_a_vias_cuts_stand_along_the_pin_that_it_stands_on"),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| {
                    [PinShape::Upright, PinShape::Level]
                        .into_iter()
                        .flat_map(move |shape| {
                            [false, true]
                                .map(|heuristic| pin_request(pdk, shape, vec![mode(heuristic)]))
                        })
                })
                .collect(),
        ),
    ));
    all.push((
        format!("{CHOICES}test_a_stated_axis_is_drawn_or_refused"),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| {
                    [false, true]
                        .map(|along_x| pin_request(pdk, PinShape::Upright, vec![two("v", along_x)]))
                })
                .collect(),
        ),
    ));
    all.push((
        format!("{CHOICES}test_a_statement_of_a_via_that_chooses_nothing_is_refused"),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| {
                    ["v-far", "far"]
                        .map(|named| pin_request(pdk, PinShape::Upright, vec![two(named, false)]))
                })
                .collect(),
        ),
    ));
    all.push((
        format!("{CHOICES}test_the_stated_ways_draw_what_the_solve_chose"),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| {
                    PIN_SHAPES
                        .into_iter()
                        .flat_map(move |shape| stated_ways(pdk, shape))
                })
                .collect(),
        ),
    ));
    all.push((
        format!("{CHOICES}test_a_via_that_fits_neither_way_keeps_one_cut"),
        firsts(
            PDKS.iter()
                .map(|&pdk| pin_request(pdk, PinShape::Square, Vec::new()))
                .collect(),
        ),
    ));
    all.push((
        format!("{CHOICES}test_mirror_images_take_mirrored_cuts"),
        firsts(
            PDKS.iter()
                .flat_map(|&pdk| mirrors(pdk).map(|h| h.request))
                .collect(),
        ),
    ));
    all
}
