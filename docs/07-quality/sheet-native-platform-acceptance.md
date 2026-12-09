<!--
Dosya Yolu: REPO_ROOT/docs/07-quality/sheet-native-platform-acceptance.md
Amac: P1.10g Sheet native kabul kanitlari ve kalan testler
Modul - Documentation Markdown
Version: 0.1.0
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

Full native acceptance remains blocked until these cases are evidenced.
Sheet close protection is implemented but not yet native-verified; force
termination and recovery ownership limitations remain. Writer shutdown
policy is unchanged. The main window capability includes allow-destroy
because Tauri's onCloseRequested wrapper uses destroy after an allowed
close. No direct application call to destroy is introduced. A close veto during queued operations or an active
editor draft is not evidence of successful save.
A passing package build or launch smoke is not production approval.
