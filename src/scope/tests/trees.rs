//! Content trees as a walk and a memo read them: one walk hands a rule each part once, where a walk
//! down every path would first; and an unnamed tree's digest tells apart two trees differing in any
//! one field, while no such tree is like another.

use proptest::prelude::*;

use crate::memory::{Bump, collect, resident};
use crate::scope::{
    ArmClause, ArmGuard, ArmNode, Binder, BornAt, Built, Identity, KnotNode, Leaf, NodeCapture,
    Part, Reach, Segment, Site, Slot, Tree, Unfolded, Within,
};
use crate::scope::{tree_own_types, tree_types};
use crate::symbols::{BinderSymbol, SymbolInterner};
use crate::type_lattice::{DeclaredType, KType, Parametric};
use crate::values::tests::TestTypes;
use crate::values::{Chain, ContentDigest};

const TYPES: [KType; 6] = [
    KType::NUMBER,
    KType::STR,
    KType::BOOL,
    KType::NULL,
    KType::ANY,
    KType::NEVER,
];

/// One node of a generated tree: its kind, the two nodes before it that it is built over, and its
/// type, each read modulo what there is.
type Node = (u8, usize, usize, usize);

fn nodes() -> impl Strategy<Value = Vec<Node>> {
    prop::collection::vec(
        (0..7u8, any::<usize>(), any::<usize>(), 0..TYPES.len()),
        1..12,
    )
}

fn unnamed<'a>(site: u32) -> Tree<'a> {
    Tree::Leaf(Leaf::Unnamed(Site(site)))
}

fn binder(slot: u32) -> Binder {
    Binder::at_slot(Segment(0), Slot(slot))
}

fn record<'a>(
    bump: &'a Bump,
    names: [BinderSymbol; 2],
    parts: [(Tree<'a>, Option<KType>); 2],
) -> Tree<'a> {
    let fields = (names.into_iter().zip(parts)).map(|(name, (tree, own))| {
        let own = own.map(Parametric::from);
        (name, Part { tree, own })
    });
    Tree::building_open(resident(bump, Built::Record(collect(bump, fields))))
}

/// The tree `nodes` writes, each built over nodes written before it, so a later one shares what an
/// earlier one holds.
fn built<'a>(
    types: &Chain<'_, '_, '_, '_>,
    bump: &'a Bump,
    names: [BinderSymbol; 2],
    nodes: &[Node],
) -> Tree<'a> {
    let mut laid: Vec<&'a Tree<'a>> = vec![resident(bump, unnamed(0))];
    for (at, (kind, left, right, ty)) in nodes.iter().copied().enumerate() {
        let (left, right) = (laid[left % laid.len()], laid[right % laid.len()]);
        let ty = TYPES[ty];
        laid.push(resident(
            bump,
            match kind {
                0 => unnamed(at as u32 + 1),
                1 => Tree::bound(binder(at as u32), &[], None),
                2 => Tree::retyped(types, ty.into(), left),
                3 => Tree::view(types, (ty.into(), ty.into()), &[], left, right, None),
                4 => Tree::arm(resident(
                    bump,
                    ArmNode {
                        arms: collect(bump, [guard(1, ty)].into_iter()),
                        index: 0,
                        clause: ArmClause::With,
                        scrutinee: *left,
                        chain: &[],
                    },
                )),
                5 => {
                    let arguments = [(Slot(0), *left), (Slot(1), *right)];
                    let call = Unfolded {
                        callee: Segment(1),
                        arguments: collect(bump, arguments.into_iter()),
                        solution: collect(bump, [(Slot(2), ty.into())].into_iter()),
                    };
                    Tree::bound(
                        binder(at as u32),
                        &[],
                        Some(resident(bump, Within::Call(call))),
                    )
                }
                _ => record(bump, names, [(*left, Some(ty)), (*right, None)]),
            },
        ));
    }
    *laid[laid.len() - 1]
}

fn guard(arm: u32, admits: KType) -> ArmGuard {
    ArmGuard {
        arm: Segment(arm),
        admits: Some(admits.into()),
    }
}

/// Each type and each unnamed leaf's site a walk down every path of `tree` meets, as it first does.
fn down_every_path(
    tree: &Tree<'_>,
    types: &mut Vec<DeclaredType<Parametric>>,
    sites: &mut Vec<Site>,
) {
    tree_own_types(tree, &mut |ty| push_new(types, ty));
    if let Tree::Leaf(Leaf::Unnamed(site)) = tree {
        push_new(sites, *site);
    }
    tree.subtrees(&mut |subtree| down_every_path(subtree, types, sites));
}

fn push_new<T: PartialEq>(into: &mut Vec<T>, each: T) {
    if !into.contains(&each) {
        into.push(each);
    }
}

fn names(symbols: &SymbolInterner) -> [BinderSymbol; 2] {
    ["a", "b"].map(|name| BinderSymbol::Value(super::value_name(name, symbols)))
}

proptest! {
    /// A walk of each part once meets every type and name a walk of every path does, in the order
    /// that one first does, and meets no laid tree twice.
    #[test]
    fn a_walk_of_each_part_once_meets_what_every_path_holds(nodes in nodes()) {
        let bump = Bump::new();
        let held = TestTypes::new(&bump);
        let types = held.load();
        let symbols = SymbolInterner::new();
        let tree = built(&types, &bump, names(&symbols), &nodes);

        let (mut every, mut sites) = (Vec::new(), Vec::new());
        down_every_path(&tree, &mut every, &mut sites);

        let mut once = Vec::new();
        tree_types(&tree, &mut |ty| push_new(&mut once, ty));
        prop_assert_eq!(every, once);

        let (mut reached, mut at) = (Vec::new(), Vec::new());
        let stopped = tree.reach(|tree| {
            at.push(std::ptr::from_ref(tree));
            if let Tree::Leaf(Leaf::Unnamed(site)) = tree {
                push_new(&mut reached, *site);
            }
            Reach::Enter
        });
        prop_assert!(!stopped);
        prop_assert_eq!(sites, reached);
        let count = at.len();
        at.sort_unstable();
        at.dedup();
        prop_assert_eq!(at.len(), count, "a laid tree is met once");
    }

    /// One text written twice, laid apart, has one identity; and a tree an unnamed leaf sits in is
    /// like no tree, itself included.
    #[test]
    fn an_identity_is_a_tree_s_fields_and_never_where_it_is_laid(nodes in nodes()) {
        let bump = Bump::new();
        let held = TestTypes::new(&bump);
        let types = held.load();
        let symbols = SymbolInterner::new();
        let [first, again] =
            [(); 2].map(|()| built(&types, &bump, names(&symbols), &nodes));
        prop_assert_eq!(first.identity(), again.identity());
        let unnamed = matches!(first.identity(), Identity::Unnamed(_));
        prop_assert_eq!(first.same_as(&again), !unnamed);
        prop_assert_eq!(first.same_as(&first), !unnamed);
    }
}

/// Two trees over an unnamed leaf that differ in one field have two digests, for each field of each
/// node built by hand: a memo keyed on one never answers for the other.
#[test]
fn an_unnamed_tree_s_digest_tells_each_field_apart() {
    let bump = &Bump::new();
    let held = TestTypes::new(bump);
    let types = &held.load();
    let symbols = SymbolInterner::new();
    let [a, b] = names(&symbols);
    let (number, text) = (KType::NUMBER, KType::STR);
    let leaf = unnamed(0);
    let [left, right] = [0, 1].map(|site| resident(bump, unnamed(site)));
    let context = |hides: KType| collect(bump, [(text, hides)].into_iter());

    let view = |application: KType, admitted: KType, context, source, underlying, from| {
        let ends = (application.into(), admitted.into());
        Tree::view(types, ends, context, source, underlying, from)
    };
    let base = view(number, number, context(number), left, left, Some(number));
    let mut differ = vec![
        ("a leaf's site", leaf, unnamed(1)),
        (
            "a retype's type",
            Tree::retyped(types, number.into(), left),
            Tree::retyped(types, text.into(), left),
        ),
        (
            "a retype's source",
            Tree::retyped(types, number.into(), left),
            Tree::retyped(types, number.into(), right),
        ),
    ];
    for (field, other) in [
        (
            "a view's application",
            view(text, number, context(number), left, left, Some(number)),
        ),
        (
            "the type a view's source is admitted at",
            view(number, text, context(number), left, left, Some(number)),
        ),
        (
            "a view's context",
            view(number, number, context(text), left, left, Some(number)),
        ),
        (
            "a view's source",
            view(number, number, context(number), right, left, Some(number)),
        ),
        (
            "a view's underlying",
            view(number, number, context(number), left, right, Some(number)),
        ),
        (
            "what a view's fit solves",
            view(number, number, context(number), left, left, None),
        ),
    ] {
        differ.push((field, base, other));
    }

    let parts = |names, own: Option<KType>, tree| record(bump, names, [(tree, own), (leaf, None)]);
    let base = parts([a, b], Some(number), leaf);
    for (field, other) in [
        ("a record's names", parts([b, a], Some(number), leaf)),
        ("a part's own type", parts([a, b], Some(text), leaf)),
        ("a part without a type", parts([a, b], None, leaf)),
        ("a part's tree", parts([a, b], Some(number), unnamed(1))),
    ] {
        differ.push((field, base, other));
    }
    let tagged = |head: KType, own: KType| {
        let payload = Part {
            tree: leaf,
            own: Some(own.into()),
        };
        Tree::building_open(resident(bump, Built::Tagged { head, payload }))
    };
    differ.push(("a head", tagged(number, number), tagged(text, number)));
    differ.push((
        "a payload's type",
        tagged(number, number),
        tagged(number, text),
    ));

    let arm = |guards: [ArmGuard; 2], index, clause, scrutinee| {
        let arms = collect(bump, guards.into_iter());
        Tree::arm(resident(
            bump,
            ArmNode {
                arms,
                index,
                clause,
                scrutinee,
                chain: &[],
            },
        ))
    };
    let guards = [guard(1, number), guard(2, number)];
    let base = arm(guards, 0, ArmClause::With, leaf);
    let under = ArmClause::Under(number.into());
    for (field, other) in [
        ("an arm's index", arm(guards, 1, ArmClause::With, leaf)),
        (
            "another arm's block",
            arm([guards[0], guard(3, number)], 0, ArmClause::With, leaf),
        ),
        (
            "a guard's type",
            arm([guards[0], guard(2, text)], 0, ArmClause::With, leaf),
        ),
        ("a clause", arm(guards, 0, under, leaf)),
        ("a scrutinee", arm(guards, 0, ArmClause::With, unnamed(1))),
    ] {
        differ.push((field, base, other));
    }

    let call = |callee, slot, point: KType, argument| {
        let call = Unfolded {
            callee: Segment(callee),
            arguments: collect(bump, [(Slot(slot), argument)].into_iter()),
            solution: collect(bump, [(Slot(5), point.into())].into_iter()),
        };
        Tree::bound(binder(0), &[], Some(resident(bump, Within::Call(call))))
    };
    let base = call(1, 0, number, leaf);
    for (field, other) in [
        ("a callee", call(2, 0, number, leaf)),
        ("a parameter", call(1, 1, number, leaf)),
        ("a point", call(1, 0, text, leaf)),
        ("an argument", call(1, 0, number, unnamed(1))),
    ] {
        differ.push((field, base, other));
    }

    let code = |_| ContentDigest::NONE;
    let knot = |body: u32, born: KType, tree, index| {
        let nodes = [0u32, 1].map(|at| KnotNode {
            body: Segment(body + at),
            born: BornAt::Solution(collect(bump, [born.into()].into_iter())),
            captures: collect(bump, [(0, NodeCapture::Tree(tree))].into_iter()),
        });
        Tree::knot(types, &code, collect(bump, nodes.into_iter()), index)
    };
    let base = knot(1, number, leaf, 0);
    for (field, other) in [
        ("a member's body", knot(2, number, leaf, 0)),
        ("a member's instance", knot(1, text, leaf, 0)),
        ("a member's capture", knot(1, number, unnamed(1), 0)),
        ("the member read", knot(1, number, leaf, 1)),
    ] {
        differ.push((field, base, other));
    }

    for (field, one, other) in differ {
        let [one, other] = [one, other].map(|tree| tree.identity());
        assert!(
            matches!((one, other), (Identity::Unnamed(_), Identity::Unnamed(_))),
            "{field}: both are unnamed"
        );
        assert_ne!(one, other, "{field} tells two trees apart");
    }
}
