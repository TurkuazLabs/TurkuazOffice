#!/usr/bin/env python3
# Dosya Yolu: REPO_ROOT/tools/test-office-native-webview.py
# Amac: DEB paketinden gercek Linux Tauri WebView suite smoke testi
# Modul - Test Python
# Version: 0.1.2
# Aciklama: Paket butunlugu, suite navigasyonu, Writer ve Sheet gorunum smoke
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

from writer_native_workflow import run_writer_workflow

BASE_URL = "http://127.0.0.1:4444"
ELEMENT_KEY = "element-6066-11e4-a52e-4f735466cecf"
HTTP = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def request(method, path, payload=None, *, timeout=15):
    data = None if payload is None else json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        BASE_URL + path, data=data, method=method,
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
                return request("GET", "/status")
            wait_for("driver readiness", ready, 20)
            result = request("POST", "/session", {
                "capabilities": {"alwaysMatch": {
                    "tauri:options": {"application": str(self.application)}
                }}
            }, timeout=90)
            self.session_id = result["sessionId"]
            return self
        except BaseException as error:
            self.__exit__(type(error), error, error.__traceback__)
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

    def visible(self, selector):
        elements = self.elements(selector)
        return any(self.command("GET", f"/element/{item[ELEMENT_KEY]}/displayed")
                   for item in elements)

    def screenshot(self, path):
        data = base64.b64decode(self.command("GET", "/screenshot"), validate=True)
        if not data.startswith(b"\x89PNG\r\n\x1a\n"):
            raise RuntimeError("WebDriver screenshot is not PNG")
        path.write_bytes(data)


# @dev-id TO-LINUX-DEB-WEBVIEW-001
# Only the executable extracted from the inventoried DEB is launched.
APP_PATH = "usr/bin/turkuaz-office-desktop"
HOME_VIEW = ".start-center"
HOME_BUTTON = ".office-titlebar__home"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify_payload(package, root, inventory, identity):
    for key, expected in identity.items():
        if inventory.get(key) != expected:
            raise ValueError(f"Inventory identity mismatch: {key}")
    if inventory["package"] != {
        "name": package.name, "size_bytes": package.stat().st_size,
        "sha256": digest(package),
    }:
        raise ValueError("DEB digest or size mismatch")
    application = root / APP_PATH
    if application.resolve(strict=True) != application or not application.is_file():
        raise ValueError("Unexpected extracted executable path")
    if not os.access(application, os.X_OK):
        raise ValueError("Extracted executable is not executable")
    records = [item for item in inventory["scan_files"] if item["path"] == APP_PATH]
    actual = {"path": APP_PATH, "type": "file",
              "size_bytes": application.stat().st_size, "sha256": digest(application)}
    if records != [actual]:
        raise ValueError("Extracted executable inventory mismatch")
    return application, actual["sha256"]


def run_sheet_appearance(session, evidence, report):
    """Verify the packaged WebView, not a DOM-only fixture."""
    session.click(".theme-settings > summary")
    wait_for("appearance settings", lambda: session.visible(".theme-settings select"))
    colors = {}
    for theme in ("light", "dark", "turkuaz"):
        session.execute("""
            const choice = document.querySelector(".theme-settings select");
            choice.value = arguments[0];
            choice.dispatchEvent(new Event("change", {bubbles: true}));
        """, theme)
        session.click(".theme-settings__actions button[type=submit]")
        wait_for(f"resolved appearance {theme}", lambda: session.execute(
            "return document.documentElement.dataset.officeTheme === arguments[0];", theme))
        appearance = session.execute("""
            const rail = document.querySelector(".suite-quick-actions");
            const work = document.querySelector(".sheet-workspace");
            const grid = document.querySelector(".sheet-grid");
            return {
                rail: getComputedStyle(rail).backgroundColor,
                surface: getComputedStyle(grid).backgroundColor,
                width: rail.getBoundingClientRect().width,
                railRight: rail.getBoundingClientRect().right,
                workLeft: work.getBoundingClientRect().left,
            };
        """)
        if not 52 <= appearance["width"] <= 56 or appearance["workLeft"] < appearance["railRight"] - 1:
            raise RuntimeError(f"Sheet quick action rail layout: {appearance}")
        colors[theme] = appearance["rail"]
        if theme == "turkuaz" and appearance["surface"] != "rgb(255, 255, 255)":
            raise RuntimeError(f"Turkuaz Sheet surface is not white: {appearance}")
        session.click(".theme-settings > summary")
        wait_for("closed appearance settings", lambda: not session.visible(".theme-settings select"))
        session.screenshot(evidence / f"sheet-theme-{theme}.png")
        session.click(".theme-settings > summary")
        wait_for("reopened appearance settings", lambda: session.visible(".theme-settings select")
                 and session.execute("return document.querySelector('.theme-settings select').value === arguments[0];", theme))
    if len(set(colors.values())) != 3:
        raise RuntimeError(f"Appearance palettes are not distinct: {colors}")
    report["checks"].extend(["native_sheet_theme_choices", "native_sheet_quick_actions_layout"])
    session.click(".theme-settings__actions button[type=button]")
    wait_for("automatic appearance reset", lambda: session.execute("""
        return document.querySelector(".theme-settings select").value === "auto"
            && ["light", "dark"].includes(document.documentElement.dataset.officeTheme);
    """))
    session.click(".theme-settings > summary")
    session.click(".sheet-menubar > details:nth-of-type(1) > summary")
    wait_for("open file menu", lambda: session.visible(".sheet-menu[open] > .sheet-menu__popup"))
    session.click(".sheet-menubar > details:nth-of-type(2) > summary")
    wait_for("exclusive edit menu", lambda: session.execute("""
        const menus = Array.from(document.querySelectorAll(".sheet-menu"));
        return !!menus[1].open && menus.filter(menu => menu.open).length === 1
            && menus.filter(menu => !menu.open).every(menu =>
                getComputedStyle(menu.querySelector(".sheet-menu__popup")).display === "none");
    """))
    session.screenshot(evidence / "sheet-exclusive-menu.png")
    session.click(".sheet-menubar > details:nth-of-type(2) > summary")
    wait_for("closed menus", lambda: not session.visible(".sheet-menu[open] > .sheet-menu__popup"))
    report["checks"].append("native_sheet_exclusive_menus")


def run(package, root, inventory_path, evidence, driver):
    repo = Path(__file__).resolve().parent.parent
    identity = {
        "checkout_sha": subprocess.check_output(
            ["git", "-C", str(repo), "rev-parse", "HEAD"], text=True).strip(),
        "event_sha": os.environ["GITHUB_SHA"],
        "pr_head_sha": os.environ.get("PR_HEAD_SHA") or None,
        "run_id": os.environ["GITHUB_RUN_ID"],
        "run_attempt": os.environ["GITHUB_RUN_ATTEMPT"],
    }
    report = {"kind": "linux-deb-native-webview-smoke", **identity,
              "package_sha256": digest(package),
              "inventory_sha256": digest(inventory_path),
              "checks": [], "status": "failed", "production_approved": False}
    try:
        inventory = json.loads(inventory_path.read_text(encoding="utf-8"))
        application, app_digest = verify_payload(package, root, inventory, identity)
        report["application_sha256"] = app_digest
        report["checks"].append("deb_and_executable_inventory_match")
        with tempfile.TemporaryDirectory(prefix="office-native-smoke-") as temp:
            profile = Path(temp)
            environment = os.environ.copy()
            for key, name in {
                "HOME": "home", "XDG_STATE_HOME": "state", "XDG_DATA_HOME": "data",
                "XDG_CACHE_HOME": "cache", "XDG_CONFIG_HOME": "config",
                "XDG_RUNTIME_DIR": "runtime",
            }.items():
                folder = profile / name
                folder.mkdir(mode=0o700)
                environment[key] = str(folder)
            report["stage"] = "webdriver_session"
            with Session(application, driver, environment, evidence / "driver.log") as session:
                report["stage"] = "suite_navigation"
                wait_for("visible start center", lambda: session.visible(HOME_VIEW))
                session.screenshot(evidence / "start-center.png")
                report["checks"].append("native_start_center_visible")
                for module, view in (
                    ("writer", ".writer-editor-layout"),
                    ("sheet", ".sheet-grid"),
                ):
                    session.click(f".start-center__module-card--{module}")
                    wait_for(f"visible {module}", lambda: session.visible(view))
                    session.screenshot(evidence / f"{module}.png")
                    report["checks"].append(f"native_{module}_visible")
                    if module == "writer":
                        report["stage"] = "writer_document_workflow"
                        run_writer_workflow(session, profile, evidence, report, wait_for)
                        report["stage"] = "suite_navigation"
                    else:
                        report["stage"] = "sheet_appearance_workflow"
                        run_sheet_appearance(session, evidence, report)
                        report["stage"] = "suite_navigation"
                    session.click(HOME_BUTTON)
                    wait_for("return to start center", lambda: session.visible(HOME_VIEW))
                    report["checks"].append(f"return_from_{module}")
        if digest(application) != app_digest or digest(package) != report["package_sha256"]:
            raise ValueError("Package or executable changed during runtime")
        report["checks"].append("package_and_executable_unchanged")
        report["status"] = "passed"
        report["stage"] = "complete"
        print(f"OFFICE_LINUX_DEB_NATIVE_PASS tests={len(report['checks'])}")
    except Exception as error:
        report["error_type"] = type(error).__name__
        raise
    finally:
        (evidence / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--package", required=True, type=Path)
    parser.add_argument("--root", required=True, type=Path)
    parser.add_argument("--inventory", required=True, type=Path)
    parser.add_argument("--evidence", required=True, type=Path)
    args = parser.parse_args()
    driver = shutil.which("tauri-driver")
    if driver is None:
        raise RuntimeError("tauri-driver is required")
    args.evidence.mkdir(parents=True, exist_ok=True)
    run(args.package.resolve(strict=True), args.root.resolve(strict=True),
        args.inventory.resolve(strict=True), args.evidence.resolve(), driver)


if __name__ == "__main__":
    main()
