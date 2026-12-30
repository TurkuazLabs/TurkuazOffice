#!/usr/bin/env python3
# Dosya Yolu: REPO_ROOT/tools/test-sheet-native-webview.py
# Amac: Gercek Linux Tauri WebView Sheet runtime kabul smoke testi
# Modul - Test Python
# Version: 0.1.6
# Aciklama: Local WebDriver UI action, autosave artifact ve restart recovery
# Bagimli Oldugu Katman: CI -> Native WebView -> Desktop UI

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from sheet_native_evidence import verify_snapshot
from sheet_native_close import (
    CANCEL_BUTTONS, CONFIRM_BUTTONS, DISCARD_BUTTONS, SHEET_MESSAGES, WRITER_MESSAGES,
    choose_close, owned_parent, request_close,
)
from writer_native_workflow import EDITOR, visible_windows

BASE_URL = "http://127.0.0.1:4444"
NATIVE_URL = "http://127.0.0.1:4445"
REQUEST_TIMEOUT_SECONDS = 15
SESSION_TIMEOUT_SECONDS = 120
ELEMENT_KEY = "element-6066-11e4-a52e-4f735466cecf"
CELL = 'input.sheet-grid__input[aria-label="A1"]'
UNDO = 'button[aria-keyshortcuts="Control+Z Meta+Z"]'
REDO = 'button[aria-keyshortcuts="Control+Y Meta+Y Control+Shift+Z Meta+Shift+Z"]'
MARKER = "Native Sheet recovery smoke"
NUMBER = "25.5"
DRAFT = "Native uncommitted Sheet draft"
WRITER_MARKER = "Native cross-module Writer draft"
HOME_BUTTON = ".office-titlebar__home"
FORMULA = "=B1*2"
EXPECTED_REVISION = 5
EXPECTED_CELLS = {
    (0, 0): {"kind": "text", "text": MARKER},
    (0, 1): {"kind": "number", "number": float(NUMBER)},
    (0, 2): {"kind": "formula", "expression": FORMULA},
}
HTTP = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def request(method, path, payload=None, *, base_url=BASE_URL, timeout=REQUEST_TIMEOUT_SECONDS):
    data = None if payload is None else json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        base_url + path, data=data, method=method,
        headers={"Content-Type": "application/json"},
    )
    try:
        with HTTP.open(req, timeout=timeout) as response:
            result = json.load(response)
    except urllib.error.HTTPError as error:
        raise RuntimeError(f"WebDriver {method} {path}: HTTP {error.code}") from error
    value = result.get("value")
    if isinstance(value, dict) and "error" in value:
        raise RuntimeError(f"WebDriver {method} {path}: {value['error']}")
    return value


def wait_for(label, predicate, seconds=30):
    deadline = time.monotonic() + seconds
    last = None
    while time.monotonic() < deadline:
        try:
            value = predicate()
            if value:
                return value
        except (RuntimeError, urllib.error.URLError, OSError) as error:
            last = error
        except subprocess.CalledProcessError as error:
            # X11 enumeration can race a GTK dialog being destroyed.
            # Retry only read-only window queries, never a sent close or click.
            # An unsuccessful query must not be treated as an empty inventory.
            args = error.cmd
            if not isinstance(args, (list, tuple)) or error.returncode != 1:
                raise
            read_query = (
                list(args) == ["xdotool", "search", "--onlyvisible", "--name", "."]
                or (len(args) == 3 and args[0] == "xdotool"
                    and args[1] in ("getwindowname", "getwindowpid"))
                or (len(args) == 4 and list(args[:2]) == ["xprop", "-id"]
                    and args[3] == "WM_TRANSIENT_FOR")
            )
            if not read_query:
                raise
            last = f"{error}; stderr={str(error.stderr)[:1000]}"
        time.sleep(0.25)
    raise RuntimeError(f"Timed out: {label}; last error={last}")


class Session:
    def __init__(self, application, driver, environment, log):
        self.application = application
        self.driver = driver
        self.environment = environment
        self.log = log
        self.process = None
        self.session_id = None

    def __enter__(self):
        self.stream = self.log.open("wb")
        try:
            self.process = subprocess.Popen(
                [self.driver], env=self.environment,
                stdout=self.stream, stderr=subprocess.STDOUT,
                start_new_session=True,
            )
            def ready():
                if self.process.poll() is not None:
                    raise RuntimeError("tauri-driver exited")
                native = request("GET", "/status", base_url=NATIVE_URL, timeout=3)
                proxy = request("GET", "/status", timeout=3)
                return native.get("ready") is True and proxy.get("ready") is True
            wait_for("native and intermediary driver readiness", ready, 30)
            print("Creating native WebDriver session", flush=True)
            result = request("POST", "/session", {
                "capabilities": {"alwaysMatch": {
                    "browserName": "wry",
                    "tauri:options": {"application": str(self.application)}
                }, "firstMatch": [{}]}
            }, timeout=SESSION_TIMEOUT_SECONDS)
            self.session_id = result["sessionId"]
            print("Native WebDriver session created", flush=True)
            return self
        except BaseException:
            self.__exit__(None, None, None)
            print(self.log.read_text(encoding="utf-8", errors="replace")[-16000:], flush=True)
            raise

    def __exit__(self, exc_type, exc, tb):
        try:
            if self.session_id is not None:
                request("DELETE", f"/session/{self.session_id}")
        except (RuntimeError, OSError):
            if exc_type is None:
                raise
        finally:
            if self.process is not None:
                try:
                    os.killpg(self.process.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
                try:
                    self.process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    os.killpg(self.process.pid, signal.SIGKILL)
                    self.process.wait(timeout=10)
            self.stream.close()

    def force_terminate(self):
        # Test-only synthetic session: bypass graceful close to simulate a crash.
        if self.process is None:
            raise RuntimeError("No process to terminate")
        os.killpg(self.process.pid, signal.SIGKILL)
        self.process.wait(timeout=10)
        self.session_id = None

    def command(self, method, path, payload=None):
        return request(method, f"/session/{self.session_id}{path}", payload)

    def elements(self, selector):
        return self.command("POST", "/elements", {
            "using": "css selector", "value": selector,
        })

    def element(self, selector):
        return wait_for(selector, lambda: next(iter(self.elements(selector)), None))[ELEMENT_KEY]

    def click(self, selector):
        self.command("POST", f"/element/{self.element(selector)}/click", {})

    def execute(self, script, *args):
        return self.command("POST", "/execute/sync", {"script": script, "args": list(args)})

    def value(self, reference="A1"):
        selector = CELL.replace("A1", reference)
        return self.execute("return document.querySelector(arguments[0])?.value ?? null;", selector)

    def enter_cell(self, reference, value):
        element = self.element(CELL.replace("A1", reference))
        self.command("POST", f"/element/{element}/click", {})
        self.command("POST", f"/element/{element}/value", {
            "text": value + "\ue007", "value": list(value + "\ue007")
        })
        wait_for(f"committed {reference}", lambda: self.value(reference) == value
                 and self.execute("return document.activeElement?.getAttribute('aria-label') !== arguments[0];", reference))

    def check_formula(self):
        self.click(CELL.replace("A1", "C1"))
        wait_for("formula evaluates to 51", lambda: self.execute(
            "const node = document.querySelector('.sheet-formula-bar__evaluated'); "
            "return !!node && node.textContent.trim().endsWith(': 51');"))

    def enabled(self, selector):
        return self.execute(
            "const e = document.querySelector(arguments[0]); return !!e && !e.disabled;",
            selector,
        )

    def open_sheet(self):
        self.click(".start-center__module-card--sheet")

    def screenshot(self, path):
        data = base64.b64decode(self.command("GET", "/screenshot"), validate=True)
        if not data.startswith(b"\x89PNG\r\n\x1a\n"):
            raise RuntimeError("WebDriver screenshot is not PNG")
        path.write_bytes(data)


def cancel_sheet_close(session, evidence, name):
    parent, pid = owned_parent(session.application)
    request_close(session.application, parent, pid)
    choose_close(parent, pid, SHEET_MESSAGES, CANCEL_BUTTONS, evidence, name, wait_for)
    wait_for("Office still alive after cancel",
             lambda: owned_parent(session.application) == (parent, pid))
    return parent, pid


def check_cross_module_close(session, evidence, report):
    # Recovered Sheet is dirty. First cancel while Sheet is visible.
    cancel_sheet_close(session, evidence, "sheet-dirty-cancel")
    wait_for("cancel preserves recovered cells",
             lambda: session.value() == MARKER and session.value("B1") == NUMBER)
    report["checks"].append("native_sheet_dirty_close_cancel_preserves_cells")
    session.screenshot(evidence / "sheet-dirty-cancel.png")

    session.click(HOME_BUTTON)
    session.click(".start-center__module-card--writer")
    editor = session.element(EDITOR)
    session.command("POST", f"/element/{editor}/click", {})
    session.command("POST", f"/element/{editor}/value",
                    {"text": WRITER_MARKER, "value": list(WRITER_MARKER)})
    def writer_text():
        return session.execute("return document.querySelector(arguments[0])?.textContent;", EDITOR)
    wait_for("Writer text", lambda: writer_text() == WRITER_MARKER)

    # The hidden Sheet must still veto a close even when Writer is visible.
    parent, pid = cancel_sheet_close(session, evidence, "hidden-sheet-cancel")
    wait_for("hidden Sheet cancel preserves Writer", lambda: writer_text() == WRITER_MARKER)
    report["checks"].append("native_hidden_dirty_sheet_veto_from_writer")

    # Approving Sheet is not sufficient: Writer gets its own decision.
    request_close(session.application, parent, pid)
    choose_close(parent, pid, SHEET_MESSAGES, CONFIRM_BUTTONS, evidence, "sheet-confirm", wait_for)
    choose_close(parent, pid, WRITER_MESSAGES, CANCEL_BUTTONS, evidence, "writer-cancel", wait_for)
    wait_for("Writer cancel preserves text", lambda: writer_text() == WRITER_MARKER)
    session.click(HOME_BUTTON)
    session.open_sheet()
    try:
        wait_for("Writer cancel preserves hidden Sheet",
                 lambda: session.value() == MARKER and session.value("B1") == NUMBER
                 and session.value("C1") == FORMULA)
        session.check_formula()
    except Exception:
        session.screenshot(evidence / "sheet-return-failure.png")
        report["sheet_return_observed"] = {
            "recovery_panel": bool(session.elements(".sheet-recovery-panel")),
            "grid": bool(session.elements(".sheet-grid")),
            "cells": {ref: session.value(ref) for ref in ("A1", "B1", "C1")},
        }
        raise
    report["checks"].append("native_sheet_approval_writer_cancel_preserves_both")
    session.screenshot(evidence / "cross-module-cancel.png")

    # Both explicit approvals are required for graceful native close.
    request_close(session.application, parent, pid)
    choose_close(parent, pid, SHEET_MESSAGES, CONFIRM_BUTTONS, evidence, "sheet-final-confirm", wait_for)
    choose_close(parent, pid, WRITER_MESSAGES, DISCARD_BUTTONS, evidence, "writer-final-discard", wait_for)
    wait_for("verified Office native window gone", lambda: parent not in visible_windows())
    wait_for("verified Office executable exited", lambda: not Path(f"/proc/{pid}/exe").exists())
    session.session_id = None
    report["checks"].append("native_both_module_approvals_graceful_exit")


def check_active_draft_close(session, evidence, report):
    session.open_sheet()
    wait_for("fresh blank cell", lambda: session.value() == "")
    editor = session.element(CELL)
    session.command("POST", f"/element/{editor}/click", {})
    session.command("POST", f"/element/{editor}/value", {"text": DRAFT, "value": list(DRAFT)})
    wait_for("uncommitted draft before close", lambda: session.value() == DRAFT
             and not session.enabled(UNDO)
             and session.execute("return document.activeElement?.getAttribute('aria-label') === 'A1';"))
    cancel_sheet_close(session, evidence, "active-draft-cancel")
    wait_for("cancel retains draft text", lambda: session.value() == DRAFT)
    report["checks"].append("native_active_sheet_draft_cancel_preserves_text")
    session.screenshot(evidence / "active-draft-cancel.png")


def snapshot_pair(root):
    directory = root / "turkuaz-office" / "recovery" / "sheet"
    for metadata in directory.glob("snapshot-*.yml"):
        package = metadata.with_suffix(".tko")
        if not package.is_file():
            continue
        package_bytes, metadata_bytes = package.read_bytes(), metadata.read_bytes()
        proof = verify_snapshot(package_bytes, metadata_bytes, EXPECTED_REVISION, EXPECTED_CELLS)
        if proof is not None:
            if metadata.stem != f"snapshot-{proof['snapshot_id']}":
                raise ValueError("Recovery metadata filename mismatch")
            return package_bytes, metadata_bytes, proof
    return None


def run(application, evidence, driver):
    report = {
        "kind": "linux-native-webview-smoke",
        "application_sha256": hashlib.file_digest(application.open("rb"), "sha256").hexdigest(),
        "commit": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
        "pr_head_sha": os.environ.get("PR_HEAD_SHA") or None,
        "run_id": os.environ.get("GITHUB_RUN_ID"),
        "run_attempt": os.environ.get("GITHUB_RUN_ATTEMPT"),
        "checks": [],
        "status": "failed",
    }
    try:
        with tempfile.TemporaryDirectory(prefix="sheet-native-smoke-") as temp:
            root = Path(temp)
            environment = os.environ.copy()
            # CI/Xvfb only: no production graphics configuration changes.
            environment.update({
                "GDK_BACKEND": "x11",
                "LIBGL_ALWAYS_SOFTWARE": "1",
                "WEBKIT_DISABLE_DMABUF_RENDERER": "1",
                "WEBKIT_DISABLE_COMPOSITING_MODE": "1",
                "RUST_BACKTRACE": "1",
            })
            state = root / "state"
            for key, folder in {
                "XDG_STATE_HOME": state, "XDG_DATA_HOME": root / "data",
                "XDG_CACHE_HOME": root / "cache", "XDG_CONFIG_HOME": root / "config",
            }.items():
                folder.mkdir()
                environment[key] = str(folder)
            with Session(application, driver, environment, evidence / "first-driver.log") as first:
                first.open_sheet()
                wait_for("blank native cell", lambda: first.value() == "")
                report["checks"].append("native_sheet_open")
                element = first.element(CELL)
                first.command("POST", f"/element/{element}/click", {})
                first.command("POST", f"/element/{element}/value", {
                    "text": MARKER + "\ue007", "value": list(MARKER + "\ue007")
                })
                wait_for("canonical undo available", lambda: first.enabled(UNDO))
                wait_for("committed cell value", lambda: first.value() == MARKER)
                report["checks"].append("native_cell_commit")
                first.click(".sheet-menubar .sheet-menu:nth-child(2) > summary")
                first.click(UNDO)
                wait_for("undo cleared cell", lambda: first.value() == "" and first.enabled(REDO))
                report["checks"].append("canonical_undo")
                # Native details can remain open after a command; open only if needed.
                if not first.execute("return document.querySelector(arguments[0]).open;", ".sheet-menubar .sheet-menu:nth-child(2)"):
                    first.click(".sheet-menubar .sheet-menu:nth-child(2) > summary")
                first.click(REDO)
                wait_for("redo restored cell", lambda: first.value() == MARKER and first.enabled(UNDO))
                report["checks"].append("canonical_redo")
                first.enter_cell("B1", NUMBER)
                first.enter_cell("C1", FORMULA)
                first.check_formula()
                report["checks"].append("native_typed_number_and_formula")
                # Read-only print projection from the installed binary; no physical print job.
                first.click('[data-quick-action="preview"]')
                wait_for("Sheet print preview with formula result", lambda: first.execute("""
                    const cells = Array.from(document.querySelectorAll(".sheet-print-page tbody td"));
                    return cells.length === 3
                        && cells[0].textContent.replace(/\\n/g, "") === arguments[0]
                        && Number(cells[1].textContent) === 25.5
                        && Number(cells[2].textContent) === 51
                        && getComputedStyle(document.querySelector(".sheet-print-page")).backgroundColor === "rgb(255, 255, 255)";
                """, MARKER))
                first.screenshot(evidence / "sheet-print-preview.png")
                first.execute("""
                    const choice = document.querySelector(".sheet-print-preview__orientation select");
                    choice.value = "portrait";
                    choice.dispatchEvent(new Event("change", {bubbles: true}));
                """)
                wait_for("portrait preview repaginated", lambda: first.execute("""
                    const page = document.querySelector(".sheet-print-page");
                    if (!page) return false;
                    const rect = page.getBoundingClientRect();
                    return rect.height > rect.width && page.querySelectorAll("tbody td").length === 3;
                """))
                first.screenshot(evidence / "sheet-print-portrait.png")
                report["checks"].append("native_sheet_print_orientation")
                first.click(".sheet-print-preview__actions button:last-child")
                wait_for("print preview closed without modifying cells", lambda:
                         not first.elements(".sheet-print-preview") and first.value("C1") == FORMULA)
                report["checks"].append("native_sheet_print_preview_canonical_values")
                first.click('[data-quick-action="pdf"]')
                wait_for("PDF printer preview ready", lambda: first.elements(".sheet-print-page"))
                first.screenshot(evidence / "sheet-pdf-printer-preview.png")
                first.click(".sheet-print-preview__actions button:last-child")
                wait_for("PDF printer preview closed", lambda: not first.elements(".sheet-print-preview"))
                report["checks"].append("native_sheet_pdf_printer_preview")
                package, metadata, proof = wait_for("autosave typed TKO and metadata", lambda: snapshot_pair(state), 90)
                (evidence / "recovery.tko").write_bytes(package)
                (evidence / "recovery.yml").write_bytes(metadata)
                report["recovery_evidence"] = proof
                first.screenshot(evidence / "sheet-before-restart.png")
                report["checks"].append("periodic_autosave_on_disk")
                first.force_terminate()
            with Session(application, driver, environment, evidence / "restart-driver.log") as second:
                second.open_sheet()
                wait_for("startup recovery panel", lambda: second.elements(".sheet-recovery-panel"))
                second.screenshot(evidence / "recovery-panel.png")
                second.click(".sheet-recovery-panel .writer-recovery__item button")
                wait_for("restored cell", lambda: second.value() == MARKER)
                report["checks"].append("restart_recovery_restored_cell")
                wait_for("restored numeric and formula cells",
                         lambda: second.value("B1") == NUMBER and second.value("C1") == FORMULA)
                second.check_formula()
                second.screenshot(evidence / "sheet-restored.png")
                report["checks"].append("restart_recovery_restored_number_formula_and_evaluation")
                check_cross_module_close(second, evidence, report)
            # Fresh profile so draft-only acceptance cannot depend on dirty recovery.
            draft_environment = environment.copy()
            for key in ("XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_CONFIG_HOME"):
                folder = root / ("draft-" + key.lower())
                folder.mkdir()
                draft_environment[key] = str(folder)
            with Session(application, driver, draft_environment, evidence / "draft-driver.log") as third:
                check_active_draft_close(third, evidence, report)
                third.force_terminate()
            report["status"] = "passed"
    except Exception as error:
        report["failure"] = {"type": type(error).__name__, "message": str(error)}
        raise
    finally:
        (evidence / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--application", type=Path, required=True)
    parser.add_argument("--evidence", type=Path, required=True)
    args = parser.parse_args()
    driver = shutil.which("tauri-driver")
    if driver is None:
        raise RuntimeError("tauri-driver is required")
    application = args.application.resolve(strict=True)
    args.evidence.mkdir(parents=True, exist_ok=True)
    run(application, args.evidence.resolve(), driver)


if __name__ == "__main__":
    main()
