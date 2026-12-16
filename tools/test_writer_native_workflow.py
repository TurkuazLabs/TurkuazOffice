# Dosya Yolu: REPO_ROOT/tools/test_writer_native_workflow.py
# Amac: Native dialog seciminin guvenli pencere kontratini test eder
# Modul - FileType: Test - Python
# Version: 0.1.6
# Aciklama: Sentetik X11 sahiplik ve belirsizlik negatif fixture testleri
# Bagimli Oldugu Katman: Test -> Tool
import unittest
from pathlib import Path
from unittest.mock import patch
from writer_native_workflow import (transient_owner, owned_dialog, enter_path, chooser_closed,
                                    expected_writer_state, MARKER, find_open_dialog)


class DialogTests(unittest.TestCase):
    def test_parse_transient_owner(self):
        self.assertEqual(transient_owner('WM_TRANSIENT_FOR(WINDOW): window id # 0x100'), 256)

    def test_missing_owner(self):
        self.assertIsNone(transient_owner('WM_TRANSIENT_FOR: not found.'))

    def test_only_new_owned_dialog(self):
        props = {2: 'window id # 0x100', 3: 'window id # 0x100', 4: 'window id # 0x200'}
        self.assertEqual(owned_dialog({2, 3, 4}, {2}, 256, props.__getitem__), 3)

    def test_unrelated_dialog_ignored(self):
        self.assertIsNone(owned_dialog({4}, set(), 256, lambda _: 'window id # 0x200'))

    def test_multiple_matches_fail(self):
        with self.assertRaisesRegex(ValueError, 'Ambiguous'):
            owned_dialog({3, 4}, set(), 256, lambda _: 'window id # 0x100')


    def test_open_accepts_unowned_same_process(self):
        self.assertEqual(find_open_dialog({2, 3}, {2}, 256, 123,
                         lambda _: 'WM_TRANSIENT_FOR: not found.',
                         lambda _: 'Open File', lambda _: 123), 3)

    def test_open_rejects_other_process(self):
        self.assertIsNone(find_open_dialog({3}, set(), 256, 123,
                          lambda _: 'WM_TRANSIENT_FOR: not found.',
                          lambda _: 'Open File', lambda _: 456))

    def test_open_rejects_other_parent(self):
        self.assertIsNone(find_open_dialog({3}, set(), 256, 123,
                          lambda _: 'window id # 0x200',
                          lambda _: 'Open File', lambda _: 123))

    def test_open_rejects_wrong_title_and_old_window(self):
        self.assertIsNone(find_open_dialog({2, 3}, {2}, 256, 123,
                          lambda _: 'WM_TRANSIENT_FOR: not found.',
                          lambda window: 'Open File' if window == 2 else 'Warning', lambda _: 123))

    def test_open_rejects_ambiguous_matches(self):
        with self.assertRaisesRegex(ValueError, 'Ambiguous'):
            find_open_dialog({3, 4}, set(), 256, 123,
                             lambda _: 'WM_TRANSIENT_FOR: not found.',
                             lambda _: 'Open File', lambda _: 123)

    def exercise_path(self, mode, focus=3, dialog_pid=123):
        sent = []

        def fake_command(*args):
            if args[0] == 'xprop':
                return 'WM_TRANSIENT_FOR(WINDOW): window id # 0x100'
            if args[1] == 'getwindowfocus':
                return str(focus)
            if args[1] == 'getwindowname':
                return 'Open File'
            if args[1] == 'getwindowpid':
                return str(dialog_pid)
            sent.append(args[1:])
            return ''

        with patch('writer_native_workflow.visible_windows', return_value={3}), patch(
                'writer_native_workflow.command', side_effect=fake_command), patch(
                'writer_native_workflow.time.sleep'), patch('writer_native_workflow.subprocess.run') as run:
            enter_path(3, 256, Path('/tmp/home/Writer native belge.tko'), mode, 123)
        return sent, run

    def test_save_home_and_accessibility_action(self):
        keys, run = self.exercise_path('save')
        self.assertEqual(len(keys), 1)
        self.assertEqual(keys[0][-1], 'alt+Home')
        args = run.call_args.args[0]
        self.assertTrue(args[1].endswith('writer_native_accessibility.py'))
        self.assertEqual(args[2:], ['--pid', '123', '--filename', 'Writer native belge.tko'])
        self.assertEqual(run.call_args.kwargs, {'timeout': 20, 'check': True})

    def test_open_location_and_accept(self):
        keys, run = self.exercise_path('open')
        self.assertEqual(keys[0][-1], 'ctrl+l')
        self.assertEqual(keys[2][-1], '/tmp/home/Writer native belge.tko')
        self.assertEqual(len(keys), 3)
        self.assertNotIn('Return', [key[-1] for key in keys])
        args = run.call_args.args[0]
        self.assertTrue(args[1].endswith('writer_native_accessibility.py'))
        self.assertEqual(args[2:], ['--pid', '123', '--mode', 'open', '--filename',
                                   '/tmp/home/Writer native belge.tko'])
        self.assertEqual(run.call_args.kwargs, {'timeout': 20, 'check': True})

    def test_wrong_dialog_process_rejected(self):
        with self.assertRaisesRegex(ValueError, 'process mismatch'):
            self.exercise_path('save', dialog_pid=456)

    def test_open_wrong_process_input_rejected(self):
        with self.assertRaisesRegex(ValueError, 'ownership or focus changed'):
            self.exercise_path('open', dialog_pid=456)

    def test_open_focus_changed_rejected(self):
        with self.assertRaisesRegex(ValueError, 'ownership or focus changed'):
            self.exercise_path('open', focus=4)

    def test_focus_changed_rejected(self):
        with self.assertRaisesRegex(ValueError, 'ownership or focus changed'):
            self.exercise_path('save', focus=4)

    def test_unsupported_mode_rejected(self):
        with self.assertRaisesRegex(ValueError, 'Unsupported'):
            self.exercise_path('other')

    def test_unexpected_modal_rejected(self):
        with patch('writer_native_workflow.visible_windows', return_value={3, 4, 256}), patch(
                'writer_native_workflow.command', return_value='window id # 0x3'):
            with self.assertRaisesRegex(ValueError, 'Unexpected modal'):
                chooser_closed(3, 256, {256})

    def test_chooser_closed_without_modal(self):
        with patch('writer_native_workflow.visible_windows', return_value={256}):
            self.assertTrue(chooser_closed(3, 256, {256}))

    def test_still_open_chooser_not_success(self):
        with patch('writer_native_workflow.visible_windows', return_value={3, 256}):
            self.assertFalse(chooser_closed(3, 256, {256}))


class WriterStateTests(unittest.TestCase):
    def test_exact_saved_state(self):
        self.assertTrue(expected_writer_state({'title': '/tmp/a.tko', 'paragraphs': [{'text': MARKER}]}, MARKER, '/tmp/a.tko'))

    def test_duplicate_text_rejected(self):
        self.assertFalse(expected_writer_state({'title': '/tmp/a.tko', 'paragraphs': [{'text': MARKER * 2}]}, MARKER, '/tmp/a.tko'))

    def test_extra_paragraph_rejected(self):
        self.assertFalse(expected_writer_state({'title': '/tmp/a.tko', 'paragraphs': [{'text': MARKER}, {'text': ''}]}, MARKER, '/tmp/a.tko'))

    def test_wrong_path_rejected(self):
        self.assertFalse(expected_writer_state({'title': '/tmp/b.tko', 'paragraphs': [{'text': MARKER}]}, MARKER, '/tmp/a.tko'))

    def test_blank_document_requires_editor(self):
        self.assertFalse(expected_writer_state({'title': 'Untitled', 'paragraphs': []}, ''))
        self.assertTrue(expected_writer_state({'title': 'Untitled', 'paragraphs': [{'text': ''}]}, ''))


if __name__ == '__main__':
    unittest.main()
