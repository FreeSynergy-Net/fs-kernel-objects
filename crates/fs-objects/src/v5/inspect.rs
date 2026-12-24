//! `Store::inspect`: what a store file is, found WITHOUT changing it (PLAN section 5.4 (3): a broken or newer file stays
//! byte-identical, nothing is created, nothing is deleted).
//!
//! Pattern: Facade over a read-only probe. How: `Store::open` writes (`bootstrap`), so the file is opened with `turso`'s
//! `Builder::read_only(true)` (turso 0.8.3, `src/lib.rs`): no copy, no folder, nothing to clean up, the original is only read.
//! Written by Claude (Anthropic) as a probe; see CHANGELOG.

use std::path::Path;

use turso::{Builder, Connection, Value};

use super::codec::{Row, get_int, get_text, text};
use super::error::Result;
use super::registry::{Domain, OWN};
use super::store::Store;

/// What a file is, found WITHOUT changing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Inspect {
    /// No file there: a first start may create it.
    Absent,
    /// Opens, registry readable, `domain` at a version this program knows (`found <= known`; 0 = not yet registered),
    /// fingerprints equal.
    Fits {
        /// The version the store has.
        found: usize,
    },
    /// More steps than this program knows.
    Newer {
        /// The version the store has.
        found: usize,
        /// The version this program knows.
        known: usize,
    },
    /// Not usable: `cause` = `not-regular` | `header` | `open` | `registry` | `steps` (fingerprint differs) | `integrity` | `changed` (the file at the path was swapped or removed during an open, see `open_existing_encrypted`).
    Broken {
        /// Why.
        cause: &'static str,
    },
}

const MAGIC: &[u8; 16] = b"SQLite format 3\0";

impl Store {
    /// Looks at `path` for `domain` and changes nothing: the file stays byte-identical, no file is left behind.
    ///
    /// A link at `path` is not followed: it is `Broken { cause: "not-regular" }` (same rule as the encrypted twin).
    ///
    /// Use it only BEFORE this process opens the store (or after the last handle on the file is closed): the engine takes
    /// and releases POSIX `fcntl` locks on the file, and such a lock belongs to the process, so closing ANY descriptor of
    /// the file in this process drops the locks of the others (the same class of error as the migrator's A2, Opus
    /// 2026-11-18). A file this process already holds open may lose its protection through the look.
    ///
    /// A file that is empty, shorter than a header, or foreign (another domain, no registry) is `Broken`: it is not a store
    /// this program may open. A damaged file that makes the engine fail or panic is `Broken { cause: "open" }`.
    ///
    /// # Errors
    /// Never for a broken file (that is `Broken`); the `Result` is kept for later causes (the signature is stable).
    pub async fn inspect(path: &str, domain: &Domain) -> Result<Inspect> {
        let p = Path::new(path);
        if let Some(early) = regular_file(p) {
            return Ok(early);
        }
        if !header_ok(p) {
            return Ok(Inspect::Broken { cause: "header" });
        }
        Ok(probe(Builder::new_local(path), domain).await)
    }

    /// The same look at an ENCRYPTED file: no plain header is asked for (the header of an encrypted file is not the plain SQLite one),
    /// the file is opened read-only with the key that `keys` gives for `store_name`. A key that does not fit makes the engine fail,
    /// and that is `Broken { cause: "open" }`: the caller cannot tell a wrong key from a damaged file by this answer alone, and must
    /// not guess (`Store::open_existing_encrypted` says it). Changes nothing; same rules for the use as `inspect`.
    ///
    /// # Errors
    /// The key provider cannot give a key.
    pub async fn inspect_encrypted(
        path: &str,
        domain: &Domain,
        keys: &dyn crate::KeyProvider,
        store_name: &str,
    ) -> Result<Inspect> {
        let p = Path::new(path);
        // the key first: a key that is refused (no key, a 128-bit cipher) is refused whatever the file is
        let builder = crate::turso::encryption::apply(Builder::new_local(path), keys, store_name)
            .map_err(|e| super::error::Error::Unavailable(e.to_string()))?;
        if let Some(early) = regular_file(p) {
            return Ok(early);
        }
        Ok(probe(builder, domain).await)
    }
}

/// `Some(answer)` where the file needs no look: it is not there, or it is not a regular file. A LINK at the store path is not a
/// regular file (card A4-K2): the look never follows one, so a link cannot be swapped under a caller between the look and the open.
pub(super) fn regular_file(p: &Path) -> Option<Inspect> {
    let meta = match std::fs::symlink_metadata(p) {
        Ok(m) => m,
        // only "there is nothing" is Absent: any other failure (a folder that cannot be read, a name too long) is not a first start
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Inspect::Absent),
        Err(_) => {
            return Some(Inspect::Broken {
                cause: "not-regular",
            });
        }
    };
    (!meta.is_file()).then_some(Inspect::Broken {
        cause: "not-regular",
    })
}

/// The identity of the REGULAR file at `p` (device and inode on Unix; `None` for a link, a folder, no file, and on every system that
/// gives none): the same file before and after an open means the path was not swapped or removed in between (card A4-K1). Limits (A4-K4):
/// a swap and swap-back after the open is not seen (only an fstat of the engine's own descriptor would see it), and on Windows there is
/// no identity (`None` on both sides), so there the check does not exist.
pub(super) fn identity(p: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::symlink_metadata(p)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .map(|m| (m.dev(), m.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = p;
        None
    }
}

pub(super) fn header_ok(p: &Path) -> bool {
    use std::io::Read;
    let mut head = [0_u8; 16];
    std::fs::File::open(p)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && &head == MAGIC
}

async fn probe(builder: Builder, d: &Domain) -> Inspect {
    let prefix = d.prefix;
    let fingerprints: Vec<String> = d
        .steps
        .iter()
        .map(super::migrate::Step::fingerprint)
        .collect();
    // A panic in the engine on a damaged copy must not take the caller down: isolate it in a task.
    let task = tokio::spawn(async move { look(builder, prefix, &fingerprints).await });
    task.await.unwrap_or(Inspect::Broken { cause: "open" })
}

async fn rows(c: &Connection, sql: &str, params: Vec<Value>) -> Option<Vec<Row>> {
    let mut r = c.query(sql, turso::params_from_iter(params)).await.ok()?;
    let mut out = Vec::new();
    while let Some(row) = r.next().await.ok()? {
        out.push(
            (0..row.column_count())
                .map(|i| row.get_value(i))
                .collect::<std::result::Result<Row, _>>()
                .ok()?,
        );
    }
    Some(out)
}

async fn look(builder: Builder, prefix: &str, prints: &[String]) -> Inspect {
    let broken = |cause| Inspect::Broken { cause };
    let Ok(db) = builder.read_only(true).build().await else {
        return broken("open");
    };
    let Ok(c) = db.connect() else {
        return broken("open");
    };
    let Some(check) = rows(&c, "PRAGMA integrity_check", Vec::new()).await else {
        return broken("open");
    };
    if check.len() != 1 || get_text(&check[0], 0).as_deref() != Ok("ok") {
        return broken("integrity");
    }
    let Some(domains) = rows(&c, "SELECT prefix, version FROM fs_domain", Vec::new()).await else {
        return broken("registry");
    };
    let known = prints.len();
    let mut found = 0;
    for r in &domains {
        let (Ok(pre), Ok(v)) = (get_text(r, 0), get_int(r, 1)) else {
            return broken("registry");
        };
        if pre == prefix {
            found = usize::try_from(v).unwrap_or(usize::MAX);
        } else if pre != OWN {
            return broken("registry");
        }
    }
    if found > known {
        return Inspect::Newer { found, known };
    }
    let Some(steps) = rows(
        &c,
        "SELECT seq, fingerprint FROM fs_step WHERE domain = ? ORDER BY seq",
        vec![text(prefix)],
    )
    .await
    else {
        return broken("registry");
    };
    if steps.len() < found {
        return broken("registry");
    }
    for (n, r) in steps.iter().enumerate().take(found) {
        let same = get_int(r, 0) == Ok(i64::try_from(n + 1).unwrap_or(-1))
            && prints
                .get(n)
                .is_some_and(|f| get_text(r, 1).as_deref() == Ok(f));
        if !same {
            return broken("steps");
        }
    }
    Inspect::Fits { found }
}
