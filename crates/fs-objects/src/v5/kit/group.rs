//! The column group of a kit, its group rules and its `ADD COLUMN` statements, all from the fs-types kit.
//!
//! Pattern: Builder (compile-time) – [`Spec`] says which kit, which prefix and which version; the `const fn`s build the
//! columns and the texts from `fs_types::kit::Kit` alone. There is no second list of fields anywhere.

use fs_types::kit::{Kit, KitField};

use super::storage::logical;
use super::text::{W, slice};
use crate::v5::spec::{Col, Logical};

/// Whether the fields the kit's form requires are `NOT NULL` in the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    /// The group is always there: the fields the form requires are `NOT NULL`, the others nullable.
    Required,
    /// The group may be absent: every field is nullable, and the group rules say "all or none" for the required ones.
    Optional,
}

/// Which text a kit run builds.
#[derive(Clone, Copy, Debug)]
pub enum Gen {
    /// The column names `<prefix>_<field>`.
    Name,
    /// The group rules of an optional group.
    Check,
    /// One `ALTER TABLE .. ADD COLUMN ..` for every field appended in version `upto`.
    Alter,
}

/// Which kit, in which table and prefix, up to which version.
#[derive(Clone, Copy)]
pub struct Spec {
    kit: &'static Kit,
    table: &'static str,
    prefix: &'static str,
    upto: u16,
}

const fn nth_required(kit: &Kit, upto: u16, n: usize) -> usize {
    let (mut i, mut seen) = (0, 0);
    while i < kit.count(upto) {
        if kit.fields[i].required {
            if seen == n {
                return i;
            }
            seen += 1;
        }
        i += 1;
    }
    panic!("the kit has fewer required fields")
}

const fn nth_since(kit: &Kit, version: u16, n: usize) -> usize {
    let (mut i, mut seen) = (0, 0);
    while i < kit.fields.len() {
        if kit.fields[i].since == version {
            if seen == n {
                return i;
            }
            seen += 1;
        }
        i += 1;
    }
    panic!("the kit has fewer fields of this version")
}

const fn count_where(kit: &Kit, upto: u16, since: bool) -> usize {
    let (mut i, mut n) = (0, 0);
    while i < kit.fields.len() {
        let f = &kit.fields[i];
        if (since && f.since == upto) || (!since && f.required && f.since <= upto) {
            n += 1;
        }
        i += 1;
    }
    n
}

const fn push_name<const T: usize>(w: &mut W<T>, prefix: &str, f: &KitField) {
    w.push(prefix);
    w.push("_");
    w.push(f.name);
}

/// `<name> <SQL>[ CHECK (..)]` of a nullable column (what `Col::def` gives for it).
const fn push_def<const T: usize>(w: &mut W<T>, prefix: &str, f: &KitField) {
    let l = logical(f);
    push_name(w, prefix, f);
    w.push(" ");
    w.push(l.sql());
    let words = match l {
        Logical::Bool => &["0", "1"],
        Logical::Enum(words) => words,
        _ => return,
    };
    let quote = matches!(l, Logical::Enum(_));
    w.push(" CHECK (");
    push_name(w, prefix, f);
    w.push(" IN (");
    let mut i = 0;
    while i < words.len() {
        if i > 0 {
            w.push(",");
        }
        if quote {
            w.push("'");
        }
        w.push(words[i]);
        if quote {
            w.push("'");
        }
        i += 1;
    }
    w.push("))");
}

impl Spec {
    /// A kit in a table (`table` only matters for [`Gen::Alter`]) with a column prefix, up to version `upto`.
    #[must_use]
    pub const fn new(
        kit: &'static Kit,
        table: &'static str,
        prefix: &'static str,
        upto: u16,
    ) -> Self {
        Self {
            kit,
            table,
            prefix,
            upto,
        }
    }

    /// How many items the run builds.
    #[must_use]
    pub const fn count(&self, g: Gen) -> usize {
        match g {
            Gen::Name => self.kit.count(self.upto),
            Gen::Check => count_where(self.kit, self.upto, false).saturating_sub(1),
            Gen::Alter => count_where(self.kit, self.upto, true),
        }
    }

    /// Write item `i` of the run (the one place that tells the three texts apart).
    const fn item<const T: usize>(&self, g: Gen, i: usize, w: &mut W<T>) {
        let (k, p) = (self.kit, self.prefix);
        match g {
            Gen::Name => push_name(w, p, &k.fields[i]),
            Gen::Check => {
                w.push("CHECK ((");
                push_name(w, p, &k.fields[nth_required(k, self.upto, 0)]);
                w.push(" IS NULL) = (");
                push_name(w, p, &k.fields[nth_required(k, self.upto, i + 1)]);
                w.push(" IS NULL))");
            }
            Gen::Alter => {
                w.push("ALTER TABLE ");
                w.push(self.table);
                w.push(" ADD COLUMN ");
                push_def(w, p, &k.fields[nth_since(k, self.upto, i)]);
            }
        }
    }

    const fn item_len(&self, g: Gen, i: usize) -> usize {
        let mut w = W::<0>::new();
        self.item(g, i, &mut w);
        w.pos
    }

    const fn start(&self, g: Gen, i: usize) -> usize {
        let (mut j, mut at) = (0, 0);
        while j < i {
            at += self.item_len(g, j);
            j += 1;
        }
        at
    }

    /// The bytes of every item of the run, one after the other (`T` = [`Self::total`]).
    ///
    /// # Panics
    /// `T` is not [`Self::total`].
    #[must_use]
    pub const fn fill<const T: usize>(&self, g: Gen) -> [u8; T] {
        let mut w = W::<T>::new();
        let mut i = 0;
        while i < self.count(g) {
            self.item(g, i, &mut w);
            i += 1;
        }
        assert!(w.pos == T, "the buffer length is not Spec::total");
        w.buf
    }

    /// The length of [`Self::fill`].
    #[must_use]
    pub const fn total(&self, g: Gen) -> usize {
        self.start(g, self.count(g))
    }

    /// The texts of the run, cut out of the buffer from [`Self::fill`].
    ///
    /// # Panics
    /// `N` is not the number of items.
    #[must_use]
    pub const fn texts<const N: usize>(&self, g: Gen, buf: &'static [u8]) -> [&'static str; N] {
        assert!(N == self.count(g), "N is not the number of items");
        let mut out = [""; N];
        let mut i = 0;
        while i < N {
            out[i] = slice(buf, self.start(g, i), self.item_len(g, i));
            i += 1;
        }
        out
    }

    /// The columns of the group: one per field up to the version, in the order of the kit.
    ///
    /// # Panics
    /// `N` is not the number of fields up to the version.
    #[must_use]
    pub const fn cols<const N: usize>(&self, names: &'static [u8], presence: Presence) -> [Col; N] {
        let texts = self.texts::<N>(Gen::Name, names);
        let mut out = [Col::opt("", Logical::Text); N];
        let mut i = 0;
        while i < N {
            let f = &self.kit.fields[i];
            let required = f.required && matches!(presence, Presence::Required);
            out[i] = if required {
                Col::req(texts[i], logical(f))
            } else {
                Col::opt(texts[i], logical(f))
            };
            i += 1;
        }
        out
    }
}

/// The columns of two groups (or of own columns and a group) one after the other.
///
/// Either side may be empty (a const fn has no value of `T` to start from, so the start value is the first element that exists).
///
/// # Panics
/// `N` is not `A + B`, or both sides are empty (a joined list of nothing has no use here).
#[must_use]
pub const fn join<T: Copy, const A: usize, const B: usize, const N: usize>(
    a: [T; A],
    b: [T; B],
) -> [T; N] {
    assert!(N == A + B, "the joined length is not the sum");
    assert!(N > 0, "nothing to join: both sides are empty");
    let mut out = [if A > 0 { a[0] } else { b[0] }; N];
    let mut i = 0;
    while i < A {
        out[i] = a[i];
        i += 1;
    }
    let mut j = 0;
    while j < B {
        out[A + j] = b[j];
        j += 1;
    }
    out
}
