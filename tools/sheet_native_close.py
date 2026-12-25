# Dosya Yolu: REPO_ROOT/tools/sheet_native_close.py
# Amac: Izole Linux CI ortaminda gercek native pencere kapatma istegi
# Modul - FileType: Test Tool - Python
# Version: 0.1.2
# Aciklama: WM_DELETE_WINDOW, surec kimligi ve sahipli GTK dialog eylemi
# Bagimli Oldugu Katman: Test -> X11 -> AT-SPI

import argparse
import ctypes as C
from contextlib import ExitStack
from pathlib import Path
from os import getpid
import json
import subprocess
import sys
import time

from writer_native_accessibility import Accessibility, ENABLED, SENSITIVE, SHOWING
from writer_native_workflow import (
    command, transient_owner, visible_windows, window_process, window_properties, window_title,
)

CLOSE_TITLES = {"Unsaved Changes", "Kaydedilmemiş Değişiklikler"}
SHEET_MESSAGES = {
    "The Sheet document contains unsaved changes or an editing draft. Unsaved data may be lost. Close anyway?",
    "Sheet belgesinde kaydedilmemiş değişiklik veya düzenleme taslağı var. Kaydedilmemiş veriler kaybolabilir. Yine de kapatılsın mı?",
}
WRITER_MESSAGES = {"Save changes to the document?", "Belgedeki değişiklikler kaydedilsin mi?"}
CANCEL_BUTTONS = {"Cancel", "İptal", "No", "Hayır"}
CONFIRM_BUTTONS = {"OK", "Yes", "Tamam", "Evet"}
DISCARD_BUTTONS = {"Don’t Save", "Don't Save", "Kaydetme"}
DIALOG_ACTIONS = {
    "sheet-cancel": (SHEET_MESSAGES, CANCEL_BUTTONS),
    "sheet-confirm": (SHEET_MESSAGES, CONFIRM_BUTTONS),
    "writer-cancel": (WRITER_MESSAGES, CANCEL_BUTTONS),
    "writer-discard": (WRITER_MESSAGES, DISCARD_BUTTONS),
}
ACTION_TIMEOUT_SECONDS = 15
WORKER_TIMEOUT_SECONDS = 30


def dialog_action_key(messages, labels):
    matches = [key for key, pair in DIALOG_ACTIONS.items() if pair == (messages, labels)]
    if len(matches) != 1:
        raise ValueError("Unsupported native close dialog decision")
    return matches[0]


class ClientMessage(C.Structure):
    _fields_ = [
        ("type", C.c_int), ("serial", C.c_ulong), ("send_event", C.c_int),
        ("display", C.c_void_p), ("window", C.c_ulong), ("message_type", C.c_ulong),
        ("format", C.c_int), ("data", C.c_long * 5),
    ]


class XEvent(C.Union):
    _fields_ = [("message", ClientMessage), ("padding", C.c_long * 24)]


def close_event(display, window, protocols, delete):
    event = XEvent()
    event.message.type = 33  # X11 ClientMessage
    event.message.display = display
    event.message.window = window
    event.message.message_type = protocols
    event.message.format = 32
    event.message.data[0] = delete
    return event


def owned_parent(application):
    matches = []
    for window in visible_windows():
        if window_title(window) != "Turkuaz Office":
            continue
        pid = window_process(window)
        if pid > 0 and Path(f"/proc/{pid}/exe").resolve(strict=True) == application:
            matches.append((window, pid))
    if len(matches) != 1:
        raise RuntimeError("Expected exactly one verified Office window")
    return matches[0]


def request_close(application, parent, pid):
    if owned_parent(application) != (parent, pid):
        raise RuntimeError("Office close target changed")
    if "WM_DELETE_WINDOW" not in command("xprop", "-id", str(parent), "WM_PROTOCOLS"):
        raise RuntimeError("Office window has no WM_DELETE_WINDOW protocol")
    lib = C.CDLL("libX11.so.6")
    for name, args, result in (
        ("XOpenDisplay", [C.c_char_p], C.c_void_p),
        ("XInternAtom", [C.c_void_p, C.c_char_p, C.c_int], C.c_ulong),
        ("XSendEvent", [C.c_void_p, C.c_ulong, C.c_int, C.c_long, C.POINTER(XEvent)], C.c_int),
        ("XSync", [C.c_void_p, C.c_int], C.c_int),
        ("XCloseDisplay", [C.c_void_p], C.c_int),
    ):
        function = getattr(lib, name)
        function.argtypes, function.restype = args, result
    display = lib.XOpenDisplay(None)
    if not display:
        raise RuntimeError("X11 display unavailable")
    try:
        protocols = lib.XInternAtom(display, b"WM_PROTOCOLS", 1)
        delete = lib.XInternAtom(display, b"WM_DELETE_WINDOW", 1)
        if not protocols or not delete:
            raise RuntimeError("X11 close atoms unavailable")
        event = close_event(display, parent, protocols, delete)
        if not lib.XSendEvent(display, parent, 0, 0, C.byref(event)):
            raise RuntimeError("X11 close request rejected")
        lib.XSync(display, 0)
    finally:
        lib.XCloseDisplay(display)


def find_dialog(windows, parent, pid, title, process, owner):
    matches = [window for window in windows - {parent}
               if title(window) in CLOSE_TITLES and process(window) == pid
               and owner(window) in (None, parent)]
    if len(matches) > 1:
        raise ValueError("Ambiguous Office close dialog")
    return matches[0] if matches else None


def current_dialog(parent, pid):
    return find_dialog(visible_windows(), parent, pid, window_title, window_process,
                       lambda window: transient_owner(window_properties(window)))


def normalized(value):
    return " ".join(value.split())


def button_label(value):
    return normalized(value).removeprefix("_")


def matching_message(values, messages):
    return bool({normalized(value) for value in values}
                .intersection(normalized(message) for message in messages))


def accessible_values(bridge, stack, obj, name, role):
    values = [name]
    if role in ("label", "text", "paragraph", "alert"):
        iface = bridge.accessible_get_text_iface(obj)
        if iface:
            text = bridge.own(stack, iface)
            length = bridge.call("text_get_character_count", text)
            if 0 < length <= 4096:
                values.append(bridge.string("text_get_text", text, 0, length))
    return values


def select_dialog_action(bridge, pid, messages, labels, diagnostic):
    with ExitStack() as stack:
        desktop = bridge.own(stack, bridge.get_desktop(0))
        apps = [obj for obj in bridge.children(stack, desktop)
                if bridge.call("accessible_get_process_id", obj) == pid]
        diagnostic.clear()
        diagnostic["matching_apps"] = len(apps)
        if len(apps) != 1:
            return False
        dialogs = []
        diagnostic["top_level"] = []
        for obj in bridge.children(stack, apps[0]):
            name = bridge.string("accessible_get_name", obj)
            role = bridge.string("accessible_get_role_name", obj)
            showing = bridge.state(stack, obj, SHOWING)
            diagnostic["top_level"].append({"name": name, "role": role, "showing": showing})
            # GTK accessibility can name a dialog by its message instead of
            # the X11 caption. X11 ownership is independently checked before
            # each action; only inspect visible modal roles or exact titles.
            if showing and (name in CLOSE_TITLES or role in ("dialog", "alert")):
                dialogs.append(obj)
        diagnostic["dialogs"] = []
        matches = []
        for dialog in dialogs:
            values, buttons, nodes = [], [], []
            diagnostic["dialogs"].append(nodes)
            for obj in bridge.descendants(stack, dialog):
                if not bridge.state(stack, obj, SHOWING):
                    continue
                name = bridge.string("accessible_get_name", obj)
                role = bridge.string("accessible_get_role_name", obj)
                fields = accessible_values(bridge, stack, obj, name, role)
                values.extend(fields)
                nodes.append({"role": role, "values": fields})
                if (button_label(name) in labels and role in ("button", "push button")
                        and bridge.state(stack, obj, ENABLED, SENSITIVE, SHOWING)):
                    buttons.append(obj)
            if matching_message(values, messages) and len(buttons) == 1:
                matches.append(buttons[0])
        diagnostic["matching_actions"] = len(matches)
        if len(matches) != 1:
            return False
        action = bridge.own(stack, bridge.accessible_get_action_iface(matches[0]))
        indices = [i for i in range(bridge.call("action_get_n_actions", action))
                   if bridge.string("action_get_name", action, i) == "click"]
        if len(indices) != 1:
            raise ValueError("Ambiguous native close dialog action")
        # An action may have reached the application even if IPC fails.
        # Do not classify an attempted click as retryable discovery.
        try:
            accepted = bridge.call("action_do_action", action, indices[0])
        except RuntimeError as error:
            raise ValueError("Native close action outcome unknown; refusing replay") from error
        if not accepted:
            raise ValueError("Native close dialog action rejected")
        return True


def run_dialog_worker(parent, pid, dialog, decision, diagnostic_path):
    # libatspi maintains process-global state. Each decision is handled
    # by a new interpreter with exactly one init/exit lifecycle.
    messages, labels = DIALOG_ACTIONS[decision]
    diagnostic = {"worker_pid": getpid()}
    bridge = Accessibility()
    if bridge.init() != 0:
        raise RuntimeError("AT-SPI initialization failed")
    try:
        bridge.set_timeout(2000, 2000)
        deadline = time.monotonic() + ACTION_TIMEOUT_SECONDS
        last = None
        while time.monotonic() < deadline:
            try:
                if current_dialog(parent, pid) != dialog:
                    raise ValueError("Native close dialog identity changed before action")
                if select_dialog_action(bridge, pid, messages, labels, diagnostic):
                    diagnostic["worker_pid"] = getpid()
                    diagnostic["decision"] = decision
                    return
            except (RuntimeError, OSError, subprocess.CalledProcessError) as error:
                last = str(error)
            time.sleep(0.25)
        raise RuntimeError(f"Native close dialog discovery timed out; last error={last}")
    finally:
        diagnostic["worker_pid"] = getpid()
        diagnostic["decision"] = decision
        diagnostic_path.write_text(json.dumps(diagnostic, ensure_ascii=False, indent=2) + "\n",
                                   encoding="utf-8")
        bridge.exit()


def invoke_dialog_worker(parent, pid, dialog, decision, diagnostic_path):
    if decision not in DIALOG_ACTIONS:
        raise ValueError("Unsupported native close dialog decision")
    # One invocation only. A failed child must never cause a second click.
    subprocess.run(
        [sys.executable, str(Path(__file__).resolve()), "--parent", str(parent),
         "--pid", str(pid), "--dialog", str(dialog), "--decision", decision,
         "--diagnostic", str(diagnostic_path)],
        timeout=WORKER_TIMEOUT_SECONDS, check=True,
    )


def choose_close(parent, pid, messages, labels, evidence, name, wait_for):
    decision = dialog_action_key(messages, labels)
    dialog = wait_for(name + " owned native dialog", lambda: current_dialog(parent, pid))
    (evidence / (name + "-dialog.txt")).write_text(
        command("xprop", "-id", str(dialog), "WM_NAME", "WM_TRANSIENT_FOR", "_NET_WM_PID"),
        encoding="utf-8",
    )
    try:
        invoke_dialog_worker(parent, pid, dialog, decision,
                             evidence / (name + "-accessibility.json"))
    except Exception:
        # Only the isolated synthetic CI display; capture before cleanup.
        try:
            subprocess.run(["scrot", str(evidence / (name + "-failure.png"))],
                           timeout=5, check=True, capture_output=True)
        except (OSError, subprocess.SubprocessError):
            pass
        raise
    wait_for(name + " dialog dismissed", lambda: dialog not in visible_windows())


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--parent", type=int, required=True)
    parser.add_argument("--pid", type=int, required=True)
    parser.add_argument("--dialog", type=int, required=True)
    parser.add_argument("--decision", choices=tuple(DIALOG_ACTIONS), required=True)
    parser.add_argument("--diagnostic", type=Path, required=True)
    args = parser.parse_args()
    if min(args.parent, args.pid, args.dialog) <= 0:
        raise ValueError("Invalid native dialog identity")
    run_dialog_worker(args.parent, args.pid, args.dialog, args.decision, args.diagnostic)


if __name__ == "__main__":
    main()
