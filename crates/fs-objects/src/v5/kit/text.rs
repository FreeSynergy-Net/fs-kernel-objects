//! A text builder that runs in a `const`: one run counts the bytes, the second run writes them.
//!
//! Pattern: Builder (compile-time, two passes) – `W::<0>` only counts, `W::<L>` fills a `[u8; L]`; no `unsafe`, no
//! allocation, so the result can be a `&'static str` (`concat!` cannot read the fs-kernel-types kit, see the cut §3).

/// The writer. With `T == 0` it only counts (`pos` is the length); with `T > 0` it writes into `buf`.
pub struct W<const T: usize> {
    /// The bytes written so far (empty in the counting pass).
    pub buf: [u8; T],
    /// The number of bytes pushed so far.
    pub pos: usize,
}

impl<const T: usize> W<T> {
    /// An empty writer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buf: [0; T],
            pos: 0,
        }
    }

    /// Append a text. A buffer that is too small is a panic in the `const`, so the code does not compile.
    pub const fn push(&mut self, s: &str) {
        let b = s.as_bytes();
        let mut i = 0;
        while i < b.len() {
            if T > 0 {
                self.buf[self.pos] = b[i];
            }
            self.pos += 1;
            i += 1;
        }
    }
}

impl<const T: usize> Default for W<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// The text of `buf[from..from + len]`.
///
/// # Panics
/// Out of range or not UTF-8 (cannot happen for what `W` wrote).
#[must_use]
pub const fn slice(buf: &'static [u8], from: usize, len: usize) -> &'static str {
    let (_, tail) = buf.split_at(from);
    let (part, _) = tail.split_at(len);
    match core::str::from_utf8(part) {
        Ok(s) => s,
        Err(_) => panic!("the text builder wrote bytes that are not UTF-8"),
    }
}
