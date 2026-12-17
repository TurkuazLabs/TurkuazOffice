# Dosya Yolu: REPO_ROOT/tools/test_sheet_native_close.py
# Amac: Native close test hedefi ve X11 protokol kontrati
# Modul - FileType: Test - Python
# Version: 0.1.2
# Aciklama: Gercek pencere aksiyonu CI WebView testinde calisir
# Bagimli Oldugu Katman: Test -> Tool

from pathlib import Path
import runpy
import subprocess
import unittest
from unittest.mock import Mock

from sheet_native_close import button_label, close_event, find_dialog, matching_message


WAIT_FOR = runpy.run_path(str(Path(__file__).with_name("test-sheet-native-webview.py")))["wait_for"]
WINDOW_QUERY = ["xdotool", "search", "--onlyvisible", "--name", "."]


class WindowQueryTests(unittest.TestCase):
    def test_window_query_race_retries_until_observed(self):
        error = subprocess.CalledProcessError(1, WINDOW_QUERY, stderr="BadWindow")
        predicate = Mock(side_effect=[error, False, True])
        self.assertIs(WAIT_FOR("dialog dismissed", predicate, 3), True)
        self.assertEqual(predicate.call_count, 3)

    def test_persistent_query_error_is_not_absence(self):
        predicate = Mock(side_effect=subprocess.CalledProcessError(
            1, WINDOW_QUERY, stderr="display unavailable"))
        with self.assertRaisesRegex(RuntimeError, "display unavailable"):
            WAIT_FOR("dialog dismissed", predicate, 0.2)
        self.assertGreaterEqual(predicate.call_count, 1)

    def test_action_failure_is_not_retried(self):
        predicate = Mock(side_effect=subprocess.CalledProcessError(
            1, ["xdotool", "key", "Return"]))
        with self.assertRaises(subprocess.CalledProcessError):
            WAIT_FOR("native action", predicate, 3)
        self.assertEqual(predicate.call_count, 1)


class CloseTargetTests(unittest.TestCase):
    def test_x11_close_protocol_event(self):
        event = close_event(123, 45, 67, 89)
        self.assertEqual(event.message.type, 33)
        self.assertEqual(event.message.display, 123)
        self.assertEqual(event.message.window, 45)
        self.assertEqual(event.message.message_type, 67)
        self.assertEqual(event.message.format, 32)
        self.assertEqual(list(event.message.data), [89, 0, 0, 0, 0])

    def test_only_owned_dialog(self):
        titles = {1: "Turkuaz Office", 2: "Unsaved Changes",
                  3: "Unsaved Changes", 4: "Other", 5: "Unsaved Changes"}
        pids = {1: 10, 2: 10, 3: 99, 4: 10, 5: 10}
        owners = {1: None, 2: 1, 3: 1, 4: 1, 5: 999}
        self.assertEqual(find_dialog(set(titles), 1, 10, titles.get, pids.get, owners.get), 2)
        self.assertIsNone(find_dialog({1, 3, 4, 5}, 1, 10, titles.get, pids.get, owners.get))

    def test_exact_message_normalizes_whitespace_only(self):
        self.assertTrue(matching_message(["Close   anyway?\n"], {"Close anyway?"}))
        self.assertFalse(matching_message(["Other. Close anyway?"], {"Close anyway?"}))
        self.assertFalse(matching_message(["Close anyway"], {"Close anyway?"}))

    def test_gtk_button_mnemonic(self):
        self.assertEqual(button_label("_Cancel"), "Cancel")
        self.assertEqual(button_label("  No  "), "No")
        self.assertNotEqual(button_label("Cancel everything"), "Cancel")

    def test_ambiguous_dialog_fails(self):
        with self.assertRaisesRegex(ValueError, "Ambiguous"):
            find_dialog({1, 2, 3}, 1, 10, lambda _: "Unsaved Changes",
                        lambda _: 10, lambda _: 1)


if __name__ == "__main__":
    unittest.main()
