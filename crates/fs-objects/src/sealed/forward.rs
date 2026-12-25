//! The focused traits of a store, forwarded to the open store; sealed, every call is the one refusal.
//!
//! Pattern: Proxy (protection proxy) - every call of the focused traits is forwarded to the open store, or refused once while sealed.

use async_trait::async_trait;
use tokio::sync::broadcast;

use super::SealedStore;
use crate::{
    Activity, ActivityFilter, ActivityId, ActivityKind, ActivityLog, By, ChangeFeed, ChangeFilter,
    CompactionReport, HistoryRetention, LogEntry, LogStats, ObjectId, ObjectQuery,
    ObjectRepository, Outcome, PurgeReport, Query, Result, Retention, StoreId, StoreInfo,
    StoredObject, Timestamp, UndoRedo, UndoState, Write,
};

#[async_trait]
impl ObjectRepository for SealedStore {
    async fn put(&self, object: StoredObject, actor: &str) -> Result<Activity> {
        ObjectRepository::put(&*self.open()?, object, actor).await
    }
    async fn put_and_log(
        &self,
        object: StoredObject,
        actor: &str,
        extra: Vec<LogEntry>,
    ) -> Result<Vec<Activity>> {
        ObjectRepository::put_and_log(&*self.open()?, object, actor, extra).await
    }
    async fn write_by(&self, by: &By, writes: Vec<Write>) -> Result<Outcome> {
        ObjectRepository::write_by(&*self.open()?, by, writes).await
    }
    async fn birth(&self, by: &By, object: StoredObject) -> Result<Outcome> {
        ObjectRepository::birth(&*self.open()?, by, object).await
    }
    async fn get(&self, id: ObjectId) -> Result<Option<StoredObject>> {
        ObjectRepository::get(&*self.open()?, id).await
    }
    async fn delete(&self, id: ObjectId, actor: &str) -> Result<Activity> {
        ObjectRepository::delete(&*self.open()?, id, actor).await
    }
}

#[async_trait]
impl ObjectQuery for SealedStore {
    async fn query(&self, query: &Query) -> Result<Vec<StoredObject>> {
        ObjectQuery::query(&*self.open()?, query).await
    }
    async fn count(&self, query: &Query) -> Result<usize> {
        ObjectQuery::count(&*self.open()?, query).await
    }
}

#[async_trait]
impl ActivityLog for SealedStore {
    async fn log(
        &self,
        kind: ActivityKind,
        object: ObjectId,
        actor: &str,
        payload: serde_json::Value,
    ) -> Result<Activity> {
        ActivityLog::log(&*self.open()?, kind, object, actor, payload).await
    }
    async fn activities(&self, filter: &ActivityFilter) -> Result<Vec<Activity>> {
        ActivityLog::activities(&*self.open()?, filter).await
    }
    async fn changes_by(&self, f: &ChangeFilter) -> Result<Vec<Activity>> {
        ActivityLog::changes_by(&*self.open()?, f).await
    }
}

impl ChangeFeed for SealedStore {
    fn subscribe(&self) -> broadcast::Receiver<Activity> {
        self.feed()
    }
}

#[async_trait]
impl UndoRedo for SealedStore {
    async fn undo(&self, actor: &str, n: usize) -> Result<Vec<Activity>> {
        UndoRedo::undo(&*self.open()?, actor, n).await
    }
    async fn redo(&self, actor: &str, n: usize) -> Result<Vec<Activity>> {
        UndoRedo::redo(&*self.open()?, actor, n).await
    }
    async fn undo_state(&self, actor: &str) -> Result<UndoState> {
        UndoRedo::undo_state(&*self.open()?, actor).await
    }
    async fn revert_by(&self, change: ActivityId, by: &By) -> Result<Outcome> {
        UndoRedo::revert_by(&*self.open()?, change, by).await
    }
}

#[async_trait]
impl HistoryRetention for SealedStore {
    async fn retention(&self) -> Result<Retention> {
        HistoryRetention::retention(&*self.open()?).await
    }
    async fn set_retention(&self, retention: Retention) -> Result<()> {
        HistoryRetention::set_retention(&*self.open()?, retention).await
    }
    async fn compact_at(&self, now: Timestamp) -> Result<CompactionReport> {
        HistoryRetention::compact_at(&*self.open()?, now).await
    }
    async fn compact(&self) -> Result<CompactionReport> {
        HistoryRetention::compact(&*self.open()?).await
    }
    async fn clear_history(&self) -> Result<CompactionReport> {
        HistoryRetention::clear_history(&*self.open()?).await
    }
    async fn mark_synced(&self, up_to: ActivityId) -> Result<usize> {
        HistoryRetention::mark_synced(&*self.open()?, up_to).await
    }
    async fn purge_object(&self, id: ObjectId) -> Result<PurgeReport> {
        HistoryRetention::purge_object(&*self.open()?, id).await
    }
    async fn shared_ever(&self, id: ObjectId) -> Result<bool> {
        HistoryRetention::shared_ever(&*self.open()?, id).await
    }
    async fn clean_files(&self) -> Result<bool> {
        HistoryRetention::clean_files(&*self.open()?).await
    }
    async fn log_stats(&self) -> Result<LogStats> {
        HistoryRetention::log_stats(&*self.open()?).await
    }
}

impl StoreInfo for SealedStore {
    /// A sealed store has no identity to tell (it is read from the closed file): the nil identity until it is open.
    fn identity(&self) -> StoreId {
        self.open()
            .map_or_else(|_| StoreId::nil(), |s| StoreInfo::identity(&*s))
    }
    fn is_encrypted(&self) -> bool {
        true
    }
}
