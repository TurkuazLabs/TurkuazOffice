<!--
📄 Dosya Yolu: REPO_ROOT/docs/02-architecture/autosave-recovery.md
📌 Amac: Autosave, crash recovery ve session restore davranislarini tanimlar
📌 Modul - FileType: Docs - Markdown
Version: 0.2.25
Aciklama: Kayip veri riskini azaltan recovery state machine ve retention sinirini tanimlar

Bagimli Oldugu Katman: Documentation
-->

# Autosave ve Recovery

## Ilke

Autosave kullanicinin explicit save islemiyle ayni sey degildir. Kullanici dosyasinin ustune sessizce yazmak yerine recovery snapshot uretilir.

## State

Belge icin en az su bilgiler takip edilir:

- document_id
- source_location
- persisted_revision
- working_revision
- recovery_revision
- last_successful_save
- last_recovery_snapshot

## Crash recovery

Uygulama normal kapanmadiysa sonraki acilista recovery index taranir. Kullanici Recover, Compare veya Discard karari verebilir.

## Retention

Snapshot sayisi ve yas limiti config uzerinden yonetilir. Inline sabitlenmez.

## Privacy

Recovery data belge kadar hassas kabul edilir. Cloud sync acik degilse local recovery dosyasi cloud'a tasinmaz.

## Session restore

Session restore, acik tab listesi ve unsaved state referanslarini tutabilir; belge icerigini ikinci kez farkli bir formatta saklamaz.


## M1 implementation baseline

- Autosave interval: config uzerinden 5000 ms (eski 30000 ms). Dirty ve yeni revision yoksa disk yazimi yapilmaz.
- Tek in-flight recovery promise kullanilir; uzun suren snapshot sirasindaki interval tetikleri kuyrugu buyutmez. Sonraki tick yeni revision'i korur.
- Snapshot ID timestamp, process ID, revision ve process-local sequence icerir; eski numeric ID'ler okunmaya devam eder.
- Yeni snapshot paketinin SHA-256 degeri metadata icinde tutulur. Yeni numeric ID formatinda son component hash version 2'dir; digest eksik veya farkli ise paket reddedilir. Eski 3/4 component ID'ler digest olmadan okunabilir. RustCrypto sha2 0.10.9 kullanilir; ozel hash algoritmasi yazilmaz. Bu kontrol kimlik dogrulama veya dijital imza degildir.
- Yeni snapshot iki dosya yazildiktan sonra normal restore kontrati ile dogrulanir; retention bundan sonra calisir. Yanlis metadata dosya adi ve invalid persisted revision reddedilir. Bozuk son paket onceki valid checkpoint'in listelenmesini engellemez.
- Autosave explicit source `.tko` dosyasini overwrite etmez.
- Snapshot content normal TKO v1 serializer kullanir.
- Metadata ayri YAML sidecar olarak tutulur.
- Her document icin en fazla 5 snapshot saklanir.
- Snapshot maksimum yasi 604800 saniyedir.
- Startup scan bos document yaratmadan once calisir.
- Kullanici Recover, Compare veya Discard karari verir.
- Explicit Save ayni document recovery snapshotlarini temizler.
- Autosave aktif mounted editor'un gercek pending debounce'ini normal commit yoluyla kuyruga alir (typing group korunur); sonra canonical Rust snapshot alir.
- IME composition veya pending structural mutation zorla flush edilmez. Basarisiz draft commit recovery error olarak raporlanir; disk snapshot yalniz acknowledged revision'i kapsar.
- Interval oncesi crash ve tamamlanmamis IME icin kalici koruma henuz kanitlanmadi.
- Tam paket serializer ve retention taramasi maliyeti buyuk belgelerde olculmelidir. 5 saniye interval bir durability SLA degildir.
- Kalici operation journal bu asamada eklenmedi: revision chain, checksum, replay, compaction, explicit save ve crash consistency kontrati ayri kabul gerektirir.

## Operation journal - P0.25 foundation

- Version 1 bounded journal envelope: checkpoint SHA-256, document ID, base revision, sequential records with before/after revision and previous hash.
- Deterministic SHA-256 over length-prefixed fields; YAML is storage only, not hash canonicalization. Record payload is opaque UTF-8; validation does not execute commands.
- Local file read/write uses existing safe replace and explicit size limits. This foundation is not wired to live editor, startup recovery or source Save. Single writer ownership is required; no concurrent append or power-loss guarantee.
- Independent JournalHead receipt (revision + SHA-256) can detect valid-prefix rollback or tail removal; caller must retain it separately. Checked append rejects stale revision. Verified persist reads the file back before returning a receipt. I/O failure requires reload before retry.
- Generation publication writes revision-specific immutable data, verifies it, then publishes a separate bounded head receipt and verifies both. Exact data-only retry may complete publication; conflicting content is rejected. Caller supplies dedicated existing checkpoint directory. Publication and explicit retirement hold an OS exclusive file lock (released when the handle closes); the lock file is not removed.
- Load requires explicit generation revision and expected anchor. No silent fallback or latest-generation discovery; previous committed generation stays readable. Loss or rollback of both files requires an independent trusted reference.
- Explicit retirement requires two strictly newer valid descendants and an independent expected retained head; receipt is removed before data. No automatic scanning, compaction or orphan removal.
- Replay must use stable generated IDs or verified postimages; do not replay nondeterministic commands blindly. Checkpoint compaction, durable acknowledgement and crash-process testing remain open.

## Writer document postimage replay (P0.29)

- Bounded proof of integration: journal payload contains the hex-encoded existing TKO package of an acknowledged Writer revision; no second document serializer or nondeterministic command replay. Checkpoint hash, document ID, base revision, independent head and each postimage revision/schema are verified before returning a document.
- Append verifies the supplied before document against replayed state, requires exactly one revision increase and preserves the journal on rejection. A 65536-byte payload permits at most 32768 package bytes. Larger documents require a future delta/checkpoint policy, not truncation.
- Test real domain editing (Unicode insertion, split, undo), persist and reload generation, reject invalid payload/revision/base. No live mutation hook, startup UI, compaction or durable editor acknowledgement yet.

## Paragraph delta (P0.30)

- `append_revision` prefers one changed top-level paragraph's existing TKO DTO (paragraph-v1 payload) if exact reconstructed canonical document equals the new state. Title, page settings, assets, other blocks and IDs cannot be silently omitted. Structural/multiple changes fall back to full postimage. Payload and journal limits remain in effect; unsupported large changes return an error without mutation.
- Replay supports mixed legacy hex TKO and paragraph delta records; validates paragraph location/ID and existing TKO package constraints. Full package validation is still CPU/memory work; delta reduces journal payload size, not all serialization cost.
- No live editor integration or new durability claim. Large individual paragraphs and structural changes need further delta/checkpoint policy.

## Run text delta (P0.31)

- `run-text-v1` stores one same-ID same-style run's changed UTF-8 span, using nonoverlapping Unicode scalar prefix/suffix and explicit byte boundaries. Existing paragraph/full-package payloads remain supported. Exact reconstruction and TKO validation precede append; replay validates location, paragraph/run ID and UTF-8 range before replacement.
- The journal still validates full canonical state; only payload size is reduced. Structural changes and multiple changed runs use existing fallbacks. Live editor integration remains disabled.

## Paragraph splice (P0.32)

- `paragraph-splice-v1` replaces a contiguous top-level paragraph range within one section using existing TKO paragraph DTOs. Unchanged prefix/suffix blocks are omitted. Section ID, removed paragraph IDs and checked range are validated; images/tables cannot be removed through this payload. Exact canonical equality and existing TKO validation precede append. Other changes use full postimage fallback. Large changed ranges remain bounded by the journal payload limit.
- No live editor integration. Recovery does not regenerate IDs or preserve undo history itself; it restores the canonical resulting document.

## Live desktop bridge (P0.33, explicit opt-in)

- `with_recovery_journal` enables a single in-memory journal for native desktop mutations. Successful command/batch/undo/redo transitions record canonical before/after; failed commands leave the journal unchanged. Failed/unsupported journal append clears the bridge, never rejects an acknowledged edit. Next edit can seed a new checkpoint. Create/open/import/reload/restore/successful Save reset the bridge.
- Autosave verifies replay equals the canonical document before using it for the existing TKO snapshot; otherwise the canonical snapshot fallback remains. Default desktop behavior is unchanged. This is not per-edit durable publication or restart journal discovery. No new journal files are created by the bridge.

## Persistent live segment (P0.34, acceptance-only)

- `with_persistent_recovery_journal` explicitly selects a new directory under an existing caller-owned parent. Exclusive directory creation prevents reusing or overwriting an existing segment. The immutable TKO checkpoint is written and read back before the base generation is published. Each supported edit publishes a locked journal generation and receipt, then reopens and checks exact canonical equality before advancing the in-memory head.
- Reopen requires explicit segment path and independently retained expected head. A failed write/replay leaves the acknowledged edit and ordinary snapshot fallback intact. Previous generations remain available; no automatic retry into an existing directory, segment rotation, startup discovery, source-path binding or cleanup. Opt-in acceptance only; default desktop behavior is unchanged. Directory durability after power loss is not proven.

## Bounded segment discovery (P0.35, acceptance-only)

- Discover direct child segment directories only under an explicit dedicated parent. No recursion, automatic restore or deletion. Maximum 1024 directory entries, 16 candidate segments, 8 newest changed generations attempted per segment. Over-limit scans fail rather than silently omit entries.
- Canonical numeric generation filenames include data-only candidates; verified receipt, anchor, TKO replay and actual document state are required. Return newest valid changed revision with highest filename revision observed, so a newer incomplete/corrupt generation is distinguishable. Base-only segments return no candidate. Per-segment errors are retained.
- Directory/file symlinks are rejected by metadata checks; this is not protection against concurrent malicious filesystem replacement (TOCTOU). Discovery assumes a trusted dedicated recovery parent. It cannot detect deletion/rollback of both receipt and data. Explicit generation reopen revalidates the expected head; startup UI remains disabled.

## Session lifecycle (P0.36, acceptance-only)

- A separate OS session lock is held for the lifetime of a persistent live segment; discovery takes the same nonblocking lock before reading. Locked/unavailable segments are reported as errors rather than offered as recoverable. Legacy segments acquire a newly created lock file on discovery; this is not a read-only scan and older running binaries do not participate.
- Successful native Save marks the exact verified canonical journal head and anchor with a bounded saved.head.yml receipt. Suppress only when this marker matches the newest observed verified generation; a missing/corrupt marker or newer incomplete generation stays visible. Save failures do not publish a marker. Marker publication failure does not undo Save. No files are removed.
- This marker records successful Save, not proof the source file still exists. Explicit discard, rotation after Save, automatic startup discovery/UI, lock-loss process tests and crash/power-loss durability remain open. Persistent opt-in still supports one segment per configured root.

## Managed segment rotation (P0.37, acceptance-only)

- A separate managed opt-in takes an existing dedicated parent, allocates an exclusive new segment using process ID, timestamp and local sequence, and never reuses a segment. The next successful edit after Save, document switch or a failed journal append seeds a new checkpoint. The fixed-path acceptance mode remains unchanged.
- Count existing directories (including incomplete ones); reaching the 16-directory limit or 1024-entry scan limit refuses new segments without deleting data. Canonical editing and ordinary recovery snapshots remain available. This is a conservative single-process capacity check, not a cross-process quota. No automatic cleanup or source-file binding; startup UI and default activation remain open.

## Explicit journal selection bridge (P0.38, acceptance-only)

- Managed segment listing keeps per-segment errors and filters to canonical segment IDs. Selection accepts a segment ID, not an arbitrary path. Re-scan under the session lock and require the same discovered identity, head and highest observed revision. Changed or saved/locked candidates are rejected, not silently substituted.
- Prepare creates a normal verified TKO recovery snapshot with no source path and conservative baseline revision 0. Existing compare/restore APIs then apply; preparation does not load the live editor or delete the journal. Normal snapshot retention still applies; repeated preparation can create duplicates. The checkpoint is not evidence of a saved source file.
- Native acceptance boundary only: no new Tauri commands or UI yet. Default behavior unchanged. Explicit discard/mark-consumed policy and source binding remain open.

## Journal IPC boundary (P0.39)

- Register `writer_list_journal_segments` and `writer_prepare_journal_recovery` in the native command handler and typed frontend IPC tool. DTOs expose managed segment ID, candidate and per-segment error code, not a local filesystem path. Revisions use canonical decimal strings across IPC to avoid JavaScript u64 precision loss. Reject malformed revision, hash and unknown candidate fields; service still revalidates the exact selection under session lock.
- Default runtime constructor and startup UI remain unchanged. Commands list no segments unless managed mode was configured; prepare does not load the editor. Frontend picker integration, opt-in runtime configuration, consumption policy and crash acceptance remain open.

## Startup recovery picker (P0.40)

- Query both ordinary TKO snapshots and managed journal segments; show recoverable candidates and per-segment errors, including a newer incomplete revision. Explicit Prepare revalidates the selected journal through IPC and adds a normal recovery copy without opening it. Existing Recover/Compare/Discard apply to that copy, not the journal. Defer continues startup without deleting files; refresh rechecks the managed list. Default native journal mode remains disabled.

## Runtime journal preview (P0.41)

- The existing desktop constructor reads `TURKUAZ_OFFICE_RECOVERY_JOURNAL` once; only exact value `1` enables managed journal publication. The existing OS state root contains a separate `writer-journal-preview` directory, not the normal recovery snapshot directory. Relative roots and non-directory final paths are rejected. Normal startup without opt-in does not create this directory. Setup failure is exposed through journal list IPC; ordinary edit and snapshot fallback remain available.
- Restart with the same opt-in to discover preview journals. No automatic deletion, migration, default enablement or new user-facing CLI. The existing Writer startup picker remains the entry point. Native child-process termination test covers published Unicode edit/split recovery with no autosave; does not prove WebView2, unacknowledged edits, power loss, capacity lifecycle or performance. Journal content is local plaintext; use disposable test documents only. Existing state-root trust and filesystem race limitations apply.

## Managed capacity rollover (P0.42)

- When an existing managed journal returns LimitExceeded, retry the same acknowledged edit once in a fresh segment anchored to its pre-edit document. The previous segment remains locked until the attempt finishes and is never deleted. Single-path and in-memory acceptance modes do not rotate. Other errors, an oversized individual edit or a full managed parent retain the existing ordinary autosave fallback. No automatic pruning, cap increase, default activation or new entry point.

## Managed generation retention (P0.43)

- Only a live managed preview session tracks its two most recent successfully published and replay-verified edit revisions. After the next generation is published and replayed, attempt to retire the oldest tracked revision through the existing locked, verified descendant-chain contract. The checkpoint and initial generation, two newest edit generations, uncertain or unrelated files and all segment directories remain untouched by this policy. Fixed-path and in-memory acceptance modes are unchanged. Failed retirement does not roll back the edit and is not retried by this session; partially unpublished files may remain. No cross-session segment cleanup or guarantee of total storage quota; journal remains opt-in.

## Publication verification cost (P0.44)

- The native append still replays the previous chain, validates the transition and verifies the reconstructed new TKO document. After publication, read the checkpoint and require byte equality with the validated checkpoint; load the receipt and complete generation using the existing chain verification, then require exact journal equality with the in-memory candidate. This replaces the redundant second document replay, not the disk readback or hash-chain checks. Only advance the in-memory head after success. Startup discovery, explicit recovery, Save verification and retirement rules remain unchanged. No schema or quota changes. Historical replay work remains proportional to chain length; no measured UI latency claim.

## Recovery journal degradation status (P0.45)

- Successful ordinary snapshot creation exposes an additive journalDegraded flag when preview startup failed or managed journal replay cannot verify the exact current document. The Writer statusbar shows a distinct localized warning for the last successful snapshot; ordinary snapshot errors remain separate. The flag clears on a later successful non-degraded snapshot or explicit document lifecycle reset. No new IPC command or polling loop; detection occurs during existing autosave, not synchronously at every keystroke. Snapshot metadata on disk and startup selection contracts are unchanged. Disabled preview is not a failure; this does not diagnose cleanup failures or prove disk durability.
