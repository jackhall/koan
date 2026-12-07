//! Shared scaffolding for `program`'s suites: a program loaded over the miniature evaluator, and a
//! later root work that reads top-level bindings — or compares two — after the drain.

mod boundary;
mod evaluator;
pub(crate) mod frame_bound;
mod programs;
mod substrate;

use std::cell::RefCell;

use crate::knot::{KValue, Knotted};
use crate::memory::Bump;
use crate::program::record::Program;
use crate::program::{CellSubstrate, KBirth, KBundle, KState, Output, Ran};
use crate::scheduler::{Action, Step, StepError};
use crate::scope::{Coordinate, Target};
use crate::type_lattice::display_name;
use crate::values::tests::parts;
use crate::values::{Chain, Knotted as _, Link, Value};

use crate::values::BuildBudget;
use evaluator::{Mini, record};

thread_local! {
    /// The top-level names the next [`inspecting`] step reads, in order.
    static WANTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// Every line written to either sink since the last [`written`], in order.
    static WRITTEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Sinks that keep what they are handed for [`written`].
fn output() -> Output {
    fn keep(text: &str) {
        WRITTEN.with(|written| written.borrow_mut().push(text.to_string()));
    }
    Output {
        print: keep,
        error: keep,
    }
}

/// Everything written to either sink since the last call, which forgets it.
fn written() -> Vec<String> {
    WRITTEN.with(|written| std::mem::take(&mut *written.borrow_mut()))
}

/// `source` loaded over the miniature evaluator on a slab of `cap` cells.
fn loaded(source: &str, cap: u32) -> CellSubstrate {
    written();
    CellSubstrate::load::<Mini>(source, "<test>", cap, BuildBudget::default(), output())
        .unwrap_or_else(|error| panic!("`{source}` loads: {error:?}"))
}

/// Run `substrate`'s program, then read `names` back through a second root work in a separate call,
/// and hand back what each read.
fn run_and_read(substrate: &mut CellSubstrate, names: &[&str]) -> Vec<String> {
    assert_eq!(
        substrate.with(|running| running.ran()),
        Ok(Ran::Completed),
        "{:?}",
        written()
    );
    read_back(substrate, names)
}

/// Read `names` through a root work resumed from what the top level left at rest.
fn read_back(substrate: &mut CellSubstrate, names: &[&str]) -> Vec<String> {
    evaluator::reset();
    WANTED
        .with(|wanted| *wanted.borrow_mut() = names.iter().map(|name| name.to_string()).collect());
    substrate.with(|running| {
        running
            .inspect(inspecting)
            .expect("the inspection runs to completion")
    });
    evaluator::recorded()
}

/// Compare the top-level bindings `left` and `right` through a root work resumed from what the top
/// level left at rest, and hand back what `equals` answered.
fn compare_back(substrate: &mut CellSubstrate, left: &str, right: &str) -> String {
    evaluator::reset();
    WANTED.with(|wanted| *wanted.borrow_mut() = vec![left.to_string(), right.to_string()]);
    substrate.with(|running| {
        running
            .inspect(comparing)
            .expect("the comparison runs to completion")
    });
    evaluator::recorded().concat()
}

/// The type of the top-level binding `name`, read through a root work resumed from what the top
/// level left at rest.
fn type_back(substrate: &mut CellSubstrate, name: &str) -> String {
    evaluator::reset();
    WANTED.with(|wanted| *wanted.borrow_mut() = vec![name.to_string()]);
    substrate.with(|running| {
        running
            .inspect(typing)
            .expect("the inspection runs to completion")
    });
    evaluator::recorded().concat()
}

/// The weight in bytes of the top-level binding `name`, read as [`type_back`] reads its type. Any
/// evaluator's program may be read so, dispatch's included.
pub(crate) fn weight_back(substrate: &mut CellSubstrate, name: &str) -> String {
    evaluator::reset();
    WANTED.with(|wanted| *wanted.borrow_mut() = vec![name.to_string()]);
    substrate.with(|running| {
        running
            .inspect(weighing)
            .expect("the inspection runs to completion")
    });
    evaluator::recorded().concat()
}

/// The content digest of the top-level binding `name`, read as [`weight_back`] reads its weight.
pub(crate) fn digest_back(substrate: &mut CellSubstrate, name: &str) -> String {
    evaluator::reset();
    WANTED.with(|wanted| *wanted.borrow_mut() = vec![name.to_string()]);
    substrate.with(|running| {
        running
            .inspect(digesting)
            .expect("the inspection runs to completion")
    });
    evaluator::recorded().concat()
}

/// Where the top-level binding `name`, a quote's code, was shaped — `written`, or `composed` and
/// its root's syntax digest — then its own syntax's digest, read as [`digest_back`] reads its
/// digest.
pub(crate) fn syntax_back(substrate: &mut CellSubstrate, name: &str) -> String {
    evaluator::reset();
    WANTED.with(|wanted| *wanted.borrow_mut() = vec![name.to_string()]);
    substrate.with(|running| {
        running
            .inspect(syntaxing)
            .expect("the inspection runs to completion")
    });
    evaluator::recorded().concat()
}

/// [`digesting`]'s sibling: it records how the wanted code was shaped, and its syntax digest.
fn syntaxing<'graph>(step: Step<'_, 'graph, '_, '_, '_, '_, KBundle>) -> Action<'graph, KBundle> {
    use crate::scope::CodeSyntax;
    use crate::values::digest::syntax_digest;
    let (step, state) = step.state();
    let KState::Born(birth @ KBirth::Inspect { program, view }) = state else {
        return step.failed(StepError::Refused);
    };
    let name = WANTED.with(|wanted| wanted.borrow()[0].clone());
    let value = wanted(program, &view, &name);
    let code = (value.as_code())
        .and_then(|member| member.code())
        .expect("the wanted binding is code");
    let shaped = match code.flat().expect("the wanted code is flat") {
        CodeSyntax::Written { .. } => "written".to_string(),
        CodeSyntax::Composed { root, segment, .. } => {
            format!("composed {:?} {segment:?}", root.digest)
        }
    };
    record(format!(
        "{shaped} {:?}",
        syntax_digest(code.body().expect("flat code"))
    ));
    step.leave(birth)
}

/// [`weighing`]'s sibling: it records the wanted binding's content digest.
fn digesting<'graph>(step: Step<'_, 'graph, '_, '_, '_, '_, KBundle>) -> Action<'graph, KBundle> {
    let (step, state) = step.state();
    let KState::Born(birth @ KBirth::Inspect { program, view }) = state else {
        return step.failed(StepError::Refused);
    };
    let name = WANTED.with(|wanted| wanted.borrow()[0].clone());
    let scratch = Bump::new();
    let types = &step.types();
    let digest = wanted(program, &view, &name).digest(types, &scratch);
    record(format!("{digest:?}"));
    step.leave(birth)
}

/// [`typing`]'s sibling: it records the wanted binding's weight.
fn weighing<'graph>(step: Step<'_, 'graph, '_, '_, '_, '_, KBundle>) -> Action<'graph, KBundle> {
    let (step, state) = step.state();
    let KState::Born(birth @ KBirth::Inspect { program, view }) = state else {
        return step.failed(StepError::Refused);
    };
    let name = WANTED.with(|wanted| wanted.borrow()[0].clone());
    record(wanted(program, &view, &name).weight().bytes().to_string());
    step.leave(birth)
}

/// [`inspecting`]'s sibling: it records the wanted binding's type.
fn typing<'graph>(step: Step<'_, 'graph, '_, '_, '_, '_, KBundle>) -> Action<'graph, KBundle> {
    let (step, state) = step.state();
    let KState::Born(birth @ KBirth::Inspect { program, view }) = state else {
        return step.failed(StepError::Refused);
    };
    let name = WANTED.with(|wanted| wanted.borrow()[0].clone());
    let value = wanted(program, &view, &name);
    let types = &step.types();
    record(display_name(value.ktype(), types, program.symbols()).to_string());
    step.leave(birth)
}

/// A root work born from the top level's resting view: it records each wanted binding and leaves
/// the view at rest again, for the next inspection.
fn inspecting<'graph>(step: Step<'_, 'graph, '_, '_, '_, '_, KBundle>) -> Action<'graph, KBundle> {
    let (step, state) = step.state();
    let KState::Born(birth @ KBirth::Inspect { program, view }) = state else {
        return step.failed(StepError::Refused);
    };
    let types = &step.types();
    for name in WANTED.with(|wanted| wanted.borrow().clone()) {
        record(describe(wanted(program, &view, &name), program, types));
    }
    step.leave(birth)
}

/// [`inspecting`]'s sibling: it records whether the two wanted bindings are equal.
fn comparing<'graph>(step: Step<'_, 'graph, '_, '_, '_, '_, KBundle>) -> Action<'graph, KBundle> {
    let (step, state) = step.state();
    let KState::Born(birth @ KBirth::Inspect { program, view }) = state else {
        return step.failed(StepError::Refused);
    };
    let names = WANTED.with(|wanted| wanted.borrow().clone());
    let [left, right] = [&names[0], &names[1]].map(|name| wanted(program, &view, name));
    let bump = Bump::new();
    let types = &step.types();
    record(format!("{:?}", left.equals(&right, types, &bump)));
    step.leave(birth)
}

/// The top-level binding `name`, read through `view`.
fn wanted<'graph, 'cell>(
    program: &'graph Program<'graph>,
    view: &crate::knot::KActivationView<'graph, 'cell>,
    name: &str,
) -> KValue<'graph, 'cell> {
    let slot = program.binding(name).expect("a top-level binding");
    view.read(Coordinate::Activation {
        hops: 0,
        target: Target::Local(slot),
    })
}

/// A value in a form a test can assert on.
fn describe<'graph>(
    value: KValue<'graph, '_>,
    program: &'graph Program<'graph>,
    types: &Chain<'_, '_, '_, '_>,
) -> String {
    match value {
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => String::from("null"),
        Value::Str(text) => format!("{text:?}"),
        Value::List(list) => {
            let scratch = Bump::new();
            let cells: Vec<_> = parts(value, types, &scratch)
                .into_iter()
                .map(|cell| describe(cell, program, types))
                .collect();
            format!("[{}]@{:p}", cells.join(" "), list)
        }
        Value::Type(value) => display_name(value.handle(), types, program.symbols()).to_string(),
        Value::Knotted(member) => describe_member(member, program, types),
        // A member a frame's declared return retyped reads as the bare member it wraps.
        Value::Retyped(retyped) => describe_member(retyped.member(), program, types),
        _ => String::from("other"),
    }
}

/// A knot member: a function by the knot it sits in, a module by its members, a quote by its code,
/// its knot's size and its bindings, a data node by its knot.
fn describe_member<'graph>(
    member: Knotted<'graph, '_>,
    program: &'graph Program<'graph>,
    types: &Chain<'_, '_, '_, '_>,
) -> String {
    let knot = member
        .member()
        .knot()
        .members()
        .next()
        .expect("a knot has a member")
        .payload();
    if let Some(module) = member.module() {
        let members: Vec<_> = module
            .members()
            .iter()
            .map(|value| describe(*value, program, types))
            .collect();
        return format!("module({})", members.join(", "));
    }
    if member.function().is_some() {
        return format!("fn in {knot:p}");
    }
    if let Some(code) = member.code() {
        let bound: Vec<_> = code
            .bound()
            .iter()
            .map(|crate::values::Binding { name, link, .. }| {
                let value = match link {
                    Link::Edge(edge) if member.sibling(*edge) == member => String::from("self"),
                    Link::Edge(_) => String::from("edge"),
                    Link::Value(value) => describe(*value, program, types),
                };
                format!("{}={value}", program.symbols().display(name.symbol()))
            })
            .collect();
        return format!(
            "#({}) in {} binding [{}]",
            code.body().expect("flat code").summary(program.symbols()),
            member.member().knot().len(),
            bound.join(" ")
        );
    }
    format!("node in {knot:p}")
}
