//! **What the members of a knot are typed as while they are typed**: a data member of a cyclic
//! component, read by its fellows before any of them is typed: its annotation where it has one. What
//! it holds is in its text, as [the tie](../../knot/README.md#the-tie) stages it: a newtype's
//! construction is its head's type whatever its payload is, so a cycle through one ends there; a
//! list, dict or record literal, and a construction through a family, is typed from its parts; a
//! fellow's name is what the fellow holds; and any other part reads no fellow's value. A member
//! that reaches itself through none but the derived kinds has no finite type, and is refused.

use crate::elaborate::judge;
use crate::memory::BumpVec;
use crate::parse::{ExpressionPart, KExpression, ListItem};
use crate::scope::{Coordinate, ShapeError, Showing, Slot, Static, Store, Target};
use crate::type_lattice::{Interval, KType, NodeSchema, Parametric};
use crate::values::record_type;

use super::{Bound, ChainLevel, list_interval, unknown};

impl<'p, 'o: 'p, 'graph: 'o + 'p, 'tier: 'o, S: Store<'o>>
    super::Pass<'p, 'o, '_, 'graph, 'tier, '_, '_, S>
{
    /// What the data member `member` of the component `members` of the shape at `level` holds, by
    /// its text; `path` holds the members being read, outermost first.
    pub(super) fn member_held(
        &mut self,
        level: ChainLevel,
        members: &[Slot],
        member: Slot,
        path: &mut BumpVec<'p, Slot>,
    ) -> Result<Interval, ShapeError<'o>> {
        let shape = self.chain[level].shape();
        let declared = self.binder_at(level, member).as_type();
        let declared = declared.unwrap_or_else(unknown);
        let births = shape.births(member).is_some();
        let Some(rhs) = shape.rhs(member).filter(|_| !births) else {
            return Ok(declared);
        };
        if path.contains(&member) {
            return Err(ShapeError::NoFiniteType {
                name: shape.slot_name(member),
                at: self.source(level, self.site(level, rhs)),
            });
        }
        path.push(member);
        let held = self.part_held(level, members, rhs, path);
        path.pop();
        // An annotated member is read at its annotation, and its value must still end.
        match shape.annotation(member) {
            Some(_) => held.map(|_| declared),
            None => held,
        }
    }

    /// [`member_held`](Self::member_held) of the part `part` of a member's right-hand side.
    fn part_held(
        &mut self,
        level: ChainLevel,
        members: &[Slot],
        part: &'graph ExpressionPart<'graph>,
        path: &mut BumpVec<'p, Slot>,
    ) -> Result<Interval, ShapeError<'o>> {
        let shape = self.chain[level].shape();
        let (types, scratch) = (self.types, self.scratch);
        Ok(match part {
            ExpressionPart::Identifier(_) => {
                let fellow =
                    shape
                        .mention(shape.site(part))
                        .and_then(|mention| match mention.coordinate {
                            Coordinate::Activation {
                                hops: 0,
                                target: Target::Local(slot),
                            } => members.contains(&slot).then_some(slot),
                            _ => None,
                        });
                match fellow {
                    Some(fellow) => self.member_held(level, members, fellow, path)?,
                    None => self.leaf_held(level, part)?,
                }
            }
            ExpressionPart::Expression(node) => match node.parts {
                [only] if node.cache().builtin_shape().is_none() => {
                    self.part_held(level, members, &only.value, path)?
                }
                [_, _] => match self.construction_held(level, members, node, path)? {
                    Some(built) => built,
                    None => self.leaf_held(level, part)?,
                },
                _ => self.leaf_held(level, part)?,
            },
            ExpressionPart::ListLiteral(items) => {
                let mut elements = BumpVec::with_capacity_in(items.len(), scratch);
                for item in items.iter() {
                    let held = self.part_held(level, members, item.part(), path)?;
                    elements.push(match item {
                        ListItem::Part(_) => held,
                        ListItem::Spread(_) => self.elements_of(held),
                    });
                }
                list_interval(self, types, scratch, &elements)
            }
            ExpressionPart::DictLiteral(pairs) => {
                let mut held = BumpVec::with_capacity_in(pairs.len(), scratch);
                for (key, value) in pairs.iter() {
                    let key = self.leaf_held(level, key)?;
                    held.push((key, self.part_held(level, members, value, path)?));
                }
                self.dict_interval(&held)
            }
            ExpressionPart::RecordLiteral(fields) => {
                let mut held = BumpVec::with_capacity_in(fields.len(), scratch);
                for (name, value) in fields.iter() {
                    held.push((*name, self.part_held(level, members, value, path)?));
                }
                Interval {
                    lower: record_type(types, scratch, held.iter().map(|(n, v)| (*n, v.lower))),
                    upper: record_type(types, scratch, held.iter().map(|(n, v)| (*n, v.upper))),
                }
            }
            _ => self.leaf_held(level, part)?,
        })
    }

    /// The static type of `part`, a part that reads no fellow's value, typed ahead of the members;
    /// unknown for a quantified function, which the type it is wanted at instances as its member
    /// is typed.
    fn leaf_held(
        &mut self,
        level: ChainLevel,
        part: &'graph ExpressionPart<'graph>,
    ) -> Result<Interval, ShapeError<'o>> {
        let segment = self.chain[level].shape().segment();
        let (instance, ahead) = self.instance_site(level, part)?;
        if let Some(ahead) = ahead {
            self.held_parts.insert((segment, ahead.site), ahead.typed);
        }
        if instance.is_some() {
            return Ok(unknown());
        }
        let typed = self.part_after(level, part, None, ahead)?;
        self.held_parts
            .insert((segment, self.site(level, part)), typed);
        Ok(typed)
    }

    /// What the construction `node` of a member's right-hand side builds: `None` where its head is
    /// no type the load knows to construct.
    fn construction_held(
        &mut self,
        level: ChainLevel,
        members: &[Slot],
        node: &'graph KExpression<'graph>,
        path: &mut BumpVec<'p, Slot>,
    ) -> Result<Option<Interval>, ShapeError<'o>> {
        let [head, payload] = node.parts else {
            return Ok(None);
        };
        let (types, scratch) = (self.types, self.scratch);
        if let Some(identity) = self.head_handle(level, &head.value) {
            return Ok(match types.member_schema(identity) {
                Some(NodeSchema::NewType(_)) => Some(Interval::point(identity.into())),
                Some(NodeSchema::TypeConstructor { .. }) => {
                    let held = self.part_held(level, members, &payload.value, path)?;
                    let lower = judge::construction(self, types, scratch, (identity, held.lower));
                    Some(Interval {
                        lower: lower.unwrap_or(Parametric::from(KType::NEVER)),
                        upper: judge::construction_upper(
                            self,
                            types,
                            scratch,
                            (identity, held.upper),
                        ),
                    })
                }
                _ => None,
            });
        }
        let Some(Static::Rigid { value, .. }) = self.head_typed(level, &head.value) else {
            return Ok(None);
        };
        Ok(match judge::declared(self, types, value) {
            Some(judge::Declared::Nominal {
                shown: Showing::Member { params: [], .. },
                ..
            }) => Some(Interval::point(value)),
            _ => None,
        })
    }

    /// Give each data member of the component `members` of the shape at `level`, each seeded
    /// already, what its annotation or else its text says it holds
    /// ([`member_held`](Self::member_held)).
    pub(super) fn seed_held(
        &mut self,
        level: ChainLevel,
        members: &[Slot],
    ) -> Result<(), ShapeError<'o>> {
        let mut held = BumpVec::with_capacity_in(members.len(), self.scratch);
        let mut path = BumpVec::new_in(self.scratch);
        for member in members {
            let shape = self.chain[level].shape();
            if shape.births(*member).is_none() && shape.rhs(*member).is_some() {
                held.push((
                    *member,
                    self.member_held(level, members, *member, &mut path)?,
                ));
            }
        }
        for (member, held) in held.iter() {
            self.set_binder(level, *member, Bound::Type(*held));
        }
        Ok(())
    }
}
