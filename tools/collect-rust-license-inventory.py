# Dosya Yolu: REPO_ROOT/tools/collect-rust-license-inventory.py
# Amac: Cargo.lock paketlerinin dogrulanmis arsivlerinden lisans bildirimlerini toplar
# Modul - FileType: Tool - Python
# Version: 0.2.1
# Aciklama: Paket checksum ve kimlik dogrulama; lisans kabul karari vermez
# Bagimli Oldugu Katman: CI -> Tool

import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import tarfile
import tomllib
import zipfile

REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
MAX_MANIFEST_BYTES = 1024 * 1024
MAX_NOTICE_BYTES = 2 * 1024 * 1024
MAX_NOTICE_FILES_PER_PACKAGE = 128
MAX_NOTICE_TOTAL_BYTES = 128 * 1024 * 1024
NOTICE_NAME = re.compile(r"^(licen[cs]e|copying|copyright|notice|authors|unlicense)(?:$|[-_.])", re.IGNORECASE)
SAFE_ID = re.compile(r"[A-Za-z0-9_.+-]+")


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def notice_candidates(tar, identity, declared_file):
    # Preserve the original archive path as metadata, never as an output path.
    declared = PurePosixPath(declared_file) if declared_file else None
    candidates = []
    for member in tar.getmembers():
        if member.isdir():
            continue
        path = PurePosixPath(member.name)
        if path.is_absolute() or ".." in path.parts or len(path.parts) < 2 or path.parts[0] != identity:
            continue
        relative = PurePosixPath(*path.parts[1:])
        is_notice = (
            (len(relative.parts) == 1 and NOTICE_NAME.match(relative.name))
            or (len(relative.parts) == 2 and relative.parts[0].casefold() == "licenses")
            or relative == declared
        )
        if is_notice:
            candidates.append((relative.as_posix(), member))
    return sorted(candidates, key=lambda item: item[0])


def collect_notices(tar, identity, name, version, declared_file, output, budget):
    candidates = notice_candidates(tar, identity, declared_file)
    seen = set()
    records = []
    for index, (relative, member) in enumerate(candidates, 1):
        if relative in seen:
            raise ValueError(f"Duplicate notice archive member: {identity}")
        seen.add(relative)
        record = {"source_path": relative}
        if index > MAX_NOTICE_FILES_PER_PACKAGE:
            record["status"] = "COUNT_LIMIT"
        elif not member.isfile():
            record["status"] = "NOT_REGULAR_FILE"
        elif not 0 < member.size <= MAX_NOTICE_BYTES:
            record["status"] = "SIZE_LIMIT_OR_EMPTY"
        elif member.size > budget[0]:
            record["status"] = "TOTAL_SIZE_LIMIT"
        else:
            with tar.extractfile(member) as stream:
                data = stream.read(MAX_NOTICE_BYTES + 1)
            if len(data) != member.size:
                raise ValueError(f"Notice archive member size mismatch: {identity}")
            entry = f"{name}@{version}/file-{index:04d}"
            output.writestr(entry, data)
            budget[0] -= len(data)
            record.update(status="COLLECTED", archive_path=entry, size_bytes=len(data),
                          sha256=hashlib.sha256(data).hexdigest())
        records.append(record)
    return records


def source_revision(tar, identity):
    try:
        member = tar.getmember(f"{identity}/.cargo_vcs_info.json")
    except KeyError:
        return None
    if not member.isfile() or not 0 < member.size <= MAX_MANIFEST_BYTES:
        return None
    try:
        with tar.extractfile(member) as stream:
            info = json.loads(stream.read(MAX_MANIFEST_BYTES + 1))
        git = info.get("git") or {}
        sha = git.get("sha1")
        path = info.get("path_in_vcs", "")
        dirty = git.get("dirty", False)
        if (not isinstance(sha, str) or not re.fullmatch(r"[a-f0-9]{40}", sha)
                or not isinstance(path, str) or not isinstance(dirty, bool)
                or PurePosixPath(path).is_absolute() or ".." in PurePosixPath(path).parts
                or "\\" in path or ":" in path):
            return None
        return {"commit": sha, "path_in_vcs": path, "dirty": dirty}
    except (ValueError, AttributeError, TypeError):
        return None


def collect(lock_path, cargo_home, notice_archive=None):
    lock = tomllib.loads(lock_path.read_text(encoding="utf-8"))
    cache = cargo_home / "registry" / "cache"
    records = []
    budget = [MAX_NOTICE_TOTAL_BYTES]
    for package in lock["package"]:
        if "source" not in package:
            continue
        name, version = package["name"], package["version"]
        checksum = package.get("checksum", "")
        if (package["source"] != REGISTRY or not re.fullmatch(r"[a-f0-9]{64}", checksum)
                or not all(SAFE_ID.fullmatch(value) and value not in {".", ".."}
                           for value in (name, version))):
            raise ValueError("Unsupported locked package identity or source")
        identity = f"{name}-{version}"
        candidates = sorted(cache.glob(f"*/{identity}.crate"))
        archive = next((path for path in candidates if sha256(path) == checksum), None)
        if archive is None:
            raise ValueError(f"Missing checksum-verified archive: {identity}")
        with tarfile.open(archive, "r:gz") as tar:
            member = tar.getmember(f"{identity}/Cargo.toml")
            if not member.isfile() or not 0 < member.size <= MAX_MANIFEST_BYTES:
                raise ValueError(f"Invalid package manifest: {identity}")
            with tar.extractfile(member) as stream:
                manifest = tomllib.loads(stream.read(MAX_MANIFEST_BYTES + 1).decode("utf-8"))
            metadata = manifest["package"]
            if (metadata["name"], metadata["version"]) != (name, version):
                raise ValueError(f"Manifest identity mismatch: {identity}")
            expression = metadata.get("license")
            license_file = metadata.get("license-file")
            if expression is not None and not isinstance(expression, str):
                raise ValueError(f"Invalid license declaration: {identity}")
            if license_file is not None and not isinstance(license_file, str):
                raise ValueError(f"Invalid license-file declaration: {identity}")
            file_present = False
            if license_file:
                relative = PurePosixPath(license_file)
                if not relative.is_absolute() and ".." not in relative.parts:
                    try:
                        file_present = tar.getmember(f"{identity}/{relative}").isfile()
                    except KeyError:
                        pass
            notices = (collect_notices(tar, identity, name, version, license_file, notice_archive, budget)
                       if notice_archive is not None else None)
            records.append({
                "notice_files": notices,
                "declared_repository": metadata.get("repository") if isinstance(metadata.get("repository"), str) else None,
                "declared_source_revision": source_revision(tar, identity),
                "name": name,
                "version": version,
                "archive_sha256": checksum,
                "declared_license": expression,
                "declared_license_file": license_file,
                "license_file_present": file_present,
                "review": "NOT_REVIEWED",
            })
    if not records or len({(p["name"], p["version"]) for p in records}) != len(records):
        raise ValueError("Empty or ambiguous registry package inventory")
    records.sort(key=lambda p: (p["name"], p["version"]))
    return {
        "scope": "checksum-verified registry archive declarations; not legal approval",
        "lock_sha256": sha256(lock_path),
        "registry_package_count": len(records),
        "without_declared_license": sum(not p["declared_license"] for p in records),
        "without_license_evidence": sum(not p["declared_license"] and not p["license_file_present"] for p in records),
        "license_review": "NOT_RUN",
        "notice_collection": "CANDIDATE_TEXTS_ONLY" if notice_archive is not None else "NOT_RUN",
        "packages_without_collected_notice": (sum(not any(n["status"] == "COLLECTED" for n in p["notice_files"]) for p in records)
                                              if notice_archive is not None else None),
        "notice_files_collected": (sum(n["status"] == "COLLECTED" for p in records for n in p["notice_files"])
                                   if notice_archive is not None else None),
        "notice_files_skipped": (sum(n["status"] != "COLLECTED" for p in records for n in p["notice_files"])
                                 if notice_archive is not None else None),
        "packages": records,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--lock", type=Path, required=True)
    parser.add_argument("--cargo-home", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--notice-archive", type=Path)
    args = parser.parse_args()
    if args.notice_archive is None:
        report = collect(args.lock, args.cargo_home)
    else:
        # Exclusive creation; a failed collection must not leave a valid-looking archive.
        with args.notice_archive.open("xb") as output:
            try:
                with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED) as archive:
                    report = collect(args.lock, args.cargo_home, archive)
            except BaseException:
                output.close()
                args.notice_archive.unlink()
                raise
        report["notice_archive_sha256"] = sha256(args.notice_archive)
        report["notice_archive_name"] = args.notice_archive.name
        print(f"Notice candidates collected: {report['notice_files_collected']}; "
              f"packages without collected notice: {report['packages_without_collected_notice']}; "
              f"skipped candidates: {report['notice_files_skipped']}")
    report["source_sha"] = os.environ.get("EXPECTED_HEAD")
    report["run_id"] = os.environ.get("GITHUB_RUN_ID")
    report["run_attempt"] = os.environ.get("GITHUB_RUN_ATTEMPT")
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"Rust registry packages: {report['registry_package_count']}; "
          f"missing license evidence: {report['without_license_evidence']}; review NOT_RUN")


if __name__ == "__main__":
    main()
