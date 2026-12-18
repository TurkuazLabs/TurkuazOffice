# Dosya Yolu: REPO_ROOT/tools/writer_tko_evidence.py
# Amac: Writer native save/open smoke icin sade belge arsivini dogrular
# Modul - FileType: Test - Python
# Version: 0.1.0
# Aciklama: Fixture-only metin, manifest, CRC ve SHA256 kabul kontrati
# Bagimli Oldugu Katman: Test -> Distribution
import hashlib
from pathlib import Path
import zipfile
import yaml

LIMITS = {'manifest.yml': 64 * 1024, 'content/writer.yml': 8 * 1024 * 1024}


def verify_document(path: Path, expected: str) -> dict:
    if path.stat().st_size > 16 * 1024 * 1024:
        raise ValueError('TKO package exceeds test limit')
    with zipfile.ZipFile(path) as archive:
        entries = archive.infolist()
        if len(entries) != len(LIMITS) or {e.filename for e in entries} != set(LIMITS):
            raise ValueError('Unexpected plain Writer package entries')
        for item in entries:
            if item.file_size > LIMITS[item.filename] or item.is_dir():
                raise ValueError('Invalid entry size or type')
        if archive.testzip() is not None:
            raise ValueError('TKO CRC mismatch')
        manifest = yaml.safe_load(archive.read('manifest.yml'))
        content = yaml.safe_load(archive.read('content/writer.yml'))
    if manifest['format_version'] != 1 or manifest['document_kind'] != 'writer':
        raise ValueError('Unexpected Writer package format')
    if (manifest['document_id'], manifest['schema_version'], manifest['revision']) != (content['id'], content['schema_version'], content['revision']):
        raise ValueError('Manifest/content identity mismatch')
    paragraphs = []
    for section in content['sections']:
        for block in section['blocks']:
            if block['kind'] != 'paragraph':
                raise ValueError('Unexpected block kind in plain smoke document')
            paragraphs.append(''.join(run['text'] for run in block['paragraph']['runs']))
    if paragraphs != [expected]:
        raise ValueError('Saved text differs from expected paragraph')
    with path.open('rb') as stream:
        sha = hashlib.file_digest(stream, 'sha256').hexdigest()
    return {'sha256': sha, 'document_id': content['id'], 'revision': content['revision'], 'schema_version': content['schema_version'], 'paragraph_count': len(paragraphs)}
