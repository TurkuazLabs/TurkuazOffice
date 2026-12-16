# Dosya Yolu: REPO_ROOT/tools/writer_native_accessibility.py
# Amac: GTK dosya secicisinin dogrulanmis Save/Open eylemini AT-SPI ile kontrol eder
# Modul - FileType: Test - Python
# Version: 0.1.2
# Aciklama: Izole CI surecinde PID, dialog, metin ve etkin dugme kontrati
# Bagimli Oldugu Katman: Test -> AT-SPI -> GTK
import argparse
import ctypes as C
from contextlib import ExitStack
import time

P = C.c_void_p
I = C.c_int
ERROR = C.POINTER(P)
# Official Atspi.StateType values; libatspi ABI 2.0.
EDITABLE, ENABLED, FOCUSED, SENSITIVE, SHOWING = 7, 8, 12, 24, 25
MAX_NODES = 512


class Accessibility:
    def __init__(self):
        self.lib = C.CDLL('libatspi.so.0')
        self.glib = C.CDLL('libglib-2.0.so.0')
        self.gobject = C.CDLL('libgobject-2.0.so.0')
        self.glib.g_free.argtypes = [P]
        self.glib.g_free.restype = None
        self.glib.g_error_free.argtypes = [P]
        self.glib.g_error_free.restype = None
        self.gobject.g_object_unref.argtypes = [P]
        self.gobject.g_object_unref.restype = None
        self.bind('init', [], I)
        self.bind('exit', [], I)
        self.bind('set_timeout', [I, I], None)
        self.bind('get_desktop', [I], P)
        for name, args, result in (
            ('accessible_get_child_count', [P, ERROR], I),
            ('accessible_get_child_at_index', [P, I, ERROR], P),
            ('accessible_get_process_id', [P, ERROR], C.c_uint),
            ('accessible_get_name', [P, ERROR], P),
            ('accessible_get_role_name', [P, ERROR], P),
            ('accessible_get_state_set', [P], P),
            ('state_set_contains', [P, I], I),
            ('accessible_clear_cache', [P], None),
            ('accessible_get_text_iface', [P], P),
            ('accessible_get_component_iface', [P], P),
            ('component_grab_focus', [P, ERROR], I),
            ('accessible_get_editable_text_iface', [P], P),
            ('editable_text_set_text_contents', [P, C.c_char_p, ERROR], I),
            ('text_get_character_count', [P, ERROR], I),
            ('text_get_text', [P, I, I, ERROR], P),
            ('accessible_get_action_iface', [P], P),
            ('action_get_n_actions', [P, ERROR], I),
            ('action_get_name', [P, I, ERROR], P),
            ('action_do_action', [P, I, ERROR], I),
        ):
            self.bind(name, args, result)

    def bind(self, name, args, result):
        fn = getattr(self.lib, 'atspi_' + name)
        fn.argtypes, fn.restype = args, result
        setattr(self, name, fn)

    def call(self, name, *args):
        error = P()
        value = getattr(self, name)(*args, C.byref(error))
        if error.value:
            self.glib.g_error_free(error)
            raise RuntimeError('AT-SPI call failed: ' + name)
        return value

    def string(self, name, *args):
        value = self.call(name, *args)
        if not value:
            raise RuntimeError('AT-SPI string unavailable: ' + name)
        try:
            return C.string_at(value).decode('utf-8')
        finally:
            self.glib.g_free(value)

    def own(self, stack, value):
        if not value:
            raise RuntimeError('AT-SPI object unavailable')
        stack.callback(self.gobject.g_object_unref, value)
        return value

    def children(self, stack, obj):
        count = self.call('accessible_get_child_count', obj)
        if not 0 <= count <= MAX_NODES:
            raise RuntimeError('AT-SPI child count outside test limit')
        return [self.own(stack, self.call('accessible_get_child_at_index', obj, i))
                for i in range(count)]

    def state(self, stack, obj, *required):
        self.accessible_clear_cache(obj)
        states = self.own(stack, self.accessible_get_state_set(obj))
        return all(self.state_set_contains(states, item) for item in required)

    def descendants(self, stack, root):
        pending = [root]
        count = 0
        while pending:
            obj = pending.pop()
            count += 1
            if count > MAX_NODES:
                raise RuntimeError('AT-SPI tree exceeds test limit')
            yield obj
            pending.extend(self.children(stack, obj))

    def accept(self, pid, title, expected, mode='save'):
        if mode not in ('save', 'open'):
            raise ValueError('Unsupported chooser mode')
        button_name = 'Save' if mode == 'save' else 'Open'
        with ExitStack() as stack:
            desktop = self.own(stack, self.get_desktop(0))
            apps = [obj for obj in self.children(stack, desktop)
                    if self.call('accessible_get_process_id', obj) == pid]
            if len(apps) != 1:
                return False
            dialogs = [obj for obj in self.children(stack, apps[0])
                       if self.string('accessible_get_name', obj) == title
                       and self.string('accessible_get_role_name', obj) == 'file chooser'
                       and self.state(stack, obj, SHOWING)]
            if len(dialogs) != 1:
                return False
            entries, buttons = [], []
            for obj in self.descendants(stack, dialogs[0]):
                role = self.string('accessible_get_role_name', obj)
                if mode == 'save' and role == 'panel' and self.state(stack, obj, SHOWING):
                    siblings = self.children(stack, obj)
                    labels = [item for item in siblings
                              if self.string('accessible_get_role_name', item) == 'label'
                              and self.string('accessible_get_name', item) == 'Name:'
                              and self.state(stack, item, SHOWING)]
                    if len(labels) == 1:
                        entries.extend(item for item in siblings
                                       if self.string('accessible_get_role_name', item) == 'text'
                                       and self.state(stack, item, EDITABLE, ENABLED, SENSITIVE, SHOWING))
                if (mode == 'open' and role in ('text', 'entry') and
                        self.state(stack, obj, EDITABLE, ENABLED, SENSITIVE, SHOWING, FOCUSED)):
                    entries.append(obj)
                if role in ('button', 'push button') and self.string('accessible_get_name', obj) == button_name and self.state(stack, obj, SHOWING):
                    buttons.append(obj)
            if len(entries) != 1 or len(buttons) != 1:
                return False
            entry = entries[0]
            if not self.state(stack, entry, FOCUSED):
                if mode == 'open':
                    return False
                component = self.own(stack, self.accessible_get_component_iface(entry))
                if not self.call('component_grab_focus', component):
                    raise RuntimeError('GTK Name focus rejected')
                return False
            text = self.own(stack, self.accessible_get_text_iface(entry))
            length = self.call('text_get_character_count', text)
            if not 0 <= length <= 4096:
                raise ValueError('GTK filename length outside test limit')
            if self.string('text_get_text', text, 0, length) != expected:
                if mode == 'open':
                    return False
                editor = self.own(stack, self.accessible_get_editable_text_iface(entry))
                if not self.call('editable_text_set_text_contents', editor, expected.encode('utf-8')):
                    raise RuntimeError('GTK Name edit rejected')
                return False
            if not self.state(stack, buttons[0], ENABLED, SENSITIVE, SHOWING):
                return False
            action = self.own(stack, self.accessible_get_action_iface(buttons[0]))
            indices = [i for i in range(self.call('action_get_n_actions', action))
                       if self.string('action_get_name', action, i) == 'click']
            if len(indices) != 1:
                raise ValueError('GTK chooser action is ambiguous or unavailable')
            if not self.call('action_do_action', action, indices[0]):
                raise RuntimeError('GTK chooser action was rejected')
            return True


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--pid', type=int, required=True)
    parser.add_argument('--filename', required=True)
    parser.add_argument('--mode', choices=('save', 'open'), default='save')
    args = parser.parse_args()
    bridge = Accessibility()
    if bridge.init() != 0:
        raise RuntimeError('AT-SPI initialization failed')
    try:
        bridge.set_timeout(2000, 2000)
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline:
            title = 'Save File' if args.mode == 'save' else 'Open File'
            if bridge.accept(args.pid, title, args.filename, args.mode):
                print(f'GTK_{args.mode.upper()}_ENABLED_ACTION_PASS')
                return
            time.sleep(0.2)
        raise RuntimeError('GTK verified text field or enabled chooser button not available')
    finally:
        bridge.exit()


if __name__ == '__main__':
    main()
