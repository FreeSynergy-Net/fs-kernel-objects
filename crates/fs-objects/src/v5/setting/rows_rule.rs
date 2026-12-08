//! The program rules of a person (`settings_program_rule`, step 7): per key whether programs may change it.
//!
//! Pattern: Repository over the [`Store`](crate::v5::Store) with Value Objects for the rows; one transaction per write, with
//! `rev + 1`. Plain keeping, NO rules: what an answer means, what a missing row means and who may write is the caller's matter.

use super::SettingRows;
use super::rows_instance::outcome;
use super::tables::{PROGRAM_RULE, RULE};
use super::{Outcome, RuleKey, RuleRow};
use crate::v5::codec::{damaged, get_text, invalid, text};
use crate::v5::conn::Conn;
use crate::v5::error::Result;

impl RuleKey {
    /// The key of a setting; the caller checked its form (as with `ScopeRow::Program`), here only: not empty.
    ///
    /// # Errors
    /// `Invalid` `settings_program_rule.key` `empty`.
    pub fn new(key: impl Into<String>) -> Result<Self> {
        let key = key.into();
        if key.is_empty() {
            return Err(invalid("settings_program_rule.key", "empty"));
        }
        Ok(Self(key))
    }

    /// The key as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl RuleRow {
    /// The stored word, one of [`RULE`].
    fn word(self) -> &'static str {
        match self {
            Self::May => RULE[0],
            Self::GlobalOnly => RULE[1],
        }
    }

    /// The row of a stored word.
    fn read(word: &str) -> Result<Self> {
        [Self::May, Self::GlobalOnly]
            .into_iter()
            .find(|r| r.word() == word)
            .ok_or_else(|| damaged("settings_program_rule.rule"))
    }
}

/// The rule stored for `key`, if there is one.
async fn held(c: &Conn<'_>, key: &RuleKey) -> Result<Option<RuleRow>> {
    let rows = c
        .query(
            "SELECT rule FROM settings_program_rule WHERE key = ?",
            vec![text(key.as_str())],
        )
        .await?;
    rows.first()
        .map(|r| RuleRow::read(&get_text(r, 0)?))
        .transpose()
}

impl SettingRows<'_> {
    /// All stored program rules, by key. A key without a row is not listed.
    ///
    /// # Errors
    /// The engine's.
    pub async fn program_rules(&self) -> Result<Vec<(RuleKey, RuleRow)>> {
        let rows = self
            .store
            .read()
            .await
            .query(
                "SELECT key, rule FROM settings_program_rule ORDER BY key",
                Vec::new(),
            )
            .await?;
        rows.iter()
            .map(|r| {
                Ok((
                    RuleKey::new(get_text(r, 0)?)?,
                    RuleRow::read(&get_text(r, 1)?)?,
                ))
            })
            .collect()
    }

    /// Keeps `rule` for `key`. The same rule again: `Same` (no new `rev`).
    ///
    /// # Errors
    /// The engine's. Nothing changed then.
    pub async fn set_program_rule(&self, key: &RuleKey, rule: RuleRow) -> Result<Outcome> {
        let c = self.store.begin().await?;
        let r = async {
            let changed = held(&c, key).await? != Some(rule);
            if changed {
                c.upsert(
                    &PROGRAM_RULE,
                    &["key"],
                    vec![text(key.as_str()), text(rule.word())],
                )
                .await?;
            }
            outcome(&c, changed).await
        }
        .await;
        c.finish(r).await
    }

    /// Removes the row of `key`. No row: `Same` (no new `rev`).
    ///
    /// # Errors
    /// The engine's. Nothing changed then.
    pub async fn clear_program_rule(&self, key: &RuleKey) -> Result<Outcome> {
        let c = self.store.begin().await?;
        let r = async {
            let gone = c
                .exec(
                    "DELETE FROM settings_program_rule WHERE key = ?",
                    vec![text(key.as_str())],
                )
                .await?;
            outcome(&c, gone > 0).await
        }
        .await;
        c.finish(r).await
    }
}
