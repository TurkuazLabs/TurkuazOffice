# Dosya Yolu: REPO_ROOT/tools/test_writer_tko_evidence.py
# Amac: Writer TKO arsiv kaniti denetleyicisini test eder
# Modul - FileType: Test - Python
# Version: 0.1.0
# Aciklama: Sentetik pozitif ve negatif arsiv fixture testleri
# Bagimli Oldugu Katman: Test -> Tool
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile, ZIP_STORED
import yaml
from writer_tko_evidence import verify_document

class EvidenceTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path = Path(self.temp.name) / 'Writer belge.tko'
        self.text = 'Turkuaz Office belge ğüşİöç'
        self.m = dict(format_version=1, document_kind='writer', document_id='doc-1', revision=3, schema_version=1)
        self.c = dict(id='doc-1', revision=3, schema_version=1, sections=[{'blocks':[{'kind':'paragraph','paragraph':{'runs':[{'text':self.text[:8]},{'text':self.text[8:]}]}}]}])
    def fixture(self, extra=None, missing=False):
        with ZipFile(self.path,'w',compression=ZIP_STORED) as z:
            z.writestr('manifest.yml',yaml.safe_dump(self.m,allow_unicode=True))
            if not missing:
                z.writestr('content/writer.yml',yaml.safe_dump(self.c,allow_unicode=True))
            if extra: z.writestr(extra,'unexpected')
    def test_unicode_split_runs(self):
        self.fixture(); self.assertEqual(verify_document(self.path,self.text)['paragraph_count'],1)
    def test_mismatch(self):
        self.fixture(); self.assertRaisesRegex(ValueError,'Saved text',verify_document,self.path,'wrong')
    def test_manifest_mismatch(self):
        self.m['revision']=4; self.fixture(); self.assertRaisesRegex(ValueError,'identity',verify_document,self.path,self.text)
    def test_missing_entry(self):
        self.fixture(missing=True); self.assertRaisesRegex(ValueError,'entries',verify_document,self.path,self.text)
    def test_extra_entry(self):
        self.fixture(extra='../escape'); self.assertRaisesRegex(ValueError,'entries',verify_document,self.path,self.text)
    def test_duplicate_entry(self):
        self.fixture(extra='manifest.yml'); self.assertRaisesRegex(ValueError,'entries',verify_document,self.path,self.text)
    def test_wrong_kind(self):
        self.m['document_kind']='sheet'; self.fixture(); self.assertRaisesRegex(ValueError,'format',verify_document,self.path,self.text)
    def test_crc_failure(self):
        self.fixture(); data=self.path.read_bytes(); data=data.replace(b'Turkuaz ', b'Xurkuaz ',1); self.path.write_bytes(data)
        self.assertRaisesRegex(ValueError,'CRC',verify_document,self.path,self.text)

if __name__ == '__main__': unittest.main()
