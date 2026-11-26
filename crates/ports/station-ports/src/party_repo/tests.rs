//! Unit test của port `PartyRepo`: bản giả giữ phiên bản từng bản ghi và cursor, kiểm các luật của `apply` và của dòng đồng bộ.

use std::collections::HashMap;
use std::sync::Mutex;

use station_core::{ErrorKind, PartyKind, PartyStatus, Person, PortError, TerminalPerson};

use super::*;
use crate::master_data_source::{Change, PartyRecord};

#[derive(Default)]
struct Inner {
    party_versions: HashMap<PartyId, u64>,
    cursor: Option<Cursor>,
    sync_state: HashMap<SyncKey, SyncState>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SyncState {
    Pending,
    Synced,
    Dead,
}

#[derive(Default)]
struct InMemoryRepo {
    inner: Mutex<Inner>,
    terminals: Vec<TerminalId>,
}

impl InMemoryRepo {
    fn state_of(&self, key: &SyncKey) -> SyncState {
        self.inner.lock().unwrap().sync_state[key]
    }
}

impl PartyRepo for InMemoryRepo {
    fn cursor(&self) -> PortResult<Option<Cursor>> {
        Ok(self.inner.lock().unwrap().cursor.clone())
    }

    fn apply(&self, batch: &PullBatch, _now: TimeMs) -> PortResult<ApplyReport> {
        let mut inner = self.inner.lock().unwrap();
        let (mut applied, mut skipped_stale) = (0, 0);
        for change in &batch.changes {
            match change {
                Change::Party(record) => {
                    let known = inner.party_versions.get(&record.person.id).copied();
                    if known.is_some_and(|version| version >= record.version) {
                        skipped_stale += 1;
                        continue;
                    }
                    inner
                        .party_versions
                        .insert(record.person.id, record.version);
                    // Có thay đổi thì mọi máy phải đồng bộ lại.
                    for terminal in &self.terminals {
                        let key = SyncKey {
                            terminal: terminal.clone(),
                            party: record.person.id,
                        };
                        inner.sync_state.insert(key, SyncState::Pending);
                    }
                    applied += 1;
                }
                Change::Credential(_)
                | Change::Face(_)
                | Change::Pump(_)
                | Change::Sensor(_)
                | Change::Terminal(_)
                | Change::Removed(_)
                | Change::Gone { .. } => applied += 1,
            }
        }
        inner.cursor = Some(batch.next_cursor.clone());
        Ok(ApplyReport {
            applied,
            skipped_stale,
        })
    }

    fn station_config(&self) -> PortResult<Vec<PumpSetup>> {
        Ok(Vec::new())
    }

    fn begin_terminal_cleanup(
        &self,
        terminal: &station_core::TerminalId,
    ) -> PortResult<Vec<PartyId>> {
        let mut inner = self.inner.lock().unwrap();
        let mut parties = Vec::new();
        for (key, state) in &mut inner.sync_state {
            if key.terminal == *terminal {
                *state = SyncState::Pending;
                parties.push(key.party);
            }
        }
        parties.sort_by_key(|party| party.0);
        Ok(parties)
    }

    fn requeue_dead_sync_for(
        &self,
        terminal: &station_core::TerminalId,
        _at: TimeMs,
    ) -> PortResult<usize> {
        let mut inner = self.inner.lock().unwrap();
        let mut requeued = 0;
        for (key, state) in &mut inner.sync_state {
            if key.terminal == *terminal && *state == SyncState::Dead {
                *state = SyncState::Pending;
                requeued += 1;
            }
        }
        Ok(requeued)
    }

    fn remove_disabled_pump(&self, _pump: station_core::PumpId) -> PortResult<bool> {
        Ok(false)
    }

    fn pending_sync(&self, _now: TimeMs, limit: usize) -> PortResult<Vec<SyncRow>> {
        let inner = self.inner.lock().unwrap();
        Ok(inner
            .sync_state
            .iter()
            .filter(|(_, state)| **state == SyncState::Pending)
            .take(limit)
            .map(|(key, _)| SyncRow {
                key: key.clone(),
                generation: 1,
                pushed_fingerprint: None,
                attempts: 0,
            })
            .collect())
    }

    fn person_state(&self, party: PartyId) -> PortResult<TerminalPerson> {
        Err(PortError::not_found(format!("không có người {}", party.0)))
    }

    fn face_source(&self, _credential: CredentialId) -> PortResult<Option<FaceSource>> {
        Ok(None)
    }

    fn forget_pushed(&self, key: &SyncKey) -> PortResult<()> {
        let inner = self.inner.lock().unwrap();
        inner
            .sync_state
            .get(key)
            .map(|_| ())
            .ok_or_else(|| PortError::not_found("không có dòng đồng bộ"))
    }

    fn mark_synced(
        &self,
        key: &SyncKey,
        _fingerprint: &str,
        _generation: u64,
        _at: TimeMs,
    ) -> PortResult<()> {
        let mut inner = self.inner.lock().unwrap();
        let state = inner
            .sync_state
            .get_mut(key)
            .ok_or_else(|| PortError::not_found("không có dòng đồng bộ"))?;
        *state = SyncState::Synced;
        Ok(())
    }

    fn mark_sync_failed(
        &self,
        key: &SyncKey,
        _error: &str,
        failure: SyncFailure,
        _at: TimeMs,
    ) -> PortResult<()> {
        let mut inner = self.inner.lock().unwrap();
        let state = inner
            .sync_state
            .get_mut(key)
            .ok_or_else(|| PortError::not_found("không có dòng đồng bộ"))?;
        if *state == SyncState::Synced {
            return Err(PortError::conflict(
                "synced không chuyển thẳng sang failed hay dead",
            ));
        }
        if failure == SyncFailure::Dead {
            *state = SyncState::Dead;
        }
        Ok(())
    }

    fn requeue_dead_sync(&self, _at: TimeMs) -> PortResult<usize> {
        let mut inner = self.inner.lock().unwrap();
        let mut count = 0;
        for state in inner.sync_state.values_mut() {
            if *state == SyncState::Dead {
                *state = SyncState::Pending;
                count += 1;
            }
        }
        Ok(count)
    }
}

fn party(id: i64, version: u64) -> Change {
    Change::Party(PartyRecord {
        person: Person {
            id: PartyId(id),
            kind: PartyKind::Driver,
            code: format!("d{id}"),
            name: "Tuấn".to_string(),
            status: PartyStatus::Active,
            valid_from: None,
            valid_to: None,
        },
        plate: None,
        cloud_id: format!("c{id}"),
        version,
    })
}

fn batch(changes: Vec<Change>, cursor: &str) -> PullBatch {
    PullBatch {
        changes,
        next_cursor: Cursor(cursor.to_string()),
        has_more: false,
    }
}

fn repo_with_terminals(names: &[&str]) -> InMemoryRepo {
    InMemoryRepo {
        inner: Mutex::new(Inner::default()),
        terminals: names.iter().map(|n| TerminalId::new(*n)).collect(),
    }
}

fn person_key(terminal: &str, id: i64) -> SyncKey {
    SyncKey {
        terminal: TerminalId::new(terminal),
        party: PartyId(id),
    }
}

/// áp lô thì dời cursor, và đặt dòng đồng bộ của MỌI máy về `pending`
#[test]
fn applying_a_batch_moves_the_cursor_and_marks_every_terminal_pending() {
    let repo = repo_with_terminals(&["T1", "T2", "T3"]);
    let port: &dyn PartyRepo = &repo;
    assert_eq!(port.cursor().expect("không lỗi"), None);

    let report = port
        .apply(&batch(vec![party(1, 1)], "c1"), TimeMs(1_000))
        .expect("không lỗi");

    assert_eq!(
        report,
        ApplyReport {
            applied: 1,
            skipped_stale: 0
        }
    );
    assert_eq!(
        port.cursor().expect("không lỗi"),
        Some(Cursor("c1".to_string()))
    );
    assert_eq!(
        port.pending_sync(TimeMs(1_000), 10)
            .expect("không lỗi")
            .len(),
        3
    );
}

/// áp lại bản cũ hơn hoặc bằng thì bỏ qua (idempotent) và không làm đồng bộ lại vô ích
#[test]
fn applying_stale_versions_is_skipped_and_causes_no_resync() {
    let repo = repo_with_terminals(&["T1"]);
    repo.apply(&batch(vec![party(1, 2)], "c1"), TimeMs(1_000))
        .expect("không lỗi");
    repo.mark_synced(&person_key("T1", 1), "fp", 2, TimeMs(1_100))
        .expect("không lỗi");

    let report = repo
        .apply(&batch(vec![party(1, 2), party(1, 1)], "c2"), TimeMs(2_000))
        .expect("không lỗi");

    assert_eq!(
        report,
        ApplyReport {
            applied: 0,
            skipped_stale: 2
        }
    );
    assert_eq!(repo.state_of(&person_key("T1", 1)), SyncState::Synced);
}

/// bản mới hơn đưa dòng đã `synced` về `pending` (synced -> pending được phép)
#[test]
fn a_newer_version_puts_a_synced_row_back_to_pending() {
    let repo = repo_with_terminals(&["T1"]);
    repo.apply(&batch(vec![party(1, 1)], "c1"), TimeMs(1_000))
        .expect("không lỗi");
    repo.mark_synced(&person_key("T1", 1), "fp", 1, TimeMs(1_100))
        .expect("không lỗi");

    repo.apply(&batch(vec![party(1, 2)], "c2"), TimeMs(2_000))
        .expect("không lỗi");

    assert_eq!(repo.state_of(&person_key("T1", 1)), SyncState::Pending);
}

/// `dead` thì không còn trong danh sách việc; người vận hành gửi lại thì quay về
#[test]
fn dead_rows_leave_the_work_list_until_requeued() {
    let repo = repo_with_terminals(&["T1"]);
    repo.apply(&batch(vec![party(1, 1)], "c1"), TimeMs(1_000))
        .expect("không lỗi");
    repo.mark_sync_failed(
        &person_key("T1", 1),
        "máy tắt",
        SyncFailure::Dead,
        TimeMs(1_100),
    )
    .expect("không lỗi");
    assert!(
        repo.pending_sync(TimeMs(9_999), 10)
            .expect("không lỗi")
            .is_empty()
    );

    let requeued = repo.requeue_dead_sync(TimeMs(2_000)).expect("không lỗi");

    assert_eq!(requeued, 1);
    assert_eq!(
        repo.pending_sync(TimeMs(2_000), 10)
            .expect("không lỗi")
            .len(),
        1
    );
}

/// dòng đã `synced` không được chuyển thẳng sang lỗi; dòng lạ thì `NotFound`
#[test]
fn invalid_sync_transitions_are_conflicts_and_unknown_rows_are_not_found() {
    let repo = repo_with_terminals(&["T1"]);
    repo.apply(&batch(vec![party(1, 1)], "c1"), TimeMs(1_000))
        .expect("không lỗi");
    repo.mark_synced(&person_key("T1", 1), "fp", 1, TimeMs(1_100))
        .expect("không lỗi");

    let conflict = repo
        .mark_sync_failed(&person_key("T1", 1), "x", SyncFailure::Dead, TimeMs(1_200))
        .expect_err("synced -> dead bị cấm");
    let missing = repo
        .mark_synced(&person_key("T9", 9), "fp", 1, TimeMs(1_200))
        .expect_err("không có dòng");

    assert_eq!(conflict.kind(), ErrorKind::Conflict);
    assert_eq!(missing.kind(), ErrorKind::NotFound);
}
