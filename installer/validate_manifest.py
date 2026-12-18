#!/usr/bin/env python3
"""Validate installer/versions.json and (optionally) emit installer/versions.iss for Inno Setup.

Usage:
  python3 installer/validate_manifest.py                 # validate only
  python3 installer/validate_manifest.py --emit-iss PATH # validate and write versions.iss
"""
import argparse
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ID_RE = re.compile(r"^[A-Za-z0-9._-]+$")
SHA_RE = re.compile(r"^[0-9a-fA-F]{64}$")
BAD_FOLDER_CHARS = set('\\/:*?"<>|')


def pascal_str(value):
    return "'" + str(value).replace("'", "''") + "'"


def validate(manifest):
    errors, warnings = [], []
    for kind in ("lekmod", "lekmap"):
        entries = manifest.get(kind)
        if not isinstance(entries, list) or not entries:
            errors.append(f"'{kind}' must be a non-empty list")
            continue
        ids, folders, defaults = set(), set(), 0
        for i, e in enumerate(entries):
            where = f"{kind}[{i}]"
            if not isinstance(e, dict):
                errors.append(f"{where}: must be an object")
                continue
            vid = e.get("id", "")
            if not ID_RE.match(str(vid)):
                errors.append(f"{where}: id '{vid}' must match {ID_RE.pattern}")
            if vid in ids:
                errors.append(f"{where}: duplicate id '{vid}'")
            ids.add(vid)
            folder = e.get("folder", "")
            if not folder or set(folder) & BAD_FOLDER_CHARS or folder in (".", ".."):
                errors.append(f"{where}: invalid folder '{folder}'")
            if folder.lower() in folders:
                errors.append(f"{where}: duplicate folder '{folder}'")
            folders.add(folder.lower())
            if not e.get("name"):
                errors.append(f"{where}: missing name")
            sha = e.get("sha256", "")
            if sha and not SHA_RE.match(sha):
                if sha.upper().startswith(("PLACEHOLDER", "TODO")):
                    warnings.append(f"{where} ({vid}): sha256 is a placeholder; downloads won't be checksum-verified")
                else:
                    errors.append(f"{where} ({vid}): sha256 must be 64 hex chars, empty, or a PLACEHOLDER")
            url, drive = e.get("url", ""), e.get("drive_id", "")
            if not url and not drive:
                warnings.append(f"{where} ({vid}): no url or drive_id; only installable from a local zip")
            for label, val in (("url", url), ("drive_id", drive)):
                if val and val.upper().startswith(("PLACEHOLDER", "TODO")):
                    warnings.append(f"{where} ({vid}): {label} is a placeholder")
            if url and not url.upper().startswith(("PLACEHOLDER", "TODO")) and not url.lower().startswith("https://"):
                errors.append(f"{where} ({vid}): url must start with https://")
            if e.get("default"):
                defaults += 1
        if defaults > 1:
            errors.append(f"'{kind}': more than one entry has default=true")
    return errors, warnings


def emit_iss(manifest, path):
    lines = ["// Generated from versions.json by validate_manifest.py. Do not edit."]
    for kind, prefix in (("lekmod", "Lekmod"), ("lekmap", "Lekmap")):
        entries = manifest[kind]
        lines.append(f"const {prefix}Count = {len(entries)};")
        for field, suffix in (("id", "Id"), ("name", "Name"), ("release_date", "Date")):
            lines.append(f"function {prefix}{suffix}(I: Integer): String;")
            lines.append("begin")
            lines.append("  case I of")
            for i, e in enumerate(entries):
                lines.append(f"    {i}: Result := {pascal_str(e.get(field, ''))};")
            lines.append("  else Result := '';")
            lines.append("  end;")
            lines.append("end;")
        lines.append(f"function {prefix}Default(I: Integer): Boolean;")
        lines.append("begin")
        lines.append("  case I of")
        for i, e in enumerate(entries):
            lines.append(f"    {i}: Result := {'True' if e.get('default') else 'False'};")
        lines.append("  else Result := False;")
        lines.append("  end;")
        lines.append("end;")
    with open(path, "w", encoding="utf-8-sig", newline="\r\n") as f:
        f.write("\n".join(lines) + "\n")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--manifest", default=os.path.join(HERE, "versions.json"))
    ap.add_argument("--emit-iss")
    args = ap.parse_args()
    try:
        with open(args.manifest, encoding="utf-8") as f:
            manifest = json.load(f)
    except (OSError, ValueError) as exc:
        print(f"ERROR: cannot read {args.manifest}: {exc}")
        return 1
    errors, warnings = validate(manifest)
    for w in warnings:
        print("WARNING:", w)
    for e in errors:
        print("ERROR:", e)
    if errors:
        return 1
    print(f"OK: {len(manifest['lekmod'])} LEKMOD versions, {len(manifest['lekmap'])} Lekmap packs")
    if args.emit_iss:
        emit_iss(manifest, args.emit_iss)
        print("Wrote", args.emit_iss)
    return 0


if __name__ == "__main__":
    sys.exit(main())
