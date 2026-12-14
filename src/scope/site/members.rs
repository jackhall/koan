//! The positions a use's selection and a `MATCH`'s arms question number their members by, and the
//! sets keyed by them.
//!
//! A candidate has three positions: on its use's list ([`ListPosition`]), among the candidates
//! the use's selection asks of ([`Asked`]), and in the list a table ranks
//! ([`Entry`](super::super::typed::Entry)); a `MATCH` arm has one, as written ([`MatchArm`]). Each
//! is its own type, so one passed for another is a compile error. A set of them is a bit each of a
//! word ([`Members`]), so a site answer holding one is `Copy` and borrows nothing; the load refuses
//! a use or a `MATCH` past [`MOST_KEPT`], and only a counter or a set mints a position a set keys
//! by, so no set is asked to hold one past its width.

use std::marker::PhantomData;

/// A candidate's position on its use's list, holes and candidates the load drops included.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ListPosition(pub u16);

/// A candidate's position among those a use's selection asks of: the candidates the load keeps,
/// in list order. Minted only by [`AskedCounter`] and [`Members`], so below [`MOST_KEPT`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Asked(u16);

/// A `MATCH` arm's position among its arms, as written. Minted only by [`Members`], so below
/// [`MOST_KEPT`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct MatchArm(u16);

/// The most candidates a use keeps, and the most arms of a `MATCH`: a set of them is a bit each of
/// a word, so a site answer holding one is `Copy` and borrows nothing.
pub const MOST_KEPT: usize = 64;

/// The witness that a position is minted by a set or a counter: only this module makes one.
pub struct Minting(());

/// A position a [`Members`] set keys by.
pub trait Member: Copy {
    /// The position as a number, from 0.
    fn index(self) -> u16;
    /// The position numbered `index`, which a set or a counter mints below [`MOST_KEPT`].
    fn at(index: u16, minting: Minting) -> Self;
}

macro_rules! member {
    ($member:ident) => {
        impl $crate::scope::Member for $member {
            fn index(self) -> u16 {
                self.0
            }
            fn at(index: u16, _: $crate::scope::Minting) -> Self {
                $member(index)
            }
        }

        impl $member {
            /// The position as a number, from 0.
            pub fn index(self) -> u16 {
                self.0
            }

            /// The position numbered `index`, for a test to build a set or a question by.
            #[cfg(test)]
            pub fn testing(index: u16) -> Self {
                $member(index)
            }
        }
    };
}

member!(Asked);
member!(MatchArm);
pub(in crate::scope) use member;

/// Mints the asked candidates of one use in order: `None` past [`MOST_KEPT`].
#[derive(Default)]
pub struct AskedCounter {
    next: u16,
}

impl AskedCounter {
    /// The next candidate's position among those asked, `None` past [`MOST_KEPT`].
    pub fn mint(&mut self) -> Option<Asked> {
        (usize::from(self.next) < MOST_KEPT).then(|| {
            self.next += 1;
            Asked(self.next - 1)
        })
    }
}

/// A set of a use's asked candidates, a `MATCH`'s arms or a table's entries, keyed by `I`: a bit
/// each.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Members<I> {
    bits: u64,
    keyed: PhantomData<I>,
}

impl<I: Member> Members<I> {
    pub const EMPTY: Self = Members {
        bits: 0,
        keyed: PhantomData,
    };

    fn of(bits: u64) -> Self {
        Members {
            bits,
            keyed: PhantomData,
        }
    }

    fn bit(member: I) -> u64 {
        1 << member.index()
    }

    /// Every member numbered below `count`, which is at most [`MOST_KEPT`].
    pub fn below(count: usize) -> Self {
        assert!(
            count <= MOST_KEPT,
            "a set holds at most {MOST_KEPT} members"
        );
        Self::of(u64::MAX.checked_shr(64 - count as u32).unwrap_or(0))
    }

    pub fn only(member: I) -> Self {
        Self::of(Self::bit(member))
    }

    pub fn insert(&mut self, member: I) {
        self.bits |= Self::bit(member);
    }

    pub fn remove(&mut self, member: I) {
        self.bits &= !Self::bit(member);
    }

    pub fn contains(self, member: I) -> bool {
        self.bits & Self::bit(member) != 0
    }

    pub fn len(self) -> usize {
        self.bits.count_ones() as usize
    }

    pub fn is_empty(self) -> bool {
        self.bits == 0
    }

    /// The member numbered `index`, where the set holds it.
    pub fn get(self, index: u16) -> Option<I> {
        let held = u32::from(index) < u64::BITS && self.bits >> index & 1 == 1;
        held.then(|| I::at(index, Minting(())))
    }

    /// The lone member, where the set holds one.
    pub fn single(self) -> Option<I> {
        (self.len() == 1).then(|| I::at(self.bits.trailing_zeros() as u16, Minting(())))
    }

    /// The members, in ascending order.
    pub fn iter(self) -> impl Iterator<Item = I> {
        let mut bits = self.bits;
        std::iter::from_fn(move || {
            let at = (bits != 0).then(|| bits.trailing_zeros() as u16)?;
            bits &= bits - 1;
            Some(I::at(at, Minting(())))
        })
    }

    pub fn union(self, other: Self) -> Self {
        Self::of(self.bits | other.bits)
    }

    pub fn intersection(self, other: Self) -> Self {
        Self::of(self.bits & other.bits)
    }

    pub fn difference(self, other: Self) -> Self {
        Self::of(self.bits & !other.bits)
    }

    /// The set as its word, a bit per member by its number: for a digest.
    pub fn word(self) -> u64 {
        self.bits
    }
}

impl<I: Member> FromIterator<I> for Members<I> {
    fn from_iter<T: IntoIterator<Item = I>>(members: T) -> Self {
        let mut set = Self::EMPTY;
        for member in members {
            set.insert(member);
        }
        set
    }
}
