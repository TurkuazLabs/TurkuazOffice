# Dosya Yolu: REPO_ROOT/tools/test_sheet_native_evidence.py
# Amac: Sheet recovery kanitinin pozitif ve negatif fixture testleri
# Modul - FileType: Test - Python
# Version: 0.1.0
# Aciklama: Stale revision, yanlis hucre ve kimlik uyusmazligi reddedilir
# Bagimli Oldugu Katman: Test -> Tool

import io
import unittest
import zipfile

import yaml

from sheet_native_evidence import verify_snapshot


class RecoveryEvidenceTests(unittest.TestCase):
    def fixture(self, revision=5, cell=None, manifest_id="sheet-1", duplicate=False):
        value = {"kind": "number", "number": 25.5} if cell is None else cell
        metadata = {"document_id": "sheet-1", "title": "Fixture", "recovery_revision": revision,
                    "persisted_revision": 0, "source_path": None, "schema_version": 1,
                    "created_by_app_version": "0.3.1"}
        manifest = {"document_id": manifest_id, "revision": revision, "format_version": 1,
                    "document_kind": "sheet", "schema_version": 1,
                    "created_by_app_version": "0.3.1"}
        cells = [{"address": {"row": 0, "column": 1}, "value": value}]
        if duplicate:
            cells.append(cells[0])
        content = {"id": "sheet-1", "title": "Fixture", "revision": revision,
                   "schema_version": 1, "worksheets": [{"cells": cells}]}
        stream = io.BytesIO()
        with zipfile.ZipFile(stream, "w") as archive:
            archive.writestr("manifest.yml", yaml.safe_dump(manifest))
            archive.writestr("content/sheet.yml", yaml.safe_dump(content))
        return stream.getvalue(), yaml.safe_dump(metadata).encode("utf-8")

    def verify(self, **kwargs):
        return verify_snapshot(*self.fixture(**kwargs), 5,
                               {(0, 1): {"kind": "number", "number": 25.5}})

    def test_exact_typed_cell(self):
        self.assertEqual(self.verify()["cell_count"], 1)

    def test_stale_revision_not_accepted(self):
        self.assertIsNone(self.verify(revision=4))

    def test_future_revision_rejected(self):
        with self.assertRaisesRegex(ValueError, "revision mismatch"):
            self.verify(revision=6)

    def test_text_not_number(self):
        with self.assertRaisesRegex(ValueError, "typed cells mismatch"):
            self.verify(cell={"kind": "text", "text": "25.5"})

    def test_manifest_identity_mismatch(self):
        with self.assertRaisesRegex(ValueError, "identity"):
            self.verify(manifest_id="other")

    def test_duplicate_address(self):
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            self.verify(duplicate=True)


if __name__ == "__main__":
    unittest.main()
