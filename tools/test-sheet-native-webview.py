#!/usr/bin/env python3
# Dosya Yolu: REPO_ROOT/tools/test-sheet-native-webview.py
# Amac: Gercek Linux Tauri WebView Sheet runtime kabul smoke testi
# Modul - Test Python
# Version: 0.1.0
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
import zipfile

BASE_URL = "http://127.0.0.1:4444"
NATIVE_URL = "http://127.0.0.1:4445"
REQUEST_TIMEOUT_SECONDS = 15
SESSION_TIMEOUT_SECONDS = 120
ELEMENT_KEY = "element-6066-11e4-a52e-4f735466cecf"
CELL = 'input.sheet-grid__input[aria-label="A1"]'
UNDO = 'button[aria-keyshortcuts="Control+Z Meta+Z"]'
REDO = 'button[aria-keyshortcuts="Control+Y Meta+Y Control+Shift+Z Meta+Shift+Z"]'
MARKER = "Native Sheet recovery smoke"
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

    def value(self):
        return self.execute("return document.querySelector(arguments[0])?.value ?? null;", CELL)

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


def snapshot_pair(root):
    directory = root / "turkuaz-office" / "recovery" / "sheet"
    for metadata in directory.glob("snapshot-*.yml"):
        package = metadata.with_suffix(".tko")
        if not package.is_file():
            continue
        with zipfile.ZipFile(package) as archive:
            if set(archive.namelist()) != {"manifest.yml", "content/sheet.yml"}:
                raise RuntimeError("Unexpected recovery archive inventory")
            if archive.testzip() is not None:
                raise RuntimeError("Recovery archive CRC failed")
            if MARKER.encode("utf-8") in archive.read("content/sheet.yml"):
                return package, metadata
    return None


def run(application, evidence, driver):
    report = {
        "kind": "linux-native-webview-smoke",
        "application_sha256": hashlib.file_digest(application.open("rb"), "sha256").hexdigest(),
        "commit": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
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
                package, metadata = wait_for("autosave TKO and metadata", lambda: snapshot_pair(state), 90)
                shutil.copy2(package, evidence / "recovery.tko")
                shutil.copy2(metadata, evidence / "recovery.yml")
                first.screenshot(evidence / "sheet-before-restart.png")
                report["checks"].append("periodic_autosave_on_disk")
                first.force_terminate()
            with Session(application, driver, environment, evidence / "restart-driver.log") as second:
                second.open_sheet()
                wait_for("startup recovery panel", lambda: second.elements(".sheet-recovery-panel"))
                second.screenshot(evidence / "recovery-panel.png")
                second.click(".sheet-recovery-panel .writer-recovery__item button")
                wait_for("restored cell", lambda: second.value() == MARKER)
                second.screenshot(evidence / "sheet-restored.png")
                report["checks"].append("restart_recovery_restored_cell")
                second.force_terminate()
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
