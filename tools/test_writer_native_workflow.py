# Dosya Yolu: REPO_ROOT/tools/test_writer_native_workflow.py
# Amac: Native dialog seciminin guvenli pencere kontratini test eder
# Modul - FileType: Test - Python
# Version: 0.1.0
# Aciklama: Sentetik X11 sahiplik ve belirsizlik negatif fixture testleri
# Bagimli Oldugu Katman: Test -> Tool
import unittest
from writer_native_workflow import transient_owner, owned_dialog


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


if __name__ == '__main__':
    unittest.main()
