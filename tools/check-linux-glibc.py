#!/usr/bin/env python3
# Dosya Yolu: REPO_ROOT/tools/check-linux-glibc.py
# Amac: Linux preview ELF GLIBC surum gereksinimlerini denetler
# Modul - FileType: Tool - Python
# Version: 0.1.0
# Aciklama: DEB ve AppImage icin paket kimligine bagli ABI raporu
# Bagimli Oldugu Katman: CI -> Distribution

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

NUMERIC = re.compile(r"GLIBC_(\d+(?:\.\d+)+)\Z")
NAME = re.compile(r"\bName:\s+(GLIBC_\S+)")


def version(value):
    return tuple(int(part) for part in value.split("."))


def needs(text):
    active = False
    result = set()
    for line in text.splitlines():
        if line.startswith("Version "):
            active = line.startswith("Version needs section ")
        if active:
            result.update(NAME.findall(line))
    return sorted(result)


def violations(names, maximum):
    bad = []
    for name in names:
        match = NUMERIC.fullmatch(name)
        if match:
            if version(match[1]) > maximum:
                bad.append(name)
        elif name != "GLIBC_ABI_DT_RELR" or maximum < (2, 36):
            bad.append(name)
    return bad


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def inspect(path, label, maximum):
    with path.open("rb") as stream:
        if stream.read(4) != b"\x7fELF":
            return None
    output = subprocess.run(["readelf", "--wide", "--version-info", str(path)],
                            check=True, capture_output=True, text=True, timeout=30,
                            env={**os.environ, "LC_ALL": "C"})
    if output.stderr.strip():
        raise ValueError(f"readelf diagnostics: {label}")
    names = needs(output.stdout)
    return {"path": label, "sha256": digest(path), "glibc_needs": names,
            "violations": violations(names, maximum)}


def scan(package, root, inventory, kind, maximum):
    if inventory["package"] != {"name": package.name,
                               "size_bytes": package.stat().st_size,
                               "sha256": digest(package)}:
        raise ValueError("Package inventory mismatch")
    records = []
    for item in inventory["scan_files"]:
        if item["type"] != "file":
            continue
        path = root / item["path"]
        if not path.is_relative_to(root) or path.resolve(strict=True) != path or not path.is_file():
            raise ValueError("Invalid inventory file path")
        record = inspect(path, item["path"], maximum)
        if record is not None:
            if record["sha256"] != item["sha256"]:
                raise ValueError("ELF inventory digest mismatch")
            records.append(record)
    if not any(item["glibc_needs"] for item in records):
        raise ValueError("No GLIBC requirements found in extracted package")
    if kind == "appimage":
        runtime = inspect(package, "<AppImage runtime>", maximum)
        if runtime is None:
            raise ValueError("AppImage runtime is not ELF")
        records.append(runtime)
    return records


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--kind", choices=("deb", "appimage"), required=True)
    parser.add_argument("--package", type=Path, required=True)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--inventory", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--max-glibc", required=True)
    args = parser.parse_args()
    maximum = version(args.max_glibc)
    inventory = json.loads(args.inventory.read_text(encoding="utf-8"))
    records = scan(args.package.resolve(strict=True), args.root.resolve(strict=True),
                   inventory, args.kind, maximum)
    failed = [item["path"] for item in records if item["violations"]]
    report = {"kind": args.kind, "max_glibc": args.max_glibc,
              "package": inventory["package"], "inventory_sha256": digest(args.inventory),
              "checkout_sha": inventory["checkout_sha"], "pr_head_sha": inventory["pr_head_sha"],
              "run_id": inventory["run_id"], "run_attempt": inventory["run_attempt"],
              "elf_count": len(records), "elf_files": records, "violations": failed,
              "status": "FAIL" if failed else "PASS", "production_approved": False}
    args.output.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"GLIBC ABI {args.kind}: {report['status']} ({len(records)} ELF, {len(failed)} violations)")
    raise SystemExit(bool(failed))


if __name__ == "__main__":
    main()
