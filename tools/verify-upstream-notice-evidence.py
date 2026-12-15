# Dosya Yolu: REPO_ROOT/tools/verify-upstream-notice-evidence.py
# Amac: Upstream lisans adaylarini paket revizyonu ve Git blob kimligiyle dogrular
# Modul - FileType: Tool - Python
# Version: 0.1.1
# Aciklama: Eksik adaylari ayri raporlar; hukuki kabul veya dagitim izni vermez
# Bagimli Oldugu Katman: CI -> Tool

import argparse
import hashlib
import json
from pathlib import Path
import re
import zipfile


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--target-evidence", type=Path, required=True)
    parser.add_argument("--output-dir", type=Path, required=True)
    args = parser.parse_args()
    mapping = json.loads(args.manifest.read_text(encoding="utf-8"))
    evidence = json.loads(args.target_evidence.read_text(encoding="utf-8"))
    missing = {(p["name"], p["version"]): p for p in evidence["missing_notice_candidates"]}
    verified = []
    seen = set()
    texts = {}
    for package in mapping["packages"]:
        key = (package["name"], package["version"])
        if key in seen or key not in missing:
            raise ValueError(f"Duplicate or stale upstream mapping: {key}")
        seen.add(key)
        record = missing[key]
        revision = record["declared_source_revision"]
        expected_repository = package.get("registry_declared_repository", package["repository"])
        if expected_repository is None and not package.get("repository_resolution"):
            raise ValueError(f"Missing repository resolution evidence: {key}")
        if not revision or revision["dirty"] or (revision["commit"], revision["path_in_vcs"]) != (
                package["commit"], package["path_in_vcs"]) or record["declared_repository"] != expected_repository:
            raise ValueError(f"Upstream revision mismatch: {key}")
        if not package["files"]:
            raise ValueError(f"No candidate texts: {key}")
        files = []
        for entry in package["files"]:
            name = entry["local_path"]
            if not re.fullmatch(r"[A-Za-z0-9_.-]+\.txt", name):
                raise ValueError("Unsafe evidence filename")
            path = args.manifest.parent / name
            if not path.is_file() or path.is_symlink():
                raise ValueError(f"Invalid evidence file: {name}")
            data = path.read_bytes()
            if not 0 < len(data) <= 2 * 1024 * 1024:
                raise ValueError(f"Invalid evidence size: {name}")
            git_blob = hashlib.sha1(f"blob {len(data)}\0".encode() + data).hexdigest()
            if git_blob != entry["git_blob"]:
                raise ValueError(f"Upstream blob mismatch: {name}")
            texts[name] = data
            files.append(dict(entry, sha256=hashlib.sha256(data).hexdigest(), size_bytes=len(data)))
        verified.append(dict(package, files=files, review="NOT_REVIEWED"))
    output = args.output_dir / "upstream-notice-candidates.zip"
    with zipfile.ZipFile(output, "x", compression=zipfile.ZIP_DEFLATED) as archive:
        for name, data in sorted(texts.items()):
            archive.writestr(name, data)
    report = {
        "scope": "verified upstream text candidates; separate from registry archive notices",
        "source_sha": evidence["source_sha"],
        "lock_sha256": evidence["lock_sha256"],
        "verified_package_count": len(verified),
        "unique_text_files": len(texts),
        "remaining_missing_candidates": [record for key, record in sorted(missing.items()) if key not in seen],
        "archive_sha256": hashlib.sha256(output.read_bytes()).hexdigest(),
        "license_review": "NOT_RUN",
        "packages": verified,
    }
    (args.output_dir / "upstream-notice-evidence.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Upstream text candidates: {len(verified)} packages, {len(texts)} files; {len(missing)-len(verified)} remaining")


if __name__ == "__main__":
    main()
