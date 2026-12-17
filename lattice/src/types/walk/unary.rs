//! The unary driver: one arm table, three entry points.
//!
//! [`children`] lists a compound node's children in a fixed order, each with the variance its
//! position carries; [`reassemble`] puts a node back together from replacement children in that
//! same order. Every structural recursion over one type is [`visit`] or [`rebuild`] over that
//! pair, so a new compound variant is a compile error in exactly two matches here. Both walk nodes
//! by reference, from node to child: [`visit`] needs no chain at all, and [`rebuild`] takes one
//! only to re-intern what it rebuilds.
//! [`visit_free_quantified`] is [`visit`] narrowed to the free `Quantified` positions, the probe
//! every scheme check shares.
//!
//! A scheme's group bounds are no children: its body's variables carry them, so [`visit`] reaches
//! each through the body. [`rebuild`] rebuilds them too, by the same rule, so the rebuilt scheme
//! binds its body at what the rule made of them.
//!
//! A signature's members and a sealed member's schema are closed content: neither driver reaches
//! inside one. The seal's two sibling walks and a carrier's read-back alone enter a signature, by a
//! rule that hands it to
//! [`TypeChain::signature_mapped`](crate::types::chain::TypeChain::signature_mapped) or its
//! read-only twin.
//!
//! Both entry points take the scratch allocator the walk's transient buffers — each node's child
//! list and the rebuilt children — are built in.
//!
//! Types are hash-consed, so a type is a DAG: a node met through two parents is one node. A walk
//! that met it once per path would cost exponentially in how deeply shared nodes nest. So
//! [`rebuild`] keeps what it rebuilt each `(node, context)` to, and rebuilds a shared node once per
//! call. That makes a rebuild rule's contract: it is a function of the node and its [`Context`],
//! and may be asked once however often the node occurs. A walk whose rule reads every occurrence
//! is a [`visit`], which keeps nothing; [`visit_once`] is the visit for an idempotent rule. A walk
//! that seeks what a node's stored flags rule out skips the node whole, which costs no table.

#[cfg(any(test, feature = "counters"))]
use std::cell::Cell;

use bumpstorage::{BumpAllocator, BumpBackedMap, BumpBackedSet, BumpVec, bump_set, bump_table};

use super::Variance;
use crate::types::chain::TypeChain;
use crate::types::handle::{Handle, KType, Naming, TypeHandle};
use crate::types::node::TypeNode;
use crate::types::record::map_fields;
use crate::types::shape::{DispatchTokenElement, map_slots};
use crate::types::stored::Linked;
use crate::types::tiers::Habitat;

/// What a [`visit`] rule does at the node it was handed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Visit {
    /// Walk this node's children.
    Descend,
    /// Leave this subtree alone and carry on with the rest of the walk.
    Skip,
    /// End the whole walk here.
    Stop,
}

/// What the driver knows about the position a rule is looking at: all a rule sees beside the node,
/// so with the node's handle it keys what [`rebuild`] keeps and what [`visit_once`] has entered.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Context {
    binder_depth: usize,
    variance: Variance,
}

impl Context {
    fn root(variance: Variance) -> Self {
        Context {
            binder_depth: 0,
            variance,
        }
    }

    /// Schemes on the path from the root to here, the root included: `0` means a
    /// [`TypeNode::Quantified`] seen here is **free**, `1` that it is bound by the root scheme's own
    /// group.
    pub fn binder_depth(&self) -> usize {
        self.binder_depth
    }

    /// Polarity of the current position: flipped once per enclosing function parameter or shape
    /// slot, [`Variance::Co`] at the root.
    pub fn variance(&self) -> Variance {
        self.variance
    }
}

/// Walk `root` pre-order, handing every node reached to `at`. Returns whether the walk stopped
/// early — the verdict a "does this type contain …" probe reads.
pub fn visit<'run>(
    scratch: BumpAllocator<'_>,
    root: Linked<'run>,
    at: &mut impl FnMut(Linked<'run>, &TypeNode<'run, Linked<'run>>, &Context) -> Visit,
) -> bool {
    visit_in(scratch, root, Variance::Co, at)
}

/// [`visit`] with the root's own polarity supplied — what a walk over a position already known to
/// be contravariant takes, such as the occurrence census over one argument slot of a shape being
/// interned, which has no shape node above it yet to flip the variance for it.
pub fn visit_in<'run>(
    scratch: BumpAllocator<'_>,
    root: Linked<'run>,
    variance: Variance,
    at: &mut impl FnMut(Linked<'run>, &TypeNode<'run, Linked<'run>>, &Context) -> Visit,
) -> bool {
    let mut context = Context::root(variance);
    visit_at(scratch, root, &mut context, at)
}

/// [`visit_in`] over the **free** `Quantified` positions of `root` alone: a nested scheme is
/// skipped whole, every other node is descended, and each free variable's index is handed to
/// `at` with its context. Returns whether `at` stopped the walk.
pub fn visit_free_quantified(
    scratch: BumpAllocator<'_>,
    root: Linked<'_>,
    variance: Variance,
    at: &mut impl FnMut(usize, &Context) -> Visit,
) -> bool {
    visit_in(scratch, root, variance, &mut |kt, node, context| {
        if !kt.contains_quantified() || node.binds_quantifiers() {
            return Visit::Skip;
        }
        match *node {
            TypeNode::Quantified { index, .. } => at(index, context),
            _ => Visit::Descend,
        }
    })
}

/// [`visit`] for a rule that is **idempotent**: one that a second visit of a `(node, context)` it
/// was handed before tells nothing new, such as a probe for something a subtree holds. Each pair
/// is entered once, so a type whose shared nodes nest costs its distinct nodes, not its paths.
pub fn visit_once<'run>(
    scratch: BumpAllocator<'_>,
    root: Linked<'run>,
    at: &mut impl FnMut(Linked<'run>, &TypeNode<'run, Linked<'run>>, &Context) -> Visit,
) -> bool {
    let mut context = Context::root(Variance::Co);
    let mut entered: BumpBackedSet<(Handle, Context)> = bump_set(scratch);
    let mut once =
        |kt: Linked<'run>, node: &TypeNode<'run, Linked<'run>>, context: &Context| match entered
            .insert((kt.handle(), *context))
        {
            true => at(kt, node, context),
            false => Visit::Skip,
        };
    visit_at(scratch, root, &mut context, &mut once)
}

fn visit_at<'run>(
    scratch: BumpAllocator<'_>,
    kt: Linked<'run>,
    context: &mut Context,
    at: &mut impl FnMut(Linked<'run>, &TypeNode<'run, Linked<'run>>, &Context) -> Visit,
) -> bool {
    #[cfg(any(test, feature = "counters"))]
    VISITED.with(|count| count.set(count.get() + 1));
    let node = kt.view();
    match at(kt, &node, context) {
        Visit::Stop => return true,
        Visit::Skip => return false,
        Visit::Descend => {}
    }
    let kids = child_list(scratch, &node);
    if kids.is_empty() {
        return false;
    }
    let binder = node.binds_quantifiers();
    if binder {
        context.binder_depth += 1;
    }
    let outer = context.variance;
    let mut stopped = false;
    for (child, flips) in kids.iter().copied() {
        context.variance = if flips { outer.flipped() } else { outer };
        if visit_at(scratch, child, context, at) {
            stopped = true;
            break;
        }
    }
    context.variance = outer;
    if binder {
        context.binder_depth -= 1;
    }
    stopped
}

/// Rebuild `root` with `rule` applied at every node before descent: `Some(k)` replaces the node and
/// stops there, `None` lets the driver descend.
///
/// Rebuilt composites re-intern through the chain's ordinary doors — a union through the
/// canonicalizing one — so a rebuild that changes nothing returns the input node and interns not
/// one node. A node met again under the same context is answered what it was rebuilt to before,
/// without asking `rule` (see the module comment).
pub fn rebuild<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    root: Linked<'run>,
    rule: &mut impl FnMut(Linked<'run>, &TypeNode<'run, Linked<'run>>, &Context) -> Option<Linked<'run>>,
) -> Linked<'run> {
    rebuild_keeping(types, scratch, root, rule, ARM)
}

/// [`rebuild`] keeping nothing: what the suite checks the kept rebuild against.
#[cfg(test)]
pub(crate) fn rebuild_unkept<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    root: Linked<'run>,
    rule: &mut impl FnMut(Linked<'run>, &TypeNode<'run, Linked<'run>>, &Context) -> Option<Linked<'run>>,
) -> Linked<'run> {
    rebuild_keeping(types, scratch, root, rule, usize::MAX)
}

/// How many nodes a rebuild enters before it starts keeping what it rebuilt: a small type, as most
/// are, is walked without a table.
const ARM: usize = 32;

/// What one [`rebuild`] call has rebuilt, by node and context, once it has entered `arm` nodes.
struct Kept<'s, 'run> {
    entered: usize,
    arm: usize,
    table: Option<BumpBackedMap<'s, (Handle, Context), Linked<'run>>>,
}

fn rebuild_keeping<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    root: Linked<'run>,
    rule: &mut impl FnMut(Linked<'run>, &TypeNode<'run, Linked<'run>>, &Context) -> Option<Linked<'run>>,
    arm: usize,
) -> Linked<'run> {
    #[cfg(any(test, feature = "counters"))]
    REBUILDS.with(|count| count.set(count.get() + 1));
    let mut context = Context::root(Variance::Co);
    let mut kept = Kept {
        entered: 0,
        arm,
        table: None,
    };
    rebuild_at(types, scratch, root, &mut context, rule, &mut kept)
}

fn rebuild_at<'s, 'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'s>,
    kt: Linked<'run>,
    context: &mut Context,
    rule: &mut impl FnMut(Linked<'run>, &TypeNode<'run, Linked<'run>>, &Context) -> Option<Linked<'run>>,
    kept: &mut Kept<'s, 'run>,
) -> Linked<'run> {
    #[cfg(any(test, feature = "counters"))]
    REBUILT.with(|count| count.set(count.get() + 1));
    let key = (kt.handle(), *context);
    if let Some(table) = &kept.table
        && let Some(&rebuilt) = table.get(&key)
    {
        return rebuilt;
    }
    kept.entered += 1;
    if kept.table.is_none() && kept.entered >= kept.arm {
        #[cfg(any(test, feature = "counters"))]
        KEPT_TABLES.with(|count| count.set(count.get() + 1));
        kept.table = Some(bump_table(scratch));
    }
    let node = kt.view();
    if let Some(replacement) = rule(kt, &node, context) {
        return replacement;
    }
    // A projection's base is a lexical variable or a derived name over concrete ends. Only a
    // reading through intervals replaces one, and that reading answers the projection itself.
    if let TypeNode::Projection { .. } = node {
        return kt;
    }
    let kids = child_list(scratch, &node);
    if kids.is_empty() {
        return kt;
    }
    let binder = node.binds_quantifiers();
    if binder {
        context.binder_depth += 1;
    }
    let outer = context.variance;
    let mut rebuilt = BumpVec::with_capacity_in(kids.len(), scratch);
    let mut changed = false;
    for (child, flips) in kids.iter().copied() {
        context.variance = if flips { outer.flipped() } else { outer };
        let new = rebuild_at(types, scratch, child, context, rule, kept);
        changed |= new != child;
        rebuilt.push(new);
    }
    context.variance = outer;
    if binder {
        context.binder_depth -= 1;
    }
    // A scheme's group bounds are handles beside its body, which binds each again at its
    // variables: each is rebuilt by the same rule, outside the group, after the body.
    if let TypeNode::Scheme { group, .. } = node {
        for bound in group.bounds {
            let held = types.enter(bound.raw());
            let new = rebuild_at(types, scratch, held, context, rule, kept);
            changed |= new != held;
            rebuilt.push(new);
        }
    }
    let rebuilt = match changed {
        true => reassemble(types, scratch, &node, &rebuilt).unwrap_or(kt),
        false => kt,
    };
    if let Some(table) = &mut kept.table {
        table.insert(key, rebuilt);
    }
    rebuilt
}

#[cfg(any(test, feature = "counters"))]
thread_local! {
    /// How many [`rebuild`] calls have run. Koan's suite reads it, beside [`REBUILT`], for the nodes
    /// a rebuild enters.
    pub static REBUILDS: Cell<usize> = const { Cell::new(0) };
    /// How many nodes every rebuild has entered, those answered from what it kept included.
    pub static REBUILT: Cell<usize> = const { Cell::new(0) };
    /// How many rebuilds entered enough nodes to start keeping them.
    pub static KEPT_TABLES: Cell<usize> = const { Cell::new(0) };
    /// How many nodes every visit has handed its rule.
    pub static VISITED: Cell<usize> = const { Cell::new(0) };
}

/// A node's children, in [`children`]'s order, in a buffer sized to their count.
fn child_list<'s, 'run>(
    scratch: BumpAllocator<'s>,
    node: &TypeNode<'run, Linked<'run>>,
) -> BumpVec<'s, (Linked<'run>, bool)> {
    let mut count = 0;
    children(node, &mut |_, _| count += 1);
    let mut kids = BumpVec::with_capacity_in(count, scratch);
    children(node, &mut |kt, flips| kids.push((kt, flips)));
    kids
}

/// **The arm table.** Every compound node's children, in the order [`reassemble`] reads them back,
/// each handed to `out` with whether its position flips variance.
///
/// A signature and a sealed member are leaves: one is closed content, the other content-addressed
/// by its component.
pub fn children<'run>(
    node: &TypeNode<'run, Linked<'run>>,
    out: &mut impl FnMut(Linked<'run>, bool),
) {
    match *node {
        TypeNode::Number
        | TypeNode::Str
        | TypeNode::Bool
        | TypeNode::Null
        | TypeNode::Identifier
        | TypeNode::Symbol
        | TypeNode::TypeNameToken
        | TypeNode::Expression
        | TypeNode::SigiledTypeExpr
        | TypeNode::RecordType
        | TypeNode::Literal
        | TypeNode::Block
        | TypeNode::Declaration
        | TypeNode::Binder
        | TypeNode::Name
        | TypeNode::Keyword
        | TypeNode::Any
        | TypeNode::AnyValue
        | TypeNode::AnyCode
        // Its kind is a ground code leaf, so nothing under it is ever rebuilt.
        | TypeNode::CodeNeeding { .. }
        | TypeNode::CodeUnbuilt { .. }
        | TypeNode::Never
        | TypeNode::OfKind(_)
        | TypeNode::DeferredReturn(_)
        | TypeNode::Sibling(_)
        // A carrier's met bound is payload, read by a signature's fit alone.
        | TypeNode::Carrier { .. }
        | TypeNode::Signature { .. }
        | TypeNode::SetMember { .. } => {}
        TypeNode::List { element } => out(element, false),
        TypeNode::Dict { key, value } => {
            out(key, false);
            out(value, false);
        }
        TypeNode::Record { fields } => fields.values().for_each(|kt| out(kt, false)),
        TypeNode::KFunction { params, ret } => {
            params.values().for_each(|kt| out(kt, true));
            out(ret, false);
        }
        TypeNode::ExpressionShape { elements, ret, .. } => {
            for element in elements.iter() {
                if let DispatchTokenElement::Slot(kt) = element {
                    out(kt, true);
                }
            }
            out(ret, false);
        }
        // The body's own node flips its parameters and slots.
        TypeNode::Scheme { body, .. } => out(body, false),
        TypeNode::Union { members } => members.iter().for_each(|m| out(m, false)),
        // A bound is concrete, and a rebuild that reaches inside one keeps it concrete: no rule
        // here finds a variable in a bound to replace.
        TypeNode::ConstructorApply {
            constructor,
            arguments,
        } => {
            out(constructor, false);
            arguments.values().for_each(|kt| out(kt, false));
        }
        // A rigid variable's one child is its bound; a lexical variable's and a derived name's
        // are its two ends.
        TypeNode::Lexical { lower, bound, .. } | TypeNode::Derived { lower, bound, .. } => {
            out(lower, false);
            out(bound, false);
        }
        TypeNode::Quantified { bound, .. }
        | TypeNode::Path { bound, .. }
        | TypeNode::Parameter { bound, .. } => out(bound, false),
        // A projection's one child is its base, which a visit descends to. A rebuild does not: a
        // reading through intervals answers the projection whole.
        TypeNode::Projection { base, .. } => out(base, false),
        // An application's pins; its signature is closed.
        TypeNode::SignatureApply { pins, .. } => pins.values().for_each(|kt| out(kt, false)),
        TypeNode::SignatureMeet { members } => members.iter().for_each(|m| out(m, false)),
    }
}

/// **The other half of the arm table.** One node plus replacement children, in [`children`]'s
/// order — a scheme's rebuilt group bounds after its body — re-interned through the chain's own
/// doors. `None` for a node with no children.
fn reassemble<'run>(
    types: &TypeChain<'run, impl Habitat<'run>>,
    scratch: BumpAllocator<'_>,
    node: &TypeNode<'run, Linked<'run>>,
    new: &[Linked<'run>],
) -> Option<Linked<'run>> {
    Some(match *node {
        TypeNode::List { .. } => types.list(new[0]),
        TypeNode::Dict { .. } => types.dict(new[0], new[1]),
        TypeNode::Record { fields } => {
            let mut values = new.iter();
            let fields = map_fields(scratch, fields.raw(), |_| {
                *values.next().expect("one replacement per field")
            });
            types.record(scratch, &fields)
        }
        TypeNode::KFunction { params, .. } => {
            let (values, ret) = new.split_at(params.len());
            let mut values = values.iter();
            let params = map_fields(scratch, params.raw(), |_| {
                *values.next().expect("one replacement per parameter")
            });
            types.function_type(scratch, &params, ret[0])
        }
        TypeNode::ExpressionShape {
            elements, classes, ..
        } => {
            let mut slots = new.iter();
            let rebuilt = map_slots(scratch, elements.iter(), |_| {
                *slots.next().expect("one replacement per slot position")
            });
            let ret = *slots.next().expect("the return follows the slots");
            types.shape_type(&rebuilt, classes.copied_into(scratch), ret)
        }
        // The rebuilt body still reads the group in its old order, which the door renumbers: a
        // rebuild that drops a variable's first occurrence moves it.
        // The rebuilt group bounds follow the body, so the group binds the body at them.
        TypeNode::Scheme { group, .. } => {
            let mut bounds = BumpVec::with_capacity_in(group.bounds.len(), scratch);
            bounds.extend(new[1..].iter().map(|bound| KType::read(bound)));
            let rebuilt = types.bind_group(scratch, group.names, &bounds, group.binding, new[0]);
            rebuilt
                .expect("a rebuild keeps the bounds its pieces read")
                .0
        }
        TypeNode::Union { .. } => types.union_of(scratch, new),
        TypeNode::ConstructorApply { arguments, .. } => {
            let mut values = new[1..].iter();
            let arguments = map_fields(scratch, arguments.raw(), |_| {
                *values.next().expect("one replacement per argument")
            });
            types.constructor_apply(scratch, new[0], &arguments)
        }
        TypeNode::Quantified { index, .. } => types.quantified_node(index, new[0]),
        TypeNode::Lexical { level, name, .. } => {
            types.lexical_node(scratch, level, name, new[0], new[1])
        }
        TypeNode::Path { class, name, .. } => types.path_node(class, name, new[0]),
        TypeNode::Derived { term, spelling, .. } => {
            types.derived_node(scratch, term, spelling, new[0], new[1])
        }
        TypeNode::Parameter { name, .. } => types.parameter(name, new[0]),
        TypeNode::SignatureApply { signature, pins } => {
            let mut values = new.iter();
            let pins = map_fields(scratch, pins.raw(), |_| {
                *values.next().expect("one replacement per pin")
            });
            types.signature_apply(scratch, signature, &pins)
        }
        TypeNode::SignatureMeet { .. } => types.signature_meet(scratch, new),
        // No wildcard: [`children`] gives each of these no child, or [`rebuild_at`] returns a
        // projection before its child, so none is ever rebuilt, and a new compound variant fails
        // to compile here rather than silently keeping its old handle.
        TypeNode::Projection { .. }
        | TypeNode::Number
        | TypeNode::Str
        | TypeNode::Bool
        | TypeNode::Null
        | TypeNode::Identifier
        | TypeNode::Symbol
        | TypeNode::TypeNameToken
        | TypeNode::Expression
        | TypeNode::SigiledTypeExpr
        | TypeNode::RecordType
        | TypeNode::Literal
        | TypeNode::Block
        | TypeNode::Declaration
        | TypeNode::Binder
        | TypeNode::Name
        | TypeNode::Keyword
        | TypeNode::Any
        | TypeNode::AnyValue
        | TypeNode::AnyCode
        | TypeNode::CodeNeeding { .. }
        | TypeNode::CodeUnbuilt { .. }
        | TypeNode::Never
        | TypeNode::OfKind(_)
        | TypeNode::DeferredReturn(_)
        | TypeNode::Sibling(_)
        | TypeNode::Carrier { .. }
        | TypeNode::Signature { .. }
        | TypeNode::SetMember { .. } => return None,
    })
}
