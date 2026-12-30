<!--
Dosya Yolu: REPO_ROOT/docs/07-quality/sheet-native-platform-acceptance.md
Amac: P1.10g Sheet native kabul kanitlari ve kalan testler
Modul - Documentation Markdown
Version: 0.1.4
Aciklama: Exact commit, paket, native runtime ve manual acceptance ayrimi
Bagimli Oldugu Katman: Documentation -> CI
-->

# Sheet native platform acceptance (P1.10g)

Status: candidate, not production approved. This matrix defines the gate;
it does not assert that the newly added native tests have passed.

## Automated evidence

- Workspace CI: all six jobs green on the exact candidate commit.
- Reachability audit: pass on the exact candidate commit.
- Community Preview: Windows raw EXE and TurkuazInstaller package/setup;
  Linux DEB and AppImage with SHA-256 artifacts.
- Windows raw EXE runtime: Sheet window title and live process, isolated
  LOCALAPPDATA and WebView data. This is launch smoke, not frontend E2E.
- Linux actual release WebView: Start Center -> Sheet -> A1 text commit ->
  native Undo -> native Redo -> timed TKO/YAML autosave -> new process
  startup recovery -> A1 value restored. Uses native WebDriver, not jsdom
  and no direct IPC injection. Driver version pinned to 2.2.0.
- Artifact JSON must contain exact checkout SHA, binary SHA-256, check
  names and passed status. Native screenshots/logs and synthetic recovery
  fixture accompany Linux report. No private documents are used.

References:
- https://v2.tauri.app/develop/tests/webdriver/
- https://v2.tauri.app/develop/tests/webdriver/ci/

## Manual acceptance still required on Windows and Linux

Use disposable synthetic files and an isolated test account/state root.
Record platform/OS, exact binary hash, commit, observed outcomes and
screenshots. Mark each case PASS, FAIL or NOT RUN; missing evidence is not PASS.

| Case | Expected outcome |
| --- | --- |
| Native file picker cancel and first save | Active content unchanged on cancel; new TKO opens after save |
| Save As to existing destination | Existing destination and active path unchanged |
| Multi-sheet TKO open and save | All sheets preserved; edit/format/find target active tab |
| Separate application processes | Second writer denied; foreign lock untouched |
| External edit/delete | Normal save refused; safe recovery to new file |
| Dirty document replacement and shutdown | No silent loss; explicit decision before close |
| Uncommitted cell/formula draft and shutdown | No silent draft loss |
| Force termination and restart | Valid recovery available; stale lock not silently removed |
| Recovery from previous versus still-active process | No deletion or mutation of another session's recovery |
| TR/EN and keyboard-only accessibility | Readable errors, focus-visible, AltGr/IME preserved |
| Windows Setup install/uninstall | Actual install, launch, clean uninstall and preserved user data |
| Linux DEB and AppImage | Actual install/launch where applicable, file permissions and data preservation |

Latest observed evidence:
- PR #83 candidate 2258d1e: Workspace CI 6/6; Windows native launch PASS.
  Linux driver package unavailable on Ubuntu 26.04.
- PR #84 candidate ca0dd04: Windows native launch PASS, Linux package
  build and driver install PASS. WebDriver POST /session timed out
  before any Sheet UI action. Frontend 246/248; two close guard test
  failures identified. No Linux UI acceptance claimed.
- Follow-up: independent close warning state prevents setLoading from
  clearing the veto message; Escape test uses the real keyboard resolver.
  Native harness uses documented wry browser capability, explicit driver
  readiness, bounded 120s session creation and Xvfb-only software graphics.
  Timeout root cause remains unverified; next CI must confirm.

## Verified follow-up checkpoints (2026-12-17, Europe/Istanbul)

Evidence is scoped to the exact source revision. It does not transfer
automatically to this stacked close-guard candidate.

| Candidate | Verified evidence | Remaining gate |
| --- | --- | --- |
| #84 `edbb9c4` | Workspace, reachability and preview PASS; Linux native recovery smoke completed | Native close interaction and newer close-guard changes |
| #83 `e1be44b` | 11/11 CI PASS; Linux typed recovery smoke, artifact 17049178059 | Manual native file picker and close interaction |
| #83 `7cf06a8` | Linux and Windows autosave integration tests: 7/7 each, including independent live-session isolation | Rust format check FAIL; subsequent format-only candidate requires CI |
| #93 `1523b50` | 16/16 CI PASS; actual Linux Writer DEB and Windows installer evidence | Combined Sheet/Writer/security acceptance |

- [Sheet native typed recovery run](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/49906009556):
  revision 5, A1 text, B1 numeric 25.5, C1 formula =B1*2, evaluated 51
  after restart. Recovery package, metadata and screenshot verified.
  This is the built release binary, not an installed DEB document test.
- [Sheet Linux isolation job](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/49909019603/job/153816743188)
  and [Windows isolation job](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/49909019603/job/153816743134):
  actual temp-directory integration tests report
  `live_sessions_with_same_document_id_preserve_foreign_snapshots ... ok`.
  These exercise two independent services in one process, not two OS
  processes or live UI windows. Both reopened saved documents match
  their own canonical view; foreign snapshot bytes are preserved.
- [Distribution and security preview](https://github.com/TurkuazLabs/TurkuazOffice/actions/runs/49904237466):
  Windows installer lifecycle and Linux native Writer verified.
  This candidate does not include the stacked Sheet feature branches.

## Stacked integration blocker

PR #84 currently has no check runs for its newer close-guard changes;
GitHub reports a merge conflict with #83. The previously prepared
reconciliation must be refreshed against current branch heads before
integration, retaining both typed recovery evidence and synthetic
crash termination, native driver readiness and bounded session startup.
No merge or release is authorized by this record.

Full native acceptance remains blocked until these cases are evidenced.
Sheet close protection is implemented but not yet native-verified; force
termination and recovery ownership limitations remain. Writer shutdown
policy is unchanged. The main window capability includes allow-destroy
because Tauri's onCloseRequested wrapper uses destroy after an allowed
close. No direct application call to destroy is introduced. A close veto during queued operations or an active
editor draft is not evidence of successful save.
A passing package build or launch smoke is not production approval.

## Combined candidate PR #94 — recovery integrity correction

The exact candidate `93aedf4` failed native Cargo Check and Ubuntu
workspace tests with E0063: Sheet snapshot creation omitted the shared
`package_sha256` field. The correction uses the shared digest helper,
versioned four-component Sheet snapshot IDs, mandatory matching SHA-256
for new snapshots, and read-only compatibility for legacy three-component
IDs. Scan and restore reject modified bytes or missing mandatory digests
without deleting the recovery files. Legacy snapshots are not authenticated;
this checksum is corruption detection, not protection against an attacker
who can rewrite both files. New disk regression cases cover these paths.
CI must verify the corrected exact head; no native or legal PASS is implied.

The stacked blocker above is historical. PR #94 combines the source
branches; the suite tool now explicitly calls native destroy only after
the combined approval callback succeeds. Actual native cross-module
close acceptance remains NOT RUN until evidenced.

## Combined candidate native close acceptance extension

The previous combined candidate `1826c4d` passed 16/16 CI jobs,
including real DEB recovery and Windows raw/installed Writer. The next
candidate extends Linux native Sheet acceptance with real X11
WM_DELETE_WINDOW requests and PID/owner/message-verified AT-SPI actions.
Cases: dirty Sheet cancel, hidden Sheet veto from Writer, Sheet approval
followed by Writer cancel and preserved values in both modules, both
explicit approvals followed by native process exit, and a fresh
uncommitted cell draft cancel. The synthetic crash remains a separate
recovery test. The added native checks are NOT RUN until CI evidence
exists; Windows Sheet full close acceptance and manual matrix remain open.

### Combined native remount regression

Candidate `e39078f`: native Sheet cancel and hidden Sheet veto from Writer
passed; all four GTK dialog actions ran in independent workers. The
return to Sheet after Writer cancel timed out. Source inspection found
that mounting an already active workbook reopens an earlier recovery
scan. Automatic recovery presentation is now limited to initial sessions
without a document; recovery metadata and manual recovery are preserved.
A view remount regression and native return diagnostics are added. The
new source change is NOT RUN until CI verifies it.
