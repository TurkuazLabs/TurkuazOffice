// # 📄 Dosya Yolu: REPO_ROOT/apps/desktop/src-tauri/tests/writer_desktop_service_tests.rs
// # 📌 Amac: Desktop Writer Service input-to-domain command koprusunu regression testleriyle dogrular
// # 📌 Modul - FileType: Test - Rust
// # Version: 0.13.3
// # Aciklama: Editor commandlari ile local TKO save/open ve error contractlarini Tauri runtime olmadan test eder
// Bagimli Oldugu Katman: Service

use turkuaz_office_desktop_lib::config::constants::{
    ERROR_DOCUMENT_REVISION_CONFLICT, ERROR_FILE_EXTENSION_INVALID, ERROR_INVALID_REPLACE_BATCH,
    ERROR_RECOVERY_INVALID,
};
use turkuaz_office_desktop_lib::services::writer_desktop_service::{
    WriterDesktopService, WriterReplaceBatchEntry,
};
use turkuaz_office_writer::{CharacterStyle, CharacterStylePatch, StyledTextRun, TextAlignment};

#[test]
fn replace_split_merge_and_undo_flow_is_stable() {
    let mut service = WriterDesktopService::new();
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();

    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "Alpha Beta")
        .expect("replace should succeed");
    assert_eq!(document.plain_text, "Alpha Beta");
    assert_eq!(document.revision, 1);

    let document = service
        .split_paragraph(&document.id, &paragraph_id, 5)
        .expect("split should succeed");
    assert_eq!(document.paragraphs.len(), 2);
    assert_eq!(document.paragraphs[0].plain_text, "Alpha");
    assert_eq!(document.paragraphs[1].plain_text, " Beta");

    let second_id = document.paragraphs[1].id.clone();
    let document = service
        .merge_with_previous(&document.id, &second_id)
        .expect("merge should succeed");
    assert_eq!(document.paragraphs.len(), 1);
    assert_eq!(document.plain_text, "Alpha Beta");

    let document = service.undo(&document.id).expect("undo should succeed");
    assert_eq!(document.paragraphs.len(), 2);

    let document = service.redo(&document.id).expect("redo should succeed");
    assert_eq!(document.paragraphs.len(), 1);
}

#[test]
fn opt_in_live_journal_tracks_native_edits_and_keeps_snapshot_fallback() {
    let root = temp_file_stem("live-recovery-journal");
    let mut service =
        WriterDesktopService::with_recovery_root(root.clone()).with_recovery_journal();
    let initial = service.create_document();
    assert!(service.recovery_journal_head().is_none());
    let paragraph = initial.paragraphs[0].id.clone();
    let edited = service
        .replace_paragraph_text(&initial.id, &paragraph, "A🙂çB")
        .expect("edit");
    let head = service.recovery_journal_head().expect("recorded edit");
    assert_eq!(head.revision, edited.revision);
    assert!(
        service
            .split_paragraph(&edited.id, &paragraph, 999)
            .is_err()
    );
    assert_eq!(service.recovery_journal_head(), Some(head));
    let split = service
        .split_paragraph(&edited.id, &paragraph, 2)
        .expect("split");
    assert_eq!(
        service
            .recovery_journal_head()
            .expect("split head")
            .revision,
        split.revision
    );
    let undone = service.undo(&split.id).expect("undo");
    assert_eq!(
        service.recovery_journal_head().expect("undo head").revision,
        undone.revision
    );
    let snapshot = service
        .create_recovery_snapshot(&undone.id, None, 0)
        .expect("snapshot");
    let mut restarted = WriterDesktopService::with_recovery_root(root.clone());
    let (restored, _) = restarted
        .restore_recovery_snapshot(&snapshot.snapshot_id)
        .expect("restore");
    assert_eq!(restored.plain_text, undone.plain_text);
    assert_eq!(restored.revision, undone.revision);
    let next = service.create_document();
    assert!(service.recovery_journal_head().is_none());
    let large = service
        .replace_paragraph_text(&next.id, &next.paragraphs[0].id, &"x".repeat(70_000))
        .expect("unsupported journal payload must not reject the edit");
    assert!(service.recovery_journal_head().is_none());
    let snapshot = service
        .create_recovery_snapshot(&large.id, None, 0)
        .expect("canonical fallback");
    let (restored, _) = restarted
        .restore_recovery_snapshot(&snapshot.snapshot_id)
        .expect("fallback restore");
    assert_eq!(restored.plain_text, large.plain_text);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn persistent_live_journal_reopens_without_autosave_and_preserves_failed_edit_fallback() {
    use turkuaz_office_desktop_lib::services::writer_recovery_journal_service::LiveWriterJournal;

    let root = temp_file_stem("persistent-live-journal");
    std::fs::create_dir_all(&root).expect("root");
    let segment = root.join("segment");
    let snapshots = root.join("snapshots");
    let mut service = WriterDesktopService::with_recovery_root(snapshots.clone())
        .with_persistent_recovery_journal(segment.clone());
    let initial = service.create_document();
    let paragraph = initial.paragraphs[0].id.clone();
    let edited = service
        .replace_paragraph_text(&initial.id, &paragraph, "A🙂çB")
        .expect("edit");
    let first = service.recovery_journal_head().expect("first head");
    let split = service
        .split_paragraph(&edited.id, &paragraph, 2)
        .expect("split");
    let head = service.recovery_journal_head().expect("split head");
    assert_eq!(head.revision, split.revision);
    assert!(!snapshots.exists());
    assert_eq!(
        LiveWriterJournal::discover_segment(&segment),
        Err(turkuaz_office_desktop_lib::tools::recovery_journal_tool::JournalError::Locked)
    );
    drop(service);
    let recovered = LiveWriterJournal::reopen_generation(&segment, &head).expect("reopen journal");
    let view = turkuaz_office_writer::WriterDocumentView::from(recovered);
    assert_eq!(view.paragraphs, split.paragraphs);
    assert_eq!(view.revision, split.revision);
    let previous = LiveWriterJournal::reopen_generation(&segment, &first).expect("prior head");
    assert_eq!(previous.revision, edited.revision);
    let candidate = LiveWriterJournal::discover_segment(&segment)
        .expect("discover")
        .expect("changed generation");
    assert_eq!(candidate.head, head);
    assert_eq!(candidate.highest_seen_revision, head.revision);
    assert_eq!(candidate.document_id, split.id);

    // Reusing the same persistent path must not overwrite the old segment.
    let mut service = WriterDesktopService::with_recovery_root(snapshots)
        .with_persistent_recovery_journal(segment.clone());
    let initial = service.create_document();
    let changed = service
        .replace_paragraph_text(&initial.id, &initial.paragraphs[0].id, "Fallback")
        .expect("edit survives journal creation failure");
    assert!(service.recovery_journal_head().is_none());
    assert_eq!(
        LiveWriterJournal::reopen_generation(&segment, &head)
            .expect("old generation still valid")
            .revision,
        split.revision
    );
    service
        .create_recovery_snapshot(&changed.id, None, 0)
        .expect("normal recovery remains available");
    drop(service);

    use turkuaz_office_desktop_lib::config::constants::{
        RECOVERY_JOURNAL_CHECKPOINT_FILE, RECOVERY_JOURNAL_DATA_SUFFIX,
        RECOVERY_JOURNAL_GENERATION_PREFIX, RECOVERY_JOURNAL_RECEIPT_SUFFIX,
    };
    let incomplete = head.revision + 1;
    std::fs::write(
        segment.join(format!(
            "{RECOVERY_JOURNAL_GENERATION_PREFIX}{incomplete}{RECOVERY_JOURNAL_DATA_SUFFIX}"
        )),
        b"incomplete",
    )
    .expect("interrupted generation");
    let candidate = LiveWriterJournal::discover_segment(&segment)
        .expect("fallback scan")
        .expect("latest complete generation");
    assert_eq!(candidate.head, head);
    assert_eq!(candidate.highest_seen_revision, incomplete);
    std::fs::write(
        segment.join(format!(
            "{RECOVERY_JOURNAL_GENERATION_PREFIX}{}{RECOVERY_JOURNAL_RECEIPT_SUFFIX}",
            head.revision
        )),
        b"corrupt",
    )
    .expect("damaged latest receipt");
    let candidate = LiveWriterJournal::discover_segment(&segment)
        .expect("fallback scan")
        .expect("previous valid generation");
    assert_eq!(candidate.head, first);
    assert_eq!(candidate.highest_seen_revision, incomplete);

    let broken = root.join("broken");
    std::fs::create_dir(&broken).expect("broken segment");
    std::fs::write(broken.join(RECOVERY_JOURNAL_CHECKPOINT_FILE), b"bad").expect("bad checkpoint");
    let discovered = LiveWriterJournal::discover_segments(&root).expect("scan parent");
    assert_eq!(discovered.len(), 2);
    assert!(discovered[0].result.is_err());
    assert_eq!(
        discovered[1].result.as_ref().expect("valid"),
        &Some(candidate)
    );
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn journal_discovery_distinguishes_active_saved_and_uncertain_segments() {
    use turkuaz_office_desktop_lib::config::constants::{
        RECOVERY_JOURNAL_DATA_SUFFIX, RECOVERY_JOURNAL_GENERATION_PREFIX,
        RECOVERY_JOURNAL_SAVED_FILE,
    };
    use turkuaz_office_desktop_lib::services::writer_recovery_journal_service::LiveWriterJournal;
    use turkuaz_office_desktop_lib::tools::recovery_journal_tool::JournalError;

    let root = temp_file_stem("journal-session-lifecycle");
    std::fs::create_dir_all(&root).expect("root");
    let segment = root.join("segment");
    let mut service =
        WriterDesktopService::with_state_roots(root.join("snapshots"), root.join("recent.yml"))
            .with_persistent_recovery_journal(segment.clone());
    let initial = service.create_document();
    let edited = service
        .replace_paragraph_text(&initial.id, &initial.paragraphs[0].id, "Kayit 🙂")
        .expect("edit");
    let head = service.recovery_journal_head().expect("head");
    assert_eq!(
        LiveWriterJournal::discover_segment(&segment),
        Err(JournalError::Locked)
    );
    let marker = segment.join(RECOVERY_JOURNAL_SAVED_FILE);
    assert!(!marker.exists());
    // Save normalizes a non-TKO extension; a missing parent really fails.
    let missing_parent = root.join("missing").join("invalid.tko");
    assert!(
        service
            .save_document(&edited.id, missing_parent.to_str().expect("path"))
            .is_err()
    );
    assert!(!marker.exists());
    assert_eq!(service.recovery_journal_head(), Some(head.clone()));
    let (saved, _) = service
        .save_document(&edited.id, root.join("saved.tko").to_str().expect("path"))
        .expect("save");
    assert_eq!(saved, edited);
    assert!(service.recovery_journal_head().is_none());
    assert_eq!(LiveWriterJournal::discover_segment(&segment), Ok(None));
    assert!(marker.is_file());
    let marker_bytes = std::fs::read(&marker).expect("marker");
    std::fs::write(&marker, b"corrupt").expect("damage marker");
    let candidate = LiveWriterJournal::discover_segment(&segment)
        .expect("scan")
        .expect("invalid marker cannot hide recovery");
    assert_eq!(candidate.head, head);
    std::fs::write(&marker, marker_bytes).expect("restore marker");
    let incomplete = head.revision + 1;
    std::fs::write(
        segment.join(format!(
            "{RECOVERY_JOURNAL_GENERATION_PREFIX}{incomplete}{RECOVERY_JOURNAL_DATA_SUFFIX}"
        )),
        b"incomplete",
    )
    .expect("newer incomplete generation");
    let candidate = LiveWriterJournal::discover_segment(&segment)
        .expect("scan")
        .expect("newer uncertain state cannot be hidden");
    assert_eq!(candidate.head, head);
    assert_eq!(candidate.highest_seen_revision, incomplete);
    drop(service);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn managed_journal_rotates_after_save_and_preserves_previous_segments() {
    use turkuaz_office_desktop_lib::services::writer_recovery_journal_service::LiveWriterJournal;
    use turkuaz_office_desktop_lib::tools::recovery_journal_tool::JournalError;

    let root = temp_file_stem("journal-managed-rotation");
    let parent = root.join("journals");
    std::fs::create_dir_all(&parent).expect("parent");
    let mut service =
        WriterDesktopService::with_state_roots(root.join("snapshots"), root.join("recent.yml"))
            .with_managed_recovery_journal(parent.clone());
    let initial = service.create_document();
    let paragraph = initial.paragraphs[0].id.clone();
    let first = service
        .replace_paragraph_text(&initial.id, &paragraph, "First")
        .expect("first");
    let first_head = service.recovery_journal_head().expect("first head");
    let first_scan = LiveWriterJournal::discover_segments(&parent).expect("scan active");
    assert_eq!(first_scan.len(), 1);
    assert_eq!(first_scan[0].result, Err(JournalError::Locked));
    let first_root = first_scan[0].root.clone();
    let target = root.join("saved.tko");
    service
        .save_document(&first.id, target.to_str().expect("path"))
        .expect("save");
    assert_eq!(LiveWriterJournal::discover_segment(&first_root), Ok(None));
    let second = service
        .replace_paragraph_text(&first.id, &paragraph, "Second 🙂")
        .expect("second");
    let second_head = service.recovery_journal_head().expect("second head");
    assert_eq!(second_head.revision, second.revision);
    let second_scan = LiveWriterJournal::discover_segments(&parent).expect("scan active");
    assert_eq!(second_scan.len(), 2);
    let second_root = second_scan
        .iter()
        .find(|entry| entry.root != first_root)
        .expect("new segment")
        .root
        .clone();
    assert_eq!(
        LiveWriterJournal::discover_segment(&second_root),
        Err(JournalError::Locked)
    );
    drop(service);
    let recovered = LiveWriterJournal::reopen_generation(&second_root, &second_head)
        .expect("recover post-save edit");
    let view = turkuaz_office_writer::WriterDocumentView::from(recovered);
    assert_eq!(view.paragraphs, second.paragraphs);
    assert_eq!(view.revision, second.revision);
    assert_eq!(
        LiveWriterJournal::reopen_generation(&first_root, &first_head)
            .expect("previous segment retained")
            .revision,
        first.revision
    );
    assert_eq!(LiveWriterJournal::discover_segment(&first_root), Ok(None));
    assert_eq!(
        LiveWriterJournal::discover_segment(&second_root)
            .expect("discover")
            .expect("unsaved candidate")
            .head,
        second_head
    );
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn managed_journal_retires_only_verified_obsolete_generations() {
    use turkuaz_office_desktop_lib::config::constants::{
        RECOVERY_JOURNAL_GENERATION_PREFIX, RECOVERY_JOURNAL_RECEIPT_SUFFIX,
    };
    use turkuaz_office_desktop_lib::services::writer_recovery_journal_service::LiveWriterJournal;
    use turkuaz_office_desktop_lib::tools::recovery_journal_tool::JournalError;

    let root = temp_file_stem("journal-managed-retention");
    let parent = root.join("journals");
    std::fs::create_dir_all(&parent).expect("parent");
    let mut service =
        WriterDesktopService::with_state_roots(root.join("snapshots"), root.join("recent.yml"))
            .with_managed_recovery_journal(parent.clone());
    let initial = service.create_document();
    let paragraph = initial.paragraphs[0].id.clone();
    let mut heads = Vec::new();
    for text in ["One", "Two", "Three"] {
        let edited = service
            .replace_paragraph_text(&initial.id, &paragraph, text)
            .expect("edit");
        let head = service.recovery_journal_head().expect("published head");
        assert_eq!(head.revision, edited.revision);
        heads.push(head);
    }
    let entries = LiveWriterJournal::discover_segments(&parent).expect("scan");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].result, Err(JournalError::Locked));
    let segment = &entries[0].root;
    assert_eq!(
        LiveWriterJournal::reopen_generation(segment, &heads[0]),
        Err(JournalError::ReadFailed)
    );
    for head in &heads[1..] {
        assert_eq!(
            LiveWriterJournal::reopen_generation(segment, head)
                .expect("retained generation")
                .revision,
            head.revision
        );
    }
    let damaged = segment.join(format!(
        "{RECOVERY_JOURNAL_GENERATION_PREFIX}{}{RECOVERY_JOURNAL_RECEIPT_SUFFIX}",
        heads[1].revision
    ));
    std::fs::write(&damaged, b"damaged").expect("corrupt obsolete receipt");
    let unrelated = segment.join("unrelated.txt");
    std::fs::write(&unrelated, b"keep").expect("unrelated");
    let edited = service
        .replace_paragraph_text(&initial.id, &paragraph, "Four")
        .expect("edit despite cleanup failure");
    let newest = service.recovery_journal_head().expect("newest head");
    assert_eq!(newest.revision, edited.revision);
    assert_eq!(std::fs::read(&damaged).expect("retained"), b"damaged");
    assert_eq!(std::fs::read(&unrelated).expect("retained"), b"keep");
    drop(service);
    let fallback =
        LiveWriterJournal::reopen_generation(segment, &heads[2]).expect("previous verified head");
    assert_eq!(fallback.revision, heads[2].revision);
    let recovered = LiveWriterJournal::reopen_generation(segment, &newest).expect("newest");
    let view = turkuaz_office_writer::WriterDocumentView::from(recovered);
    assert_eq!(view.paragraphs, edited.paragraphs);
    assert_eq!(view.revision, edited.revision);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn managed_journal_rolls_over_on_the_edit_that_exceeds_segment_capacity() {
    use turkuaz_office_desktop_lib::services::writer_recovery_journal_service::LiveWriterJournal;

    let root = temp_file_stem("journal-managed-rollover");
    let parent = root.join("journals");
    let snapshots = root.join("snapshots");
    std::fs::create_dir_all(&parent).expect("parent");
    let mut service =
        WriterDesktopService::with_state_roots(snapshots.clone(), root.join("recent.yml"))
            .with_managed_recovery_journal(parent.clone());
    let initial = service.create_document();
    let paragraph = initial.paragraphs[0].id.clone();
    // Each replacement fits the individual payload limit, but the cumulative
    // journal exceeds its encoded byte limit within this bounded loop.
    let texts = ["a".repeat(48_000), "b".repeat(48_000)];
    let mut previous_head = None;
    let mut rollover = None;
    for index in 0..32 {
        let edited = service
            .replace_paragraph_text(&initial.id, &paragraph, &texts[index % 2])
            .expect("canonical edit");
        let head = service
            .recovery_journal_head()
            .expect("same edit published");
        assert_eq!(head.revision, edited.revision);
        if std::fs::read_dir(&parent).expect("segments").count() == 2 {
            rollover = Some((edited, head));
            break;
        }
        previous_head = Some(head);
    }
    let (edited, head) = rollover.expect("bounded capacity rollover");
    let previous_head = previous_head.expect("previous segment head");
    assert!(!snapshots.exists());
    drop(service);

    let entries = LiveWriterJournal::discover_segments(&parent).expect("discover");
    assert_eq!(entries.len(), 2);
    for expected in [&previous_head, &head] {
        let entry = entries
            .iter()
            .find(|entry| {
                entry
                    .result
                    .as_ref()
                    .ok()
                    .and_then(Option::as_ref)
                    .is_some_and(|candidate| &candidate.head == expected)
            })
            .expect("verified segment retained");
        let recovered =
            LiveWriterJournal::reopen_generation(&entry.root, expected).expect("replay generation");
        let view = turkuaz_office_writer::WriterDocumentView::from(recovered);
        assert_eq!(view.revision, expected.revision);
        if expected == &head {
            assert_eq!(view.paragraphs, edited.paragraphs);
        }
    }
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn managed_journal_capacity_preserves_edits_and_existing_directories() {
    use turkuaz_office_desktop_lib::config::constants::MAX_RECOVERY_JOURNAL_SEGMENTS;

    let root = temp_file_stem("journal-managed-capacity");
    let parent = root.join("journals");
    std::fs::create_dir_all(&parent).expect("parent");
    for index in 0..MAX_RECOVERY_JOURNAL_SEGMENTS {
        std::fs::create_dir(parent.join(format!("existing-{index}"))).expect("existing");
    }
    let mut service =
        WriterDesktopService::with_state_roots(root.join("snapshots"), root.join("recent.yml"))
            .with_managed_recovery_journal(parent.clone());
    let initial = service.create_document();
    let edited = service
        .replace_paragraph_text(&initial.id, &initial.paragraphs[0].id, "Safe fallback")
        .expect("edit");
    assert!(service.recovery_journal_head().is_none());
    assert_eq!(
        std::fs::read_dir(&parent).expect("directories").count(),
        MAX_RECOVERY_JOURNAL_SEGMENTS
    );
    let (snapshot, degraded) = service
        .create_recovery_snapshot_with_journal_status(&edited.id, None, 0)
        .expect("snapshot fallback");
    assert!(degraded);
    assert_eq!(snapshot.recovery_revision, edited.revision);

    std::fs::remove_dir(parent.join("existing-0")).expect("free test slot");
    let next = service
        .replace_paragraph_text(&edited.id, &edited.paragraphs[0].id, "Resumed")
        .expect("next edit");
    let (snapshot, degraded) = service
        .create_recovery_snapshot_with_journal_status(&next.id, None, 0)
        .expect("snapshot with journal");
    assert!(!degraded);
    assert_eq!(snapshot.recovery_revision, next.revision);
    drop(service);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn selected_managed_journal_prepares_verified_snapshot_without_loading_editor() {
    use turkuaz_office_desktop_lib::config::constants::{
        RECOVERY_JOURNAL_DATA_SUFFIX, RECOVERY_JOURNAL_GENERATION_PREFIX,
    };

    let root = temp_file_stem("journal-selection");
    let parent = root.join("journals");
    let snapshots = root.join("snapshots");
    let recent = root.join("recent.yml");
    std::fs::create_dir_all(&parent).expect("parent");
    let mut service = WriterDesktopService::with_state_roots(snapshots.clone(), recent.clone())
        .with_managed_recovery_journal(parent.clone());
    let initial = service.create_document();
    let edited = service
        .replace_paragraph_text(&initial.id, &initial.paragraphs[0].id, "Recovered 🙂")
        .expect("edit");
    let active = service
        .list_managed_journal_segments()
        .expect("active scan");
    assert_eq!(active.len(), 1);
    assert!(active[0].result.is_err());
    drop(service);

    let mut restarted = WriterDesktopService::with_state_roots(snapshots, recent)
        .with_managed_recovery_journal(parent);
    let current = restarted.create_document();
    let entries = restarted.list_managed_journal_segments().expect("scan");
    let entry = &entries[0];
    let id = entry
        .root
        .file_name()
        .and_then(|name| name.to_str())
        .expect("id");
    let selected = entry
        .result
        .as_ref()
        .expect("valid")
        .as_ref()
        .expect("candidate");
    assert!(
        restarted
            .list_recovery_snapshots()
            .expect("list")
            .is_empty()
    );
    assert!(
        restarted
            .prepare_journal_recovery("../other", selected)
            .is_err()
    );
    let mut wrong = selected.clone();
    wrong.head.sha256 = "0".repeat(64);
    assert!(restarted.prepare_journal_recovery(id, &wrong).is_err());
    let incomplete = selected.highest_seen_revision + 1;
    std::fs::write(
        entry.root.join(format!(
            "{RECOVERY_JOURNAL_GENERATION_PREFIX}{incomplete}{RECOVERY_JOURNAL_DATA_SUFFIX}"
        )),
        b"incomplete",
    )
    .expect("newer incomplete generation");
    assert!(restarted.prepare_journal_recovery(id, selected).is_err());
    assert!(
        restarted
            .list_recovery_snapshots()
            .expect("list")
            .is_empty()
    );
    let entries = restarted.list_managed_journal_segments().expect("refresh");
    let selected = entries[0]
        .result
        .as_ref()
        .expect("valid")
        .as_ref()
        .expect("candidate");
    assert_eq!(selected.highest_seen_revision, incomplete);
    let snapshot = restarted
        .prepare_journal_recovery(id, selected)
        .expect("prepare");
    assert_eq!(snapshot.recovery_revision, edited.revision);
    assert_eq!(snapshot.persisted_revision, 0);
    assert!(snapshot.source_path.is_none());
    let comparison = restarted
        .compare_recovery_snapshot(&snapshot.snapshot_id)
        .expect("compare");
    assert_eq!(comparison.recovery_plain_text, edited.plain_text);
    assert!(comparison.source_plain_text.is_none());
    // Preparation does not replace the current editor.
    assert_eq!(
        restarted
            .replace_paragraph_text(&current.id, &current.paragraphs[0].id, &current.plain_text)
            .expect("unchanged current document"),
        current
    );
    let (restored, _) = restarted
        .restore_recovery_snapshot(&snapshot.snapshot_id)
        .expect("restore");
    assert_eq!(restored.paragraphs, edited.paragraphs);
    assert_eq!(restored.revision, edited.revision);
    assert_eq!(
        restarted
            .list_managed_journal_segments()
            .expect("journal retained")
            .len(),
        1
    );
    drop(restarted);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn runtime_journal_preview_is_opt_in_and_reports_unavailable_storage() {
    use std::ffi::OsStr;
    use turkuaz_office_desktop_lib::config::constants::RECOVERY_JOURNAL_DIRECTORY_NAME;

    let root = temp_file_stem("journal-runtime-preview");
    let parent = root.join(RECOVERY_JOURNAL_DIRECTORY_NAME);
    for value in [None, Some(OsStr::new("0")), Some(OsStr::new("true"))] {
        let mut service =
            WriterDesktopService::with_state_roots(root.join("snapshots"), root.join("recent.yml"))
                .with_runtime_recovery_journal(&root, value);
        let initial = service.create_document();
        service
            .replace_paragraph_text(&initial.id, &initial.paragraphs[0].id, "Normal")
            .expect("normal edit");
        assert!(service.recovery_journal_head().is_none());
        assert!(
            service
                .list_managed_journal_segments()
                .expect("disabled")
                .is_empty()
        );
        assert!(!parent.exists());
    }
    std::fs::create_dir_all(&root).expect("root");
    std::fs::write(&parent, b"existing file").expect("blocked path");
    let mut service =
        WriterDesktopService::with_state_roots(root.join("snapshots"), root.join("recent.yml"))
            .with_runtime_recovery_journal(&root, Some(OsStr::new("1")));
    assert!(service.list_managed_journal_segments().is_err());
    let initial = service.create_document();
    let edited = service
        .replace_paragraph_text(&initial.id, &initial.paragraphs[0].id, "Fallback")
        .expect("normal edit");
    assert!(service.recovery_journal_head().is_none());
    service
        .create_recovery_snapshot(&edited.id, None, 0)
        .expect("fallback");
    assert_eq!(
        std::fs::read(&parent).expect("existing file"),
        b"existing file"
    );
    drop(service);
    std::fs::remove_dir_all(root).expect("cleanup");
}

const JOURNAL_CRASH_TEST_ROOT_ENV: &str = "TURKUAZ_TEST_JOURNAL_CRASH_ROOT";

// A test-only child runs the actual native service. The parent kills it
// after two verified edits, before autosave or normal destructor execution.
#[test]
fn runtime_journal_crash_child() {
    use std::ffi::OsStr;

    let Some(root) = std::env::var_os(JOURNAL_CRASH_TEST_ROOT_ENV) else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    let mut service =
        WriterDesktopService::with_state_roots(root.join("snapshots"), root.join("recent.yml"))
            .with_runtime_recovery_journal(&root, Some(OsStr::new("1")));
    let initial = service.create_document();
    let paragraph = initial.paragraphs[0].id.clone();
    let edited = service
        .replace_paragraph_text(&initial.id, &paragraph, "A🙂çB")
        .expect("edit");
    let split = service
        .split_paragraph(&edited.id, &paragraph, 2)
        .expect("split");
    assert_eq!(
        service.recovery_journal_head().expect("published").revision,
        split.revision
    );
    std::fs::write(root.join("ready"), b"ready").expect("ready");
    // Bounded fallback if the parent disappears; no unbounded child wait.
    std::thread::sleep(std::time::Duration::from_secs(60));
    drop(service);
    panic!("parent did not terminate child");
}

#[test]
fn runtime_journal_recovers_after_abrupt_native_process_termination() {
    use std::ffi::OsStr;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let root = temp_file_stem("journal-crash-process");
    std::fs::create_dir_all(&root).expect("root");
    let mut child = Command::new(std::env::current_exe().expect("test executable"))
        .args(["--exact", "runtime_journal_crash_child", "--nocapture"])
        .env(JOURNAL_CRASH_TEST_ROOT_ENV, &root)
        .stdout(Stdio::null())
        .spawn()
        .expect("start native child");
    let deadline = Instant::now() + Duration::from_secs(30);
    let ready = loop {
        if root.join("ready").is_file() {
            break true;
        }
        if child.try_wait().expect("child status").is_some() || Instant::now() >= deadline {
            break false;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let kill_result = child.kill();
    let status = child.wait().expect("child reaped");
    assert!(ready, "child failed to publish before timeout");
    kill_result.expect("terminate native process");
    assert!(!status.success());
    assert!(!root.join("snapshots").exists());

    let mut restarted =
        WriterDesktopService::with_state_roots(root.join("snapshots"), root.join("recent.yml"))
            .with_runtime_recovery_journal(&root, Some(OsStr::new("1")));
    let entries = restarted.list_managed_journal_segments().expect("discover");
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    let id = entry
        .root
        .file_name()
        .and_then(|name| name.to_str())
        .expect("segment ID");
    let candidate = entry
        .result
        .as_ref()
        .expect("lock released by OS")
        .as_ref()
        .expect("candidate");
    assert_eq!(candidate.head.revision, candidate.highest_seen_revision);
    let snapshot = restarted
        .prepare_journal_recovery(id, candidate)
        .expect("prepare");
    let (restored, _) = restarted
        .restore_recovery_snapshot(&snapshot.snapshot_id)
        .expect("restore");
    assert_eq!(restored.paragraphs.len(), 2);
    assert_eq!(restored.paragraphs[0].plain_text, "A🙂");
    assert_eq!(restored.paragraphs[1].plain_text, "çB");
    assert_eq!(restored.revision, snapshot.recovery_revision);
    drop(restarted);
    std::fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn replace_and_split_is_atomic_and_undoable() {
    let mut service = WriterDesktopService::new();
    let original = service.create_document();
    let paragraph_id = original.paragraphs[0].id.clone();
    let before = service
        .replace_paragraph_text(&original.id, &paragraph_id, "A🙂B")
        .expect("seed text");
    let result = service
        .replace_and_split_paragraph(&before.id, &paragraph_id, "A🙂çB", 3, None)
        .expect("one atomic edit and split");
    assert_eq!(result.revision, before.revision + 1);
    assert_eq!(result.paragraphs.len(), 2);
    assert_eq!(result.paragraphs[0].plain_text, "A🙂ç");
    assert_eq!(result.paragraphs[1].plain_text, "B");
    let undone = service.undo(&result.id).expect("one undo");
    assert_eq!(undone.paragraphs.len(), 1);
    assert_eq!(undone.plain_text, before.plain_text);
    let redone = service.redo(&result.id).expect("one redo");
    assert_eq!(redone.paragraphs.len(), 2);
    assert_eq!(redone.plain_text, result.plain_text);

    let invalid = service.replace_and_split_paragraph(&redone.id, &paragraph_id, "new", 4, None);
    assert!(invalid.is_err());
    let unchanged = service
        .undo(&redone.id)
        .expect("failed split did not add an undo entry");
    assert_eq!(unchanged.plain_text, before.plain_text);
}

#[test]
fn ordinary_typing_group_keeps_revisions_and_one_undo_per_word() {
    let mut service = WriterDesktopService::new();
    let original = service.create_document();
    let paragraph_id = original.paragraphs[0].id.clone();
    let first = service
        .replace_paragraph_text_with_typing_group(
            &original.id,
            &paragraph_id,
            "A",
            None,
            Some("group-a"),
        )
        .expect("first typing commit");
    let second = service
        .replace_paragraph_text_with_typing_group(
            &original.id,
            &paragraph_id,
            "A🙂 ",
            None,
            Some("group-a"),
        )
        .expect("second typing commit");
    assert_eq!(first.revision, original.revision + 1);
    assert_eq!(second.revision, first.revision + 1);
    let third = service
        .replace_paragraph_text_with_typing_group(
            &original.id,
            &paragraph_id,
            "A🙂 ç",
            None,
            Some("group-b"),
        )
        .expect("new word group");
    let previous = service.undo(&third.id).expect("undo second word");
    assert_eq!(previous.plain_text, "A🙂 ");
    let empty = service.undo(&third.id).expect("undo entire first group");
    assert_eq!(empty.plain_text, "");
    let redone = service.redo(&third.id).expect("redo first group");
    assert_eq!(redone.plain_text, "A🙂 ");
    let branch = service
        .replace_paragraph_text_with_typing_group(
            &third.id,
            &paragraph_id,
            "A🙂 x",
            None,
            Some("group-a"),
        )
        .expect("typing after redo must start a fresh group");
    assert!(service.redo(&branch.id).is_err());
    let restored = service.undo(&branch.id).expect("undo new typing only");
    assert_eq!(restored.plain_text, "A🙂 ");
}

#[test]
fn deletion_and_structural_edit_break_typing_history_groups() {
    let mut service = WriterDesktopService::new();
    let original = service.create_document();
    let paragraph_id = original.paragraphs[0].id.clone();
    let typed = service
        .replace_paragraph_text_with_typing_group(
            &original.id,
            &paragraph_id,
            "ab",
            None,
            Some("same-token"),
        )
        .expect("type");
    let deleted = service
        .replace_paragraph_text_with_typing_group(
            &typed.id,
            &paragraph_id,
            "a",
            None,
            Some("same-token"),
        )
        .expect("delete");
    let next = service
        .replace_paragraph_text_with_typing_group(
            &deleted.id,
            &paragraph_id,
            "ax",
            None,
            Some("same-token"),
        )
        .expect("insert after delete");
    let split = service
        .split_paragraph(&next.id, &paragraph_id, 1)
        .expect("split");
    let restored = service.undo(&split.id).expect("undo split");
    assert_eq!(restored.plain_text, "ax");
    let restored = service.undo(&split.id).expect("undo insert");
    assert_eq!(restored.plain_text, "a");
    let restored = service.undo(&split.id).expect("undo delete");
    assert_eq!(restored.plain_text, "ab");
    let restored = service.undo(&split.id).expect("undo initial typing");
    assert_eq!(restored.plain_text, "");
}

#[test]
fn cross_paragraph_replace_preserves_unicode_suffix_and_atomic_history() {
    let mut service = WriterDesktopService::new();
    let original = service.create_document();
    let paragraph_id = original.paragraphs[0].id.clone();
    let seeded = service
        .replace_range_with_paragraphs_checked(
            &original.id,
            &paragraph_id,
            0,
            0,
            vec![StyledTextRun {
                text: "A🙂\n\nçZ".to_owned(),
                style: CharacterStyle::default(),
            }],
            Some(original.revision),
        )
        .expect("three paragraphs");
    let last_id = seeded.paragraphs[2].id.clone();
    let rejected = service.replace_cross_paragraph_range_checked(
        &seeded.id,
        &paragraph_id,
        1,
        &last_id,
        1,
        vec![StyledTextRun {
            text: "invalid".to_owned(),
            style: CharacterStyle {
                font_size_half_points: 0,
                ..CharacterStyle::default()
            },
        }],
        seeded.revision,
    );
    assert!(rejected.is_err());
    // Query through the public no-op edit contract. Any unintended mutation
    // would change the revision or the complete document text.
    let unchanged = service
        .replace_paragraph_text(&seeded.id, &paragraph_id, &seeded.paragraphs[0].plain_text)
        .expect("unchanged document");
    assert_eq!(unchanged.plain_text, seeded.plain_text);
    assert_eq!(unchanged.revision, seeded.revision);
    let replaced = service
        .replace_cross_paragraph_range_checked(
            &seeded.id,
            &paragraph_id,
            1,
            &last_id,
            1,
            vec![StyledTextRun {
                text: "x\n🙂".to_owned(),
                style: CharacterStyle {
                    bold: true,
                    ..CharacterStyle::default()
                },
            }],
            seeded.revision,
        )
        .expect("atomic replace");
    assert_eq!(replaced.paragraphs.len(), 2);
    assert_eq!(replaced.paragraphs[0].plain_text, "Ax");
    assert_eq!(replaced.paragraphs[1].plain_text, "🙂Z");
    assert_eq!(replaced.revision, seeded.revision + 1);
    assert!(
        replaced.paragraphs[1]
            .runs
            .iter()
            .any(|run| run.text == "🙂" && run.style.bold)
    );
    assert!(
        replaced.paragraphs[1]
            .runs
            .iter()
            .any(|run| run.text == "Z" && !run.style.bold)
    );
    let restored = service.undo(&replaced.id).expect("one undo");
    assert_eq!(restored.plain_text, seeded.plain_text);
    let redone = service.redo(&restored.id).expect("one redo");
    assert_eq!(redone.plain_text, replaced.plain_text);
}

#[test]
fn cross_paragraph_delete_preserves_suffix_and_one_step_history() {
    let mut service = WriterDesktopService::new();
    let original = service.create_document();
    let paragraph_id = original.paragraphs[0].id.clone();
    let seeded = service
        .replace_range_with_paragraphs_checked(
            &original.id,
            &paragraph_id,
            0,
            0,
            vec![StyledTextRun {
                text: "A🙂\n\nçZ".to_owned(),
                style: CharacterStyle::default(),
            }],
            Some(original.revision),
        )
        .expect("three paragraphs");
    let last_id = seeded.paragraphs[2].id.clone();
    let deleted = service
        .delete_cross_paragraph_range_checked(
            &seeded.id,
            &paragraph_id,
            1,
            &last_id,
            1,
            seeded.revision,
        )
        .expect("one cross-paragraph delete");
    assert_eq!(deleted.plain_text, "AZ");
    assert_eq!(deleted.paragraphs.len(), 1);
    assert_eq!(deleted.revision, seeded.revision + 1);
    let restored = service.undo(&deleted.id).expect("one undo");
    assert_eq!(restored.plain_text, seeded.plain_text);
    assert_eq!(restored.paragraphs.len(), 3);
    let stale = service.delete_cross_paragraph_range_checked(
        &restored.id,
        &paragraph_id,
        1,
        &last_id,
        1,
        seeded.revision,
    );
    assert!(stale.is_err());
    let redone = service.redo(&restored.id).expect("redo remains available");
    assert_eq!(redone.plain_text, "AZ");
}

#[test]
fn multiline_paste_preserves_blank_paragraphs_styles_and_one_step_history() {
    let mut service = WriterDesktopService::new();
    let original = service.create_document();
    let paragraph_id = original.paragraphs[0].id.clone();
    let seeded = service
        .replace_paragraph_text(&original.id, &paragraph_id, "AXZ")
        .expect("seed");
    let pasted = service
        .replace_range_with_paragraphs_checked(
            &seeded.id,
            &paragraph_id,
            1,
            2,
            vec![StyledTextRun {
                text: "🙂\n\nç\n".to_owned(),
                style: CharacterStyle {
                    bold: true,
                    ..CharacterStyle::default()
                },
            }],
            Some(seeded.revision),
        )
        .expect("multiline paste");
    assert_eq!(pasted.revision, seeded.revision + 1);
    assert_eq!(pasted.paragraphs.len(), 4);
    assert_eq!(pasted.paragraphs[0].id, paragraph_id);
    assert_eq!(pasted.paragraphs[0].plain_text, "A🙂");
    assert_eq!(pasted.paragraphs[1].plain_text, "");
    assert_eq!(pasted.paragraphs[2].plain_text, "ç");
    assert_eq!(pasted.paragraphs[3].plain_text, "Z");
    assert!(
        pasted.paragraphs[2]
            .runs
            .iter()
            .any(|run| run.text == "ç" && run.style.bold)
    );
    assert!(
        pasted.paragraphs[3]
            .runs
            .iter()
            .any(|run| run.text == "Z" && !run.style.bold)
    );
    let undone = service.undo(&pasted.id).expect("one undo");
    assert_eq!(undone.plain_text, "AXZ");
    assert_eq!(undone.paragraphs.len(), 1);
    let redone = service.redo(&pasted.id).expect("one redo");
    assert_eq!(redone.plain_text, pasted.plain_text);
    assert_eq!(redone.paragraphs.len(), 4);
}

#[test]
fn multiline_paste_rejects_stale_revision_and_paragraph_limit() {
    let mut service = WriterDesktopService::new();
    let original = service.create_document();
    let paragraph_id = original.paragraphs[0].id.clone();
    let seeded = service
        .replace_paragraph_text(&original.id, &paragraph_id, "AB")
        .expect("seed");
    let stale = service.replace_range_with_paragraphs_checked(
        &seeded.id,
        &paragraph_id,
        1,
        1,
        vec![StyledTextRun {
            text: "x\ny".to_owned(),
            style: CharacterStyle::default(),
        }],
        Some(original.revision),
    );
    assert!(stale.is_err());
    let oversized = service.replace_range_with_paragraphs_checked(
        &seeded.id,
        &paragraph_id,
        1,
        1,
        vec![StyledTextRun {
            text: "\n".repeat(1024),
            style: CharacterStyle::default(),
        }],
        Some(seeded.revision),
    );
    assert!(oversized.is_err());
    let undone = service.undo(&seeded.id).expect("undo only seed");
    assert_eq!(undone.plain_text, "");
}

#[test]
fn unicode_offset_is_logical_not_utf8_byte_based() {
    let mut service = WriterDesktopService::new();
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();

    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "A\u{1F642}B")
        .expect("unicode replace should succeed");
    let document = service
        .split_paragraph(&document.id, &paragraph_id, 2)
        .expect("unicode split should succeed");

    assert_eq!(document.paragraphs[0].plain_text, "A\u{1F642}");
    assert_eq!(document.paragraphs[1].plain_text, "B");
}
#[test]
fn inline_style_and_minimal_text_diff_preserve_run_formatting() {
    let mut service = WriterDesktopService::new();
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();

    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "Alpha Beta")
        .expect("replace should succeed");
    let document = service
        .apply_character_style(
            &document.id,
            &paragraph_id,
            6,
            10,
            CharacterStylePatch {
                bold: Some(true),
                italic: None,
                underline: None,
                ..CharacterStylePatch::default()
            },
        )
        .expect("style should succeed");
    assert_eq!(document.paragraphs[0].runs.len(), 2);
    assert!(document.paragraphs[0].runs[1].style.bold);

    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "Alpha Beta!")
        .expect("minimal diff should succeed");
    assert_eq!(document.plain_text, "Alpha Beta!");
    assert!(document.paragraphs[0].runs.iter().any(|run| run.style.bold));
}

#[test]
fn unicode_minimal_diff_uses_scalar_offsets() {
    let mut service = WriterDesktopService::new();
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();

    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "A\u{1F642}B")
        .expect("initial unicode replace should succeed");
    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "A\u{1F642}XB")
        .expect("unicode diff should succeed");

    assert_eq!(document.plain_text, "A\u{1F642}XB");
}

#[test]
fn typing_style_is_applied_only_to_inserted_diff() {
    let mut service = WriterDesktopService::new();
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();
    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "AB")
        .expect("initial text should succeed");

    let typing_style = CharacterStyle {
        bold: true,
        font_family: "Georgia".to_owned(),
        font_size_half_points: 28,
        ..CharacterStyle::default()
    };
    let document = service
        .replace_paragraph_text_with_style(
            &document.id,
            &paragraph_id,
            "AXB",
            Some(typing_style.clone()),
        )
        .expect("styled diff should succeed");

    assert_eq!(document.paragraphs[0].plain_text, "AXB");
    assert_eq!(document.paragraphs[0].runs.len(), 3);
    assert_eq!(document.paragraphs[0].runs[1].text, "X");
    assert_eq!(document.paragraphs[0].runs[1].style, typing_style);
}

#[test]
fn font_patch_and_paragraph_alignment_are_exposed_in_read_model() {
    let mut service = WriterDesktopService::new();
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();
    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "Office")
        .expect("text should succeed");
    let document = service
        .apply_character_style(
            &document.id,
            &paragraph_id,
            0,
            6,
            CharacterStylePatch {
                font_family: Some("Georgia".to_owned()),
                font_size_half_points: Some(36),
                ..CharacterStylePatch::default()
            },
        )
        .expect("font patch should succeed");
    let document = service
        .apply_paragraph_alignment(&document.id, &paragraph_id, TextAlignment::Right)
        .expect("alignment should succeed");

    assert_eq!(document.paragraphs[0].runs[0].style.font_family, "Georgia");
    assert_eq!(
        document.paragraphs[0].runs[0].style.font_size_half_points,
        36
    );
    assert_eq!(document.paragraphs[0].style.alignment, TextAlignment::Right);
}

fn temp_file_stem(name: &str) -> std::path::PathBuf {
    let token = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system time")
        .as_nanos();
    std::env::temp_dir().join(format!(
        "turkuaz-office-{name}-{}-{token}",
        std::process::id()
    ))
}

#[test]
fn local_tko_save_open_round_trip_preserves_document() {
    let mut service = WriterDesktopService::new();
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();
    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "Local TKO")
        .expect("replace should succeed");

    let stem = temp_file_stem("round-trip");
    let path_text = stem.to_string_lossy().into_owned();
    let (_, saved_path) = service
        .save_document(&document.id, &path_text)
        .expect("save should succeed");
    assert!(saved_path.ends_with(".tko"));

    let mut reopened_service = WriterDesktopService::new();
    let reopened = reopened_service
        .open_document(&saved_path)
        .expect("open should succeed");
    assert_eq!(reopened.plain_text, "Local TKO");
    assert_eq!(reopened.revision, document.revision);

    let _ = std::fs::remove_file(saved_path);
}

#[test]
fn local_open_rejects_non_tko_extension() {
    let mut service = WriterDesktopService::new();
    let path = temp_file_stem("invalid-extension").with_extension("txt");
    std::fs::write(&path, b"not a tko").expect("fixture write");
    let error = service
        .open_document(path.to_string_lossy().as_ref())
        .expect_err("non-TKO extension should fail");
    assert_eq!(error.code, ERROR_FILE_EXTENSION_INVALID);
    let _ = std::fs::remove_file(path);
}

#[test]
fn recovery_snapshot_can_be_listed_restored_and_discarded() {
    let recovery_root = temp_file_stem("recovery-round-trip");
    std::fs::create_dir_all(&recovery_root).expect("recovery root");
    let mut service = WriterDesktopService::with_recovery_root(recovery_root.clone());
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();
    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "Recover me")
        .expect("edit should succeed");
    let snapshot = service
        .create_recovery_snapshot(&document.id, None, 0)
        .expect("snapshot should succeed");

    let listed = service
        .list_recovery_snapshots()
        .expect("list should succeed");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].snapshot_id, snapshot.snapshot_id);

    let mut restored_service = WriterDesktopService::with_recovery_root(recovery_root.clone());
    let (restored, restored_snapshot) = restored_service
        .restore_recovery_snapshot(&snapshot.snapshot_id)
        .expect("restore should succeed");
    assert_eq!(restored.plain_text, "Recover me");
    assert_eq!(restored_snapshot.recovery_revision, document.revision);

    restored_service
        .discard_recovery_snapshot(&snapshot.snapshot_id)
        .expect("discard should succeed");
    assert!(
        restored_service
            .list_recovery_snapshots()
            .expect("list after discard")
            .is_empty()
    );
    let _ = std::fs::remove_dir_all(recovery_root);
}

#[test]
fn recovery_snapshots_from_distinct_sessions_do_not_share_identity() {
    let recovery_root = temp_file_stem("recovery-distinct-sessions");
    let mut first = WriterDesktopService::with_recovery_root(recovery_root.clone());
    let mut second = WriterDesktopService::with_recovery_root(recovery_root.clone());
    let first_document = first.create_document();
    let second_document = second.create_document();
    let first_document = first
        .replace_paragraph_text(
            &first_document.id,
            &first_document.paragraphs[0].id,
            "First",
        )
        .expect("first edit");
    let second_document = second
        .replace_paragraph_text(
            &second_document.id,
            &second_document.paragraphs[0].id,
            "Second",
        )
        .expect("second edit");
    assert_eq!(first_document.revision, second_document.revision);
    let a = first
        .create_recovery_snapshot(&first_document.id, None, 0)
        .expect("first snapshot");
    let b = second
        .create_recovery_snapshot(&second_document.id, None, 0)
        .expect("second snapshot");
    assert_ne!(a.snapshot_id, b.snapshot_id);
    let mut restarted = WriterDesktopService::with_recovery_root(recovery_root.clone());
    assert_eq!(restarted.list_recovery_snapshots().expect("list").len(), 2);
    let (restored_a, _) = restarted
        .restore_recovery_snapshot(&a.snapshot_id)
        .expect("first restore");
    let (restored_b, _) = restarted
        .restore_recovery_snapshot(&b.snapshot_id)
        .expect("second restore");
    assert_eq!(restored_a.plain_text, "First");
    assert_eq!(restored_b.plain_text, "Second");
    let _ = std::fs::remove_dir_all(recovery_root);
}

#[test]
fn recovery_compare_uses_saved_source_when_available() {
    let recovery_root = temp_file_stem("recovery-compare");
    std::fs::create_dir_all(&recovery_root).expect("recovery root");
    let mut service = WriterDesktopService::with_recovery_root(recovery_root.clone());
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();
    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "Disk copy")
        .expect("disk text");
    let save_stem = temp_file_stem("recovery-source");
    let (_, saved_path) = service
        .save_document(&document.id, save_stem.to_string_lossy().as_ref())
        .expect("source save");
    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "Disk copy plus recovery")
        .expect("recovery text");
    let snapshot = service
        .create_recovery_snapshot(&document.id, Some(&saved_path), 1)
        .expect("snapshot");
    let comparison = service
        .compare_recovery_snapshot(&snapshot.snapshot_id)
        .expect("compare");

    assert_eq!(comparison.source_plain_text.as_deref(), Some("Disk copy"));
    assert_eq!(comparison.recovery_plain_text, "Disk copy plus recovery");
    assert_eq!(comparison.source_revision, Some(1));

    let _ = std::fs::remove_file(saved_path);
    let _ = std::fs::remove_dir_all(recovery_root);
}

#[test]
fn explicit_save_clears_recovery_snapshots_for_document() {
    let recovery_root = temp_file_stem("recovery-clear-on-save");
    std::fs::create_dir_all(&recovery_root).expect("recovery root");
    let mut service = WriterDesktopService::with_recovery_root(recovery_root.clone());
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();
    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "Dirty")
        .expect("edit");
    service
        .create_recovery_snapshot(&document.id, None, 0)
        .expect("snapshot");
    assert_eq!(service.list_recovery_snapshots().expect("list").len(), 1);

    let save_stem = temp_file_stem("recovery-save-clear");
    let (_, saved_path) = service
        .save_document(&document.id, save_stem.to_string_lossy().as_ref())
        .expect("save");
    assert!(
        service
            .list_recovery_snapshots()
            .expect("list after save")
            .is_empty()
    );

    let _ = std::fs::remove_file(saved_path);
    let _ = std::fs::remove_dir_all(recovery_root);
}

#[test]
fn recovery_retention_keeps_latest_five_snapshots() {
    let recovery_root = temp_file_stem("recovery-retention");
    std::fs::create_dir_all(&recovery_root).expect("recovery root");
    let mut service = WriterDesktopService::with_recovery_root(recovery_root.clone());
    let document = service.create_document();
    let document_id = document.id.clone();
    let paragraph_id = document.paragraphs[0].id.clone();

    for index in 0..6 {
        let document = service
            .replace_paragraph_text(&document_id, &paragraph_id, &format!("Revision {index}"))
            .expect("edit");
        service
            .create_recovery_snapshot(&document.id, None, 0)
            .expect("snapshot");
    }

    assert_eq!(service.list_recovery_snapshots().expect("list").len(), 5);
    let _ = std::fs::remove_dir_all(recovery_root);
}

#[test]
fn recovery_scan_ignores_misnamed_metadata_and_falls_back_from_corrupt_latest() {
    use turkuaz_office_desktop_lib::config::constants::{
        RECOVERY_METADATA_EXTENSION, RECOVERY_SNAPSHOT_EXTENSION, RECOVERY_SNAPSHOT_PREFIX,
    };
    let root = temp_file_stem("recovery-corrupt-latest");
    let mut service = WriterDesktopService::with_recovery_root(root.clone());
    let initial = service.create_document();
    let paragraph_id = initial.paragraphs[0].id.clone();
    let first = service
        .replace_paragraph_text(&initial.id, &paragraph_id, "Safe")
        .expect("first edit");
    let old = service
        .create_recovery_snapshot(&first.id, None, 0)
        .expect("old snapshot");
    let second = service
        .replace_paragraph_text(&first.id, &paragraph_id, "Latest")
        .expect("second edit");
    let latest = service
        .create_recovery_snapshot(&second.id, None, 0)
        .expect("latest snapshot");
    let path = |id: &str, extension: &str| {
        root.join(format!("{RECOVERY_SNAPSHOT_PREFIX}{id}.{extension}"))
    };
    std::fs::copy(
        path(&old.snapshot_id, RECOVERY_METADATA_EXTENSION),
        path("999-999-999", RECOVERY_METADATA_EXTENSION),
    )
    .expect("misnamed metadata");
    assert_eq!(service.list_recovery_snapshots().expect("list").len(), 2);
    std::fs::write(
        path(&latest.snapshot_id, RECOVERY_SNAPSHOT_EXTENSION),
        b"incomplete package",
    )
    .expect("simulate interrupted or corrupt snapshot");
    let mut restarted = WriterDesktopService::with_recovery_root(root.clone());
    let listed = restarted
        .list_recovery_snapshots()
        .expect("valid candidates");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].snapshot_id, old.snapshot_id);
    assert!(
        restarted
            .restore_recovery_snapshot(&latest.snapshot_id)
            .is_err()
    );
    let (restored, _) = restarted
        .restore_recovery_snapshot(&old.snapshot_id)
        .expect("restore previous checkpoint");
    assert_eq!(restored.plain_text, "Safe");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn recovery_digest_rejects_valid_but_changed_package_and_missing_hash() {
    use turkuaz_office_desktop_lib::config::constants::{
        RECOVERY_METADATA_EXTENSION, RECOVERY_SNAPSHOT_EXTENSION, RECOVERY_SNAPSHOT_PREFIX,
    };
    use turkuaz_office_desktop_lib::tools::recovery_metadata_tool::RecoveryMetadataTool;
    use turkuaz_office_writer::TkoPackageService;

    let root = temp_file_stem("recovery-package-digest");
    let mut service = WriterDesktopService::with_recovery_root(root.clone());
    let initial = service.create_document();
    let edited = service
        .replace_paragraph_text(&initial.id, &initial.paragraphs[0].id, "Text")
        .expect("edit");
    let snapshot = service
        .create_recovery_snapshot(&edited.id, None, 0)
        .expect("snapshot");
    let path = |id: &str, extension: &str| {
        root.join(format!("{RECOVERY_SNAPSHOT_PREFIX}{id}.{extension}"))
    };
    let package_path = path(&snapshot.snapshot_id, RECOVERY_SNAPSHOT_EXTENSION);
    let metadata_path = path(&snapshot.snapshot_id, RECOVERY_METADATA_EXTENSION);
    let original = std::fs::read(&package_path).expect("package");
    let metadata_bytes = std::fs::read(&metadata_path).expect("metadata");
    let mut metadata = RecoveryMetadataTool::deserialize(&metadata_bytes).expect("decode");
    assert_eq!(
        metadata.package_sha256.as_deref(),
        Some(RecoveryMetadataTool::package_sha256(&original).as_str())
    );
    let mut changed = TkoPackageService::deserialize(&original).expect("valid package");
    changed.title = "Changed".to_owned();
    let bytes = TkoPackageService::serialize(&changed, "test").expect("changed valid package");
    std::fs::write(&package_path, bytes).expect("replace package");
    assert!(service.list_recovery_snapshots().expect("list").is_empty());
    assert!(
        service
            .restore_recovery_snapshot(&snapshot.snapshot_id)
            .is_err()
    );

    std::fs::write(&package_path, &original).expect("restore original package");
    metadata.package_sha256 = None;
    std::fs::write(
        &metadata_path,
        RecoveryMetadataTool::serialize(&metadata).expect("encode"),
    )
    .expect("remove hash");
    assert!(service.list_recovery_snapshots().expect("list").is_empty());
    assert!(
        service
            .restore_recovery_snapshot(&snapshot.snapshot_id)
            .is_err()
    );

    // The actual previous ID format (without the hash-version suffix)
    // remains readable; a hash is not retroactively required.
    let legacy_id = snapshot
        .snapshot_id
        .rsplit_once('-')
        .expect("version suffix")
        .0;
    metadata.snapshot_id = legacy_id.to_owned();
    std::fs::write(path(legacy_id, RECOVERY_SNAPSHOT_EXTENSION), original).expect("legacy package");
    std::fs::write(
        path(legacy_id, RECOVERY_METADATA_EXTENSION),
        RecoveryMetadataTool::serialize(&metadata).expect("legacy metadata"),
    )
    .expect("legacy sidecar");
    let (restored, _) = service
        .restore_recovery_snapshot(legacy_id)
        .expect("legacy restore");
    assert_eq!(restored.plain_text, "Text");
    assert_eq!(service.list_recovery_snapshots().expect("list").len(), 1);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn recovery_snapshot_rejects_invalid_persisted_revision() {
    use turkuaz_office_desktop_lib::config::constants::{
        RECOVERY_METADATA_EXTENSION, RECOVERY_SNAPSHOT_PREFIX,
    };
    use turkuaz_office_desktop_lib::tools::recovery_metadata_tool::RecoveryMetadataTool;

    let root = temp_file_stem("recovery-invalid-baseline");
    let mut service = WriterDesktopService::with_recovery_root(root.clone());
    let initial = service.create_document();
    let edited = service
        .replace_paragraph_text(&initial.id, &initial.paragraphs[0].id, "Text")
        .expect("edit");
    let snapshot = service
        .create_recovery_snapshot(&edited.id, None, 0)
        .expect("snapshot");
    let path = root.join(format!(
        "{RECOVERY_SNAPSHOT_PREFIX}{}.{RECOVERY_METADATA_EXTENSION}",
        snapshot.snapshot_id
    ));
    let bytes = std::fs::read(&path).expect("metadata");
    let mut metadata = RecoveryMetadataTool::deserialize(&bytes).expect("decode");
    metadata.persisted_revision = metadata.recovery_revision + 1;
    std::fs::write(
        path,
        RecoveryMetadataTool::serialize(&metadata).expect("encode"),
    )
    .expect("invalid baseline");
    assert!(service.list_recovery_snapshots().expect("list").is_empty());
    assert_eq!(
        service
            .restore_recovery_snapshot(&snapshot.snapshot_id)
            .expect_err("invalid persisted revision")
            .code,
        ERROR_RECOVERY_INVALID
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn recovery_snapshot_id_rejects_path_traversal() {
    let recovery_root = temp_file_stem("recovery-traversal");
    std::fs::create_dir_all(&recovery_root).expect("recovery root");
    let service = WriterDesktopService::with_recovery_root(recovery_root.clone());
    let error = service
        .discard_recovery_snapshot("../outside")
        .expect_err("traversal snapshot id must fail");
    assert_eq!(error.code, ERROR_RECOVERY_INVALID);
    let _ = std::fs::remove_dir_all(recovery_root);
}

#[test]
fn second_process_style_session_opens_locked_document_read_only() {
    use turkuaz_office_desktop_lib::config::constants::ERROR_FILE_LOCKED;

    let save_stem = temp_file_stem("lock-read-only");
    let saved_path;
    {
        let mut owner = WriterDesktopService::new();
        let document = owner.create_document();
        let paragraph_id = document.paragraphs[0].id.clone();
        let document = owner
            .replace_paragraph_text(&document.id, &paragraph_id, "Owner")
            .expect("owner edit");
        let (_, path) = owner
            .save_document(&document.id, save_stem.to_string_lossy().as_ref())
            .expect("owner save");
        saved_path = path;

        let mut reader = WriterDesktopService::new();
        let opened = reader.open_document(&saved_path).expect("read-only open");
        let status = reader.file_session_status(&opened.id).expect("status");
        assert!(status.read_only);
        assert!(!status.lock_owned);

        let error = reader
            .replace_paragraph_text(&opened.id, &opened.paragraphs[0].id, "Blocked")
            .expect_err("read-only mutation must fail");
        assert_eq!(error.code, ERROR_FILE_LOCKED);
    }
    let _ = std::fs::remove_file(saved_path);
}

#[test]
fn external_change_blocks_same_path_save_until_explicit_acknowledge() {
    use turkuaz_office_desktop_lib::config::constants::ERROR_EXTERNAL_CHANGE_CONFLICT;
    use turkuaz_office_desktop_lib::services::writer_file_session_service::WriterExternalChangeState;

    let save_stem = temp_file_stem("external-change-conflict");
    let mut service = WriterDesktopService::new();
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();
    let document = service
        .replace_paragraph_text(&document.id, &paragraph_id, "Local")
        .expect("edit");
    let (_, saved_path) = service
        .save_document(&document.id, save_stem.to_string_lossy().as_ref())
        .expect("initial save");

    let mut bytes = std::fs::read(&saved_path).expect("read fixture");
    bytes.extend_from_slice(b"external-change");
    std::fs::write(&saved_path, bytes).expect("external write");

    let status = service
        .file_session_status(&document.id)
        .expect("modified status");
    assert_eq!(status.external_state, WriterExternalChangeState::Modified);
    let error = service
        .save_document(&document.id, &saved_path)
        .expect_err("silent overwrite must fail");
    assert_eq!(error.code, ERROR_EXTERNAL_CHANGE_CONFLICT);

    service
        .acknowledge_external_change(&document.id)
        .expect("explicit keep-local acknowledgement");
    service
        .save_document(&document.id, &saved_path)
        .expect("save after acknowledgement");
    let status = service
        .file_session_status(&document.id)
        .expect("clean status");
    assert_eq!(status.external_state, WriterExternalChangeState::Unchanged);

    drop(service);
    let _ = std::fs::remove_file(saved_path);
}

#[test]
fn image_asset_insert_and_fetch_are_exposed_by_desktop_service() {
    let mut service = WriterDesktopService::new();
    let document = service.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();
    let png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    let document = service
        .insert_image_data(
            &document.id,
            &paragraph_id,
            "image/png",
            png.clone(),
            "Clipboard image",
            None,
            None,
        )
        .expect("image insert");
    assert_eq!(document.images.len(), 1);

    let asset = service
        .get_asset(&document.id, &document.images[0].asset_id)
        .expect("asset fetch");
    assert_eq!(asset.media_type, "image/png");
    assert_eq!(asset.bytes, png);
}

#[test]
fn image_asset_survives_save_reopen_and_lazy_fetch() {
    let save_stem = temp_file_stem("image-asset-reopen");
    let mut source = WriterDesktopService::new();
    let document = source.create_document();
    let paragraph_id = document.paragraphs[0].id.clone();
    let png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    let document = source
        .insert_image_data(
            &document.id,
            &paragraph_id,
            "image/png",
            png.clone(),
            "Reopen image",
            None,
            None,
        )
        .expect("image insert");
    let (_, saved_path) = source
        .save_document(&document.id, save_stem.to_string_lossy().as_ref())
        .expect("image document save");

    drop(source);

    let mut reopened_service = WriterDesktopService::new();
    let reopened = reopened_service
        .open_document(&saved_path)
        .expect("image document reopen");
    assert_eq!(reopened.images.len(), 1);
    assert_eq!(reopened.images[0].alt_text, "Reopen image");

    let asset = reopened_service
        .get_asset(&reopened.id, &reopened.images[0].asset_id)
        .expect("lazy asset fetch");
    assert_eq!(asset.media_type, "image/png");
    assert_eq!(asset.bytes, png);

    drop(reopened_service);
    let _ = std::fs::remove_file(saved_path);
}

#[test]
fn writer_replace_one_preserves_surrounding_runs_and_one_step_undo_redo() {
    let mut service = WriterDesktopService::new();
    let original = service.create_document();
    let paragraph_id = original.paragraphs[0].id.clone();

    let initial = service
        .replace_paragraph_text(&original.id, &paragraph_id, "💠alpha beta")
        .expect("seed text should succeed");
    let styled = service
        .apply_character_style(
            &initial.id,
            &paragraph_id,
            7,
            11,
            CharacterStylePatch {
                bold: Some(true),
                ..CharacterStylePatch::default()
            },
        )
        .expect("seed formatting should succeed");

    let replacement = service
        .replace_range_with_styled_runs(
            &styled.id,
            &paragraph_id,
            7,
            11,
            vec![StyledTextRun {
                text: "BETA".to_string(),
                style: CharacterStyle {
                    bold: true,
                    ..CharacterStyle::default()
                },
            }],
        )
        .expect("single range Replace should succeed");

    assert_eq!(replacement.plain_text, "💠alpha BETA");
    assert_eq!(replacement.revision, styled.revision + 1);
    assert!(
        replacement.paragraphs[0]
            .runs
            .iter()
            .any(|run| run.text == "BETA" && run.style.bold)
    );
    assert!(
        replacement.paragraphs[0]
            .runs
            .iter()
            .any(|run| run.text.contains("alpha") && !run.style.bold)
    );

    let undone = service
        .undo(&replacement.id)
        .expect("one undo should revert Replace");
    assert_eq!(undone.plain_text, "💠alpha beta");
    assert!(
        undone.paragraphs[0]
            .runs
            .iter()
            .any(|run| run.text == "beta" && run.style.bold)
    );

    let redone = service
        .redo(&replacement.id)
        .expect("one redo should replay Replace");
    assert_eq!(redone.plain_text, "💠alpha BETA");
}

#[test]
fn writer_replace_rejects_stale_revision_before_history_is_mutated() {
    let mut service = WriterDesktopService::new();
    let created = service.create_document();
    let paragraph_id = created.paragraphs[0].id.clone();
    let seeded = service
        .replace_paragraph_text(&created.id, &paragraph_id, "alpha")
        .expect("seed document");
    let changed = service
        .replace_paragraph_text(&created.id, &paragraph_id, "alpha beta")
        .expect("second editor mutation");

    let stale = service
        .replace_range_with_styled_runs_checked(
            &changed.id,
            &paragraph_id,
            6,
            10,
            vec![StyledTextRun {
                text: "BETA".to_string(),
                style: CharacterStyle::default(),
            }],
            Some(seeded.revision),
        )
        .expect_err("old revisions must never write");
    assert_eq!(stale.code, ERROR_DOCUMENT_REVISION_CONFLICT);

    let undone = service
        .undo(&changed.id)
        .expect("stale check added no undo");
    assert_eq!(undone.plain_text, "alpha");
    let redone = service.redo(&changed.id).expect("redo only original edit");
    assert_eq!(redone.plain_text, "alpha beta");

    let accepted = service
        .replace_range_with_styled_runs_checked(
            &redone.id,
            &paragraph_id,
            6,
            10,
            vec![StyledTextRun {
                text: "BETA".to_string(),
                style: CharacterStyle::default(),
            }],
            Some(redone.revision),
        )
        .expect("current expected revision must write");
    assert_eq!(accepted.plain_text, "alpha BETA");
    assert_eq!(accepted.revision, redone.revision + 1);
}

#[test]
fn writer_replace_all_commits_multi_match_unicode_batch_with_one_undo() {
    let mut service = WriterDesktopService::new();
    let created = service.create_document();
    let paragraph_id = created.paragraphs[0].id.clone();
    let before = service
        .replace_paragraph_text(&created.id, &paragraph_id, "💠alpha beta alpha!")
        .expect("seed document");

    let updated = service
        .replace_all_ranges_checked(
            &before.id,
            before.revision,
            vec![
                WriterReplaceBatchEntry {
                    paragraph_id: paragraph_id.clone(),
                    start_offset: 12,
                    end_offset: 17,
                    runs: vec![StyledTextRun {
                        text: "B".to_string(),
                        style: CharacterStyle::default(),
                    }],
                },
                WriterReplaceBatchEntry {
                    paragraph_id,
                    start_offset: 1,
                    end_offset: 6,
                    runs: vec![StyledTextRun {
                        text: "A".to_string(),
                        style: CharacterStyle::default(),
                    }],
                },
            ],
        )
        .expect("one atomic document batch");
    assert_eq!(updated.plain_text, "💠A beta B!");
    assert_eq!(updated.revision, before.revision + 1);

    let undone = service
        .undo(&updated.id)
        .expect("one undo reverts all matches");
    assert_eq!(undone.plain_text, "💠alpha beta alpha!");
    let redone = service
        .redo(&updated.id)
        .expect("one redo restores all matches");
    assert_eq!(redone.plain_text, "💠A beta B!");
}

#[test]
fn writer_replace_all_rejects_stale_overlapping_and_failed_mid_batch_atomically() {
    let mut service = WriterDesktopService::new();
    let created = service.create_document();
    let paragraph_id = created.paragraphs[0].id.clone();
    let before = service
        .replace_paragraph_text(&created.id, &paragraph_id, "alpha beta alpha")
        .expect("seed document");
    let good = || WriterReplaceBatchEntry {
        paragraph_id: paragraph_id.clone(),
        start_offset: 11,
        end_offset: 16,
        runs: vec![StyledTextRun {
            text: "B".to_string(),
            style: CharacterStyle::default(),
        }],
    };
    let stale = service
        .replace_all_ranges_checked(&before.id, before.revision - 1, vec![good()])
        .expect_err("old revision must fail");
    assert_eq!(stale.code, ERROR_DOCUMENT_REVISION_CONFLICT);
    let overlapping = service
        .replace_all_ranges_checked(
            &before.id,
            before.revision,
            vec![
                good(),
                WriterReplaceBatchEntry {
                    paragraph_id: paragraph_id.clone(),
                    start_offset: 10,
                    end_offset: 14,
                    runs: vec![],
                },
            ],
        )
        .expect_err("overlapping spans must fail before mutation");
    assert_eq!(overlapping.code, ERROR_INVALID_REPLACE_BATCH);

    let invalid_newline = service
        .replace_all_ranges_checked(
            &before.id,
            before.revision,
            vec![WriterReplaceBatchEntry {
                paragraph_id: paragraph_id.clone(),
                start_offset: 11,
                end_offset: 16,
                runs: vec![StyledTextRun {
                    text: "row\nnext".to_string(),
                    style: CharacterStyle::default(),
                }],
            }],
        )
        .expect_err("paragraph-breaking replacement must be rejected");
    assert_eq!(invalid_newline.code, ERROR_INVALID_REPLACE_BATCH);

    let invalid_style = CharacterStyle {
        font_size_half_points: 0,
        ..CharacterStyle::default()
    };
    service
        .replace_all_ranges_checked(
            &before.id,
            before.revision,
            vec![
                good(),
                WriterReplaceBatchEntry {
                    paragraph_id,
                    start_offset: 0,
                    end_offset: 5,
                    runs: vec![StyledTextRun {
                        text: "A".to_string(),
                        style: invalid_style,
                    }],
                },
            ],
        )
        .expect_err("failed second command must roll back first");
    // Failed batches never add undo entries; the next undo must revert
    // the prior successful seed rather than a partial replacement.
    let undone = service
        .undo(&before.id)
        .expect("undo skips rejected batches");
    assert_eq!(undone.plain_text, "");
    let redone = service
        .redo(&before.id)
        .expect("original seed is the only redo");
    assert_eq!(redone.plain_text, "alpha beta alpha");
}

#[test]
fn application_exit_releases_writer_lock_before_service_drop() {
    use std::path::Path;
    use turkuaz_office_desktop_lib::tools::file_lock_tool::FileLockTool;

    let save_stem = temp_file_stem("writer-exit-lock");
    let mut service = WriterDesktopService::new();
    let document = service.create_document();
    let (_, saved_path) = service
        .save_document(&document.id, save_stem.to_string_lossy().as_ref())
        .expect("save");
    let path = Path::new(&saved_path);
    let bytes = std::fs::read(path).expect("saved bytes");
    service.release_application_lock().expect("release");
    service
        .release_application_lock()
        .expect("idempotent release");
    let status = service.file_session_status(&document.id).expect("status");
    assert!(status.read_only);
    assert!(!status.lock_owned);
    let mut other = FileLockTool::acquire(path).expect("another editor can open");
    // A later destructor from the closed editor must not release a new owner.
    drop(service);
    FileLockTool::verify_owner(&other).expect("new owner protected");
    assert_eq!(std::fs::read(path).expect("document"), bytes);
    FileLockTool::release(&mut other).expect("release");
    std::fs::remove_file(path).expect("cleanup");
}
