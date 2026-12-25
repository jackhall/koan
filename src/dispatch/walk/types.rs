//! The walk's side of the type half: the walk as the elaborator's [`TypeContext`], and steps two
//! and three of a unit — its declarations, then its type expressions, its guards, its
//! registrations and the callables it births — through the elaborator's entry points
//! ([`crate::elaborate::declarations`] and its siblings).
//!
//! A registration closed and unquantified is checked against the builtin overloads at its key
//! where it is typed ([`overlap`]), outside a quote's code, whose
//! closing record keeps its first overlap for the `EVAL` running it to report. A binding that makes
//! a deferred body's part no code refuses it in its words
//! ([`SiteRule::NeverCode`](crate::scope::SiteRule::NeverCode)).

use crate::elaborate::judge;
use crate::elaborate::{self, Signatures, Stop, Tools, TypeContext};
use crate::elaborate::{SignatureMember, signature_member};
use crate::memory::BumpVec;
use crate::scope::{
    Answer, AskRole, BodyShape, Born, Component, Coordinate, LexicalLevel, Located, NeverSatisfied,
    PathName, Position, Question, Registration, Resolved, Segment, ShapeError, ShapeKind, Shapes,
    Site, SiteLayout, Slot, StaticCallable, StaticRegistered, StaticType, Store, TypeExpression,
    Unknown, Variable,
};
use crate::symbols::BinderSymbol;
use crate::type_lattice::{DeclaredType, Interval, KType, Parametric, PathClass};

use super::super::check::overlap;
use super::{Bound, ChainLevel, Pass};

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>> TypeContext<'graph, 'o>
    for Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    fn shapes(&self) -> &'graph Shapes<'graph> {
        self.shapes
    }

    fn declared(&self, body: Segment, slot: Slot) -> StaticType<'o> {
        self.declared_cell(self.shape_at(body), slot)
    }

    fn registered(&self, body: Segment, slot: Slot) -> StaticRegistered<'o> {
        self.registered_cell(self.shape_at(body), slot)
    }

    fn callable(&self, body: Segment) -> StaticCallable<'o> {
        self.callable_cell(self.shape_at(body))
    }

    fn surfaced(&self, body: Segment, slot: Slot) -> Option<KType> {
        self.surfaced_type(self.level_of(body)?, slot)
    }

    fn group_levels(&self, body: Segment) -> &'o [Parametric] {
        self.born(body).map_or(&[], |born| born.levels)
    }

    fn expression(&self, segment: Segment, site: Site) -> StaticType<'o> {
        self.type_cell(self.shape_at(segment), site)
    }

    fn value_holding(&self, segment: Segment, coordinate: Coordinate) -> Option<Bound<'o>> {
        let level = self.level_of(segment)?;
        let held = self.read_declared(level, coordinate);
        let Bound::Type(typed) = held else {
            return Some(held);
        };
        // A read one point is that type: closed, the name a binder or a quote's code's capture is
        // typed at, or written over the paths of the names behind the binder, which their binding
        // closes.
        if judge::spelled_point(typed).is_some() {
            return Some(held);
        }
        // A module binder whose static type is not one point carries a name beside it, which
        // every binding of it answers. `read_declared` noted what the read crossed.
        let carried = (self.landed_slot_ungathered(level, coordinate))
            .and_then(|(at, slot)| self.giver_ungathered(self.unknown_at(at, slot)))
            .and_then(|giver| giver.carried())
            .filter(|carried| judge::is_carried(self, self.types, carried.ty()));
        Some(match carried {
            Some(carried) => Bound::Type(Interval::point(carried.ty())),
            None => held,
        })
    }

    fn resolution(&self, root: Segment, level: usize) -> Option<Resolved> {
        self.resolution_at(root, level)
    }

    fn class_variable(&self, segment: Segment, class: PathClass) -> Option<Variable> {
        let level = self.level_of(segment)?;
        (self.reachable(level, class)).then(|| self.located_class(level, class))
    }

    fn note(&self, unknowns: &[Unknown]) {
        Pass::note(self, unknowns);
    }

    fn marks(&self) -> &dyn crate::elaborate::judge::Derives<Unwalked = std::convert::Infallible> {
        self
    }
}

impl<'p, 'o: 'p, 'x, 'graph: 'o + 'p, 'tier: 'o, 'pair, 'reg, S: Store<'o>>
    Pass<'p, 'o, 'x, 'graph, 'tier, 'pair, 'reg, S>
{
    /// The type the surfaced type name at `slot` of the `USING … SCOPE` body at `level` is, where
    /// the module its `USING` reads declares the member exactly at its static type: a manifest
    /// member, or a head parameter the type pins, closed. A member the type leaves abstract, or
    /// declares over a name a run binds, is the run's to bind.
    pub(super) fn surfaced_type(&self, level: ChainLevel, slot: Slot) -> Option<KType> {
        judge::static_of(self.types, self.surfaced_as(level, slot)?)
    }

    /// The type the module the `USING` of the body at `level` reads declares for the type name its
    /// block surfaces at `slot`, at its static type: a manifest member, or what the type pins a
    /// head parameter to. `None` for any other name, and one the type leaves unpinned.
    pub(super) fn surfaced_as(&self, level: ChainLevel, slot: Slot) -> Option<Parametric> {
        let shape = self.chain[level].shape();
        if !matches!(shape.slot_name(slot), BinderSymbol::Type(_))
            || shape.position_of(slot) != Position::PARAMETER
        {
            return None;
        }
        let super::Entering::Surfaced(surfacing, tag, _) = self.entering_of(level.outer()?, shape)
        else {
            return None;
        };
        self.gather(tag);
        self.surfaced_at(surfacing.upper, shape, slot)
    }

    /// The type a module of static upper end `module` declares for the type name the `USING …
    /// SCOPE` body `shape` surfaces at `slot`: `None` for any other name, and one `module` leaves
    /// unpinned.
    pub(super) fn surfaced_at(
        &self,
        module: Parametric,
        shape: &BodyShape<'_>,
        slot: Slot,
    ) -> Option<Parametric> {
        let name @ BinderSymbol::Type(_) = shape.slot_name(slot) else {
            return None;
        };
        if shape.position_of(slot) != Position::PARAMETER {
            return None;
        }
        match signature_member(self, self.types, self.scratch, module, name)? {
            SignatureMember {
                declared: DeclaredType::Type(declared),
                unpinned: None,
            } => Some(declared),
            _ => None,
        }
    }

    /// What the type half's rules are handed.
    pub(super) fn tools(
        &self,
    ) -> Tools<'_, 'p, 'graph, 'tier, 'pair, 'reg, 'x, crate::knot::Knotted<'graph, 'graph>> {
        Tools {
            builtins: self.builtins,
            types: self.types,
            scratch: self.scratch,
            symbols: self.store.spellings().symbols(),
        }
    }

    /// `attempt`, typed again after each path it asks for is resolved ([`Stop::Unresolved`]): what
    /// an asking attempt gathered is dropped, so what it types is gathered once. It ends, since
    /// each request resolves one more of the chain's paths or refuses.
    fn typing<T>(
        &mut self,
        mut attempt: impl FnMut(&Self) -> Result<T, Stop<'o>>,
    ) -> Result<T, ShapeError<'o>> {
        loop {
            let gathered = self.units.gathered();
            match attempt(self) {
                Ok(typed) => return Ok(typed),
                Err(Stop::Refused(refusal)) => return Err(refusal),
                Err(Stop::Unresolved(asked)) => {
                    self.units.ungather(gathered);
                    self.resolve_asked(asked)?;
                }
            }
        }
    }

    /// Step two: declare `component`, a component of type binders of the shape at `level`.
    pub(super) fn declare(
        &mut self,
        level: ChainLevel,
        component: &Component<'graph>,
    ) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape();
        let mut fixed = BumpVec::new_in(self.scratch);
        self.typing(|pass| {
            fixed.clear();
            elaborate::declarations(
                pass,
                pass.tools(),
                pass.lay,
                shape,
                component,
                &mut |slot, typed| fixed.push((slot, typed)),
            )
        })?;
        for (slot, typed) in fixed {
            self.set_declared(level, slot, typed);
        }
        Ok(())
    }

    /// Step three's types: the type expressions of the shape at `level` at `expressions`, indices
    /// into its own in program order, then each `MATCH … WITH` guard against the others of its arm
    /// set, what a binding may make alike laid at the first expression's site
    /// ([`SiteRule::RepeatedGuard`](crate::scope::SiteRule::RepeatedGuard)), and each
    /// `MATCH … UNDER`'s arms against its union.
    pub(super) fn type_expressions(
        &mut self,
        level: ChainLevel,
        expressions: &[u32],
    ) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape();
        let all = shape.type_expressions();
        let mut written: BumpVec<'_, &TypeExpression<'graph>> = BumpVec::new_in(self.scratch);
        written.extend(expressions.iter().map(|at| &all[*at as usize]));
        for expression in written.iter() {
            self.type_expression(level, expression)?;
        }
        let repeats = elaborate::guards(
            self,
            self.types,
            shape,
            &written,
            self.scratch,
            |expression| self.type_cell(shape, expression.site),
        );
        // The first repeat refuses in its words, here or under a binding making two guards alike.
        if let Some(first) = written.first() {
            let mut chain = self.refusals(level, first.site, SiteLayout::RepeatedGuard);
            for (question, rigid, refusal) in repeats.iter() {
                let role = |refusal| AskRole::Repeats { refusal };
                chain.refuses(role, *question, rigid.map(Answer::Bool), *refusal)?;
            }
            self.lay_refusals(chain);
        }
        let bound = |clause| {
            let level = LexicalLevel::of_node(judge::lexical_level(self.types, clause)?);
            self.shapes.written_bound(shape.segment(), level)
        };
        elaborate::arms_under(
            self.scratch,
            shape,
            &written,
            |expression| self.type_cell(shape, expression.site),
            |clause| self.shown_variants(clause),
            bound,
        )
    }

    /// Type `expression`, one of the shape at `level`'s.
    pub(super) fn type_expression(
        &mut self,
        level: ChainLevel,
        expression: &TypeExpression<'graph>,
    ) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape();
        let typed = self.typing(|pass| {
            elaborate::expression(pass, pass.tools(), pass.lay, shape, expression)
        })?;
        self.set_expression(level, expression.site, typed);
        Ok(())
    }

    /// Step three's registration: the entry of `registration`, one the shape at `level` binds, and
    /// its overlap check.
    pub(super) fn register(
        &mut self,
        level: ChainLevel,
        registration: &Registration<'graph>,
    ) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape();
        let typed = self.typing(|pass| {
            let mut signatures: Signatures<'p> = BumpVec::new_in(pass.scratch);
            elaborate::registration(
                pass,
                pass.tools(),
                pass.lay,
                shape,
                registration,
                &mut signatures,
            )
        })?;
        self.set_registered(level, registration.slot, typed);
        let asked = overlap(
            &*self,
            shape,
            registration,
            typed,
            self.builtins,
            self.types,
            self.scratch,
        );
        // A quote's code keeps an overlap at every binding for the `EVAL` running it to report
        // (its closing record's); one a binding makes is the instance's at the `EVAL`'s entry.
        let in_code =
            (self.chain.up_to(level).iter()).any(|at| at.shape().kind() == ShapeKind::Code);
        // A builtin it overlaps refuses it in that overload's words, here or under a binding
        // making it overlap.
        let (Some(asked), Some(site)) = (asked, shape.birth_site(registration.slot)) else {
            return Ok(());
        };
        let mut chain = self.refusals(level, site, SiteLayout::Overlap);
        for refusal in asked.refusals.iter() {
            chain.arm(*refusal);
        }
        let refused = chain.refuses_in(AskRole::Overlaps, asked.question, asked.rigid);
        match refused {
            Err(_) if in_code => Ok(()),
            refused => {
                refused?;
                self.lay_refusals(chain);
                Ok(())
            }
        }
    }

    /// Step three's birth: the callable `body`, born in the shape at `level`, typed through its
    /// encloser's names, beside its own group as its body reads it and its parameters that digest
    /// at a constant cost. An untraced body's part is typed first, read where the callable is born.
    pub(super) fn birth(
        &mut self,
        level: ChainLevel,
        body: &'graph BodyShape<'graph>,
    ) -> Result<(), ShapeError<'o>> {
        if body.deferred() {
            self.deferred(level, body)?;
        }
        let shape = self.chain[level].shape();
        // A combined form's every slot births the one body: its registration's is among them.
        let registration = self
            .shapes
            .parent(body.segment())
            .and_then(|(_, statement)| {
                (shape.statement_slots(statement as usize).iter())
                    .filter_map(|slot| shape.registration(*slot))
                    .find(|registration| {
                        (shape.births(registration.slot))
                            .is_some_and(|born| born.segment() == body.segment())
                    })
            });
        let typed = self.typing(|pass| {
            elaborate::callable(pass, pass.tools(), pass.lay, shape, body, registration)
        })?;
        let levels = elaborate::own_levels(&*self, self.tools(), self.lay, body, typed);
        let born = Born {
            callable: typed,
            levels,
            instance: None,
        };
        self.set_born(body.segment(), born);
        // A body whose value is read takes its last statement's: a registration's quantified
        // function there would hand on a value no type solves.
        if let Some(registration) = registration
            && let Some(index) = shape.position_of(registration.slot).statement_index()
            && index + 1 == shape.body().len()
            && matches!(
                shape.kind(),
                ShapeKind::Callable | ShapeKind::Block | ShapeKind::Code
            )
            && matches!(self.callable(body), Bound::Scheme(..))
        {
            return Err(ShapeError::QuantifiedValue {
                at: shape.body()[index].source,
            });
        }
        Ok(())
    }

    /// The part an untraced `body`, born in the shape at `level`, is written as, typed there: a load
    /// refusal where it can never be code, laid as a binding's
    /// ([`SiteRule::NeverCode`](crate::scope::SiteRule::NeverCode)).
    fn deferred(
        &mut self,
        level: ChainLevel,
        body: &'graph BodyShape<'graph>,
    ) -> Result<(), ShapeError<'o>> {
        let shape = self.chain[level].shape();
        let form = body.form().expect("a callable's body records its form");
        let site = shape
            .site_of_body(form)
            .expect("a callable's form has a body");
        let Located::Part(part) = shape.located(site) else {
            unreachable!("a body's site locates its part")
        };
        let typed = self.part(level, part)?;
        self.offered(level, site, form.source)?;
        let (types, scratch) = (self.types, self.scratch);
        let wanted = KType::ANY_CODE.into();
        let at = self.source(level, site);
        // A binding that puts the part outside all code refuses it in these words.
        let refused = NeverSatisfied {
            value: typed,
            wanted,
        };
        let asked = Question::Satisfies {
            value: typed,
            wanted,
        };
        let refusal = ShapeError::BodyNotCode { refused, at };
        let mut chain = self.refusals(level, site, SiteLayout::NeverCode);
        let rigid = judge::satisfies_decided(self, types, scratch, typed, wanted);
        let role = |refusal| AskRole::Unsatisfiable { refusal };
        chain.refuses(role, asked, rigid, refusal)?;
        self.lay_refusals(chain);
        Ok(())
    }

    /// What the path at `level` of the chain `root` roots resolves to, where the walk resolved it,
    /// what resolving it gathered gathered again.
    pub(super) fn resolution_at(&self, root: Segment, level: usize) -> Option<Resolved> {
        Some(self.resolved_at(root, PathName::Spelled(level))?.resolved)
    }
}
