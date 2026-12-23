//! OV5-2 and OV5-3: the stamp of an activity: where the change came from, which command, which run and step, and the revision the object
//! had after it. Every part is a typed column; a part nobody said is NULL (never an empty text), an old row reads as untold.
//!
//! Pattern: Value Object (checked on construction by `new`; the log writes it, `of` reads it back). Deviation: none.

use fs_kernel_types::{BasicValue, ChangeOrigin, Reference, Revision};
use turso::Value;

use super::codec::{get_opt_int, get_opt_text, invalid, opt_int, opt_text, text};
use super::conn::Conn;
use super::error::Result;

/// The longest command key, run or step.
const PART_MAX: usize = 200;

/// Who, with which command, in which run and step, and at which revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// Where the change came from (person, program, instance, device).
    pub origin: ChangeOrigin,
    /// The key of the command this write is (`note.create`); `None` = not named.
    pub command: Option<String>,
    /// The run of `step`.
    pub context: Option<String>,
    /// The step inside `context`.
    pub step: Option<String>,
    /// The revision the object had after the write (set by `put_and_log`); `None` = not known (an old row).
    pub revision: Option<Revision>,
}

impl Default for Stamp {
    fn default() -> Self {
        Self {
            origin: ChangeOrigin::untold(),
            command: None,
            context: None,
            step: None,
            revision: None,
        }
    }
}

fn line(field: &str, v: Option<&str>) -> Result<Option<String>> {
    let Some(v) = v else { return Ok(None) };
    if v.is_empty() || v.chars().count() > PART_MAX || v.chars().any(char::is_control) {
        return Err(invalid(
            &format!("activity.{field}"),
            "one clean line, 1 to 200 characters",
        ));
    }
    Ok(Some(v.to_owned()))
}

impl Stamp {
    /// The eight values of the stamp columns, in the order of `STAMP_COLS`.
    ///
    /// # Errors
    /// `Invalid` for a command, run or step that is empty, too long or not one line.
    pub fn values(&self) -> Result<[Value; 8]> {
        let o = &self.origin;
        Ok([
            opt_text(o.person().map(BasicValue::canonical).as_deref()),
            opt_text(o.program()),
            opt_text(o.instance()),
            opt_text(o.device()),
            opt_text(line("command_key", self.command.as_deref())?.as_deref()),
            opt_text(line("context", self.context.as_deref())?.as_deref()),
            opt_text(line("step", self.step.as_deref())?.as_deref()),
            opt_int(
                self.revision
                    .map(|r| i64::try_from(r.number()).unwrap_or(i64::MAX)),
            ),
        ])
    }

    /// The stamp of one activity (untold when the row is old or the activity is not there).
    ///
    /// # Errors
    /// The engine's error, or a damaged row.
    pub async fn of(c: &Conn<'_>, activity: &str) -> Result<Self> {
        let rows = c
            .query(
                "SELECT origin_person, origin_program, origin_instance, origin_device, command_key, context, step, rev \
                 FROM activity WHERE id = ?",
                vec![text(activity)],
            )
            .await?;
        let Some(r) = rows.first() else {
            return Ok(Self::default());
        };
        let person = get_opt_text(r, 0)?
            .map(|p| Reference::parse(&p))
            .transpose()
            .map_err(|_| invalid("activity.origin_person", "not a reference"))?;
        let part = |i| get_opt_text(r, i);
        let origin = ChangeOrigin::new(
            person,
            part(1)?.as_deref().unwrap_or(""),
            part(2)?.as_deref().unwrap_or(""),
            part(3)?.as_deref().unwrap_or(""),
        )
        .map_err(|_| invalid("activity.origin", "not one clean line"))?;
        Ok(Self {
            origin,
            command: part(4)?,
            context: part(5)?,
            step: part(6)?,
            revision: get_opt_int(r, 7)?.map(|n| Revision::read(u64::try_from(n).unwrap_or(0))),
        })
    }
}
