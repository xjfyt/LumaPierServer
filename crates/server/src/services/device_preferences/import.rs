//! Explicit, metadata-only migration of a user's own private legacy entries.
//! Each source row has one outcome, including merged rows. No source deletion.
use super::{insert_error, prefs, valid_id, Error, Preference};
use entity::{
    address_book as book, address_book_collection as collection,
    address_book_collection_rule as sharing, device_preference_import as ledger, peer, user,
};
use sea_orm::{
    prelude::DateTime, sea_query::OnConflict, ColumnTrait, DatabaseConnection, EntityTrait,
    FromQueryResult, QueryFilter, QueryOrder, QuerySelect, QueryTrait, Set, TransactionTrait,
};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

const MAX_ROWS: u64 = 10_000;

// Never load full book::Model rows: the legacy schema also holds credentials.
#[derive(FromQueryResult)]
struct Source {
    row_id: i32,
    id: String,
    alias: String,
    note: String,
    tags: serde_json::Value,
    updated_at: Option<DateTime>,
}

#[derive(Default, Serialize)]
pub(crate) struct Report {
    preview: bool,
    total: u64,
    excluded: u64,
    merged: u64,
    invalid: u64,
    unmatched: u64,
    ambiguous: u64,
    existing: u64,
    eligible: u64,
    inserted: u64,
}

pub(crate) async fn reconcile(
    db: &DatabaseConnection,
    user_id: i32,
    apply: bool,
) -> Result<Report, Error> {
    if user_id <= 0 {
        return Err(Error::NotFound);
    }
    let tx = db.begin().await?;
    let own = book::Entity::find().filter(book::Column::UserId.eq(user_id));
    let mut sources = own
        .clone()
        .select_only()
        .column(book::Column::RowId)
        .order_by_asc(book::Column::RowId)
        .limit(MAX_ROWS + 1);
    if apply {
        sources = sources.lock_exclusive();
    }
    let mut outcomes: BTreeMap<_, _> = sources
        .into_tuple::<i32>()
        .all(&tx)
        .await?
        .into_iter()
        .map(|id| (id, ("excluded", false)))
        .collect();
    let total = outcomes.len() as u64;
    if total > MAX_ROWS {
        return Err(Error::Limit);
    }
    let records = ledger::Entity::find()
        .filter(ledger::Column::UserId.eq(user_id))
        .filter(
            ledger::Column::SourceRowId.in_subquery(
                own.clone()
                    .select_only()
                    .column(book::Column::RowId)
                    .into_query(),
            ),
        )
        .all(&tx)
        .await?;
    let prior: HashMap<_, _> = records.into_iter().map(|r| (r.source_row_id, r)).collect();
    let mut report = Report {
        total,
        preview: !apply,
        ..Default::default()
    };
    let shared = sharing::Entity::find()
        .select_only()
        .column(sharing::Column::CollectionId)
        .into_query();
    let private = collection::Entity::find()
        .select_only()
        .column(collection::Column::Id)
        .filter(collection::Column::UserId.eq(user_id))
        .filter(collection::Column::Id.not_in_subquery(shared))
        .into_query();
    let cid = book::Column::CollectionId;
    let rows = own
        .filter(cid.eq(0).or(cid.in_subquery(private)))
        .filter(book::Column::SameServer.eq(true))
        .filter(book::Column::ForceAlwaysRelay.eq(false))
        .select_only()
        .columns([
            book::Column::RowId,
            book::Column::Id,
            book::Column::Alias,
            book::Column::Note,
            book::Column::Tags,
            book::Column::UpdatedAt,
        ])
        .limit(MAX_ROWS + 1)
        .into_model::<Source>()
        .all(&tx)
        .await?;
    report.excluded = total
        .checked_sub(rows.len() as u64)
        .ok_or(Error::Conflict)?;

    let mut candidates = BTreeMap::new();
    for row in rows {
        let outcome = outcomes.get_mut(&row.row_id).ok_or(Error::Conflict)?;
        if let Some(previous) = prior.get(&row.row_id).filter(|p| p.applied) {
            if previous.outcome == "merged" {
                report.merged += 1;
            } else {
                report.existing += 1;
            }
            continue;
        }
        let Ok(tags) = serde_json::from_value::<Vec<String>>(row.tags) else {
            outcome.0 = "invalid";
            report.invalid += 1;
            continue;
        };
        let mut value = Preference {
            id: row.id.clone(),
            version: 1,
            favorite: false,
            alias: row.alias,
            note: row.note,
            tags,
        };
        if !valid_id(&row.id) || value.normalize().is_err() {
            outcome.0 = "invalid";
            report.invalid += 1;
            continue;
        }
        if value.alias.is_empty() && value.note.is_empty() && value.tags.is_empty() {
            report.excluded += 1;
            continue;
        }
        candidates
            .entry(row.id)
            .or_insert_with(Vec::new)
            .push(((row.updated_at, row.row_id), value));
    }
    // Stable dated entries first, newest non-empty metadata per field wins.
    let mut selected = Vec::new();
    for (_, mut duplicates) in candidates {
        duplicates.sort_unstable_by_key(|item| item.0);
        let Some(((_, source), mut value)) = duplicates.pop() else {
            continue;
        };
        report.merged += duplicates.len() as u64;
        let mut merged = Vec::with_capacity(duplicates.len());
        for ((_, row_id), older) in duplicates.into_iter().rev() {
            outcomes.insert(row_id, ("merged", false));
            merged.push(row_id);
            if value.alias.is_empty() {
                value.alias = older.alias;
            }
            if value.note.is_empty() {
                value.note = older.note;
            }
            if value.tags.is_empty() {
                value.tags = older.tags;
            }
        }
        selected.push((source, value, merged));
    }

    // Batch lookups and writes; keep SQLite below its older bind count limit.
    for chunk in selected.chunks(64) {
        let ids: Vec<String> = chunk.iter().map(|(_, v, _)| v.id.clone()).collect();
        let mut query = peer::Entity::find()
            .select_only()
            .columns([
                peer::Column::Id,
                peer::Column::RowId,
                peer::Column::UserId,
                peer::Column::Status,
                peer::Column::Guid,
            ])
            .filter(peer::Column::Id.is_in(ids))
            .order_by_asc(peer::Column::RowId);
        if apply {
            query = query.lock_exclusive();
        }
        let rows = query
            .into_tuple::<(String, i32, i32, i32, String)>()
            .all(&tx)
            .await?;
        let mut exact = HashMap::new();
        for (id, key, owner, status, guid) in rows {
            // Rust keys compare bytes even with a case-insensitive MySQL collation.
            exact
                .entry(id)
                .or_insert_with(Vec::new)
                .push((key, owner, status, guid));
        }
        let mut eligible = Vec::new();
        for (source, pref, merged) in chunk {
            let Some(matches) = exact
                .get(&pref.id)
                .filter(|rows| rows.iter().any(|row| row.1 == user_id))
            else {
                outcomes.insert(*source, ("unmatched", false));
                report.unmatched += 1;
                continue;
            };
            if matches.len() != 1 {
                outcomes.insert(*source, ("ambiguous", false));
                report.ambiguous += 1;
                continue;
            }
            let (key, owner, status, guid) = &matches[0];
            if *owner != user_id || *status != user::STATUS_ENABLE || guid.is_empty() {
                outcomes.insert(*source, ("unmatched", false));
                report.unmatched += 1;
                continue;
            }
            eligible.push((*key, *source, pref, merged));
        }
        if eligible.is_empty() {
            continue;
        }
        let existing: HashSet<i32> = prefs::Entity::find()
            .select_only()
            .column(prefs::Column::PeerRowId)
            .filter(prefs::Column::UserId.eq(user_id))
            .filter(prefs::Column::PeerRowId.is_in(eligible.iter().map(|(key, ..)| *key)))
            .into_tuple::<i32>()
            .all(&tx)
            .await?
            .into_iter()
            .collect();
        let mut inserts = Vec::new();
        for (key, source, pref, merged) in eligible {
            if existing.contains(&key) {
                outcomes.insert(source, ("existing", false));
                report.existing += 1;
                continue;
            }
            report.eligible += 1;
            if apply {
                outcomes.insert(source, ("imported", true));
                for &row_id in merged {
                    outcomes.insert(row_id, ("merged", true));
                }
                inserts.push(pref.model(user_id, key));
            }
        }
        if !inserts.is_empty() {
            report.inserted += prefs::Entity::insert_many(inserts)
                .exec_without_returning(&tx)
                .await
                .map_err(insert_error)?;
        }
    }
    if apply {
        if report.inserted != report.eligible {
            return Err(Error::Conflict);
        }
        // Applied source rows are permanent tombstones for this user. Replaying
        // an import must not attach old preferences to a recycled public ID.
        let now = chrono::Utc::now().naive_utc();
        let changes: Vec<_> = outcomes
            .into_iter()
            .filter_map(|(row_id, (outcome, applied))| {
                if prior.get(&row_id).is_some_and(|row| {
                    row.applied || (row.outcome == outcome && row.applied == applied)
                }) {
                    return None;
                }
                Some(ledger::ActiveModel {
                    user_id: Set(user_id),
                    source_row_id: Set(row_id),
                    outcome: Set(outcome.to_owned()),
                    applied: Set(applied),
                    updated_at: Set(now),
                })
            })
            .collect();
        use ledger::Column as C;
        for batch in changes.chunks(128) {
            ledger::Entity::insert_many(batch.to_vec())
                .on_conflict(
                    OnConflict::columns([C::UserId, C::SourceRowId])
                        .update_columns([C::Outcome, C::Applied, C::UpdatedAt])
                        .to_owned(),
                )
                .exec_without_returning(&tx)
                .await?;
        }
        tx.commit().await?;
    } else {
        tx.rollback().await?;
    }
    Ok(report)
}
