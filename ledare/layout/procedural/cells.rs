//! The rows of cells' words, as `#[starlark_module]` functions
//! (proposals/done/stick_hierarchy.md, "Phase 3"; procedural_layouts.md, "Rows
//! of cells" and "Subcells"): `cells`, Stick's row of cells, the
//! schematic's instances each placed as the cell that its block's own
//! layout drew, or a subcell alone, a function of the script's top level,
//! placed as the cell that its function drew; and, before
//! `place_rows`, the statements that speak of rows of cells alone, `meet`
//! of two sets of pins that `contact_set` gives, of a row or of a half that
//! `left` and `right` give, and `exclude_fill`. Each writes what Stick's
//! expansion writes of a diagram's (declarations.proto's `Instances`,
//! `Meet`, `PinSet` and `FillGroup`), and refuses at its call what Stick's
//! front end refuses of it there, of the schematic and the rows declared;
//! what needs the rows as `place_rows` lists them, a meet's rows' places
//! and their gap, stands at the statement, found at `place_rows`
//! (rows.rs), as a gap's does.

use circuit_rust_proto::ledare::Instance;
use circuit_rust_proto::ledare::module::Body;
use procedural_host::{
    Call, Defined, Function, Host, Keywords, described, function_of, known_keywords, nearest,
    no_keywords, str_of, strs,
};
use rows::declarations::{self as declared, Half, Instances, Pins};
use rows::native::Native;
use rows::text::Value as Given;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::tuple::UnpackTuple;

use crate::host::{Layout, Mode, PROGRAM};
use crate::recorder::{FillStated, MeetStated};
use crate::rows::{
    before_placement, declare, new_row_name, refused, row_before_placement, source, turns,
};
use crate::values::{HalfValue, PinSetValue, half_text};

/// The instances of the block's module, the schematic's, in its order.
fn instances<'a>(call: &Call<'a, '_>) -> &'a [Instance] {
    match &Layout::of(call.host).inputs.module().body {
        Some(Body::Netlist(netlist)) => &netlist.instances,
        _ => &[],
    }
}

/// What kind of row `row` is, as a refusal names it.
pub(crate) fn row_kind(row: &Native) -> &'static str {
    use rows::declarations::CellRow;
    match row {
        Native::Resistors(_) => "row of resistors",
        Native::Capacitors(_) => "row of a capacitor",
        Native::Cell(CellRow::Taps(_)) => "row of taps",
        Native::Cell(CellRow::Transistors(_)) => "row of transistors",
        Native::Instances(_) => "row of cells",
        Native::Other(_) => "row",
    }
}

/// The row of cells named `name`, the argument `argument`, that a row's word
/// declared, with the line of its word's call and the subcell that it
/// places, if it places one; or the call's failure, naming the nearest, or
/// the row's kind where it is no row of cells, which `does` says what the
/// word does with it.
fn cells_row(
    call: &Call,
    argument: &str,
    name: &str,
    does: &str,
) -> starlark::Result<(Instances, u32, Option<String>)> {
    let recorder = Layout::of(call.host).recorder.borrow();
    let Some(row) = recorder.row(name) else {
        let hint = match nearest(name, recorder.rows.iter().map(|r| r.name.as_str())) {
            Some(near) => format!(": the nearest is `{near}`"),
            None => ": declare it with `cells(...)` first".to_string(),
        };
        return Err(call.fail(format!(
            "`{argument}` is {name:?}, which no row's word declares{hint}"
        )));
    };
    match &row.row {
        Native::Instances(cells) => Ok((cells.clone(), call.line(&row.place), row.subcell.clone())),
        other => Err(call.fail(format!(
            "`{name}` is a {} and no row of cells: {does}",
            row_kind(other)
        ))),
    }
}

/// What a row of cells' pattern is, as a refusal says it.
const PATTERN: &str = "a row of cells' instances, a str, as \"X1 | X2\", or a subcell, a function \
                       of no parameters that the script's top level defines, `def name():`";

/// The subcell that `value`, a row of cells' pattern that is no str, is,
/// by its function's name: a function of no parameters that the script's
/// top level defines by a `def` of its own, told from the host's words and
/// the rest by its identity (`procedural_host::function_of`), never by its
/// name alone; but not `layout()`, the block's own program. Where the run
/// draws, the subcell is one of those whose parts and cells its cut is
/// given (`Inputs::with_subcells`). Anything else is refused at the call.
fn subcell_of<'v>(
    call: &Call,
    value: Value<'v>,
    eval: &Evaluator<'v, '_, '_>,
) -> starlark::Result<String> {
    let name = match function_of(eval, value) {
        Function::Own(Defined { name, .. }) if name == PROGRAM => {
            return Err(call.fail(format!(
                "`pattern` is `{PROGRAM}`, the block's own program, which the host calls: a row \
                 of cells places a subcell, another function of the script's top level, `def \
                 name():`"
            )));
        }
        Function::Own(Defined {
            name,
            parameters: Some(parameters),
            ..
        }) => {
            return Err(call.fail(format!(
                "the subcell `{name}` takes parameters, `{name}({parameters})`: a subcell is a \
                 function of no parameters, `def {name}():`, which the host calls alone, as a \
                 row of cells places it once; a subcell placed many times, with arguments, is to \
                 come"
            )));
        }
        Function::Own(Defined { name, .. }) => name,
        Function::Word(word) => {
            return Err(call.fail(format!(
                "`pattern` is `{word}`, a word of the host's or a function of Starlark's, and no \
                 function of the script's own: {PATTERN}"
            )));
        }
        Function::Lambda => {
            return Err(call.fail(format!(
                "`pattern` is a lambda, which names no subcell: {PATTERN}"
            )));
        }
        Function::Other(name) => {
            return Err(call.fail(format!(
                "`pattern` is the function `{name}`, which no `def` of the script's top level \
                 defines alone, as a function defined within another or one whose name the top \
                 level binds otherwise too: a subcell is a function of the top level, `def \
                 {name}():`, which the host calls alone"
            )));
        }
        Function::None => {
            return Err(call.fail(format!("`pattern` is {}: {PATTERN}", described(value))));
        }
    };
    let layout = Layout::of(call.host);
    if layout.mode == Mode::Draw && layout.inputs.subcell(&name).is_none() {
        return Err(call.fail(format!(
            "the subcell `{name}`'s part and cell aren't given: a layout's subcells are drawn \
             before it, the deepest first, each given to its placer, its part and its cell \
             (script_layout's `--callee`, or the block's own layout's `--subcells` and \
             `--subcell-cells`), once the plan has found their parts (`--plan`)"
        )));
    }
    Ok(name)
}

/// Refuses a second row of cells of the cut that places the subcell
/// `name`, as a subcell is placed once; the plan refuses a second in
/// another cut.
fn placed_once(call: &Call, name: &str) -> starlark::Result<()> {
    let recorder = Layout::of(call.host).recorder.borrow();
    let before = recorder
        .rows
        .iter()
        .find(|row| row.subcell.as_deref() == Some(name));
    match before {
        Some(row) => Err(call.fail(format!(
            "the subcell `{name}` is placed by the row of cells `{}` of line {} too: a subcell \
             is placed once, alone in its row of cells",
            row.name,
            call.line(&row.place)
        ))),
        None => Ok(()),
    }
}

/// `row`'s instances in `half`, left to right: the whole row's, or a
/// mirrored row's half's.
fn of_half(row: &Instances, half: Half) -> Vec<String> {
    match half {
        Half::Whole => row.names(),
        Half::Left => row.left.clone(),
        Half::Right => row.right.clone().unwrap_or_default(),
    }
}

/// The rows of cells' words.
#[starlark_module]
pub(crate) fn cells_words(builder: &mut GlobalsBuilder) {
    /// A row of cells named `name`, the schematic's instances of `pattern`,
    /// left to right, `|` its axis where it is mirrored, each placed as the
    /// cell that its block's own layout drew: those of `mirrored` mirrored
    /// left to right about their cells' own y axes, then those of `turned`
    /// turned counterclockwise, as Stick's `cells` says. Or, where
    /// `pattern` is a subcell, a function of no parameters that the
    /// script's top level defines (`def name():`), the subcell alone, its
    /// one instance named after the function, which `mirrored` and `turned`
    /// name, placed as the cell that its function drew (stick_format.md,
    /// "Subcells").
    fn cells<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(require = pos)] pattern: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "cells")?;
        row_before_placement(&call, "cells")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "cells", &keywords, &["mirrored", "turned"])?;
        let name = new_row_name(&call, name)?;
        let subcell = match pattern.unpack_str() {
            Some(_) => None,
            None => Some(subcell_of(&call, pattern, eval)?),
        };
        let named = Given::Str(name.clone());
        let (left, right) = match &subcell {
            Some(subcell) => (vec![subcell.clone()], None),
            None => {
                let text = str_of(&call, "pattern", pattern, PATTERN)?;
                declared::instances(text).map_err(|wrong| {
                    refused(&call, &declared::instances_call(text, &named), wrong)
                })?
            }
        };
        let mirrored = match keywords.given("mirrored") {
            None => Vec::new(),
            Some(value) => strs(
                &call,
                "mirrored",
                value,
                "a list of the instances mirrored left to right, each a str",
            )?,
        };
        let turned = match keywords.given("turned") {
            None => Vec::new(),
            Some(value) => turns(&call, value)?,
        };
        for (instance, angle) in &turned {
            declared::check_turn(instance, *angle)
                .map_err(|wrong| call.fail(format!("`cells`' `turned` {wrong}")))?;
        }
        let found = Instances {
            left,
            right,
            name: named,
            mirrored,
            turned,
            source: Some(source(&call)),
        };
        declared::check_instances(&found)
            .map_err(|wrong| refused(&call, &declared::instances_repr(&found), wrong))?;
        if let Some(subcell) = subcell {
            placed_once(&call, &subcell)?;
            let value = declare(call, "cells", name, Native::Instances(found), None, eval)?;
            let layout = Layout::of(Host::of(eval));
            if let Some(row) = layout.recorder.borrow_mut().rows.last_mut() {
                row.subcell = Some(subcell);
            }
            return Ok(value);
        }
        // Each an instance of the schematic's, which no row of cells
        // declared before places, as Stick's front end holds a diagram's.
        let all = instances(&call);
        for instance in found.names() {
            if !all.iter().any(|i| i.name == instance) {
                let top = &Layout::of(call.host).inputs.module().name;
                let hint = match nearest(&instance, all.iter().map(|i| i.name.as_str())) {
                    Some(near) => format!(": the nearest is `{near}`"),
                    None => String::new(),
                };
                return Err(call.fail(format!(
                    "`{instance}` is no instance of {top}, the schematic's module, which a row \
                     of cells places{hint}"
                )));
            }
            let recorder = Layout::of(call.host).recorder.borrow();
            let before = recorder.rows.iter().find(|row| {
                matches!(&row.row, Native::Instances(cells) if cells.names().contains(&instance))
            });
            if let Some(row) = before {
                return Err(call.fail(format!(
                    "`{instance}` stands in the row of cells `{}` of line {}: a row of cells \
                     places each instance, and an instance stands in one row",
                    row.name,
                    call.line(&row.place)
                )));
            }
        }
        declare(call, "cells", name, Native::Instances(found), None, eval)
    }

    /// The left half of the mirrored row named `row`, which `contact_set`
    /// takes.
    fn left<'v>(
        #[starlark(require = pos)] row: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "left")?;
        no_keywords(&call, "left", kwargs)?;
        let row = str_of(&call, "row", row, "a mirrored row's name, a str")?.to_string();
        Ok(eval.heap().alloc(HalfValue {
            row,
            half: Half::Left,
        }))
    }

    /// The right half of the mirrored row named `row`, which `contact_set`
    /// takes.
    fn right<'v>(
        #[starlark(require = pos)] row: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "right")?;
        no_keywords(&call, "right", kwargs)?;
        let row = str_of(&call, "row", row, "a mirrored row's name, a str")?.to_string();
        Ok(eval.heap().alloc(HalfValue {
            row,
            half: Half::Right,
        }))
    }

    /// The pins on `net` of the cells of the row of cells `row`, a row's
    /// name or a half of a mirrored one, `left(row)` or `right(row)`, which
    /// `meet` takes (Stick's `contact_set`).
    fn contact_set<'v>(
        #[starlark(require = pos)] row: Value<'v>,
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "contact_set")?;
        no_keywords(&call, "contact_set", kwargs)?;
        let (name, half) = match HalfValue::from_value(row) {
            Some(given) => (given.row.clone(), given.half),
            None => {
                let wanted = "a row of cells' name, a str, or a half of a mirrored one, \
                              `left(row)` or `right(row)`";
                (str_of(&call, "row", row, wanted)?.to_string(), Half::Whole)
            }
        };
        let net = str_of(&call, "net", net, "a net's name, a str")?.to_string();
        let (cells, _, subcell) = cells_row(
            &call,
            "row",
            &name,
            "a set of pins is the pins of a row of cells' cells",
        )?;
        if half != Half::Whole && cells.right.is_none() {
            return Err(call.fail(format!(
                "`{name}` has no halves, as its pattern {:?} has no `|`",
                cells.left.join(" ")
            )));
        }
        // An instance of the set's that joins the net, through the
        // schematic's connections, as Stick's front end reads a row of
        // cells' sets: whether a pin of it stands where the set needs it is
        // the rows' placement's to find. A subcell's pins are its part's
        // ports, which a plan, finding the parts from the block's layout
        // down, doesn't know yet as it runs its placer.
        let names = of_half(&cells, half);
        let layout = Layout::of(call.host);
        let joins = match &subcell {
            Some(_) if layout.mode == Mode::Plan => true,
            Some(subcell) => layout
                .inputs
                .subcell(subcell)
                .and_then(|s| s.part.as_option())
                .is_some_and(|part| part.ports.contains(&net)),
            None => instances(&call)
                .iter()
                .any(|i| names.contains(&i.name) && i.connections.iter().any(|c| c.net == net)),
        };
        if !joins {
            let whose = match half {
                Half::Whole => format!("`{name}`"),
                Half::Left => format!("the left half of `{name}`"),
                Half::Right => format!("the right half of `{name}`"),
            };
            let why = match &subcell {
                Some(subcell) => format!(
                    "the subcell `{subcell}`'s pins are its part's ports, the nets that cross its \
                     cut, and {net:?} is none of them"
                ),
                None => "none of its instances joins it".to_string(),
            };
            return Err(call.fail(format!("{whose} has no pin of {net:?}: {why}")));
        }
        Ok(eval.heap().alloc(PinSetValue {
            row: name,
            half,
            net,
        }))
    }

    /// Two sets of pins, of neighbouring rows of cells, that stand at one
    /// place across and join by touching (Stick's `meet`): `a` of the row
    /// above, `b` of the row below, whose cells the rows' placement moves
    /// across so that each of `b`'s pins stands under one of `a`'s; stated
    /// before `place_rows`, which places the meets stated before it, each
    /// where `exact_gap` pins its rows' gap at 0.
    fn meet<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "meet")?;
        before_placement(
            &call,
            "meet",
            "states how two rows of cells stand, which the rows are placed by",
            "state",
        )?;
        no_keywords(&call, "meet", kwargs)?;
        let wanted = "a set of a row of cells' pins, of `contact_set(row, net)`";
        let set = |argument: &str, value: Value| -> starlark::Result<Pins> {
            match PinSetValue::from_value(value) {
                Some(given) => Ok(Pins {
                    row: given.row.clone(),
                    half: given.half,
                    net: given.net.clone(),
                }),
                None => Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value)))),
            }
        };
        let (a, b) = (set("a", a)?, set("b", b)?);
        let (below, _, _) = cells_row(&call, "b", &b.row, "a meet joins rows of cells' pins")?;
        if b.half == Half::Whole && below.right.is_some() {
            return Err(call.fail(format!(
                "`meet`'s `b` is a whole row with an axis, `{0}`: the rows' placement moves a \
                 half of a mirrored row with its image, so name a half, `left({0:?})` or \
                 `right({0:?})`",
                b.row
            )));
        }
        if a.net != b.net {
            return Err(call.fail(format!(
                "this `meet` joins pins of {:?} to pins of {:?}: two sets that touch are of one \
                 net",
                a.net, b.net
            )));
        }
        let text_of = |set: &Pins| {
            format!(
                "contact_set({}, {:?})",
                half_text(&set.row, set.half),
                set.net
            )
        };
        let layout = Layout::of(call.host);
        {
            let recorder = layout.recorder.borrow();
            for set in [&a, &b] {
                let earlier = recorder
                    .meets
                    .iter()
                    .find(|meet| meet.a == *set || meet.b == *set);
                if let Some(meet) = earlier {
                    return Err(call.fail(format!(
                        "{} meets others already, at line {}: a set meets one other",
                        text_of(set),
                        call.line(&meet.place)
                    )));
                }
            }
        }
        let text = format!("meet({}, {})", text_of(&a), text_of(&b));
        layout.recorder.borrow_mut().meets.push(MeetStated {
            a,
            b,
            text,
            place: call.place,
        });
        Ok(Value::new_none())
    }

    /// The rows of cells `rows`, by their names, whose cells' fill
    /// exclusions merge over the gaps between them, for the reason `why`
    /// (Stick's `exclude_fill`, `Layout.exclude_fill` of their instances);
    /// stated before `place_rows`, which keeps no fill marker's space
    /// between two of their cells.
    fn exclude_fill<'v>(
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = crate::words::layout_call(eval, "exclude_fill")?;
        before_placement(
            &call,
            "exclude_fill",
            "groups rows of cells whose fill exclusions merge, which the rows are placed by",
            "state",
        )?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "exclude_fill", &keywords, &["why"])?;
        let Some(why) = keywords.get("why") else {
            return Err(call.fail("`exclude_fill` takes `why = `, which is left out"));
        };
        let why = str_of(
            &call,
            "why",
            why,
            "the reason, a str, which the sign-off table names",
        )?
        .to_string();
        // Refused here, at the script's place, as `leave_open`'s is: the
        // drawing's `Layout.exclude_fill` refuses it too, at none.
        if why.trim().is_empty() {
            return Err(call.fail(
                "a blank `why`: say why the rows' cells keep the fill out, which the sign-off \
                 table names",
            ));
        }
        if args.items.is_empty() {
            return Err(call.fail(
                "`exclude_fill` names no row: name its rows of cells, one or more, by their names",
            ));
        }
        let mut rows: Vec<String> = Vec::new();
        let mut members: Vec<String> = Vec::new();
        for (i, value) in args.items.iter().enumerate() {
            let argument = format!("row {}", i + 1);
            let name = str_of(&call, &argument, *value, "a row of cells' name, a str")?;
            let (cells, _, _) = cells_row(
                &call,
                &argument,
                name,
                "`exclude_fill` merges the fill exclusions of rows of cells' cells",
            )?;
            let recorder = Layout::of(call.host).recorder.borrow();
            let earlier = recorder
                .fills
                .iter()
                .find(|fill| fill.rows.iter().any(|r| r == name))
                .map(|fill| call.line(&fill.place));
            if rows.iter().any(|r| r == name) || earlier.is_some() {
                let first =
                    earlier.map_or_else(String::new, |line| format!(", first at line {line}"));
                return Err(call.fail(format!(
                    "`{name}` is excluded from the fill twice{first}: name each row of cells once, \
                     in one `exclude_fill`"
                )));
            }
            rows.push(name.to_string());
            members.extend(cells.names());
        }
        Layout::of(call.host)
            .recorder
            .borrow_mut()
            .fills
            .push(FillStated {
                rows,
                members,
                why,
                place: call.place,
            });
        Ok(Value::new_none())
    }
}

#[cfg(test)]
#[path = "cells_tests.rs"]
mod tests;
