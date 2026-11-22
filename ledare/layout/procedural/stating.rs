//! The layout's statements, as a script states them
//! (proposals/done/procedural_layouts.md, "Statements"): Stick's words, which
//! write what Stick's expansion writes, a spacing's, a width's and a same
//! metal's graph item named by its text and the layout's statement beside
//! it, `spacing`, `width`, `same_metal`, `least_spaces`, `clear`, `shield`,
//! `allow_unrelated_conductors`, `abut`, `pins_at`, `leave_open` and
//! `cut_choices`; and
//! Python's statements of a choice that the graph leaves open, `order` and
//! `side`. A via's room for two cuts, `cuts`, is stated where a routing
//! word makes the via ([`state_cuts`]).
//!
//! Each statement is checked at its word's call as `Layout.state` checks it:
//! by its own check, in `stated_problem`'s words, as a statement's
//! constructor refuses it; then against the layout as it stands there, the
//! circuit, the rules, the rows placed or not, nothing drawn before them,
//! the statements before it and no lowering (`statements::stating`), but
//! for the checks against all of them, of the images of a net's single
//! cuts and relaxations, which the host makes after the run, as a script
//! may state a net's image after it ([`crate::checks`]).

use buffa::MessageField;
use cell_rust_proto::ledare::OpenLayers;
use graph_rust_proto::ledare::routing::{SameMetal, Spacing, Width, same_metal};
use parameters_rust_proto::ledare::EdgePin;
use procedural_host::{
    Call, Keywords, MessageValue, Reading, described, known_keywords, nearest, no_keywords, str_of,
    strs,
};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::tuple::UnpackTuple;
use statements::{Coverage, Relaxed, Stated, Value as Written, Written as Statement};
use units_rust_proto::ledare::{Length, length};

use crate::handles::thing_of;
use crate::host::{Layout, stating};
use crate::recorder::{Goes, Stating};
use crate::things::{Axis, Kind, Thing, origin};
use crate::words::{int_of, layout_call};

/// `items` as a statement holds them, a tuple of strs.
fn tuple(items: &[String]) -> Written {
    Written::tuple(items)
}

/// A str as a statement holds it.
fn text(item: &str) -> Written {
    Written::Str(item.into())
}

/// Whether `statement` is one that the rows draw by: a `least_spaces` of
/// the rows' poly or diffusion figures, which is stated before them.
fn draws_rows(statement: &Stated) -> bool {
    match statement {
        Stated::Relaxation(r) => {
            r.kind == Relaxed::LeastSpaces && r.layers.iter().any(|l| l == "poly" || l == "diff")
        }
        _ => false,
    }
}

/// States `statement` at the call: refused by its own check, in its words,
/// or by the layout's, in `Layout.state`'s; recorded, where it isn't stated
/// already, to go as `goes` says, or else where it goes by its kind. Gives
/// its record.
pub(crate) fn state(
    call: &Call,
    statement: &Statement,
    goes: Option<Goes>,
) -> starlark::Result<Stated> {
    let record = statements::typed(statement).map_err(|words| call.fail(words))?;
    let layout = Layout::of(call.host);
    let mut recorder = layout.recorder.borrow_mut();
    let rows = recorder.placed.as_ref().map(|p| p.checked.clone());
    let before = recorder.statements.clone();
    let count = before.len();
    let stated = stating(
        layout.inputs,
        rows.as_deref(),
        before,
        vec![record.clone()],
        false,
    )
    .map_err(|words| call.fail(words))?;
    if stated.len() > count {
        let goes = goes.unwrap_or(if draws_rows(&record) {
            Goes::Rows
        } else {
            Goes::Layout
        });
        recorder.statements = stated;
        recorder.origins.push(Stating {
            place: Some(call.place.clone()),
            field: None,
            goes,
        });
    }
    Ok(record)
}

/// States the two cuts of each via of `vias` that a word made with
/// `cuts`, a statement of two cuts at the via along its axis, each checked
/// as `Layout.state` checks it, which the `Expanded` writes as one statement
/// of each axis, at its vias in the order of their calls.
pub(crate) fn state_cuts(call: &Call, vias: &[std::sync::Arc<Thing>]) -> starlark::Result<()> {
    for via in vias {
        let Kind::Via(v) = &via.kind else {
            continue;
        };
        let Some(along) = v.cuts else {
            continue;
        };
        let statement = Statement::TwoCuts {
            at: tuple(std::slice::from_ref(&via.name)),
            along: text(along.word()),
        };
        state(
            call,
            &statement,
            Some(Goes::Cuts {
                via: via.name.clone(),
                along,
            }),
        )?;
    }
    Ok(())
}

/// The nets, devices or layers of the argument `argument`, a list of strs,
/// which `wanted` says.
fn names(call: &Call, argument: &str, value: Value, wanted: &str) -> starlark::Result<Vec<String>> {
    strs(call, argument, value, wanted)
}

/// The keyword `keyword` of a call of `word`, which the word requires.
fn required<'v>(
    call: &Call,
    word: &str,
    keywords: &Keywords<'v>,
    keyword: &str,
) -> starlark::Result<Value<'v>> {
    keywords
        .get(keyword)
        .ok_or_else(|| call.fail(format!("`{word}` takes `{keyword} = `, which is left out")))
}

/// The reason of the keyword `why`, which the word requires.
fn why<'v>(call: &Call, word: &str, keywords: &Keywords<'v>) -> starlark::Result<&'v str> {
    let value = required(call, word, keywords, "why")?;
    str_of(
        call,
        "why",
        value,
        "the reason, a str, which the sign-off table names",
    )
}

/// Records the graph's item of a spacing, a width or a same metal, which
/// `item` writes, named by `record`'s text, with its provenance; refused
/// where its text is a name that a call took.
fn named_item(
    call: &Call,
    record: &Stated,
    item: impl FnOnce(&str, &mut crate::things::Routing),
) -> starlark::Result<()> {
    let name = record.to_string();
    let layout = Layout::of(call.host);
    let mut recorder = layout.recorder.borrow_mut();
    if let Some(place) = recorder.routing.named(&name) {
        return Err(call.fail(format!(
            "the statement {name} is stated twice, first at line {}",
            call.line(place)
        )));
    }
    recorder
        .routing
        .names
        .insert(name.clone(), call.place.clone());
    item(&name, &mut recorder.routing);
    Ok(())
}

/// The name of the thing of the argument `argument`, a node, a segment or a
/// row's bound, which a statement of a choice names.
fn item_of(call: &Call, argument: &str, value: Value) -> starlark::Result<String> {
    let wanted = "a node, a segment or a row's bound, of the routing";
    let kinds = [
        "terminal", "junction", "via", "boundary", "segment", "bound",
    ];
    match thing_of(value) {
        Some(thing) if kinds.contains(&thing.word()) => Ok(thing.name.clone()),
        Some(thing) => Err(call.fail(format!(
            "`{argument}` is the {} `{}`: {wanted}",
            thing.word(),
            thing.name
        ))),
        None => Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value)))),
    }
}

/// The relation of an order, or of a pad's side, as Python's statements
/// write it.
const RELATIONS: &str = "\"left of\", \"right of\", \"below\" or \"above\"";

/// The layout's statements.
#[starlark_module]
pub(crate) fn statement_words(builder: &mut GlobalsBuilder) {
    /// Wires of the nets `a` stand at least `times` each metal's least
    /// space from those of the nets `b`, from m2 up.
    fn spacing<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "spacing")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "spacing", &keywords, &["times"])?;
        let a = names(&call, "a", a, "a list of nets, each a str")?;
        let b = names(&call, "b", b, "a list of nets, each a str")?;
        let times = int_of(
            &call,
            "times",
            required(&call, "spacing", &keywords, "times")?,
            "a whole number of times each metal's least space, an int",
        )?;
        let statement = Statement::Spaced {
            a: tuple(&a),
            b: tuple(&b),
            times: Written::Int(times),
        };
        let record = state(&call, &statement, None)?;
        named_item(&call, &record, |name, routing| {
            routing.graph.spacings.push(Spacing {
                name: name.to_string(),
                a,
                b,
                times,
                label: name.to_string(),
                ..Default::default()
            });
            let what = format!("the statement {name}");
            routing.spacings.push(origin(name, &call.place, &what));
        })?;
        Ok(Value::new_none())
    }

    /// The segments of the nets `nets` are `value` nm wide, on the metals
    /// from m2 up that `layers` names, or on every one; `value` None states
    /// nothing.
    fn width<'v>(
        #[starlark(require = pos)] nets: Value<'v>,
        #[starlark(require = pos)] value: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "width")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "width", &keywords, &["layers"])?;
        let nets = names(&call, "nets", nets, "a list of nets, each a str")?;
        if value.is_none() {
            return Ok(Value::new_none());
        }
        let nm = int_of(
            &call,
            "value",
            value,
            "the width, an int of nm, or None for none in the variant",
        )?;
        let layers = match keywords.given("layers") {
            None => Vec::new(),
            Some(given) => {
                let layers = names(&call, "layers", given, "a list of metals, each a str")?;
                if layers.is_empty() {
                    return Err(call.fail(
                        "`layers` names no metal: name a metal, or metals, from m2 up, or leave \
                         it out for every one",
                    ));
                }
                layers
            }
        };
        let statement = Statement::Widened {
            nets: tuple(&nets),
            nm: Written::Int(nm),
            layers: tuple(&layers),
        };
        let record = state(&call, &statement, None)?;
        named_item(&call, &record, |name, routing| {
            routing.graph.widths.push(Width {
                name: name.to_string(),
                nets,
                nm,
                layers,
                label: name.to_string(),
                ..Default::default()
            });
            let what = format!("the statement {name}");
            routing.widths.push(origin(name, &call.place, &what));
        })?;
        Ok(Value::new_none())
    }

    /// The same metal over the gates of the matched devices `devices`, no
    /// metal over them (`coverage = "none"`) or the same share of each one's
    /// gates under each metal (`"equal"`).
    fn same_metal<'v>(
        #[starlark(require = pos)] devices: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "same_metal")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "same_metal", &keywords, &["coverage"])?;
        let devices = names(&call, "devices", devices, "a list of devices, each a str")?;
        let coverage = required(&call, "same_metal", &keywords, "coverage")?;
        let coverage = str_of(&call, "coverage", coverage, "\"none\" or \"equal\"")?;
        let statement = Statement::SameMetal {
            members: tuple(&devices),
            coverage: text(coverage),
        };
        let record = state(&call, &statement, None)?;
        let Stated::SameMetal(stated) = &record else {
            return Err(call.fail("a same metal's record is of another kind, a fault of Ledare's"));
        };
        let coverage = match stated.coverage {
            Coverage::Nothing => same_metal::Coverage::NONE,
            Coverage::Equal => same_metal::Coverage::EQUAL,
        };
        named_item(&call, &record, |name, routing| {
            routing.graph.same_metals.push(SameMetal {
                name: name.to_string(),
                members: devices,
                coverage: buffa::EnumValue::from(coverage),
                ..Default::default()
            });
            let what = format!("the statement {name}");
            routing.same_metals.push(origin(name, &call.place, &what));
        })?;
        Ok(Value::new_none())
    }

    /// Two nets' metal on the layers `layers` may stand at the PDK's least
    /// space, for `why`; with `nets`, only where one of the two is of
    /// them. `"poly"` or `"diff"`, with no nets and no metal, keeps the
    /// rows' own figures at the least, and is stated before `place_rows`.
    fn least_spaces<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "least_spaces")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "least_spaces", &keywords, &["nets", "layers", "why"])?;
        let nets = match keywords.given("nets") {
            None => Vec::new(),
            Some(value) => names(&call, "nets", value, "a list of nets, each a str")?,
        };
        let layers = match keywords.given("layers") {
            None => Vec::new(),
            Some(value) => names(&call, "layers", value, "a list of layers, each a str")?,
        };
        let why = why(&call, "least_spaces", &keywords)?;
        let rows_figure = layers.iter().find(|l| *l == "poly" || *l == "diff");
        if let Some(figure) = rows_figure {
            let layout = Layout::of(call.host);
            let placed = layout
                .recorder
                .borrow()
                .placed
                .as_ref()
                .map(|p| p.place.clone());
            if let Some(placed) = placed {
                return Err(call.fail(format!(
                    "`least_spaces` of `{figure}` keeps the rows' figures at the least, but the \
                     rows were placed at line {}: state it before `place_rows`",
                    call.line(&placed)
                )));
            }
        }
        let statement = Statement::Relaxation {
            kind: Relaxed::LeastSpaces,
            nets: tuple(&nets),
            layers: tuple(&layers),
            why: text(why),
            // A NoEndPads's vias; no other kind names any.
            at: tuple(&[]),
        };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }

    /// No wire or column passes over the row `first`, or over every row
    /// from `first` to `last` of `place_rows`' list, but those of the nets
    /// that their own transistors and rails are on.
    fn clear<'v>(
        #[starlark(require = pos)] first: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "clear")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "clear", &keywords, &["last"])?;
        let first = str_of(&call, "first", first, "a row's name, a str")?.to_string();
        let last = match keywords.given("last") {
            None => first.clone(),
            Some(value) => {
                str_of(&call, "last", value, "a row's name, a str, or None")?.to_string()
            }
        };
        let layout = Layout::of(call.host);
        let names = layout.recorder.borrow().placed.as_ref().map(|p| {
            p.checked
                .iter()
                .map(|r| r.name.clone())
                .collect::<Vec<String>>()
        });
        let rows = match names {
            // Before the rows, the layout's check refuses it.
            None if first == last => vec![first],
            None => vec![first, last],
            Some(names) => {
                let at = |name: &str, argument: &str| match names.iter().position(|n| n == name) {
                    Some(at) => Ok(at),
                    None => {
                        let hint = nearest(name, names.iter().map(String::as_str))
                            .map_or_else(String::new, |near| format!(": the nearest is `{near}`"));
                        Err(call.fail(format!(
                            "`{argument}` is {name:?}, which is no row of `place_rows`' list{hint}"
                        )))
                    }
                };
                let (a, b) = (at(&first, "first")?, at(&last, "last")?);
                names[a.min(b)..=a.max(b)].to_vec()
            }
        };
        state(&call, &Statement::Cleared { rows: tuple(&rows) }, None)?;
        Ok(Value::new_none())
    }

    /// Along each column of `net` on m3 or above, the nearest metal on each
    /// side that isn't `net`'s is of the supply or ground `by`.
    fn shield<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "shield")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "shield", &keywords, &["by"])?;
        let net = str_of(&call, "net", net, "a net's name, a str")?;
        let by = required(&call, "shield", &keywords, "by")?;
        let by = str_of(&call, "by", by, "a supply's or ground's net, a str")?;
        let statement = Statement::Shielded {
            net: text(net),
            by: text(by),
        };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }

    /// The lowering doesn't keep other nets' routing off the gates of the
    /// matched group `devices`, all its members, for `why`.
    fn allow_unrelated_conductors<'v>(
        #[starlark(require = pos)] devices: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "allow_unrelated_conductors")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "allow_unrelated_conductors", &keywords, &["why"])?;
        let devices = names(&call, "devices", devices, "a list of devices, each a str")?;
        let why = why(&call, "allow_unrelated_conductors", &keywords)?;
        let statement = Statement::AllowUnrelatedConductors {
            members: tuple(&devices),
            why: text(why),
        };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }

    /// The cell abuts its neighbours on the edges `edges`, "top",
    /// "bottom", "left" or "right" (`Layout.abut`).
    fn abut<'v>(
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "abut")?;
        no_keywords(&call, "abut", kwargs)?;
        if args.items.is_empty() {
            return Err(call
                .fail("`abut` names an edge or more, \"top\", \"bottom\", \"left\" or \"right\""));
        }
        let wanted = "\"top\", \"bottom\", \"left\" or \"right\", an edge of the cell";
        let mut edges = Vec::new();
        for (i, value) in args.items.iter().enumerate() {
            let argument = format!("edge {}", i + 1);
            let edge = str_of(&call, &argument, *value, wanted)?;
            if !["top", "bottom", "left", "right"].contains(&edge) {
                return Err(call.fail(format!("`{argument}` is {}: {wanted}", value.to_repr())));
            }
            edges.push(edge.to_string());
        }
        let layout = Layout::of(call.host);
        let mut recorder = layout.recorder.borrow_mut();
        for edge in edges {
            if !recorder.abut.contains(&edge) {
                recorder.abut.push(edge);
            }
        }
        Ok(Value::new_none())
    }

    /// The ports' pins stand where `pins` says along their edges, each a
    /// `ledare.EdgePin` of the parameters, `p().pins` (`Layout.pins_at`):
    /// each a port's of the module that declares an edge, placed once over
    /// every call, on the grid, as `Layout.pins_at` checks it
    /// (`statements::pin_problem`, `pin_grid_problem`).
    fn pins_at<'v>(
        #[starlark(require = pos)] pins: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "pins_at")?;
        no_keywords(&call, "pins_at", kwargs)?;
        let wanted = "a list of the parameters' pins, as `p()` reads a repeated `ledare.EdgePin` \
                      field";
        let Some(list) = ListRef::from_value(pins) else {
            return Err(call.fail(format!("`pins` is {}: {wanted}", described(pins))));
        };
        // Each pin checked as `Layout.pins_at` checks it, against those of
        // the calls before and those before it in this one.
        let layout = Layout::of(call.host);
        let inputs = layout.inputs;
        let mut placed: Vec<String> = (layout.recorder.borrow().pins_at.iter())
            .map(|pin| pin.port.clone())
            .collect();
        let mut found = Vec::new();
        for item in list.content() {
            let pin = MessageValue::from_value(*item)
                .filter(|m| m.0.full_name == "ledare.EdgePin")
                .ok_or_else(|| call.fail(format!("`pins` holds {}: {wanted}", described(*item))))?;
            let port = match pin.0.fields.get("port") {
                Some(Reading::Str(port)) => port.clone(),
                _ => String::new(),
            };
            let at = match pin.0.fields.get("at") {
                Some(Reading::Int(at)) => Some(*at),
                _ => None,
            };
            let block = &inputs.package().top;
            let refused =
                statements::pin_problem(inputs.module(), block, &port, &placed, at.is_some())
                    .or_else(|| {
                        at.and_then(|at| {
                            statements::pin_grid_problem(&port, at, inputs.tech().grid())
                        })
                    });
            if let Some(words) = refused {
                return Err(call.fail(words));
            }
            let Some(at) = at else {
                return Err(call.fail("a pin's place passed its check unread, a fault of Ledare's"));
            };
            placed.push(port.clone());
            found.push(EdgePin {
                port,
                at: MessageField::some(Length {
                    value: Some(length::Value::Nm(at)),
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
        layout.recorder.borrow_mut().pins_at.extend(found);
        Ok(Value::new_none())
    }

    /// The cell leaves the layers `layers` open for what places it, for
    /// `why`, as a stick diagram's `leave_open` states it: its own fill
    /// draws no squares and no mark over its box on them, so that a parent
    /// may route and fill over it there (`Layout.leave_open`). Refused as
    /// Stick's front end refuses a diagram's: a call that names no layer,
    /// a layer that the PDK doesn't draw, one left open twice, by one call
    /// or two, and a reason left out or blank.
    fn leave_open<'v>(
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "leave_open")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "leave_open", &keywords, &["why"])?;
        if args.items.is_empty() {
            return Err(call.fail(
                "`leave_open` names no layer: name a layer or more that the PDK draws, each a str",
            ));
        }
        let why = why(&call, "leave_open", &keywords)?;
        if why.trim().is_empty() {
            return Err(call.fail(
                "a blank `why`: say why the layers stay open, which a reader of the script reads",
            ));
        }
        let layout = Layout::of(call.host);
        let tech = layout.inputs.tech();
        let mut recorder = layout.recorder.borrow_mut();
        let mut layers: Vec<String> = Vec::new();
        for (i, value) in args.items.iter().enumerate() {
            let argument = format!("layer {}", i + 1);
            let layer = str_of(&call, &argument, *value, "a layer's name, a str")?;
            if !tech.has(layer) {
                return Err(call.fail(format!("{} draws no {layer:?}", tech.name())));
            }
            if layers.iter().any(|l| l == layer) {
                return Err(call.fail(format!(
                    "{layer:?} is left open twice: name each layer once, in one `leave_open`"
                )));
            }
            let before = recorder
                .open_layers
                .iter()
                .find(|(opened, _)| opened.layers.iter().any(|l| l == layer));
            if let Some((_, place)) = before {
                return Err(call.fail(format!(
                    "{layer:?} is left open twice, first at line {}: name each layer once, in \
                     one `leave_open`",
                    call.line(place)
                )));
            }
            layers.push(layer.to_string());
        }
        let opened = OpenLayers {
            layers,
            why: why.to_string(),
            ..Default::default()
        };
        recorder.open_layers.push((opened, call.place.clone()));
        Ok(Value::new_none())
    }

    /// A smaller solve of the vias' cuts, in which each group of vias
    /// chooses between one cut and two along the wires' axis only:
    /// `"heuristic"`, as a stick diagram states it.
    fn cut_choices<'v>(
        #[starlark(require = pos)] mode: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "cut_choices")?;
        no_keywords(&call, "cut_choices", kwargs)?;
        let wanted = "\"heuristic\", the smaller solve, as a stick diagram states it";
        let mode = str_of(&call, "mode", mode, wanted)?;
        if mode == "auto" {
            return Err(call.fail(
                "`mode` is \"auto\", the lowering's default, which a script states by stating \
                 none: `cut_choices` takes \"heuristic\", as a stick diagram's does",
            ));
        }
        if mode != "heuristic" {
            return Err(call.fail(format!("`mode` is {mode:?}: {wanted}")));
        }
        let statement = Statement::CutChoices { mode: text(mode) };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }

    /// The value of an order that the graph leaves open: the things
    /// `first` and `second`, nodes, segments or rows' bounds, `first`
    /// `relation` `second` on `layers`, or on every layer.
    fn order<'v>(
        #[starlark(require = pos)] first: Value<'v>,
        #[starlark(require = pos)] second: Value<'v>,
        #[starlark(require = pos)] relation: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "order")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "order", &keywords, &["layers"])?;
        let first = item_of(&call, "first", first)?;
        let second = item_of(&call, "second", second)?;
        let relation = str_of(&call, "relation", relation, RELATIONS)?;
        let layers = match keywords.given("layers") {
            None => Vec::new(),
            Some(value) => names(&call, "layers", value, "a list of layers, each a str")?,
        };
        let statement = Statement::Ordered {
            first: text(&first),
            second: text(&second),
            relation: text(relation),
            layers: tuple(&layers),
        };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }

    /// The side of a shape of `other`, a node, a segment, a row's bound or
    /// "existing geometry", that the pads of the via `via` on `layer` stand
    /// on, `via` `relation` `other`: of its shape at place `shape` among
    /// them, where it holds several there.
    fn side<'v>(
        #[starlark(require = pos)] via: Value<'v>,
        #[starlark(require = pos)] other: Value<'v>,
        #[starlark(require = pos)] relation: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "side")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "side", &keywords, &["layer", "shape"])?;
        let via = match thing_of(via) {
            Some(thing) if thing.word() == "via" => thing.name.clone(),
            Some(thing) => {
                return Err(call.fail(format!(
                    "`via` is the {} `{}`: a via, whose pads stand on a side",
                    thing.word(),
                    thing.name
                )));
            }
            None => {
                return Err(call.fail(format!(
                    "`via` is {}: a via, whose pads stand on a side",
                    described(via)
                )));
            }
        };
        let other = match other.unpack_str() {
            Some("existing geometry") => "existing geometry".to_string(),
            Some(word) => {
                return Err(call.fail(format!(
                    "`other` is {word:?}: a node, a segment or a row's bound, or \"existing \
                     geometry\", the shapes that no object holds"
                )));
            }
            None => item_of(&call, "other", other)?,
        };
        let relation = str_of(&call, "relation", relation, RELATIONS)?;
        let layer = required(&call, "side", &keywords, "layer")?;
        let layer = str_of(&call, "layer", layer, "the pads' layer, a str")?;
        let shape = match keywords.given("shape") {
            None => None,
            Some(value) => Some(Written::Int(int_of(
                &call,
                "shape",
                value,
                "the shape's place among the item's, an int from 0, or None",
            )?)),
        };
        let statement = Statement::Sided {
            via: text(&via),
            other: text(&other),
            relation: text(relation),
            layer: text(layer),
            shape,
        };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }
}

/// The axes of the statements of two cuts that `origins` record, each with
/// its vias in the order of their calls, the axes in the order of their
/// first vias.
pub(crate) fn two_cuts(origins: &[Stating]) -> Vec<(Axis, Vec<String>)> {
    let mut found: Vec<(Axis, Vec<String>)> = Vec::new();
    for stating in origins {
        let Goes::Cuts { via, along } = &stating.goes else {
            continue;
        };
        match found.iter_mut().find(|(axis, _)| axis == along) {
            Some((_, vias)) => vias.push(via.clone()),
            None => found.push((*along, vec![via.clone()])),
        }
    }
    found
}

#[cfg(test)]
#[path = "stating_tests.rs"]
mod tests;
