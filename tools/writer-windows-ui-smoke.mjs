// Dosya Yolu: REPO_ROOT/tools/writer-windows-ui-smoke.mjs
// Amac: Staged Windows EXE uzerinde gercek WebView2 edit ve recovery akisini sinar.
// Modul - FileType: Test - JavaScript
// Version: 0.1.1
// Aciklama: Yalniz izole CI surecinde loopback CDP ve mevcut Writer UI kullanir.
// Bagimli Oldugu Katman: CI -> Desktop View

import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import { mkdtemp, readdir } from "node:fs/promises";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { resolve, join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

const TIMEOUT_MS = 60_000;
const COMMAND_MS = 10_000;
const POLL_MS = 150;
const LOOPBACK = "127.0.0.1";
const EDITOR = '.writer-paragraph[contenteditable="true"]';
const FIRST = "Türkçe çığ 🙂";
const SECOND = "İkinci paragraf";
const PREPARE = ["Prepare recovery copy", "Kurtarma kopyasını hazırla"];
const RECOVER = ["Recover", "Kurtar"];

async function until(label, action) {
  const deadline = Date.now() + TIMEOUT_MS;
  let last;
  while (Date.now() < deadline) {
    try {
      const value = await action();
      if (value) return value;
    } catch (error) {
      last = error;
    }
    await delay(POLL_MS);
  }
  throw new Error(label + " timed out", { cause: last });
}

async function freePort() {
  const server = createServer();
  await new Promise((ok, fail) => {
    server.once("error", fail);
    server.listen(0, LOOPBACK, ok);
  });
  const port = server.address().port;
  await new Promise((ok, fail) => server.close(error => error ? fail(error) : ok()));
  return port;
}

class Cdp {
  constructor(socket) {
    this.socket = socket;
    this.nextId = 0;
    this.pending = new Map();
    socket.addEventListener("message", event => {
      const response = JSON.parse(event.data);
      const pending = this.pending.get(response.id);
      if (!pending) return;
      this.pending.delete(response.id);
      clearTimeout(pending.timer);
      if (response.error) pending.fail(new Error(response.error.message));
      else pending.ok(response.result);
    });
    socket.addEventListener("close", () => {
      for (const pending of this.pending.values()) {
        clearTimeout(pending.timer);
        pending.fail(new Error("CDP connection closed"));
      }
      this.pending.clear();
    });
  }

  call(method, params = {}) {
    return new Promise((ok, fail) => {
      const id = ++this.nextId;
      const timer = setTimeout(() => {
        this.pending.delete(id);
        fail(new Error(method + " timed out"));
      }, COMMAND_MS);
      this.pending.set(id, { ok, fail, timer });
      try {
        this.socket.send(JSON.stringify({ id, method, params }));
      } catch (error) {
        clearTimeout(timer);
        this.pending.delete(id);
        fail(error);
      }
    });
  }

  async evaluate(expression) {
    const result = await this.call("Runtime.evaluate", { expression, returnByValue: true });
    if (result.exceptionDetails) throw new Error("UI evaluation failed: " + expression);
    return result.result.value;
  }

  close() {
    this.socket.close();
  }
}

async function start(exe, root, profile) {
  const port = await freePort();
  const child = spawn(exe, ["--module=writer"], {
    cwd: root,
    stdio: "ignore",
    env: {
      ...process.env,
      LOCALAPPDATA: root,
      WEBVIEW2_USER_DATA_FOLDER: join(root, profile),
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:
        "--remote-debugging-address=" + LOOPBACK + " --remote-debugging-port=" + port,
      TURKUAZ_OFFICE_RECOVERY_JOURNAL: "1",
    },
  });
  let spawnError;
  child.on("error", error => { spawnError = error; });
  const running = () => {
    if (spawnError) throw spawnError;
    assert.equal(child.exitCode, null, "Writer exited");
  };
  try {
    const target = await until("Writer WebView target", async () => {
      running();
      const response = await fetch("http://" + LOOPBACK + ":" + port + "/json/list", {
        signal: AbortSignal.timeout(1_500),
      });
      if (!response.ok) return false;
      return (await response.json()).find(item => {
        if (item.type !== "page" || !item.webSocketDebuggerUrl) return false;
        const page = new URL(item.url);
        return page.hostname === "tauri.localhost";
      });
    });
    const url = new URL(target.webSocketDebuggerUrl);
    assert.equal(url.protocol, "ws:");
    assert.ok([LOOPBACK, "localhost"].includes(url.hostname));
    assert.equal(url.port, String(port));
    url.hostname = LOOPBACK;
    const socket = new WebSocket(url);
    await new Promise((ok, fail) => {
      const timer = setTimeout(() => {
        socket.close();
        fail(new Error("CDP socket open timeout"));
      }, COMMAND_MS);
      socket.addEventListener("open", () => { clearTimeout(timer); ok(); }, { once: true });
      socket.addEventListener("error", () => {
        clearTimeout(timer);
        fail(new Error("CDP socket open failed"));
      }, { once: true });
    });
    return { child, cdp: new Cdp(socket) };
  } catch (error) {
    stop({ child });
    throw error;
  }
}

function stop(session) {
  if (!session) return;
  session.cdp?.close();
  const child = session.child;
  if (child.pid && child.exitCode === null) {
    execFileSync("taskkill.exe", ["/PID", String(child.pid), "/T", "/F"], {
      stdio: "ignore", timeout: COMMAND_MS,
    });
  }
}

const query = JSON.stringify(EDITOR);
const texts = cdp => cdp.evaluate(
  "Array.from(document.querySelectorAll(" + query + "), e => e.textContent)"
);
const status = cdp => cdp.evaluate(
  "Array.from(document.querySelectorAll('.writer-statusbar span'), e => e.textContent.trim())"
);
async function revision(cdp) {
  const values = await status(cdp);
  const match = values.map(value => /^(?:Revision|Revizyon): (\d+)$/.exec(value)).find(Boolean);
  return match ? Number(match[1]) : -1;
}
async function focusEnd(cdp, index) {
  assert.equal(await cdp.evaluate(
    "(() => { const e = document.querySelectorAll(" + query + ")[" + index + "];" +
    "if (!e) return false; e.focus(); const range = document.createRange();" +
    "range.selectNodeContents(e); range.collapse(false); const s = getSelection();" +
    "s.removeAllRanges(); s.addRange(range); return document.activeElement === e; })()"
  ), true);
}
async function historyShortcut(cdp, key, virtualKey) {
  const code = "Key" + key.toUpperCase();
  await cdp.call("Input.dispatchKeyEvent", {
    type: "rawKeyDown", key, code, modifiers: 2, windowsVirtualKeyCode: virtualKey,
  });
  await cdp.call("Input.dispatchKeyEvent", {
    type: "keyUp", key, code, modifiers: 2, windowsVirtualKeyCode: virtualKey,
  });
}

async function clickButton(cdp, labels, last = false) {
  const expression = "(() => { const items = Array.from(document.querySelectorAll('.writer-recovery button'))" +
    ".filter(e => !e.disabled && " + JSON.stringify(labels) + ".includes(e.textContent.trim()));" +
    "const e = items[" + (last ? "items.length-1" : "0") + "];" +
    "if (!e) return null; e.scrollIntoView({block:'center'}); const r=e.getBoundingClientRect();" +
    "return {x:r.x+r.width/2,y:r.y+r.height/2}; })()";
  const point = await until("Recovery action " + labels[0], () => cdp.evaluate(expression));
  await cdp.call("Input.dispatchMouseEvent", { type: "mousePressed", ...point, button: "left", clickCount: 1 });
  await cdp.call("Input.dispatchMouseEvent", { type: "mouseReleased", ...point, button: "left", clickCount: 1 });
}

async function main() {
  assert.equal(process.platform, "win32", "Windows runner required");
  assert.ok(process.argv[2], "Staged EXE path required");
  const exe = resolve(process.argv[2]);
  const root = await mkdtemp(join(tmpdir(), "turkuaz-writer-ui-"));
  let session;
  try {
    session = await start(exe, root, "webview-first");
    const cdp = session.cdp;
    await until("Blank Writer editor", async () => (await texts(cdp)).length === 1 && await revision(cdp) === 0);
    await focusEnd(cdp, 0);
    await cdp.call("Input.insertText", { text: FIRST });
    await until("Acknowledged Unicode edit", async () =>
      (await texts(cdp))[0] === FIRST && await revision(cdp) >= 1);
    await focusEnd(cdp, 0);
    await cdp.call("Input.dispatchKeyEvent", {
      type: "rawKeyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13,
    });
    await cdp.call("Input.dispatchKeyEvent", {
      type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13,
    });
    await until("Acknowledged paragraph split", async () =>
      (await texts(cdp)).length === 2 && await revision(cdp) >= 2);
    await focusEnd(cdp, 1);
    await cdp.call("Input.insertText", { text: SECOND });
    const typedRevision = await until("Acknowledged second paragraph", async () => {
      const actual = await texts(cdp);
      const rev = await revision(cdp);
      return actual.length === 2 && actual[0] === FIRST && actual[1] === SECOND && rev >= 3 ? rev : false;
    });
    await focusEnd(cdp, 1);
    await historyShortcut(cdp, "z", 90);
    const undoRevision = await until("Acknowledged undo", async () => {
      const actual = await texts(cdp);
      const rev = await revision(cdp);
      return actual.length === 2 && actual[0] === FIRST && actual[1] === "" && rev > typedRevision
        ? rev : false;
    });
    await focusEnd(cdp, 1);
    await historyShortcut(cdp, "y", 89);
    const finalRevision = await until("Acknowledged redo", async () => {
      const actual = await texts(cdp);
      const rev = await revision(cdp);
      return actual.length === 2 && actual[0] === FIRST && actual[1] === SECOND && rev > undoRevision
        ? rev : false;
    });
    console.log("PASS: WebView2 undo and redo acknowledged", undoRevision, finalRevision);
    const journal = join(root, "TurkuazLabs", "TurkuazOffice", "writer-journal-preview");
    await until("Published journal receipt", async () => {
      const segments = await readdir(journal, { withFileTypes: true });
      for (const segment of segments.filter(entry => entry.isDirectory())) {
        if ((await readdir(join(journal, segment.name))).includes("journal-" + finalRevision + ".head.yml")) return true;
      }
      return false;
    });
    console.log("PASS: WebView2 Unicode typing, Enter split and acknowledged journal revision", finalRevision);
    stop(session);
    session = null;

    session = await start(exe, root, "webview-restart");
    await clickButton(session.cdp, PREPARE);
    await until("Journal preparation completed", async () =>
      await session.cdp.evaluate("!Array.from(document.querySelectorAll('.writer-recovery button')).some(e => " +
        JSON.stringify(PREPARE) + ".includes(e.textContent.trim()))"));
    // Prepared copy is appended after any ordinary startup snapshots.
    await clickButton(session.cdp, RECOVER, true);
    await until("Recovered editor exact revision and paragraphs", async () => {
      const actual = await texts(session.cdp);
      return actual.length === 2 && actual[0] === FIRST && actual[1] === SECOND &&
        await revision(session.cdp) === finalRevision;
    });
    assert.deepEqual(await texts(session.cdp), [FIRST, SECOND]);
    console.log("PASS: restart, journal Prepare/Recover UI and exact restored paragraphs");
  } finally {
    stop(session);
    // Hosted runner owns this disposable directory; never remove user state.
  }
}

await main();
