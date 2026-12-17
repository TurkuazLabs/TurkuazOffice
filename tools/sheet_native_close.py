# Dosya Yolu: REPO_ROOT/tools/sheet_native_close.py
# Amac: Izole Linux CI ortaminda gercek native pencere kapatma istegi
# Modul - FileType: Test Tool - Python
# Version: 0.1.0
# Aciklama: WM_DELETE_WINDOW, surec kimligi ve sahipli GTK dialog eylemi
# Bagimli Oldugu Katman: Test -> X11 -> AT-SPI

import ctypes as C
from contextlib import ExitStack
from pathlib import Path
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


def select_dialog_action(bridge, pid, messages, labels):
    with ExitStack() as stack:
        desktop = bridge.own(stack, bridge.get_desktop(0))
        apps = [obj for obj in bridge.children(stack, desktop)
                if bridge.call("accessible_get_process_id", obj) == pid]
        if len(apps) != 1:
            return False
        dialogs = [obj for obj in bridge.children(stack, apps[0])
                   if bridge.string("accessible_get_name", obj) in CLOSE_TITLES
                   and bridge.state(stack, obj, SHOWING)]
        if len(dialogs) != 1:
            return False
        names, buttons = set(), []
        for obj in bridge.descendants(stack, dialogs[0]):
            if not bridge.state(stack, obj, SHOWING):
                continue
            name = bridge.string("accessible_get_name", obj)
            names.add(name)
            if (name in labels and bridge.string("accessible_get_role_name", obj) in ("button", "push button")
                    and bridge.state(stack, obj, ENABLED, SENSITIVE, SHOWING)):
                buttons.append(obj)
        if not names.intersection(messages) or len(buttons) != 1:
            return False
        action = bridge.own(stack, bridge.accessible_get_action_iface(buttons[0]))
        indices = [i for i in range(bridge.call("action_get_n_actions", action))
                   if bridge.string("action_get_name", action, i) == "click"]
        if len(indices) != 1:
            raise ValueError("Ambiguous native close dialog action")
        if not bridge.call("action_do_action", action, indices[0]):
            raise RuntimeError("Native close dialog action rejected")
        return True


def choose_close(parent, pid, messages, labels, evidence, name, wait_for):
    dialog = wait_for(name + " owned native dialog", lambda: current_dialog(parent, pid))
    (evidence / (name + "-dialog.txt")).write_text(
        command("xprop", "-id", str(dialog), "WM_NAME", "WM_TRANSIENT_FOR", "_NET_WM_PID"),
        encoding="utf-8",
    )
    bridge = Accessibility()
    if bridge.init() != 0:
        raise RuntimeError("AT-SPI initialization failed")
    try:
        bridge.set_timeout(2000, 2000)
        def accept():
            if current_dialog(parent, pid) != dialog:
                raise ValueError("Native close dialog identity changed before action")
            return select_dialog_action(bridge, pid, messages, labels)
        wait_for(name + " exact message and button", accept, 15)
    finally:
        bridge.exit()
    wait_for(name + " dialog dismissed", lambda: dialog not in visible_windows())
