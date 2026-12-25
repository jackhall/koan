//! A path read through a module a body builds or is handed: every way here to make the module, by
//! every way to hold it, by every place to read the path. What the load can name the module by
//! turns on all three together, so a rule that answers one pair of them says little of the third.

use super::run;
use crate::dispatch::graph::COMPARED;

/// `Counter`, two modules at it that carry different types, the types and functions the
/// programs hold and make modules by, and `NAME`, one overload to each carried type and one taking
/// whatever a carrier may be, so that a call over an open carrier loads.
const GIVEN: &str = "\
SIG Counter FOR ALL #[Carrier] = #[(VAL zero :Carrier)]
SIG Outer = #[(VAL inner :Counter)]
SIG Deep = #[(VAL mid :Outer)]
MODULE ints = (LET zero = 0)
MODULE strs = (LET zero = \"s\")
NEWTYPE Hop = :{it :Counter}
NEWTYPE Box = :{o :Outer}
NEWTYPE Two = :{h :Hop}
EXPR #(MKM c :Counter) -> Counter = #(MODULE m OVER #[c] = (LET zero = c.zero))
EXPR #(MKT c :Counter) -> Counter = #(MKM c)
EXPR #(KEEP c :Counter) -> Counter = #(c)
EXPR #(MKO c :Counter) -> Outer = #(MODULE q OVER #[c] = (LET inner = c))
EXPR #(MKN c :Counter) -> Outer = #(MODULE q OVER #[c] = (LET inner = (MKM c)))
EXPR #(NAME x :Number) -> Str = #(\"number\")
EXPR #(NAME x :Str) -> Str = #(\"str\")
EXPR FOR ALL #[Elt] #(NAME x :Elt) -> Str = #(\"other\")
";

/// The local module `LOCAL` builds in the body itself, at no signature.
const LOCAL: &str = "k";

/// Each expression making a module over the body's parameter `d`.
const MAKES: [&str; 9] = [
    "d",
    "(MKM d)",
    "(MKT d)",
    "((MKM d) :! Counter)",
    "(MKM (MKM d))",
    "(KEEP (MKM d))",
    LOCAL,
    "(MATCH 1 WITH #{0: d, _: d})",
    "(MATCH 1 WITH #{0: (MKM d), _: (MKM d)})",
];

/// A way to hold the made module, written `@`, under the name `r`.
struct Hold {
    statements: &'static [&'static str],
    /// The value members from `r` to the module.
    chain: &'static str,
    /// The type a parameter holding `r` is declared at.
    typed: &'static str,
    /// Whether a type gives the module a signature on the way, so a module built at none has a
    /// `Carrier` to read.
    signed: bool,
}

const fn hold(
    statements: &'static [&'static str],
    chain: &'static str,
    typed: &'static str,
    signed: bool,
) -> Hold {
    Hold {
        statements,
        chain,
        typed,
        signed,
    }
}

const HOLDS: [Hold; 14] = [
    hold(&["LET r = @"], "", ":Counter", false),
    hold(&["LET r :Counter = @"], "", ":Counter", true),
    hold(&["LET r = (Hop {it = @})"], ".it", ":Hop", true),
    hold(
        &["LET e = @", "LET r = (Hop {it = e})"],
        ".it",
        ":Hop",
        true,
    ),
    hold(&["LET r = {it = @}"], ".it", ":{it :Counter}", false),
    hold(
        &["LET r :{it :Counter} = {it = @}"],
        ".it",
        ":{it :Counter}",
        true,
    ),
    hold(
        &["LET e = @", "MODULE r OVER #[e] = (LET inner = e)"],
        ".inner",
        ":Outer",
        false,
    ),
    hold(
        &[
            "LET e = @",
            "MODULE q OVER #[e] = (LET inner = e)",
            "LET r :Outer = q",
        ],
        ".inner",
        ":Outer",
        true,
    ),
    hold(&["LET r = (MKO @)"], ".inner", ":Outer", true),
    hold(&["LET r = (MKN @)"], ".inner", ":Outer", true),
    hold(&["LET r = (Box {o = (MKO @)})"], ".o.inner", ":Box", true),
    hold(
        &["LET r = (Two {h = (Hop {it = @})})"],
        ".h.it",
        ":Two",
        true,
    ),
    hold(
        &["LET o = (MKO @)", "MODULE r OVER #[o] = (LET mid = o)"],
        ".mid.inner",
        ":Deep",
        true,
    ),
    hold(
        &["LET r = (MATCH 1 WITH #{0: (MKO @), _: (MKO @)})"],
        ".inner",
        ":Outer",
        true,
    ),
];

/// A place to read the path at.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    /// In the body holding the module.
    Here,
    /// Nowhere: the value alone is read.
    Value,
    /// Off another name for the module.
    Alias,
    /// Off the root, over a value read off another name for the module.
    Mixed,
    /// In a `MATCH` branch, a closure's body or a `MODULE` body inside that one.
    Branch,
    Closure,
    Module,
    /// Off another name for the module, in a closure's body or a `MODULE` body.
    AliasClosure,
    AliasModule,
    /// In a `MODULE` body, off a name annotated there.
    Annotated,
    /// In a function passed what holds the module, a closure inside one, one passing it on, and
    /// one recurring on it.
    Callee,
    CalleeClosure,
    Relay,
    Recursion,
}

const PLACES: [Place; 14] = [
    Place::Here,
    Place::Value,
    Place::Alias,
    Place::Mixed,
    Place::Branch,
    Place::Closure,
    Place::Module,
    Place::AliasClosure,
    Place::AliasModule,
    Place::Annotated,
    Place::Callee,
    Place::CalleeClosure,
    Place::Relay,
    Place::Recursion,
];

impl Place {
    /// What reads the path here: its declarations at top level, and the body's last statements.
    fn reading(self, hold: &Hold) -> (String, String) {
        let Hold { chain, typed, .. } = hold;
        let read = |path: &str| format!("(LET t :({path}.Carrier) = {path}.zero)");
        let path = format!("r{chain}");
        let here = read(&path);
        let callee = format!("EXPR #(READ r {typed}) -> Str = #({here} (NAME t))\n");
        let (declared, body) = match self {
            Place::Here => (String::new(), format!("{here}\n  (NAME t)")),
            Place::Value => (String::new(), format!("(NAME {path}.zero)")),
            Place::Alias => {
                let read = read("i");
                (
                    String::new(),
                    format!("(LET i = {path})\n  {read}\n  (NAME t)"),
                )
            }
            Place::Mixed => (
                String::new(),
                format!("(LET i = {path})\n  (LET t :({path}.Carrier) = i.zero)\n  (NAME t)"),
            ),
            Place::Branch => (
                String::new(),
                format!("(MATCH 0 WITH #{{0: ({here} (NAME t)), _: (\"other\")}})"),
            ),
            Place::Closure => (
                String::new(),
                format!(
                    "(LET f = (FN :{{x :Number}} -> Str = #({here} (NAME t))))\n  (f {{x = 1}})"
                ),
            ),
            Place::Module => (
                String::new(),
                format!(
                    "(MODULE w OVER #[r] = (LET one :({path}.Carrier) = {path}.zero))\n  \
                     (NAME w.one)"
                ),
            ),
            Place::AliasClosure => {
                let read = read("i");
                (
                    String::new(),
                    format!(
                        "(LET i = {path})\n  \
                         (LET f = (FN :{{x :Number}} -> Str = #({read} (NAME t))))\n  (f {{x = 1}})"
                    ),
                )
            }
            Place::AliasModule => (
                String::new(),
                format!(
                    "(LET i = {path})\n  \
                     (MODULE w OVER #[i] = (LET one :(i.Carrier) = i.zero))\n  (NAME w.one)"
                ),
            ),
            Place::Annotated => (
                String::new(),
                format!(
                    "(MODULE w OVER #[r] = ((LET i :Counter = {path}) \
                     (LET one :(i.Carrier) = i.zero)))\n  (NAME w.one)"
                ),
            ),
            Place::CalleeClosure => (
                format!(
                    "EXPR #(READ r {typed}) -> Str = #(\n  \
                     (LET f = (FN :{{x :Number}} -> Str = #({here} (NAME t))))\n  (f {{x = 1}})\n)\n"
                ),
                "(READ r)".to_string(),
            ),
            Place::Callee => (callee, "(READ r)".to_string()),
            Place::Relay => (
                format!("{callee}EXPR #(RELAY r {typed}) -> Str = #(READ r)\n"),
                "(RELAY r)".to_string(),
            ),
            Place::Recursion => (
                format!(
                    "EXPR #(DOWN r {typed} n :Number) -> Str = #(\n  {here}\n  \
                     (MATCH n WITH #{{0: (NAME t), Number: (DOWN r (n - 1))}})\n)\n"
                ),
                "(DOWN r 2)".to_string(),
            ),
        };
        (declared, body)
    }

    /// Whether the path is read off a parameter or an annotated name, whose declared type signs it.
    fn signs(self) -> bool {
        matches!(
            self,
            Place::Annotated
                | Place::Callee
                | Place::CalleeClosure
                | Place::Relay
                | Place::Recursion
        )
    }
}

/// The program making a module by `make`, holding it by `hold` and reading it at `place`, over a
/// module carrying `Number`, then one carrying `Str`.
fn program(make: &str, hold: &Hold, place: Place) -> String {
    let (declared, reading) = place.reading(hold);
    let mut body = String::new();
    if make == LOCAL {
        body.push_str("(MODULE k OVER #[d] = (LET zero = d.zero))\n  ");
    }
    for statement in hold.statements {
        body.push_str(&format!("({})\n  ", statement.replace('@', make)));
    }
    format!(
        "{GIVEN}{declared}EXPR #(GO d :Counter) -> Str = #(\n  {body}{reading}\n)\n\
         PRINT (GO ints)\nPRINT (GO strs)"
    )
}

/// One program to each way of holding a module and place to read it, the ways of making it taken
/// in turn: those that load, and read a name of each kind the combinations do.
pub(super) fn one_to_each_hold_and_place() -> Vec<String> {
    let pairs = (HOLDS.iter()).flat_map(|hold| PLACES.iter().map(move |place| (hold, *place)));
    (pairs.enumerate())
        .filter(|(at, (hold, _))| hold.signed || MAKES[at % MAKES.len()] != LOCAL)
        .map(|(at, (hold, place))| program(MAKES[at % MAKES.len()], hold, place))
        .collect()
}

/// Assert that every program making its module by `make` reads the type the module carries, or is
/// refused where nothing gives the module a `Carrier`; and that the binding graph answers every
/// name the programs' questions read.
fn reads_everywhere(make: &str) {
    COMPARED.with(|compared| compared.set(Some((0, 0))));
    for hold in &HOLDS {
        for place in PLACES {
            let source = program(make, hold, place);
            let printed = run(&source);
            let signed = make != LOCAL || hold.signed || place.signs();
            if signed || place == Place::Value {
                assert_eq!(printed, "number\nstr", "{source}");
            } else {
                assert!(
                    printed.starts_with("load: ")
                        && printed.contains("Module has no member Carrier"),
                    "{printed}\n{source}"
                );
            }
        }
    }
    let counts = COMPARED.with(|compared| compared.replace(None));
    let (_, apart) = counts.expect("the test set it");
    assert_eq!(
        apart, 0,
        "some reduction read a name the graph gave nothing for"
    );
}

#[test]
fn a_module_a_body_is_handed_is_read_wherever_it_is_held() {
    reads_everywhere(MAKES[0]);
}

#[test]
fn a_module_a_callee_builds_is_read_wherever_it_is_held() {
    reads_everywhere(MAKES[1]);
}

#[test]
fn a_module_a_callee_s_callee_builds_is_read_wherever_it_is_held() {
    reads_everywhere(MAKES[2]);
}

#[test]
fn a_built_module_ascribed_is_read_wherever_it_is_held() {
    reads_everywhere(MAKES[3]);
}

#[test]
fn a_module_built_over_a_built_one_is_read_wherever_it_is_held() {
    reads_everywhere(MAKES[4]);
}

#[test]
fn a_built_module_a_callee_hands_back_is_read_wherever_it_is_held() {
    reads_everywhere(MAKES[5]);
}

#[test]
fn a_module_the_body_itself_builds_is_read_wherever_a_type_signs_it() {
    reads_everywhere(MAKES[6]);
}

#[test]
fn a_module_a_match_gives_is_read_wherever_it_is_held() {
    reads_everywhere(MAKES[7]);
}

#[test]
fn a_built_module_a_match_gives_is_read_wherever_it_is_held() {
    reads_everywhere(MAKES[8]);
}

/// A module built over a `FOR ALL` name and held at a meet of two signatures leaving `Carrier`
/// open is typed at what it carries, never at the parameter's bound, and a path through the binder
/// is that type.
#[test]
fn a_module_held_at_a_meet_is_read_at_the_type_it_carries() {
    for make in [
        "loc",
        "(MKS x)",
        "(MATCH 1 WITH #{0: (MKS x), _: (MKS x)})",
        "(MATCH ([(MKS x)] 0) UNDER Result WITH #{Ok: (it), _: (MKS x)})",
    ] {
        for reading in [
            "(LET t :(m.Carrier) = m.zero)\n  (NAME t)",
            "(LET xs = [m])\n  (NAME m.zero)",
            "(LET r = {it = m})\n  (NAME r.it.zero)",
            "(MODULE w OVER #[m] = (LET one :(m.Carrier) = m.zero))\n  (NAME w.one)",
            "(MODULE w OVER #[m] = (LET inner = m))\n  (NAME w.inner.zero)",
            "(LET f = (FN :{n :Number} -> Str = #((LET t :(m.Carrier) = m.zero) (NAME t))))\n  \
             (f {n = 1})",
        ] {
            let source = format!(
                "{GIVEN}SIG Stack FOR ALL #[Carrier] = #[(VAL zero :Carrier) (VAL more :Carrier)]\n\
                 EXPR FOR ALL #[El] #(MKS x :El) -> (Stack WITH {{Carrier = El}}) = #(\n  \
                 MODULE m OVER #[x] = ((LET zero = x) (LET more = x))\n  m\n)\n\
                 EXPR FOR ALL #{{Elt: :(Number | Str)}} #(GO x :Elt) -> Str = #(\n  \
                 (MODULE loc OVER #[x] = ((LET zero = x) (LET more = x)))\n  \
                 (LET m :(Counter & Stack) = {make})\n  {reading}\n)\n\
                 PRINT (GO 1)\nPRINT (GO \"a\")"
            );
            let printed = run(&source);
            assert_eq!(printed, "number\nstr", "{source}");
        }
    }
}

/// A finished module signs a member at the type its annotation reads off a name of its own body:
/// the module's type, not its value's.
#[test]
fn a_module_signs_a_member_at_a_path_off_a_name_it_binds() {
    for bound in [
        ":Counter = h.it",
        "= h.it",
        ":Counter = (MATCH 1 WITH #{0: h.it, _: h.it})",
        "= (MATCH 1 WITH #{0: h.it, _: h.it})",
        "= (MATCH 1 WITH #{0: (KEEP h.it), _: h.it})",
    ] {
        let source = format!(
            "{GIVEN}MODULE wide = (LET zero :(Number | Str) = 1)\n\
             EXPR #(GO h :{{it :Counter}}) -> Str = #(\n  \
             (MODULE w OVER #[h] = ((LET i {bound}) (LET t :(i.Carrier) = i.zero)))\n  \
             (PRINT [w])\n  (\"ok\")\n)\nPRINT (GO {{it = wide}})"
        );
        let printed = run(&source);
        assert!(
            printed.contains("t: :(Number | Str),") && printed.ends_with("ok"),
            "{printed}\n{source}"
        );
    }
}

#[test]
fn two_modules_built_alike_and_a_view_of_one_carry_one_type() {
    for body in [
        "(LET m = (MKM d))\n  (LET n = (MKM d))\n  (LET t :(m.Carrier) = n.zero)\n  (NAME t)",
        "(LET m = (MKM d))\n  (LET v = (m :| Counter))\n  (LET t :(v.Carrier) = v.zero)\n  \
         (LET u :(m.Carrier) = m.zero)\n  (NAME u)",
    ] {
        let source = format!(
            "{GIVEN}EXPR #(GO d :Counter) -> Str = #(\n  {body}\n)\n\
             PRINT (GO ints)\nPRINT (GO strs)"
        );
        assert_eq!(run(&source), "number\nstr", "{source}");
    }
}
