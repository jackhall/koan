//! Symbol identity: [`Symbol`], the fixed-width handle every syntactic name travels as, and
//! [`SymbolInterner`], the run-scoped side table that turns one back into text.
//!
//! A symbol — a record field name, a struct schema field, an FN parameter name — originates in
//! source text and is fixed at declaration, so its identity is a content digest: the low 128 bits
//! of BLAKE3 over its UTF-8 bytes, the same width and collision footing as a type lattice
//! digest. [`Symbol::of`] is a pure function:
//! making a symbol needs no interner, no registry, no execution context, and equal text yields
//! equal symbols in every run.
//!
//! The interner is therefore *not* a lookup authority. Comparisons and probes go straight through
//! symbol bits; the table is written only where a syntactic name is constructed and read only
//! where one is rendered. Its growth is bounded by the run's source text. The load's table freezes
//! at the load's end, and a name recorded after it lands in the agent's overlay. Below both may lie
//! a [`StaticTexts`] tier compiled into the binary, which a record never writes.
//!
//! See [README.md](symbols/README.md): identity is a content digest, the interner is not an
//! authority.

use std::borrow::Borrow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use bumpstorage::{FrozenTable, Keyed};

/// A symbol's content identity: the low 128 bits of a BLAKE3 hash of its UTF-8 bytes.
///
/// `Copy`, lifetime-free, and compared and hashed without touching text. `Ord` is the numeric
/// order of those bits — the canonical field order for digest feeds and record cell layout.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct Symbol(pub u128);

impl Symbol {
    /// The symbol's digest. Pure — no interner, no allocation, no ambient state.
    pub fn of(text: &str) -> Symbol {
        Symbol::of_hash(blake3::hash(text.as_bytes()))
    }

    /// The low 128 bits of a finished BLAKE3 hash — the single funnel [`of`](Self::of) ends in.
    fn of_hash(hash: blake3::Hash) -> Symbol {
        let low: [u8; 16] = hash.as_bytes()[..16]
            .try_into()
            .expect("BLAKE3 output is 32 bytes");
        Symbol(u128::from_le_bytes(low))
    }
}

/// What a render path prints for a symbol whose text this run never recorded. Rendering is total,
/// so a miss is this placeholder rather than a panic.
const MISSING_SYMBOL: &str = "<symbol>";

/// The program's digest → text side table for symbols, in two tiers: the load's table, frozen at
/// the load's end ([`freeze`](Self::freeze)), and the agent's overlay, which holds each text first
/// recorded after it — a name `EVAL` parses at the run. Both may rest on a [`StaticTexts`] tier
/// ([`resting_on`](Self::resting_on)), whose texts a record skips. A render reads the overlay, the
/// load's table, then the static tier; a symbol is its text's digest, so the tiers never disagree.
///
/// Interior mutability by `RefCell`, matching the type lattice's tiers beside it: construction
/// sites hold a shared `&RunRegistries` and still need to record text. Never borrowed across a call
/// that can re-enter — [`intern`](Self::intern) and [`resolve`](Self::resolve) each take and
/// release the borrows within one statement.
#[derive(Default)]
pub struct SymbolInterner {
    texts: RefCell<TextMap>,
    overlay: RefCell<TextMap>,
    frozen: Cell<bool>,
    image: Option<&'static StaticTexts>,
}

/// One tier of a [`SymbolInterner`]: each recorded text under its symbol.
type TextMap = HashMap<Symbol, Box<str>, IdentityBuildHasher>;

impl SymbolInterner {
    pub fn new() -> Self {
        SymbolInterner::default()
    }

    /// An empty interner resting on `image`: a text the image holds renders without being
    /// recorded, and recording it writes nothing.
    pub fn resting_on(image: &'static StaticTexts) -> Self {
        SymbolInterner {
            image: Some(image),
            ..SymbolInterner::default()
        }
    }

    /// Record `text` under its symbol and hand the symbol back. Insert-if-absent: equal text
    /// already recorded costs one lookup.
    pub fn intern(&self, text: &str) -> Symbol {
        let symbol = Symbol::of(text);
        self.record_text(symbol, text);
        symbol
    }

    /// Record `text` under `symbol`, the digest the caller already holds. The one write door the
    /// public ones funnel through: a caller that classified the text has minted its digest
    /// already, so the recording costs a map lookup and no second hash.
    /// After the freeze, a text the load's table lacks goes into the overlay. A text the static
    /// tier holds is recorded nowhere.
    fn record_text(&self, symbol: Symbol, text: &str) {
        if self.image.is_some_and(|image| image.get(symbol).is_some()) {
            return;
        }
        if !self.frozen.get() {
            let mut texts = self.texts.borrow_mut();
            texts.entry(symbol).or_insert_with(|| text.into());
        } else if !self.texts.borrow().contains_key(&symbol) {
            let mut overlay = self.overlay.borrow_mut();
            overlay.entry(symbol).or_insert_with(|| text.into());
        }
    }

    /// Freeze the load's table: every text recorded from now on that it lacks goes into the
    /// overlay. Called once, at the load's end.
    pub fn freeze(&self) {
        assert!(!self.frozen.replace(true), "a symbol table freezes once");
    }

    /// `read` over the text recorded for `symbol` — the overlay's, the load's, then the static
    /// tier's — under both borrows, released as it returns.
    fn with_text<R>(&self, symbol: Symbol, read: impl FnOnce(Option<&str>) -> R) -> R {
        let (overlay, texts) = (self.overlay.borrow(), self.texts.borrow());
        read(
            overlay
                .get(&symbol)
                .or_else(|| texts.get(&symbol))
                .map(|text| &**text)
                .or_else(|| self.image?.get(symbol)),
        )
    }

    /// The text recorded for `symbol`, or `None` if nothing interned it in this run. Render paths
    /// only — a miss is a rendering placeholder, never an error.
    pub fn resolve(&self, symbol: Symbol) -> Option<String> {
        self.with_text(symbol, |text| text.map(str::to_string))
    }

    /// The text for `symbol`, or the standard placeholder when this run never interned it — the
    /// total form of [`resolve`](Self::resolve) every render path uses.
    pub fn render(&self, symbol: Symbol) -> String {
        self.resolve(symbol)
            .unwrap_or_else(|| MISSING_SYMBOL.to_string())
    }

    /// [`render`](Self::render) as a `Display` view rather than a `String`: the recorded text goes
    /// straight into the caller's formatter. A message that names a symbol costs the message's own
    /// buffer and nothing else, so a diagnostic built on the path that succeeds is as cheap as one
    /// built from a borrowed name.
    pub fn display(&self, symbol: Symbol) -> SymbolDisplay<'_> {
        SymbolDisplay {
            symbols: self,
            symbol,
        }
    }

    /// Order two symbols by their recorded text, without rendering either into a `String`.
    ///
    /// The sorted rendering arms — a record's fields, a signature's schema — order by the name a
    /// reader sees, not by digest bits, so they need text order. This compares the recorded slices
    /// in place under one borrow; a symbol this run never recorded compares as the same
    /// placeholder [`display`](Self::display) writes for it, so an unrecorded name keeps a fixed
    /// position rather than a hash-dependent one.
    pub fn compare_texts(&self, a: Symbol, b: Symbol) -> std::cmp::Ordering {
        self.with_text(a, |left| {
            self.with_text(b, |right| {
                left.unwrap_or(MISSING_SYMBOL)
                    .cmp(right.unwrap_or(MISSING_SYMBOL))
            })
        })
    }

    /// How many distinct symbols this run has recorded, in both tiers; the static tier's texts are
    /// not counted.
    pub fn len(&self) -> usize {
        self.texts.borrow().len() + self.overlay_len()
    }

    /// Whether the load's table or the overlay holds `symbol`'s text; the static tier is not read.
    /// Tests read it — koan's among them, through the `counters` feature.
    #[cfg(any(test, feature = "counters"))]
    pub fn records(&self, symbol: Symbol) -> bool {
        self.texts.borrow().contains_key(&symbol) || self.overlay.borrow().contains_key(&symbol)
    }

    /// How many distinct symbols the overlay holds: texts first recorded after the freeze.
    pub fn overlay_len(&self) -> usize {
        self.overlay.borrow().len()
    }

    /// Record a [`StaticName`]'s spelling under its memoized symbol and hand the classified symbol
    /// back — the declaration door for a name fixed in Rust source. The symbol is read off the
    /// memo, so registering the same builtin parameter in a second run costs one map lookup and no
    /// hash.
    pub fn record<S: ClassifiedSymbol>(&self, name: &StaticName<S>) -> S {
        let classified = name.symbol();
        self.record_text(classified.symbol(), name.text());
        classified
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A [`SymbolInterner::display`] view: one symbol plus the interner that may hold its text.
///
/// Holds the interner borrow only for the length of the write, so a `Display` chain that names
/// several symbols never nests the `RefCell` borrow.
pub struct SymbolDisplay<'a> {
    symbols: &'a SymbolInterner,
    symbol: Symbol,
}

impl std::fmt::Display for SymbolDisplay<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (self.symbols).with_text(self.symbol, |text| {
            formatter.write_str(text.unwrap_or(MISSING_SYMBOL))
        })
    }
}

/// A symbol's text compiled into the binary: an entry of a [`StaticTexts`] tier.
pub struct StaticText {
    symbol: Symbol,
    text: &'static str,
}

impl StaticText {
    /// The entry for `text` under `symbol`, which must be `Symbol::of(text)`: BLAKE3 is not
    /// `const`, so a generated image writes the digest as a literal and a golden test checks it.
    #[doc(hidden)]
    pub const fn imaged(symbol: u128, text: &'static str) -> Self {
        StaticText {
            symbol: Symbol(symbol),
            text,
        }
    }

    pub fn symbol(&self) -> Symbol {
        self.symbol
    }

    pub fn text(&self) -> &'static str {
        self.text
    }
}

impl Keyed for StaticText {
    type Key = Symbol;

    fn key(&self) -> Symbol {
        self.symbol
    }

    fn word(key: Symbol) -> u64 {
        key.0 as u64
    }
}

/// A tier of texts compiled into the binary, which a [`SymbolInterner`] may rest on: a frozen table
/// of [`StaticText`]s, read after the interner's own tiers and never written.
pub struct StaticTexts {
    table: FrozenTable<'static, StaticText>,
}

impl StaticTexts {
    /// The tier over `table`.
    #[doc(hidden)]
    pub const fn imaged(table: FrozenTable<'static, StaticText>) -> Self {
        StaticTexts { table }
    }

    /// The text the tier holds for `symbol`.
    pub fn get(&self, symbol: Symbol) -> Option<&'static str> {
        self.table.get(symbol).map(StaticText::text)
    }

    /// Visit every text, in slot order.
    pub fn each(&self, visit: impl FnMut(&'static StaticText)) {
        self.table.each(visit);
    }

    pub fn len(&self) -> usize {
        self.table.len()
    }

    pub fn is_empty(&self) -> bool {
        self.table.is_empty()
    }
}

/// The lexical Type-token classifier: first char ASCII-uppercase plus at least one
/// ASCII-lowercase elsewhere (`IntOrd`, `Ordered`, `Carrier`). The single canonical
/// predicate for "this name classifies as a Type token" — the parser uses it to tag a
/// `Type` part, the type-language partition (type members vs value slots in a SIG) reuses it, and [`TypeSymbol`] mints against it. See [README.md](symbols/README.md).
///
/// `const`, so a generated image checks a text's class as it compiles. It reads bytes: an ASCII
/// byte appears in UTF-8 only as itself, so it answers what a test of `char`s would.
pub const fn is_type_name(tok: &str) -> bool {
    let bytes = tok.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_uppercase() {
        return false;
    }
    let mut index = 1;
    while index < bytes.len() {
        if bytes[index].is_ascii_lowercase() {
            return true;
        }
        index += 1;
    }
    false
}

/// True iff `text` classifies as a value token: neither keyword-class nor Type-class, nor a
/// type spelling ([`is_type_spelling`]).
pub const fn is_value_name(text: &str) -> bool {
    !is_keyword_token(text) && !is_type_name(text) && !is_type_spelling(text)
}

/// True iff `text` is a **type spelling**: a parenthesized rendering, holding a space, that names
/// a type no token names — `(ELEMENT OF Elt)`, which [`TypeSymbol::spelled`] mints. No token holds
/// a space, so a spelling is disjoint from every token class and no parse reads one.
pub const fn is_type_spelling(text: &str) -> bool {
    let bytes = text.as_bytes();
    let n = bytes.len();
    if n < 3 || bytes[0] != b'(' || bytes[n - 1] != b')' {
        return false;
    }
    let mut index = 1;
    while index < n - 1 {
        if bytes[index] == b' ' {
            return true;
        }
        index += 1;
    }
    false
}

/// Suggest a value-classified rewrite of a Type-classified binder name: `IntOrd` → `int_ord`. Each
/// interior uppercase letter opens a new word. Beside [`is_type_name`] because it
/// is that classifier read backwards — the respelling every diagnostic offers when a value binds
/// under a Type token.
pub fn snake_case_identifier(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 2);
    for (i, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// The universal hole token `_`: a pure-symbol token, so [`is_keyword_token`] classifies it
/// keyword-class and it needs no lexer arm of its own. Declared once for the whole run because two
/// unrelated surfaces read the same token — `MATCH`'s catch-all arm tag, and a `CLOSE OVER`
/// capture pattern's slot position (`(HELPER _)`) — and both recognize it by comparing against this
/// memoized symbol rather than by re-classifying the spelling.
pub static WILDCARD: StaticName<KeywordSymbol> = crate::static_name!(KeywordSymbol, "_");

/// Every classified newtype below wraps exactly one [`Symbol`] behind a private field and is
/// minted only through the hidden `classify` funnel or [`declared`](ValueSymbol::declared), which
/// run the class predicate on the text. There is no raw-`Symbol` constructor: a `Symbol` alone carries no
/// evidence of what its text looked like, so admitting one would let a caller assert a class the
/// digest cannot witness. A seam holding a bare `Symbol` that needs a class classifies where the
/// text still existed, resolves the text through the run's [`SymbolInterner`] and classifies that,
/// or recovers the class from a table already keyed by a classified symbol — the recovery door
/// the `Borrow<Symbol>` impl below opens.
///
/// The classes partition by construction: [`is_keyword_token`] and [`is_type_name`] are disjoint
/// (a Type token has a lowercase letter, a keyword-class alphabetic token has none), and
/// [`ValueSymbol`] is the complement of both. So a [`ValueSymbol`] and a [`TypeSymbol`] can never
/// wrap the same text — which is what makes a value/type binding collision unrepresentable rather
/// than something a write door has to probe for.
///
macro_rules! classified_symbol {
    ($(#[$meta:meta])* $name:ident, $classifies:expr, $class:literal) => {
        $(#[$meta])*
        ///
        /// `Copy` and hashed as the single `u128` its symbol is — every table keyed by it runs the
        /// identity hasher rather than re-mixing digest bits.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
        pub struct $name(Symbol);

        impl $name {
            #[doc = concat!("The symbol for `text` if it classifies as ", $class, ", else `None`.")]
            ///
            /// Pure classification — no interning. The hidden funnel
            /// [`declared`](Self::declared) and [`static_name!`](crate::static_name) share. Only
            /// [`KeywordSymbol`] re-exports it as a surface probe (`of`): the operator and dispatch
            /// tables key by fixed tokens read back out of source. A *name* is minted at the parse
            /// that classifies it, on both sides of the partition, and every later reader carries
            /// that symbol rather than re-classifying a spelling.
            #[doc(hidden)]
            pub fn classify(text: &str) -> Option<Self> {
                $classifies(text).then(|| $name(Symbol::of(text)))
            }

            /// The symbol of a static tier's `text`, its class checked as the image compiles.
            #[doc(hidden)]
            pub const fn imaged(text: &'static StaticText) -> Self {
                assert!(
                    $classifies(text.text),
                    concat!("an imaged text classifies as ", $class)
                );
                $name(text.symbol)
            }

            #[doc = concat!("Classify `text` as ", $class, " **and** record it for rendering.")]
            ///
            /// The **declaration** constructor: a name that enters a binding table is interned so a
            /// later diagnostic naming it can resolve the text back.
            pub fn declared(text: &str, symbols: &SymbolInterner) -> Option<Self> {
                let classified = $name::classify(text)?;
                symbols.record_text(classified.symbol(), text);
                Some(classified)
            }

            /// The raw digest — for digest feeds and schema scans.
            pub fn symbol(self) -> Symbol {
                self.0
            }
        }

        impl sealed::Sealed for $name {}

        impl ClassifiedSymbol for $name {
            fn symbol(self) -> Symbol {
                self.0
            }
        }
    };
}

classified_symbol!(
    /// A **value** binding name: a token that is neither keyword-class nor Type-class (`xs`,
    /// `int_ord`, `it`). The key type of every value-side binding table.
    ValueSymbol,
    is_value_name,
    "a value token"
);

classified_symbol!(
    /// A **type** binding name: a Type token per [`is_type_name`] (`IntOrd`, `Carrier`). The key
    /// type of every type-side binding table.
    TypeSymbol,
    is_type_name,
    "a Type token"
);

classified_symbol!(
    /// A **keyword-class** token: fixed syntax, per [`is_keyword_token`] — `FN`, `+`, `<=`. Nothing
    /// *binds* to one; the class exists because the dispatch lane keys by fixed tokens.
    KeywordSymbol,
    is_keyword_token,
    "a keyword-class token"
);

impl TypeSymbol {
    /// The **spelling door**: a type symbol over a type spelling ([`is_type_spelling`]), recorded for
    /// rendering — the name of a lexical variable standing for a type no token names, spelled as
    /// that type renders. `None` where `text` is no spelling. A parse never mints one: a token is
    /// classified, and a spelling is no token.
    pub fn spelled(text: &str, symbols: &SymbolInterner) -> Option<Self> {
        let spelled = is_type_spelling(text).then(|| TypeSymbol(Symbol::of(text)))?;
        symbols.record_text(spelled.symbol(), text);
        Some(spelled)
    }
}

/// What a head reads off one of its parameters ([`TypeSymbol::head_read`]): a type member,
/// `elem.Carrier`, or the parameter's type, `TYPE OF elem`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum HeadRead {
    Member(TypeSymbol),
    TypeOf,
}

impl TypeSymbol {
    /// The key of the type-channel slot holding the head read `read` of `parameter`: a digest of
    /// the tagged pair, as [`RegistrationSymbol::of`] digests a registration, so no written name
    /// equals it. [`SymbolInterner::record_head_read`] records its spelling.
    pub fn head_read(parameter: ValueSymbol, read: HeadRead) -> TypeSymbol {
        let mut hasher = blake3::Hasher::new();
        hasher
            .update(b"head read")
            .update(&parameter.symbol().0.to_le_bytes());
        match read {
            HeadRead::Member(label) => hasher.update(&[0]).update(&label.symbol().0.to_le_bytes()),
            HeadRead::TypeOf => hasher.update(&[1]),
        };
        TypeSymbol(Symbol::of_hash(hasher.finalize()))
    }
}

impl SymbolInterner {
    /// A render-only type name spelled `text`, recorded: the Type token `text` where it is one, so
    /// it equals that written name, and otherwise a symbol tagged apart from every token's, which
    /// no written name equals. How a hidden variable is named where its name is no token (`X`).
    pub fn render_name(&self, text: &str) -> TypeSymbol {
        if let Some(name) = TypeSymbol::declared(text, self) {
            return name;
        }
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"render name").update(text.as_bytes());
        let minted = TypeSymbol(Symbol::of_hash(hasher.finalize()));
        self.record_text(minted.symbol(), text);
        minted
    }

    /// Mint the head read `read` of `parameter` ([`TypeSymbol::head_read`]) and record its
    /// spelling as written in the head, `elem.Carrier` or `TYPE OF elem`, so a message naming its
    /// slot shows the read.
    pub fn record_head_read(&self, parameter: ValueSymbol, read: HeadRead) -> TypeSymbol {
        let minted = TypeSymbol::head_read(parameter, read);
        let parameter = self.render(parameter.symbol());
        let text = match read {
            HeadRead::Member(label) => format!("{parameter}.{}", self.render(label.symbol())),
            HeadRead::TypeOf => format!("TYPE OF {parameter}"),
        };
        self.record_text(minted.symbol(), &text);
        minted
    }
}

impl KeywordSymbol {
    /// The probe constructor: classify `text` without interning it. The operator and dispatch
    /// tables key by fixed tokens read back out of source, so the keyword side admits a bare probe.
    pub fn of(text: &str) -> Option<Self> {
        KeywordSymbol::classify(text)
    }
}

/// The **recovery door**: a table keyed by [`TypeSymbol`] admits a probe by bare symbol bits, and a
/// hit hands back the *stored* key — a classified symbol minted where its text existed. Symbol
/// equality is text equality on the shared collision footing, so the probe's originating text is
/// the key's text and the recovered class is witnessed rather than asserted. Nothing is minted on
/// this path and insertion still requires a classified key, so a wrong-class probe misses against a
/// table that could never have held it.
///
/// The `Borrow` contract holds because the derived `Hash` impl hashes the single [`Symbol`] the
/// newtype wraps, byte for byte as `Symbol`'s own does, and equality is that symbol's equality.
///
/// Only `TypeSymbol` carries this: `WITH`'s pin walk and the union-variant probes are the sites
/// where a bare record-field symbol meets a Type-class member table, and nothing probes the other
/// classes by bits. See [README.md](symbols/README.md).
impl Borrow<Symbol> for TypeSymbol {
    fn borrow(&self) -> &Symbol {
        &self.0
    }
}

/// A **bindable** name: the two classes a declaration can install under by name, and the
/// registration a keyworded definition installs under its bucket key. Keywords are fixed syntax and
/// bind to nothing, so they are not a variant — [`declared`](Self::declared) of keyword text is
/// `None`.
///
/// This is the currency of a seam that accepts any class and routes on the answer: an FN
/// parameter name, a slot of a body's shape, a capture. The variant is the channel, so a site
/// carrying one threads no separate kind tag beside the name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum BinderSymbol {
    Value(ValueSymbol),
    Type(TypeSymbol),
    /// A registration slot, which no text spells: a keyworded use reaches it through its bucket
    /// key.
    Registration(RegistrationSymbol),
    /// A bucket key named where a name could be: a keyworded hole or `\` mark of a quote's code,
    /// or a key a `NEEDING` list or an `EVAL` offers. No binder declares one.
    Key(KeySymbol),
}

impl BinderSymbol {
    /// The hidden classification funnel, mirroring the per-class [`classify`](ValueSymbol::classify)
    /// the macro writes: the two bindable classes are disjoint, so probing Type-side first and
    /// value-side second decides the variant, and keyword-class text answers `None` on both.
    #[doc(hidden)]
    pub fn classify(text: &str) -> Option<Self> {
        match TypeSymbol::classify(text) {
            Some(name) => Some(BinderSymbol::Type(name)),
            None => ValueSymbol::classify(text).map(BinderSymbol::Value),
        }
    }

    /// Classify `text` as bindable **and** record it for rendering — the declaration constructor,
    /// and the only surface way to mint a `BinderSymbol` from text.
    pub fn declared(text: &str, symbols: &SymbolInterner) -> Option<Self> {
        let classified = BinderSymbol::classify(text)?;
        symbols.intern(text);
        Some(classified)
    }

    /// The raw digest.
    pub fn symbol(self) -> Symbol {
        match self {
            BinderSymbol::Value(name) => name.symbol(),
            BinderSymbol::Type(name) => name.symbol(),
            BinderSymbol::Registration(registration) => registration.symbol(),
            BinderSymbol::Key(key) => key.symbol(),
        }
    }

    /// Which side of the value/type partition this name binds on. A registration binds a function,
    /// and a key the list of functions filling it, which are values.
    pub fn bind_kind(self) -> BindKind {
        match self {
            BinderSymbol::Value(_) | BinderSymbol::Registration(_) | BinderSymbol::Key(_) => {
                BindKind::Value
            }
            BinderSymbol::Type(_) => BindKind::Type,
        }
    }
}

/// One registration's identity: the slot a keyworded definition's function is bound to, under one
/// of its bucket keys. No text spells it, and it is distinct on any chain of enclosing bodies: it
/// digests the key, the depth of the body declaring it, the statement's position there, and which
/// of the statement's keys it is. A diagnostic names the key, never this.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct RegistrationSymbol(Symbol);

impl RegistrationSymbol {
    /// The registration under `key` that the statement at `position` of a body `depth` bodies deep
    /// declares as its key number `which`.
    pub fn of(key: KeySymbol, depth: u32, position: u32, which: u8) -> RegistrationSymbol {
        let mut hasher = blake3::Hasher::new();
        hasher
            .update(b"registration")
            .update(&key.symbol().0.to_le_bytes())
            .update(&depth.to_le_bytes())
            .update(&position.to_le_bytes())
            .update(&[which]);
        RegistrationSymbol(Symbol::of_hash(hasher.finalize()))
    }

    /// The raw digest.
    pub fn symbol(self) -> Symbol {
        self.0
    }
}

/// A **bucket key's** identity: a digest of its run of keywords and slots, so `LOG _` and a call
/// spelling `LOG` beside one argument arrive at the same symbol. The run is digested as symbol bits,
/// not text, so minting one needs no interner; [`SymbolInterner::record_key`] records the spelling
/// (`LOG _`) where one is written, for a diagnostic or a rendered type naming it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct KeySymbol(Symbol);

impl KeySymbol {
    /// The key a run spells: each keyword's symbol, `None` at each slot. Tagged apart from a
    /// token's own digest, so no key's bits are a name's.
    pub fn of(run: impl IntoIterator<Item = Option<KeywordSymbol>>) -> KeySymbol {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"key");
        for element in run {
            match element {
                Some(keyword) => hasher
                    .update(&[1])
                    .update(&keyword.symbol().0.to_le_bytes()),
                None => hasher.update(&[0]),
            };
        }
        KeySymbol(Symbol::of_hash(hasher.finalize()))
    }

    /// The raw digest.
    pub fn symbol(self) -> Symbol {
        self.0
    }
}

impl SymbolInterner {
    /// Mint the key `run` spells and record its spelling — each keyword's recorded text, `_` at a
    /// slot, one space apart — so a rendering of the key reads as it is written.
    pub fn record_key(
        &self,
        run: impl IntoIterator<Item = Option<KeywordSymbol>> + Clone,
    ) -> KeySymbol {
        let key = KeySymbol::of(run.clone());
        let mut text = String::new();
        for (index, element) in run.into_iter().enumerate() {
            if index > 0 {
                text.push(' ');
            }
            match element {
                Some(keyword) => text.push_str(&self.render(keyword.symbol())),
                None => text.push_str(WILDCARD.text()),
            }
        }
        self.record_text(key.symbol(), &text);
        key
    }

    /// The key `text` spells — keywords and a `_` per slot, one space apart, `PRINT _` — minted
    /// and recorded as [`record_key`](Self::record_key) does, each keyword declared as it goes.
    /// `None` when a word is neither a keyword nor `_`. How a builtin table names the key of an
    /// overload.
    pub fn key(&self, text: &str) -> Option<KeySymbol> {
        let mut run = Vec::new();
        for word in text.split(' ') {
            run.push(match word {
                "_" => None,
                word => Some(KeywordSymbol::declared(word, self)?),
            });
        }
        Some(self.record_key(run.iter().copied()))
    }
}

/// The diagnostic a declaration raises when its binder name will not classify into the channel it
/// binds into: `wanted` is that channel, `name` the text as written. This is the token-class
/// partition stated **at the text→symbol seam** — past it the classified key types make a crossing
/// unrepresentable, so this is the one place the rule is a runtime disposition rather than a type.
/// See [README.md](symbols/README.md).
pub fn wrong_binder_class(name: &str, wanted: BindKind) -> String {
    match wanted {
        BindKind::Type => format!(
            "`{name}` is a value token, so it names a value — a type binds under a Type token \
             (uppercase-leading with at least one lowercase letter)"
        ),
        BindKind::Value => format!(
            "`{name}` is a Type token, so it names a type — a value binds under a value token \
             (snake_case)"
        ),
    }
}

/// The classified-symbol types as one bound: what [`StaticName`] is parameterized over and what
/// [`SymbolInterner::record`] accepts. Sealed — the three class newtypes plus [`BinderSymbol`] are
/// the vocabulary entire, and a further implementor would be a class the token grammar does not
/// have.
pub trait ClassifiedSymbol: Copy + sealed::Sealed {
    /// The raw digest, so a generic seam can compare and intern without knowing the class.
    fn symbol(self) -> Symbol;
}

/// Whether a binding — committed or an in-flight placeholder — lives in the value language or the
/// type language. The `data`/`types` partition is mutually exclusive: the two tables key by
/// disjoint classified symbol types, so a name is one xor the other by construction. A
/// forward-reference placeholder carries its name's own class ([`BinderSymbol`]), so a type
/// placeholder is never satisfied by a value bind, nor the reverse.
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum BindKind {
    Value,
    Type,
}

/// True iff `s` classifies as a keyword (fixed token) ([README.md](symbols/README.md)):
/// pure-symbol tokens (no ASCII letters) are always
/// keywords; alphabetic tokens are keywords iff they have at least two ASCII-uppercase letters and
/// no ASCII-lowercase letters.
///
/// `const`, reading bytes, as [`is_type_name`] is.
pub const fn is_keyword_token(s: &str) -> bool {
    let bytes = s.as_bytes();
    let (mut upper, mut lower) = (0, false);
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_uppercase() {
            upper += 1;
        } else if bytes[index].is_ascii_lowercase() {
            lower = true;
        }
        index += 1;
    }
    !lower && (upper == 0 || upper >= 2)
}

/// The hasher every 128-bit-digest-keyed map runs: the interner here, the classified scope
/// binding tables and the type lattice's node tables. A type lattice digest and a [`Symbol`] are
/// each the low 128 bits of a BLAKE3 hash, so they are already uniformly distributed and
/// re-hashing would only cost cycles: keep the low 64 bits and use them directly as the bucket
/// index.
///
/// Every other write is a bug — such a table is keyed by one `u128` digest and nothing else, so a
/// call to any other `write_*` means a key type slipped in that this hasher cannot distribute.
#[derive(Default)]
pub struct IdentityHasher(u64);

impl Hasher for IdentityHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _bytes: &[u8]) {
        panic!("an identity-hashed table is keyed by a single 128-bit digest and nothing else");
    }

    fn write_u128(&mut self, value: u128) {
        self.0 = value as u64;
    }
}

/// [`IdentityHasher`] as a `BuildHasher`.
pub type IdentityBuildHasher = BuildHasherDefault<IdentityHasher>;

mod sealed {
    pub trait Sealed {}
}

impl sealed::Sealed for BinderSymbol {}

impl ClassifiedSymbol for BinderSymbol {
    fn symbol(self) -> Symbol {
        BinderSymbol::symbol(self)
    }
}

/// A symbol whose spelling is fixed in Rust source — a keyword a builtin shape fixes, a builtin
/// type's name — declared once and minted once.
///
/// The text is `&'static`, so its symbol is the same bits for the whole process and there is no
/// reason to re-derive it. The memo is a [`LazyLock`](std::sync::LazyLock) over the class's own
/// `classify`, which makes the first read a mint and every read after it a load: a path that reads
/// the name on every call hashes nothing, and the class predicate still runs, at first touch,
/// on the same text the spelling would have been classified from.
///
/// A `LazyLock` memo of a pure function is not run state: [`Symbol::of`] answers the same bits in
/// every run and every process, so the cached value cannot carry anything from one run into the
/// next. Build one with [`static_name!`](crate::static_name), which supplies the mint closure and
/// names the class in the panic message.
pub struct StaticName<S: 'static> {
    text: &'static str,
    symbol: std::sync::LazyLock<S>,
}

impl<S: 'static> StaticName<S> {
    /// Declare a name from its spelling and the mint that classifies it. `const`, so a `static`
    /// can hold one; nothing runs until the first [`symbol`](Self::symbol).
    pub const fn new(text: &'static str, mint: fn() -> S) -> Self {
        StaticName {
            text,
            symbol: std::sync::LazyLock::new(mint),
        }
    }

    /// The spelling as written — what a diagnostic naming this name renders.
    pub fn text(&self) -> &'static str {
        self.text
    }
}

impl<S: Copy> StaticName<S> {
    /// The classified symbol, minted on first read and loaded thereafter.
    pub fn symbol(&self) -> S {
        *self.symbol
    }
}

/// Declare a [`StaticName`] of a given class from a literal spelling:
/// `static NAME: StaticName<ValueSymbol> = static_name!(ValueSymbol, "name");`.
///
/// The class predicate runs at first read, and a spelling that will not classify panics there
/// naming itself and the class it failed — a build-time mistake in programmer-written text, not a
/// runtime disposition.
#[macro_export]
macro_rules! static_name {
    ($class:ty, $text:literal) => {
        $crate::symbols::StaticName::<$class>::new($text, || {
            <$class>::classify($text).expect(concat!(
                "`",
                $text,
                "` classifies as a ",
                stringify!($class)
            ))
        })
    };
}

#[cfg(test)]
mod tests;
