"""Compare final verification records with the non-3D release catalog."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys


FEATURE_ROW = re.compile(r"^\|\s*([A-Z0-9]+(?:-[A-Z0-9]+)+)\s*\|")
EXCLUDED_CELL = re.compile(r"\|\s*Excluded from Sroster\.\s*\|")
HEADING = re.compile(r"^#{1,6}\s+(.+)$")
COMMIT = re.compile(r"[0-9a-f]{40}")
AFTER_GATE = {"RELEASE-3D", "RELEASE-PUBLIC-HTTPS", "RELEASE-TRANSITION", "BROWSER-3D"}
RESULTS = ("passed", "excluded", "failed", "pending")
PENDING_DETAIL = "Awaiting verification against this candidate."


def required_features(markdown):
    rows = {}
    for line_number, line in enumerate(markdown.splitlines(), 1):
        match = FEATURE_ROW.match(line)
        if match:
            feature = match[1]
            if feature in rows:
                raise ValueError(f"Duplicate catalog ID {feature} on lines {rows[feature]} and {line_number}.")
            rows[feature] = line_number
    if "RELEASE-NON3D" not in rows or not any(feature.startswith("LEGACY-") for feature in rows):
        raise ValueError("Expected RELEASE-NON3D and the legacy regressions in FEATURES.md.")
    return {
        feature: line_number
        for feature, line_number in rows.items()
        if feature != "RELEASE-NON3D" and feature not in AFTER_GATE
        and not feature.startswith(("3D-", "UI-3D-"))
    }


def nonempty_text(value):
    return isinstance(value, str) and bool(value.strip())


def check_coverage(markdown, revision, record):
    if not COMMIT.fullmatch(revision):
        raise ValueError("Provide the full Git commit hash for the release candidate.")
    if not isinstance(record, dict) or record.get("revision") != revision:
        raise ValueError("Verification records must name the exact release candidate revision.")
    checks = record.get("checks")
    if not isinstance(checks, list):
        raise ValueError("Expected a checks array in the verification record.")

    required = required_features(markdown)
    catalog_lines = markdown.splitlines()
    outcomes = {result: [] for result in RESULTS}
    seen = set()
    for index, check in enumerate(checks, 1):
        if not isinstance(check, dict):
            raise ValueError(f"Check {index} must be an object.")
        ids, result = check.get("ids"), check.get("result")
        detail, evidence = check.get("detail"), check.get("evidence")
        if not isinstance(ids, list) or not ids or not all(nonempty_text(feature) for feature in ids):
            raise ValueError(f"Check {index} must list one or more exact catalog IDs.")
        if result not in RESULTS or not nonempty_text(detail):
            raise ValueError(f"Check {index} must record a result and describe its scope or remaining work.")
        if result != "pending" and detail.strip() == PENDING_DETAIL:
            raise ValueError(f"Check {index} needs a description of what was checked or decided.")
        if result in ("passed", "excluded") and not nonempty_text(evidence):
            raise ValueError(f"Check {index} needs an evidence or approval reference.")
        for feature in ids:
            if feature not in required:
                raise ValueError(f"{feature} is outside this candidate's non-3D catalog.")
            if result == "excluded" and not EXCLUDED_CELL.search(catalog_lines[required[feature] - 1]):
                raise ValueError(f"{feature} must be verified. The candidate catalog does not exclude it from Sroster.")
            if feature in seen:
                raise ValueError(f"{feature} has more than one outcome. Record its combined result once.")
            seen.add(feature)
            outcomes[result].append(feature)

    missing = [feature for feature in required if feature not in seen]
    return {
        "revision": revision,
        "coverage_complete": not (missing or outcomes["pending"] or outcomes["failed"]),
        "required": len(required),
        "passed": len(outcomes["passed"]),
        "excluded": outcomes["excluded"],
        "failed": outcomes["failed"],
        "pending": outcomes["pending"],
        "missing": missing,
    }


def prepare_register(markdown, revision, record):
    """Fill absent IDs with pending entries sourced from the candidate catalog."""
    coverage = check_coverage(markdown, revision, record)
    missing = set(coverage["missing"])
    section = None
    pending = []
    for line_number, line in enumerate(markdown.splitlines(), 1):
        if heading := HEADING.match(line):
            section = heading[1].strip()
        if (feature := FEATURE_ROW.match(line)) and feature[1] in missing:
            catalog = {"path": "FEATURES.md", "line": line_number, "section": section}
            if EXCLUDED_CELL.search(line):
                catalog["exclusion_allowed"] = True
            pending.append({
                "ids": [feature[1]],
                "result": "pending",
                "detail": PENDING_DETAIL,
                "catalog": catalog,
            })
    return {**record, "checks": [*record["checks"], *pending]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("record", type=Path, nargs="?", help="JSON verification records")
    parser.add_argument("--revision", required=True, help="Full Git commit hash of the release candidate")
    parser.add_argument("--prepare", action="store_true", help="Write a register with pending entries for absent catalog IDs")
    args = parser.parse_args()
    if args.record is None and not args.prepare:
        parser.error("Provide the verification record, or use --prepare to start a new one.")
    try:
        if not COMMIT.fullmatch(args.revision):
            raise ValueError("Provide the full Git commit hash for the release candidate.")
        catalog = subprocess.run(
            ["git", "show", f"{args.revision}:FEATURES.md"],
            cwd=Path(__file__).resolve().parents[2], check=True, capture_output=True, encoding="utf-8",
        ).stdout
        record = {"revision": args.revision, "checks": []}
        if args.record is not None:
            record = json.loads(args.record.read_text(encoding="utf-8"))
        if args.prepare:
            print(json.dumps(prepare_register(catalog, args.revision, record), ensure_ascii=False, indent=2))
            return 0
        report = check_coverage(catalog, args.revision, record)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 2
    print(json.dumps(report, indent=2))
    return 0 if report["coverage_complete"] else 1


if __name__ == "__main__":
    sys.exit(main())
