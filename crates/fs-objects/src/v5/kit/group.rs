//! The column group of a kit, its group rules and its `ADD COLUMN` statements, all from the fs-kernel-types kit.
//!
//! Pattern: Builder (compile-time) – [`Spec`] says which kit, which prefix and which version; the `const fn`s build the
//! columns and the texts from `fs_kernel_types::kit::Kit` alone. There is no second list of fields anywhere.

use fs_kernel_types::kit::{Kit, KitField};

use super::storage::{part_count, part_of};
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

/// Which fields a run walks.
#[derive(Clone, Copy)]
enum Sel {
    /// Every field up to the version (the columns of the group).
    Upto,
    /// The fields appended in exactly this version (`ADD COLUMN`).
    Since,
    /// The fields the form requires, up to the version (the all-or-none rule).
    Required,
}

const fn picks(kit: &Kit, sel: Sel, upto: u16, i: usize) -> bool {
    let f = &kit.fields[i];
    match sel {
        Sel::Upto => f.since <= upto,
        Sel::Since => f.since == upto,
        Sel::Required => f.required && f.since <= upto,
    }
}

/// How many columns the picked fields make (a measure is three).
const fn columns_of(kit: &Kit, sel: Sel, upto: u16) -> usize {
    let (mut i, mut n) = (0, 0);
    while i < kit.fields.len() {
        if picks(kit, sel, upto, i) {
            n += part_count(&kit.fields[i]);
        }
        i += 1;
    }
    n
}

/// Field and part of the `n`-th column of the picked fields.
const fn locate(kit: &Kit, sel: Sel, upto: u16, n: usize) -> (usize, usize) {
    let (mut i, mut seen) = (0, 0);
    while i < kit.fields.len() {
        if picks(kit, sel, upto, i) {
            let w = part_count(&kit.fields[i]);
            if n < seen + w {
                return (i, n - seen);
            }
            seen += w;
        }
        i += 1;
    }
    panic!("the kit has fewer columns in this run")
}

/// Field number of the `n`-th measure field up to the version.
const fn nth_measure(kit: &Kit, upto: u16, n: usize) -> usize {
    let (mut i, mut seen) = (0, 0);
    while i < kit.fields.len() {
        if kit.fields[i].since <= upto && part_count(&kit.fields[i]) > 1 {
            if seen == n {
                return i;
            }
            seen += 1;
        }
        i += 1;
    }
    panic!("the kit has fewer measure fields")
}

const fn measures(kit: &Kit, upto: u16) -> usize {
    let (mut i, mut n) = (0, 0);
    while i < kit.fields.len() {
        if kit.fields[i].since <= upto && part_count(&kit.fields[i]) > 1 {
            n += 1;
        }
        i += 1;
    }
    n
}

const fn push_name<const T: usize>(w: &mut W<T>, prefix: &str, f: &KitField, part: usize) {
    w.push(prefix);
    w.push("_");
    w.push(f.name);
    w.push(part_of(f, part).0);
}

/// `<name> <SQL>[ CHECK (..)]` of a nullable column (what `Col::def` gives for it).
const fn push_def<const T: usize>(w: &mut W<T>, prefix: &str, f: &KitField, part: usize) {
    let l = part_of(f, part).1;
    push_name(w, prefix, f, part);
    w.push(" ");
    w.push(l.sql());
    let Some((words, quote)) = l.check_words() else {
        return;
    };
    w.push(" CHECK (");
    push_name(w, prefix, f, part);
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

/// `CHECK ((a IS NULL) = (b IS NULL))` for the columns `a` and `b` of the picked fields.
const fn push_same_null<const T: usize>(
    w: &mut W<T>,
    prefix: &str,
    (fa, pa): (&KitField, usize),
    (fb, pb): (&KitField, usize),
) {
    w.push("CHECK ((");
    push_name(w, prefix, fa, pa);
    w.push(" IS NULL) = (");
    push_name(w, prefix, fb, pb);
    w.push(" IS NULL))");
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

    /// How many columns the group has (a field of the basic type measure makes three).
    #[must_use]
    pub const fn columns(&self) -> usize {
        columns_of(self.kit, Sel::Upto, self.upto)
    }

    /// How many items the run builds.
    #[must_use]
    pub const fn count(&self, g: Gen) -> usize {
        match g {
            Gen::Name => self.columns(),
            Gen::Check => {
                columns_of(self.kit, Sel::Required, self.upto).saturating_sub(1)
                    + measures(self.kit, self.upto) * 2
            }
            Gen::Alter => columns_of(self.kit, Sel::Since, self.upto),
        }
    }

    /// Write item `i` of the run (the one place that tells the three texts apart).
    const fn item<const T: usize>(&self, g: Gen, i: usize, w: &mut W<T>) {
        let (k, p) = (self.kit, self.prefix);
        match g {
            Gen::Name => {
                let (f, part) = locate(k, Sel::Upto, self.upto, i);
                push_name(w, p, &k.fields[f], part);
            }
            Gen::Check => {
                let all_or_none = columns_of(k, Sel::Required, self.upto).saturating_sub(1);
                if i < all_or_none {
                    let (f0, p0) = locate(k, Sel::Required, self.upto, 0);
                    let (f1, p1) = locate(k, Sel::Required, self.upto, i + 1);
                    push_same_null(w, p, (&k.fields[f0], p0), (&k.fields[f1], p1));
                } else {
                    // a measure is all or none within itself: value = scale, value = unit
                    let j = i - all_or_none;
                    let f = &k.fields[nth_measure(k, self.upto, j / 2)];
                    push_same_null(w, p, (f, 0), (f, 1 + j % 2));
                }
            }
            Gen::Alter => {
                let (f, part) = locate(k, Sel::Since, self.upto, i);
                w.push("ALTER TABLE ");
                w.push(self.table);
                w.push(" ADD COLUMN ");
                push_def(w, p, &k.fields[f], part);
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

    /// The columns of the group: one per field up to the version (three for a measure), in the order of the kit.
    ///
    /// # Panics
    /// `N` is not the number of columns ([`Self::columns`]).
    #[must_use]
    pub const fn cols<const N: usize>(&self, names: &'static [u8], presence: Presence) -> [Col; N] {
        let texts = self.texts::<N>(Gen::Name, names);
        let mut out = [Col::opt("", Logical::Text); N];
        let mut i = 0;
        while i < N {
            let (fi, part) = locate(self.kit, Sel::Upto, self.upto, i);
            let f = &self.kit.fields[fi];
            let required = f.required && matches!(presence, Presence::Required);
            let l = part_of(f, part).1;
            out[i] = if required {
                Col::req(texts[i], l)
            } else {
                Col::opt(texts[i], l)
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
