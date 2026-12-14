<!--
Dosya Yolu: REPO_ROOT/docs/07-quality/autosave-recovery-test-matrix.md
Amac: Writer autosave ve recovery regression senaryolarini tanimlar
Modul - FileType: Docs - Markdown
Version: 0.2.58
Aciklama: Snapshot, startup scan, restore, compare, discard, cleanup ve retention kalite bariyerlerini listeler
Bagimli Oldugu Katman: Test
-->

# Autosave Recovery Test Matrix

## Rust Service

- Dirty document TKO recovery snapshot uretebilir.
- Snapshot listesinde document ve revision metadata korunur.
- Snapshot yeni WriterDesktopService instance'i ile restore edilebilir.
- Compare source TKO mevcutsa disk ve recovery metnini ayri verir.
- Discard package ve YAML metadata sidecar dosyalarini temizler.
- Explicit Save ayni document_id recovery snapshotlarini temizler.
- Invalid snapshot id path traversal olarak kullanilamaz.
- Retention document basina snapshot sayisini ve yas limitini uygular.
- Yeni snapshot package + metadata restore dogrulamasi tamamlanmadan success donulmez ve eski valid checkpoint prune edilmez.
- Yanlis isimli metadata ve persisted_revision > recovery_revision list/restore icin reddedilir; corrupt latest package onceki valid checkpoint'i gizlemez.
- SHA-256: ayni document ID ve revision ile yeniden serialize edilmis farkli gecerli paket reddedilir; version 2 ID'de digest eksikligi reddedilir; eski ID formatinin digest olmadan restore'u korunur.
- Ayni process icindeki farkli belge session'larinin ayni revision snapshot'lari ayri ID ile listelenir ve restore edilir.

## Frontend

- Startup recovery adayi varsa bos document otomatik olusturulmaz.
- Recover recovered document'i dirty baseline ile acar.
- Compare read-only comparison yuzeyi acar.
- Discard son aday silinince yeni belge akisini baslatir.
- Autosave yalniz dirty document icin ve ayni revision tekrar yazilmayacak sekilde calisir.
- Autosave failure aktif belgeyi kapatmaz; recovery error status olarak kalir.
- Ilk native edit beklerken tetiklenen autosave, mutation queue sonrasi dirty/revision kontrolu yapar.
- Basarisiz ilk edit snapshot uretmez; ayni revision icin iki tick tek snapshot uretir.
- Yavas snapshot sirasinda 20 ek tick ayni promise'i paylasir; basari/hata sonrasi yeni revision sonraki tick'te yazilir.
- Belge degisirse onceki tick yeni belgeye uygulanmaz.
- Aktif mounted editor pending debounce'u varsa autosave once ayni typing group ile normal commit kuyruguna alir; duplicate tick timer'i tekrar commit etmez.
- Basarisiz draft commit recovery error olarak gorunur; varsa onceki dirty canonical revision snapshot'i korunur.
- IME composition, pending split ve history sirasinda zorla DOM commit edilmez; unmount kayit temizligi test edilir.
- Acik P0: IME tamamlanmamis metin, commit failure retry, interval oncesi process crash (default snapshot). Normal ve opt-in journal restart kabul kaniti icin P0.64 kaydina bakin.
- 5 saniye interval buyuk belge CPU/IO/IPC gecikmesi ve retention tarihcesi icin gercek benchmark gerektirir; operation journal ayri opt-in preview olup default runtime'da aktif degildir.
- Explicit New/Open discard karari sonrasi mevcut document recovery temizligi istenir.

## Runtime

- Windows LOCALAPPDATA recovery rootu.
- Linux XDG_STATE_HOME veya HOME fallback recovery rootu.
- Crash sonrasi gercek process restart ile startup recovery paneli.
- Recovery snapshot privacy ve filesystem permission smoke testi.

## Journal foundation (not runtime-enabled)

- Hash chain binds document ID, checkpoint digest, before/after revision, sequence and opaque payload.
- Reject changed payload, changed checkpoint, reordered/deleted middle record, invalid revision, wrong sequence, oversized payload/file and unknown format version.
- Independent expected head rejects a structurally valid truncated prefix, wrong revision or newer unexpected head. Checked append rejects stale revision without mutation.
- Verified persist returns receipt after read-back; reload compares the supplied independent receipt.
- Generation publication: missing receipt rejects data-only generation; exact retry completes; conflicting revision is rejected; rollback of data or corrupted receipt fails; previous generation remains readable.
- OS lock rejects concurrent generation publication/retirement; closing the handle allows retry. Retirement rejects wrong expected head and preserves two verified newer descendants.
- Live editing integration, automatic generation cleanup and process crash acceptance remain open.

## Writer postimage integration (not runtime-enabled)

- Actual Writer domain revisions round-trip from verified TKO checkpoint through journal, including split-generated IDs, Unicode and undo; exact canonical equality after generation reload.
- Reject wrong checkpoint digest, stale before state, skipped revision, invalid TKO payload and oversized package without partial result.

## Paragraph delta (not runtime-enabled)

- A 40000-character unchanged paragraph plus small Unicode edit exceeds full-postimage limit but fits bounded paragraph delta; replay equals canonical after state. Unsupported oversized title-only change is rejected without mutation. Mixed paragraph delta and full postimage split/undo replay retained.

## Run text delta (not runtime-enabled)

- 70000-character run with emoji prefix and Turkish suffix: small Unicode replacement and reverse replacement replay exactly, payload below 2048 bytes; reject invalid UTF-8 boundary or wrong run identity. Existing mixed format replay remains covered.

## Paragraph splice (not runtime-enabled)

- Large unchanged paragraph plus real split/merge of short paragraph: journal stores only changed range, exact replay preserves generated IDs; incorrect removed ID rejected. Existing run text, paragraph and full package replay remain supported.

## Live desktop bridge (explicit opt-in)

- Native typing, invalid split, valid split, undo and existing snapshot restore; journal head matches successful revisions and stays unchanged on rejected command. New document resets journal; oversized insertion remains successful and falls back to canonical snapshot.
- Default constructor unchanged; no runtime durability or crash recovery improvement until generation publication and lifecycle acceptance.

## Persistent live segment (acceptance-only)

- Explicit new segment, actual typing and split, drop desktop service without autosave, reopen both published revisions using expected heads. Verify paragraph equality and revision. Existing segment reuse fails closed without losing the new edit; ordinary snapshot fallback succeeds. No startup discovery or real process-kill/power-loss proof.

## Segment discovery (acceptance-only)

- Reopen typed/split document after service drop. Scan valid latest generation, data-only newer filename, then damaged latest receipt; return earlier verified revision and report highest observed revision. Corrupt checkpoint remains a per-segment error; unrelated snapshot directory ignored. No automatic selection, restore or deletion.

## Session lifecycle (acceptance-only)

- Discovering a live segment returns Locked; dropping the owning service releases lock and exposes the verified candidate. Failed Save leaves head and marker unchanged. Successful Save of exact journal state suppresses only that generation; corrupt marker or newer incomplete generation exposes the recovery candidate again. No automatic deletion or UI integration.

## Managed rotation (acceptance-only)

- Save failure uses a missing parent, not a non-TKO extension (Save normalizes extensions). Save success suppresses the old exact head; a subsequent real edit creates a distinct locked segment. After service drop the new unsaved revision is discoverable and replayed exactly; the old generation remains explicitly readable.
- Full managed parent rejects allocation without deleting existing directories or failing the native edit; ordinary snapshot fallback remains available.

## Journal selection bridge (acceptance-only)

- Active candidate blocked; reject traversal ID, wrong head and stale selection after incomplete newer generation appears. Refreshed exact selection prepares an untracked verified recovery copy; compare/restore use existing APIs, current editor stays unchanged during preparation and journal remains readable. Normal snapshot retention applies. UI wiring and process crash proof remain open.

## Journal IPC boundary

- DTO conversion round-trips u64 max revision values without truncation; rejects leading zeros, negative/overflow/whitespace revisions, highest revision below candidate and invalid hash case. Segment DTO keeps only ID and error code for locked entries. Native command registration and frontend tool names are paired; actual WebView invocation and startup picker remain unverified.

## Startup recovery picker

- Journal-only startup blocks ordinary document creation; selecting Prepare creates an ordinary recovery copy without opening the editor. Duplicate clicks are guarded; failed preparation preserves the candidate and reports an error. Deferred startup does not discard snapshots or journals. Actual WebView2 acceptance and runtime opt-in remain open.

## Runtime journal preview

- Exact opt-in only; disabled/invalid values do not create preview storage. Existing file at preview root rejects setup, reports discovery failure and preserves canonical edit and TKO fallback. No overwrite of existing file.
- Native process test: start the integration test binary as a child with isolated state root, publish Unicode insertion and split, signal readiness, kill and reap child before autosave. Restart service with same opt-in; OS lock released, discover and explicitly prepare/restore expected two paragraphs. Test is bounded and not a real Tauri/WebView2 process or electrical power-cut test.

## Managed capacity rollover (P0.42)

- Alternate bounded 48,000-character paragraph replacements until the encoded journal capacity is reached. Every acknowledged edit must publish its own revision, including the rollover edit, with no ordinary snapshot created. After releasing the service, discover and replay both the retained old head and the new head; the latter must match the edited paragraphs. Existing capacity and fixed-path fallback tests remain applicable. Native test does not establish UI latency, concurrent quota enforcement or automatic cleanup safety.

## Managed generation retention (P0.43)

- Three successive managed edits retire only the oldest tracked generation, leaving both newer generations independently replayable. Corrupt the next obsolete receipt, add an unrelated file and perform another edit: retirement must refuse the corrupt generation without discarding the new acknowledged edit or the unrelated file. After service drop, replay both retained verified heads and compare the newest paragraphs and revision. Capacity rollover and fixed-path tests remain applicable. Real filesystem power-loss durability and whole-segment cleanup are not established.

## Publication verification cost (P0.44)

- Publish an edit, independently replay it, then compare a different valid journal sharing the same anchor and revision: exact publication verification must reject the alternate chain. Replace the checkpoint with a different valid TKO and attempt a subsequent edit: reject it without advancing the in-memory head; restore the checkpoint and replay the previous verified generation. Existing Unicode, crash, rollover and retention regressions remain mandatory. This is an operation-count optimization, not a measured latency benchmark.

## Recovery journal degradation status (P0.45)

- A full managed directory permits an ordinary snapshot with degradation flag true; freeing a test-only slot and making another edit permits publication and a snapshot with flag false. Frontend autosave regression verifies a successful degraded snapshot does not set the ordinary snapshot error and a later successful snapshot clears the warning. Native WebView statusbar rendering remains manual acceptance.

## Windows native preview acceptance (P0.46)

- Existing community-preview Windows job launches its staged raw EXE with --module=writer, a disposable LOCALAPPDATA and WebView2 profile, and exact journal opt-in. Require a native window handle and Writer title within 60 seconds, the isolated journal root, and a graceful zero-code exit within 15 seconds. Failure is a CI failure; no installer or production release is implied. This checks native launch/close only, not WebView rendering or editing.
- Manual Windows acceptance on the same candidate SHA: type Turkish/Unicode text; split at end and middle, repeat Enter, test rapid typing, selection, undo/redo, IME and paste. Save/reopen and compare paragraphs. With disposable preview state, terminate after acknowledged edits, restart with opt-in, prepare the candidate, recover and compare text/revision. Test full managed capacity warning on ordinary autosave, then a later successful journal snapshot clearing it. Verify keyboard menu exclusivity, Escape, outside click and statusbar localization. Record OS/WebView2 version, EXE SHA256, exact candidate, each outcome and evidence; unexecuted cases remain NOT RUN.

## Windows WebView edit and journal recovery (P0.47)

- The existing Windows preview job runs a Node 24 test against the staged EXE. No additional dependency or production IPC is introduced. WebView2 debugging is enabled only for the disposable child process on loopback with a separate profile for each launch; validate the target origin and endpoint before connecting. Use CDP browser input for Unicode text, Enter and recovery button clicks, not direct native commands or synthetic repository mutations. Verify paragraph text, acknowledged statusbar revision and published journal receipt, terminate the test process tree, restart using the same disposable state root, select Prepare and Recover in the existing startup UI, and verify exact paragraphs/revision. The prepared recovery copy is selected after any ordinary startup snapshots. Bounded timeouts fail CI; runner-owned test data is not recursively deleted. This is not IME, electrical power-loss, save-dialog, or journal-only timing proof; ordinary autosave may have run before termination. Actual runner execution is required for a PASS.

## Windows standard-token UI acceptance (P0.48)

- P0.47 workspace CI and native window smoke passed, but WebView target discovery failed with ECONNREFUSED. WebView2 150 elevated-host security hardening is a plausible cause (upstream wry issue 1782; MicrosoftEdge/WebView2Feedback issue 5645), not yet confirmed on this runner. Do not change WebView security policy, registry, production configuration or downgrade the runtime. A hosted-CI wrapper checks token elevation; if needed, use a uniquely named temporary interactive scheduled task with Limited run level under the existing runner identity. The worker rejects an elevated token, reports log/exit status and the parent unregisters its own task. If no limited interactive token is available, fail rather than report a false PASS. CDP stays loopback and child-only. Node syntax check precedes the test.
- Extend the real edit scenario with Ctrl+Z and Ctrl+Y, requiring the second paragraph to become empty and then return exactly, with increasing acknowledged revisions before journal recovery. File dialog Save/Open and rapid input acceptance remain NOT RUN until separately implemented and executed.

## Native Windows UI Automation acceptance (P0.49)

- P0.48 workspace CI and native launch passed. The limited scheduled task remained elevated and correctly failed closed. Supersede the P0.47/P0.48 CDP and task-wrapper approach with the existing smoke entrypoint rewritten to use Windows UI Automation (UIAutomationClient/Types) and Windows Forms input in STA. Remove the obsolete Node script; no scheduled tasks, new accounts, WebView debugging ports, security policy changes or production hooks. Run only on disposable hosted CI, isolate LOCALAPPDATA and browser profiles, require the exact launched window and foreground before keyboard input. Clipboard contains only test text and is cleared after the run. Force renderer accessibility for the child process only. Select localized paragraph controls via UIA, read Value/Text patterns, verify exact text and increasing revision after Unicode paste, Enter split, undo and redo. Require a journal receipt, terminate the launched process tree, restart and invoke the existing Prepare/Recover buttons; verify exact restored paragraphs and revision. UIA discovery/input/verification failures fail CI. No claimed PASS until runner evidence. Save/Open, physical keyboard IME and journal-only crash timing remain NOT RUN.

## Windows UIA startup diagnostics (P0.50a)

- P0.49 workspace CI and native launch/close passed, but Blank Writer UIA editor timed out before any edit. The log did not identify whether the editor, text or revision predicate failed. Search the outer window and up to 64 owned descendant HWND provider roots individually, not by merging duplicate editor/button results. Accept a complete localized revision string or an adjacent numeric Text sibling after the exact revision label. Preserve exact text, count and revision assertions; normalize an empty PowerShell output to an empty string only. On failure, log window identity, up to 12 scopes/240 nodes, matched editor count, revision and text lengths before cleanup. Diagnostics are restricted to disposable fixture windows, not the global desktop or clipboard. No production code or policy changes. The Save/New/Open candidate remains unpublished until this acceptance boundary is verified; rebase it onto the eventual verified head. Root cause is not yet proven; runner evidence is required.

## Windows UIA revision token parsing (P0.50b)

- Actual Windows log from run 49006553370 / job 150735403497 confirmed one blank editor (text length zero), a visible Writer statusbar and three distinct UIA text nodes: Revizyon, colon, zero. The previous reader returned -1. Parse only text nodes within the existing writer-statusbar class and accept exactly one localized revision sequence, including one-, two- and three-node forms. Reject unrelated recovery revisions, incomplete labels, negative values, duplicates and i64 overflow. Nine deterministic parser regressions execute before launching the staged EXE; they do not replace the native UI checks. Keep the same strict edit, count, history and recovery assertions, no production code or Windows security changes. Save/New/Open remains a separate unpublished candidate until the existing acceptance sequence passes. The updated parser and full UI flow require new runner evidence.

## Native Save/New/Open round trip (P0.50c candidate)

- Rebase the unpublished P0.50 Save/New/Open candidate (b72c119) onto P0.50b, preserving the observed revision token parser, all nine regression cases and bounded failure diagnostics. After recovery, capture the original Writer HWND before each dialog shortcut; require a foreground native dialog with the launched process ID and a different handle, even if Process.MainWindowHandle changes during modal display. Require unique enabled native file-name and confirmation controls. Save a new disposable .tko and verify exact path and Saved state inside the statusbar, nonempty file and SHA256. Create a blank revision-zero document before Open; require exact recovered text/revision, Saved state, path and unchanged SHA256. No production hooks or dialog bypass. Still unpublished while run 49073891933 is active; actual UIA native dialog IDs and behavior remain unverified. Do not advance the active branch until the existing acceptance result is evaluated.

## Buffered structural input regressions (P0.51 candidate)

- Independently extend the existing WriterSessionService Enter regression suite: delay the second native split acknowledgement, append another Enter and Unicode text while it is pending, and require file-operation flush to await the same mutation. On success require exactly three splits, one text replacement, four paragraphs with the original suffix preserved, and the final logical caret offset. On rejection retain every unacknowledged buffered entry in order, keep the last acknowledged document, report an error and do not perform subsequent mutation or focus restoration. These two deterministic service cases use mocked native IPC, not a Windows GUI or a native rapid typing test. Staged on top of the unpublished P0.50c candidate; CI execution is pending and the active acceptance run is not cancelled.

## Writer menu interaction regressions (P0.52 candidate)

- Extend the existing jsdom WriterRibbon regression: cycle every enabled menu in both directions, require exactly one open details element, preserve that element during tr-TR to en-US locale change, and keep shortcut hints. Escape during IME composition must not close the menu; ordinary Escape from the external editor closes it without moving focus. Escape with no open menu or after ribbon disposal must not be consumed. These are component DOM tests with mocked controller, not native keyboard/IME acceptance. Staged after P0.51 while Windows run 49073891933 remains active; execution pending.

## Native file dialog provider mismatch (P0.54)

- Run 49074895736 / job 150956552124: all nine revision parser cases passed, blank editor revision 0, Unicode paste revision 1, Enter revision 2, second paragraph revision 3, undo revision 4, redo and recovered exact paragraphs revision 5. The actual Save As dialog opened but UIA exposed its native Edit/1001 and Button/1 as Pane, so the previous type-filtered reader timed out. Workspace CI run 49074895713 passed all six jobs, including 226 frontend tests (Enter suite 8, ribbon suite 2). P0.51 and P0.52 component/service regressions are verified; Save/New/Open remains incomplete.
- Keep UIA for the Writer editor and recovery buttons. For the native file dialog only, select a unique enabled visible child HWND matching exact class and ID: Edit/1001 and Button/1. Revalidate the foreground #32770 dialog, process ownership and child identity before each action; reject unrelated ToolbarWindow32/1001 and other controls. Use bounded WM_SETTEXT/WM_GETTEXT and exact Unicode path readback, then post BM_CLICK to the verified confirmation control. Success still requires the subsequent disk, statusbar, blank-document, reopen and SHA256 checks. No global keyboard fallback, security policy changes, new dependencies or production IPC. Updated native dialog behavior requires actual runner execution; installed-payload acceptance remains pending.

## Distinct Save and Open native controls (P0.55)

- Run 49077678604 / job 150965341071 passed the nine revision cases, editing, undo/redo, exact recovery revision 5, Save dialog filename write/readback and confirmation, nonempty saved TKO, Saved state and path, SHA256 capture and New blank revision 0. Open dialog appeared, but its filename is native Edit/1148 nested inside ComboBoxEx32/1148 and ComboBox/1148; the old Save-only Edit/1001 lookup timed out. Workspace CI 49077678609 and Linux packaging passed. Explicit Save/Open mode now requires the correct localized dialog title and confirmation name, selects only the corresponding exact native Edit ID, and uses the verified dialog handle and existing ownership checks. Do not accept arbitrary edits or switch to unscoped input. Log successful disk verification separately. Native Open and final SHA256 comparison still require runner evidence; installed-package acceptance remains pending.

## Generated Setup installed Writer acceptance (P0.56 candidate)

- Use the existing pinned TurkuazInstaller v0.2.24 (10101dee8b6efe4775f5cf72aa05f3a3da934bfa) CLI contract verified in rust/crates/installer-cli/src/main.rs and local receipt engine. Invoke the generated native Setup with install-local-self --target on a new GUID-owned temporary child, check exit code and timeout, ownership receipt .turkuaz-local-install.json and exact staged EXE SHA256. Reuse the existing Writer UI acceptance script on the installed EXE, with its own disposable document/state root. Recheck executable digest after the UI round trip. Add an unowned sentinel, invoke pinned uninstall-local with explicit package ID and confirmation, and require owned executable/receipt removal plus unchanged sentinel SHA256. No global uninstall, registry or recursive target removal. Gate setup artifact upload on success. This is unsigned local engine acceptance only, not wizard clicks, UAC, OS integration or signed production release. Staged without moving the active branch while P0.55 CI is active; runtime verification pending.

## Native ribbon menu exclusivity (P0.58 candidate)

- Baseline run 49078945145 / job 150969322673 passed the complete staged EXE recovery, Save/New/Open and unchanged TKO SHA256 sequence; the Installer artifact was produced. Extend the existing native acceptance entrypoint after the verified document round trip. Locate the four existing writer-menu UIA groups and localized summary buttons, activate each through foreground-checked keyboard Enter, require exactly one group with visible command buttons after each switch, then Escape closes it and retains Format summary focus. Toggle File open/closed, verify the same exact document and revision and unchanged saved digest. No command execution, DOM injection, alternate entrypoint or production code changes. UIA popup representation and keyboard focus require actual runner verification. This candidate is staged while installed acceptance run 49108735652 is active; do not cancel that run. The shared acceptance script is reused for staged and installed EXE.

## Browser-owned DOM text duplication (P0.60)

- User's 2026-12-13 installed Writer screenshot shows duplicate-looking words (burakburak, testtestte), five paragraphs, revision 14. Real user acceptance failed despite earlier paste-based CI success. Exact trigger not yet reproduced on Windows. Code inspection identifies competing ownership of contenteditable children: the browser may insert text outside Solid-managed spans; replacing only known runs can leave those nodes alongside canonical text. Eliminate framework child reconciliation inside the editor. Build canonical styled spans in a detached fragment and replace all children only at the existing accepted snapshot boundary; preserve newer active drafts and capture current logical selection before replacing acknowledged text. Existing paragraph identity, split buffering, IME guard, history and persistence paths are retained. Add deterministic DOM regression with browser-created sibling text, stale and current acknowledgement, exact run count and logical caret. Add real native keyboard acceptance (no clipboard) in a fresh ordinary runtime with preview journal disabled: type burak once, append a word without resetting caret, rapid Enter plus typing, then exact paragraphs/revision after settling. Reuse this entrypoint for the installed EXE. These new tests and the hypothesis still require execution; do not label the reported defect resolved before actual validation. No production release; prefer this data integrity fix over ongoing menu acceptance.

## Default-runtime typing persistence acceptance (P0.62)

- Baseline ac37b07: all three workflows passed (49130619931, 49130619927, 49130619905). Frontend 227/227, paragraph suite 10/10; actual keyboard input, exact three paragraphs at revision 8 after settling, native menus, journal recovery, Save/New/Open SHA256, setup installation and owned uninstall passed on both raw and installed Writer. Artifact 16683746814. User's personal Windows retest remains outstanding.
- Extend only the existing ordinary-runtime keyboard acceptance. Reuse the exact localized statusbar parser with separate recovery labels and four deterministic cases; wait until ordinary recovery snapshot revision equals the current document revision, confirm no text or revision change, type an intentionally repeated word (must not deduplicate valid input), perform Home/Backspace/Right middle-word edit, wait for the subsequent recovery acknowledgement, then Save/New/Open exact paragraphs and unchanged SHA256 using native dialogs. Default journal remains disabled. This checks the ordinary snapshot path reported in the screenshot, not just the opt-in journal path. No production code changes or alternative entrypoint. New runner evidence required; user retest is still required to close the defect.

## Default-runtime recovery restart and continued typing (P0.63)

- Baseline 9fc678a: all three workflows completed successfully (49136450985, 49136450956, 49136450964). Windows job 151151218089 passed the ordinary snapshot acknowledgement, intentional repeated word, middle edit, exact Save/New/Open and unchanged SHA256 on raw and installed EXE; final ordinary revision 10 and 9 respectively, reflecting valid asynchronous input grouping. Setup artifact 16686640871 was uploaded. User's personal machine retest is not yet confirmed.
- Extend the same default-runtime fixture before its first explicit Save. After the exact ordinary snapshot revision is acknowledged, terminate only the launched process tree and restart with the same isolated state root and a new WebView profile, journal disabled. Require a recoverable candidate and no journal preparation button. Recover newest-first candidate (writer_recovery_service.rs list_snapshots sorts descending by creation and revision), verify all three exact paragraphs and revision, then type a further word using keyboard, wait for its ordinary snapshot acknowledgement, and reuse native Save/New/Open and hash checks with the extended text. This proves recovery of ordinary typed content and subsequent editing, not only the opt-in journal. No production code changes; new Windows evidence pending.

## P0.64 - Writer stabilization acceptance checkpoint (2026-12-13)

Tested source: `9fa5120eb4451cff7bbf00584e8c9d6e4d15b673` (PR #88, modules/writer). All three workflows succeeded: [workspace](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/49141856792), [reachability](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/49141856810), [community preview](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/49141856812). [Windows job evidence](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/49141856812/job/151168404965): ordinary recovery restores exact revision 10 (raw EXE) and 11 (installed EXE); continued keyboard typing reaches revisions 12 and 13 respectively without duplication. Both pass persisted TKO integrity, menu navigation and journal recovery; installed fixture also passes owned uninstall preserving unowned data. Linux preview succeeds. Revision count varies with valid asynchronous grouping; exact content, not a fixed revision increment per key, is the contract.

| Acceptance gate | Status |
| --- | --- |
| Browser-owned text node regression and native keyboard acceptance | PASS |
| Ordinary autosave, intentional repetitions and middle edit | PASS |
| Restart from acknowledged ordinary snapshot, continue typing, Save/New/Open and unchanged package digest | PASS on raw and installed EXE |
| Opt-in journal recovery and exclusive native menus | PASS |
| Generated unsigned local Setup install, exact payload and owned uninstall | PASS |
| Independent user-machine confirmation of duplicate typing fix | NOT RUN / awaiting user result |
| Interactive installer wizard, real IME sessions, default crash before first snapshot, large-document benchmarks | Not covered by this acceptance |

Manual retest: use [verified test artifact](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/49141856812/artifacts/16687384792) (v0.3.1 Preview; not a production release). Extract ZIP; run TurkuazOffice-Setup.exe; use a new test directory, do not overwrite an existing installation or modify real documents. Start the newly installed Writer, create a disposable blank document, type words and repeated Enter using the physical keyboard, wait for recovery snapshot ready, edit in the middle of a word, Save/New/Open and compare exact text. Record the artifact/commit, whether duplicate typing recurs and the smallest reproducible steps. A user-machine PASS must be explicitly reported; do not infer it from CI. Do not publish a release or activate preview journal by default as a result of this checkpoint.

### P0.64 documentation contract correction (P0.65)

- Documentation-only commit 2138f91 increased the roadmap header to 0.3.2 despite the existing product contract CURRENT_VERSION=0.3.1. Workspace run 49145963113 failed Project Contract at verify-project.sh line 416; the other five jobs passed. Restore the product-bound roadmap header to 0.3.1, keep the P0.64 evidence and user-machine acceptance gate, and use a repository-relative HTML comment header. Do not change product version, verifier, runtime code or test thresholds. New exact-head CI evidence remains pending.

## P0.66 - Focused draft file-operation gate and stable snapshot acceptance

- P0.65 source 1c6c4bd: workspace 49147046563 and reachability 49147046592 PASS; community 49147046545 FAIL only installed UI acceptance. Windows job 151185096016: continued ordinary typing first observed revision 10, then diagnostics confirmed both current document and ordinary recovery status at revision 11 with three expected text lengths (10, 5, 15). The original test incorrectly waited for snapshot revision 10 forever. Require exact paragraph text, current revision >= observed minimum, snapshot revision equal to current revision, and a 750 ms quiet observation window; then carry the final acknowledged revision into crash/reopen assertions. Do not relax content or hash checks.
- Existing prepareFileOperation flushed the active paragraph and waited for the queue but ignored whether the canonical text actually matched it. Reuse the history draft check after queue completion; reject document identity changes and unacknowledged focused text before file commands, preserve an existing error code, and return without save/export/replace/print dialogs or mutation. Apply to all existing prepareFileOperation callers. Explicit retry through the same commit path can proceed after successful acknowledgement. Eight parameterized service cases cover failed flush and successful retry with exact Unicode text and saved revision. This is a focused-editor guard, not a complete unfocused or unmounted draft ledger, automatic retry loop, or protection against process termination before acknowledgement. New CI evidence pending; no release or default journal change.

## P0.67 - User-machine typing acceptance and recovery presentation

- User confirmed duplicate typing resolved on the verified P0.63 Windows package. P0.66 exact source b6ce24e: workspace 49153351670, reachability 49153351679 and preview 49153351689 PASS. New request: remove the blue paragraph focus stripe and clarify repeated recovery entries and comparison on restart.
- Remove only the decorative inset focus shadow; native text caret remains. Group ordinary recovery candidates by document ID (not title or file path), order by latest creation time/revision, keep previous copies in collapsed history. All candidates remain intact; explicit recovery/compare/delete retain original snapshot ID. Show copy time and selected revision in comparison, distinguish unsaved source from unavailable saved source, permit direct recovery from comparison. Preserve journal candidates and default recovery behavior. Turkish labels use UTF-8. Existing shared UI version remains 0.12.0. Add two component tests for grouping, preserved history and exact comparison recovery. New UI/Windows CI pending.
- Existing restart behavior is expected for unsaved changes: ordinary snapshots are retained and startup offers recovery; the current desktop shell has no normal window-close save/discard/cancel guard. Do not delete recovery files automatically or suppress startup recovery. A separate graceful-close lifecycle implementation is still needed. The screenshots alone cannot establish that all displayed copies have the same document ID. No production release.

## P0.68 - Graceful Writer window close

- P0.67 preview 49160078958 failed Windows and Linux TypeScript build because the comparison test fixture omitted required sourceRevision; fixed with null (unsaved source). Workspace frontend had the same failure. Do not claim prior UI acceptance passed.
- Main-window lifetime adapter registers one Tauri close listener at suite bootstrap; native close is prevented until approval, concurrent requests are ignored, and only approved requests destroy the main window. Scoped core:window:allow-destroy is required by the Tauri window API. Existing dialog plugin 2.7.3 supports custom yes/no/cancel message buttons; unknown/dismissed results are cancel. Writer state is checked even when navigating away from Writer. Sheet lifecycle is unchanged.
- Flush and await the mutation queue; reject unacknowledged mounted text, document/revision change and failed save. Pause ordinary autosave while the decision is pending. Cancel preserves existing snapshots; Save uses existing TKO save path, including Save As cancellation. Explicit Don't Save clears only current document ordinary recovery copies; clear failure blocks close, and invalidated recovery acknowledgement allows a new snapshot if native close fails. Closing startup recovery review does not delete any candidate. Eight service scenarios added. Opt-in journal discard marker, unmounted failed draft ledger, OS-forced shutdown and real native close dialog acceptance remain separate. CI pending; no production release.

## P0.69 - Native normal-close acceptance

- P0.68 source a4c2c12: workspace 49160910964, audit 49160911024, preview 49160911025 PASS. Frontend 245/245 (36 files), typing service 41/41 and recovery panel 2/2. Windows job 151229331860 passed existing raw and installed acceptance; Setup artifact 16696805750. This does not yet prove actual three-choice native dialog interaction.
- Extend existing Windows acceptance in a separate ordinary-runtime state root. Request native main-window close, require foreground same-process confirmation with exact localized title and all three unique enabled choices; invoke selected choice via UIA. Verify Cancel preserves exact document/revision and recovery acknowledgement; Discard exits with code zero and fresh restart opens a blank document without recovery; Save uses native Save As, exits, restarts without recovery and reopens exact saved text/revision and unchanged digest. Verify clean close exits without a prompt. Existing abrupt journal and ordinary recovery tests remain. New native dialog provider representation is unverified and may require a narrowly scoped adapter correction. No production changes; new CI pending. Manual retest of focus stripe and recovery UX remains open.

## P0.70 - Close adapter and autosave concurrency coverage

- P0.69 runs 49165851883 and 49165851932 were active during candidate preparation; do not cancel native close acceptance. P0.68 remains the verified installation baseline. Add three window adapter cases (duplicate close, approval failure, native destroy failure), eight dialog adapter cases (exact localized decision, unknown/dismissal defaults to cancel, error propagation) and one session concurrency case. Verify the close decision waits for an existing recovery snapshot, prevents new snapshot publication while pending, rejects a stale discard approval after a later revision, and resumes snapshot publication on cancellation. These are mocked adapter/service regressions, not proof of native dialog behavior. No production code or capability changes. Candidate tests have not run yet.

## P0.71 - Native close script parser correction

- P0.69 source 604883c: workspace 49165851932 and reachability 49165851874 PASS; Linux preview passed. Windows job 151245091986 compiled and passed native window startup and clean process exit, but the existing PowerShell syntax gate rejected the added close-dialog script before UIA execution (UnexpectedToken t, then cascading parser errors). The smart apostrophe in the single-quoted English discard label was interpreted as a string delimiter. Construct the identical U+2019 label using an explicit character expression; keep exact localized matching and the parser gate. Activate the P0.70 regression candidate with this correction only after the previous run has finished. No native dialog interaction was executed in the failed run. New CI required; no production code or capability changes.

## P0.72 - Save cancellation and recovery recreation coverage

- P0.71 frontend job 151248241972 passed all 257 tests (38 files), including 42 typing service tests, 3 close adapter tests and 8 native dialog adapter tests. All 12 P0.70 additions passed. Native acceptance run 49166842951 is still active during preparation; preserve it.
- Extend the native close fixture to choose Save, cancel the owned Save As dialog via exact Button/2 and localized label, require foreground return, exact text and revision, acknowledged recovery, and no file creation; then retry the existing Save flow. Add three service cases verifying ordinary snapshot recreation after cleanup or native destroy failure and close blocking for an unacknowledged mounted unfocused paragraph. No production change. New cases staged pending CI; native dialog representation and manual user acceptance remain unverified.

## P0.73 - Mounted unfocused draft preservation

- Code review found an unconditional focus-loss exception in WriterParagraphEditor canonical render acceptance. An older acknowledgement or layout refresh could replace uncommitted browser text after blur. Remove only that exception; retain exact acknowledgement, unchanged-DOM authoritative updates, paragraph identity and split rules. Regression tests model blur with unacknowledged Unicode text, stale snapshot and zoom refresh, later exact acknowledgement, focus preservation and subsequent undo.
- Extend existing file-operation boundary to check registered mounted paragraph drafts after the mutation queue drains (same helper already used by normal close). Do not save or replace a document with unacknowledged mounted text; focus the affected paragraph and retry through the existing commit path. Regression test checks that blocked Save has no dialog or native persistence call, then focused retry saves exact text. No automatic draft replay, unmounted ledger or changes to document format. Both tests and the production changes require CI; P0.72 candidate is the parent, and P0.71 native acceptance must complete before activating a successor. Workspace run 49166842947 and audit 49166842971 succeeded; native preview 49166842951 still active at review time.

## P0.74 - Observed Windows TaskDialog control identity

- P0.71 preview 49166842951: Linux bundle PASS; Windows job 151248242018 built and passed clean exit, ordinary typing without duplication, autosave/crash recovery and TKO save/open. Native close fixture reached acknowledged revision 2. Three-choice dialog appeared with title Kaydedilmemis Degisiklikler (localized UTF-8); its actual provider reported Pane / CCPushButton, CommandButton_1004 Save, CommandButton_1008 Discard and CommandButton_1001 Cancel. The earlier test filtered for standard Button and timed out before selecting any choice. This is an observed test-adapter mismatch, not evidence of a failed close decision in production.
- Require the exact observed class, automation ID, localized label, enabled/visible state and same-process foreground dialog for all three choices. Revalidate the dialog immediately before sending the documented Win32 TDM_CLICK_BUTTON message with the selected exact ID; no generic key or coordinate fallback. Reference: https://learn.microsoft.com/en-us/windows/win32/controls/tdm-click-button. The subsequent Cancel, Discard and Save/restart assertions remain mandatory. Activate P0.72 and P0.73 candidates with this test correction after P0.71 completed. New CI required; actual close decisions remain unverified. No additional production changes in this commit.

## P0.75 - Revalidate discard after asynchronous cleanup

- P0.74 frontend job 151253217225 passed 262/262 (38 files), including paragraph 11/11 and typing service 46/46. All five new frontend cases from P0.72/P0.73 passed. Native preview run 49168401705 remains active at review time.
- Close approval was revalidated before ordinary recovery cleanup, but not after its asynchronous IPC. A concurrent queued write could therefore be acknowledged or fail during cleanup and still permit window destruction. Await the mutation queue after cleanup and revalidate the same document ID/revision, error state, active text and mounted drafts before approval. If no longer valid, keep the window open and resume ordinary autosave with invalidated recovery acknowledgement. Two deferred IPC regressions model successful and failed queued writes during cleanup, exact retained document/DOM draft and subsequent canonical snapshot recreation. Failed unacknowledged text remains in the mounted editor, not in the ordinary snapshot. This is a bounded post-cleanup check, not a complete shutdown transaction, unmounted draft ledger or OS termination guarantee. Candidate requires CI and must not cancel the active native run.

## P0.76 - History guard for mounted unfocused drafts

- P0.74 workspace 49168401728 and audit 49168401738 completed successfully. Linux bundle job 151253217535 passed. Windows job 151253217295 advanced beyond the raw native UI acceptance into Installer build; installed acceptance must still complete before claiming the full package. P0.75 remains staged.
- Extend the existing Undo/Redo queue boundary to reject unacknowledged mounted text regardless of focus. This closes a separate risk from the file-operation gate: an unfocused draft could otherwise disappear when undo removes its paragraph. Two parameterized cases model both history actions with an unfocused second paragraph, verify no native history mutation, then explicitly refocus and acknowledge the exact Unicode draft before history proceeds. No automatic stale draft replay. Unmounted draft retention remains outside scope. Candidate includes P0.75 and requires CI; do not cancel the current native installed acceptance.

## P0.77 - Accurate recovery coverage for mounted drafts

- The P0.74 raw Windows UI acceptance completed successfully; installed acceptance remains pending. Existing ordinary snapshot coverage is limited to acknowledged canonical revisions. A mounted unfocused draft, or text typed during snapshot IPC, must not be represented as fully protected.
- Check mounted drafts before snapshot publication and again after acknowledgement. Retain the successful canonical snapshot and its exact revision, but report incomplete recovery coverage while unacknowledged text remains. Two deferred snapshot scenarios cover text present before and arriving during the native request, unchanged revision on repeated ticks, and successful recovery acknowledgement after the draft is committed. No change to snapshot storage or automatic replay. Candidate includes P0.75/P0.76 and requires CI. Preserve active Windows installed acceptance; no production release.

## P0.78 - Verified native close and staged safety activation

- P0.74 exact source ca5b6f0: workspace 49168401728, audit 49168401738 and community preview 49168401705 all PASS. Frontend 262/262, paragraph 11/11 and typing service 46/46. Windows job 151253217295 confirmed both raw EXE and installed application: Cancel retained exact text and recovery revision 2; Discard exited and restart opened a blank document revision 0; Save As cancellation preserved exact text and recovery revision 3; successful Save closed, restart opened blank revision 0, and saved TKO reopened exactly at revision 3 with unchanged SHA256. Existing ordinary crash recovery, typing and installed ownership/uninstall acceptance also passed. Verified Setup artifact 16700310023 (16322355 bytes, not expired when checked). Test package, not production release; manual visual acceptance still outstanding.
- Activate the already prepared P0.75-P0.77 commits in order after the complete P0.74 CI baseline passed. These include post-cleanup close revalidation, Undo/Redo guard for mounted unfocused drafts, and accurate reporting of incomplete recovery coverage. Six new service regressions require new CI. P0.78 records evidence only; no additional production changes in this commit. Unmounted drafts and forced shutdown remain outside this protection.

## P0.81 - Separate native startup and history input diagnostics

- P0.78 workspace 49222948476 and audit 49222948462 PASS; frontend 268/268 and typing 52/52. Preview 49222948519 attempt 1 passed ordinary crash recovery, normal close Cancel/Discard/Save, Save As cancellation and exact TKO round trip; Undo reached revision 4, Redo timed out with ready status and revision 4. Root cause not established. Attempt 2 Windows job 151500442471 built successfully but timed out before finding the first native Writer window; no history interaction ran in that attempt. Linux passed. Do not conflate these failures or mark either acceptance passed.
- Keep production source identical to P0.78 for isolation; P0.79 candidate 414ae84 remains staged, not included. Extend initial startup readiness to bounded 120 seconds with process/window/title/journal-root observations on change, require all original conditions and clean exit. After Undo require exact expected text, revision, foreground and UIA focused-element identity for a continuous 600 ms before sending Ctrl+Y once. No retry of history input, no bypass or weakened revision assertions. If focus identity cannot be established, fail at the explicit readiness boundary instead of mislabeling a missing input as a Redo failure. New Windows CI required; neither a runner-only nor a production-only cause is yet proven.

## P0.79 - Revalidate Save and Save As after native dialog

- P0.78 frontend job 151428567033 passed 268/268 (38 files), typing service 52/52. All six P0.75-P0.77 additions passed. Preview 49222948519 and workspace 49222948476 remain active at review time; audit 49222948462 passed.
- Both Save and Save As formerly checked the document before opening a native path dialog, then invoked persistence without rechecking inside the mutation queue. Share a single persistence boundary, TO-WRITER-SAVE-001, that checks the original document ID and unacknowledged active/mounted text before the native write. Same-document acknowledged edits can still be saved at the newest revision. A different document or unacknowledged draft blocks persistence and never marks that revision saved. Six tests cover both commands with document replacement, unacknowledged draft and acknowledged newer revision during the dialog. No changes to native storage, file format or export/open workflows. Candidate pending CI; preserve active package acceptance.

## P0.82 - Verified native baseline and save dialog activation

- P0.81 source 566ea01: workspace 49268989749, audit 49268989968 and community preview 49268989828 all PASS. Windows job 151582046269 observed initial window title Turkuaz Office, then the Writer title and isolated journal root within the original timeout. Both raw and installed Windows tests passed normal close and exact TKO integrity; Undo reached revision 4, exact focused history readiness passed and Redo reached revision 5. The prior timeouts are not proven to have a single root cause. Installed round trip and owned uninstall also passed. Verified Setup artifact 16742684140 (16319039 bytes, not expired when checked). Test package only.
- Apply P0.79 production and test changes from candidate 414ae84 onto the now verified P0.81 branch. Both service and service-test baseline blobs matched the original candidate parent exactly. Preserve P0.81 workflow and UI smoke changes. Six new regressions require new CI; no production release or merge. Manual visual acceptance remains outstanding.
