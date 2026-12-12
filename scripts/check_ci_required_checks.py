#!/usr/bin/env python3
"""M067 structural guard: hosted required-status-check contract.

The main-protection ruleset requires sixteen status contexts. This guard
records that contract in .github/required-checks.json -- the in-tree
projection of the live ruleset, which is owner-side configuration a hosted
job cannot read -- and proves the owned workflows still produce every
recorded context.

Two invariants:

1. Context producibility. Each recorded context is derived from the job
   that produces it by expanding the job's strategy.matrix in declaration
   order, exactly as GitHub renders the context name. A job that disappears,
   or a matrix value that changes the rendered name, fails closed.
2. Single qualifying run. A workflow that triggers on both push and
   pull_request must scope push, otherwise every branch produces a second
   full run that feeds no required context. ci.yml must push only to main,
   and it must carry concurrency control that cancels a superseded run on
   the same ref.

Stdlib only: no YAML dependency, no network. Usage:

  python3 scripts/check_ci_required_checks.py --check    # real tree
  python3 scripts/check_ci_required_checks.py --fixture  # inline self-test
"""

import json
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
CONTRACT_REL = ".github/required-checks.json"
WORKFLOWS_REL = ".github/workflows"


class ContractError(Exception):
    """A workflow or contract shape this guard refuses to interpret."""


def _indent(line):
    return len(line) - len(line.lstrip(" "))


def _key(line):
    """Return the mapping key when the line is key: or key: value."""
    text = line.strip()
    if text.startswith("#") or ":" not in text:
        return None
    head = text.split(":", 1)[0].strip()
    if not head or head.startswith("-"):
        return None
    return head


def _value(line):
    return line.split(":", 1)[1].strip() if ":" in line else ""


def _child_range(lines, header):
    """Return the index range of lines nested under lines[header]."""
    base = _indent(lines[header])
    end = header + 1
    while end < len(lines):
        raw = lines[end]
        if not raw.strip() or raw.lstrip().startswith("#"):
            end += 1
            continue
        if _indent(raw) <= base:
            break
        end += 1
    return header + 1, end


def _top_level(lines, name):
    for index, line in enumerate(lines):
        if _indent(line) == 0 and _key(line) == name:
            return index
    return None


def _parse_inline_list(value):
    value = value.strip()
    if not (value.startswith("[") and value.endswith("]")):
        return None
    inner = value[1:-1].strip()
    if not inner:
        return []
    return [item.strip().strip('"').strip("'") for item in inner.split(",")]


def _job_block(lines, jobs_index, job):
    start, end = _child_range(lines, jobs_index)
    for index in range(start, end):
        if _indent(lines[index]) == 2 and _key(lines[index]) == job:
            return index
    return None


def _matrix(lines, job_index):
    """Return [(key, [values])] for one job, or [] when it has no matrix."""
    start, end = _child_range(lines, job_index)
    for index in range(start, end):
        if _key(lines[index]) != "strategy":
            continue
        strategy_start, strategy_end = _child_range(lines, index)
        for nested in range(strategy_start, strategy_end):
            if _key(lines[nested]) != "matrix":
                continue
            matrix_start, matrix_end = _child_range(lines, nested)
            return _matrix_keys(lines, matrix_start, matrix_end)
    return []


def _matrix_keys(lines, start, end):
    keys = []
    base = None
    for index in range(start, end):
        line = lines[index]
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if base is None:
            base = _indent(line)
        if _indent(line) != base:
            continue
        key = _key(line)
        if key in ("include", "exclude"):
            raise ContractError(
                "matrix key " + repr(key) + " is not supported by this guard; "
                "record the rendered contexts explicitly instead"
            )
        values = _parse_inline_list(_value(line))
        if values is None:
            values = []
            item_start, item_end = _child_range(lines, index)
            for item in range(item_start, item_end):
                text = lines[item].strip()
                if text.startswith("- "):
                    values.append(text[2:].strip().strip('"').strip("'"))
            if not values:
                raise ContractError("matrix key " + repr(key) + " has no values")
        keys.append((key, values))
    if not keys:
        raise ContractError("empty strategy.matrix block")
    return keys


def expand_contexts(job, matrix):
    """Render the context names GitHub produces for one job."""
    if not matrix:
        return [job]
    combos = [()]
    for _key_name, values in matrix:
        combos = [combo + (value,) for combo in combos for value in values]
    return [job + " (" + ", ".join(combo) + ")" for combo in combos]


def _triggers(text):
    """Map trigger name -> {"branches": list|None}. Supports block and inline."""
    lines = text.splitlines()
    index = _top_level(lines, "on")
    if index is None:
        return {}
    inline = _parse_inline_list(_value(lines[index]))
    if inline is not None:
        return {name: {"branches": None} for name in inline}
    start, end = _child_range(lines, index)
    found = {}
    for nested in range(start, end):
        if _indent(lines[nested]) != 2:
            continue
        name = _key(lines[nested])
        if name not in ("push", "pull_request"):
            continue
        branches = None
        child_start, child_end = _child_range(lines, nested)
        for child in range(child_start, child_end):
            if _key(lines[child]) == "branches":
                branches = _parse_inline_list(_value(lines[child])) or []
        found[name] = {"branches": branches}
    return found


def _concurrency(text):
    lines = text.splitlines()
    index = _top_level(lines, "concurrency")
    if index is None:
        return None
    group = ""
    cancel = False
    start, end = _child_range(lines, index)
    for nested in range(start, end):
        key = _key(lines[nested])
        if key == "group":
            group = _value(lines[nested]).strip().strip('"').strip("'")
        elif key == "cancel-in-progress":
            cancel = _value(lines[nested]).strip().lower() == "true"
    return {"group": group, "cancel": cancel}


def check_tree(root):
    """Return error strings for the tree rooted at root."""
    contract_path = root / CONTRACT_REL
    if not contract_path.is_file():
        return ["missing contract: " + CONTRACT_REL]
    try:
        contract = json.loads(contract_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        return [CONTRACT_REL + ": invalid JSON: " + str(error)]
    errors = []
    if contract.get("schema") != 1:
        errors.append(CONTRACT_REL + ": unsupported schema")
    ruleset = contract.get("ruleset")
    if not isinstance(ruleset, dict):
        errors.append(CONTRACT_REL + ": missing ruleset block")
    else:
        for field in ("id", "name", "strict_required_status_checks_policy"):
            if field not in ruleset:
                errors.append(CONTRACT_REL + ": ruleset missing " + repr(field))
        if ruleset.get("strict_required_status_checks_policy") is not True:
            errors.append(
                CONTRACT_REL + ": strict policy must be recorded as true"
            )
    entries = contract.get("contexts")
    if not isinstance(entries, list) or not entries:
        return errors + [CONTRACT_REL + ": no recorded contexts"]
    seen = set()
    for entry in entries:
        context = entry.get("context")
        workflow = entry.get("workflow")
        job = entry.get("job")
        if not (context and workflow and job):
            errors.append(CONTRACT_REL + ": context entry needs context/workflow/job")
            continue
        if context in seen:
            errors.append(CONTRACT_REL + ": duplicate context " + repr(context))
        seen.add(context)
        path = root / WORKFLOWS_REL / workflow
        if not path.is_file():
            errors.append(workflow + ": missing workflow for context " + repr(context))
            continue
        lines = path.read_text(encoding="utf-8").splitlines()
        jobs_index = _top_level(lines, "jobs")
        if jobs_index is None:
            errors.append(workflow + ": no jobs block")
            continue
        job_index = _job_block(lines, jobs_index, job)
        if job_index is None:
            errors.append(workflow + ": job " + repr(job) + " no longer exists")
            continue
        try:
            produced = expand_contexts(job, _matrix(lines, job_index))
        except ContractError as error:
            errors.append(workflow + ": " + job + ": " + str(error))
            continue
        if context not in produced:
            errors.append(
                workflow + ": job " + repr(job) + " no longer produces context "
                + repr(context) + " (produces: " + ", ".join(sorted(produced)) + ")"
            )
    errors.extend(_check_triggers(root))
    return errors


def _check_triggers(root):
    errors = []
    for path in sorted((root / WORKFLOWS_REL).glob("*.yml")):
        text = path.read_text(encoding="utf-8")
        triggers = _triggers(text)
        if "pull_request" in triggers and "push" in triggers:
            branches = triggers["push"]["branches"]
            if branches is None:
                errors.append(
                    path.name + ": unqualified push duplicates "
                    "pull-request validation and doubles hosted runner demand"
                )
            elif any("*" in branch for branch in branches):
                errors.append(
                    path.name + ": wildcard push branches duplicate "
                    "pull-request validation"
                )
    ci = root / WORKFLOWS_REL / "ci.yml"
    if ci.is_file():
        text = ci.read_text(encoding="utf-8")
        triggers = _triggers(text)
        push = triggers.get("push")
        if push is None:
            errors.append("ci.yml: missing push trigger for the default branch")
        elif push["branches"] != ["main"]:
            errors.append(
                "ci.yml: push must be scoped to exactly ['main'], got "
                + repr(push["branches"])
            )
        if "pull_request" not in triggers:
            errors.append("ci.yml: missing pull_request trigger")
        concurrency = _concurrency(text)
        if concurrency is None:
            errors.append("ci.yml: missing top-level concurrency block")
        else:
            if not concurrency["cancel"]:
                errors.append("ci.yml: concurrency must set cancel-in-progress: true")
            for required in ("github.workflow", "github.ref"):
                if required not in concurrency["group"]:
                    errors.append(
                        "ci.yml: concurrency group must reference " + required
                    )
    return errors


def run_fixture():
    """Inline self-test: valid layout passes; each drift fails."""
    concurrency_group = "ci-$" "{ github.workflow }-$" "{ github.ref }"
    ci = """name: CI
on:
  push:
    branches: [main]
  pull_request:
concurrency:
  group: GROUP
  cancel-in-progress: true
jobs:
  check:
    strategy:
      matrix:
        os: [ubuntu-latest, macos-latest]
    runs-on: HOST
    steps:
      - run: true
  review:
    runs-on: ubuntu-latest
    steps:
      - run: true
""".replace("GROUP", concurrency_group).replace("HOST", "$" "{ matrix.os }")
    dependency_review = """name: Dependency review
on:
  pull_request:
jobs:
  review:
    runs-on: ubuntu-latest
    steps:
      - run: true
"""
    contract = {
        "schema": 1,
        "ruleset": {
            "id": 1,
            "name": "fixture",
            "strict_required_status_checks_policy": True,
        },
        "contexts": [
            {"context": "check (ubuntu-latest)", "workflow": "ci.yml", "job": "check"},
            {"context": "check (macos-latest)", "workflow": "ci.yml", "job": "check"},
            {"context": "review", "workflow": "dependency-review.yml", "job": "review"},
        ],
    }
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        workflows = root / WORKFLOWS_REL
        workflows.mkdir(parents=True)
        (workflows / "ci.yml").write_text(ci, encoding="utf-8")
        (workflows / "dependency-review.yml").write_text(
            dependency_review, encoding="utf-8"
        )
        (root / CONTRACT_REL).write_text(json.dumps(contract), encoding="utf-8")
        assert check_tree(root) == [], check_tree(root)

        mutated = ci.replace("ubuntu-latest, macos-latest", "macos-latest")
        (workflows / "ci.yml").write_text(mutated, encoding="utf-8")
        assert any("check (ubuntu-latest)" in e for e in check_tree(root))
        (workflows / "ci.yml").write_text(ci, encoding="utf-8")

        mutated = ci.replace("  push:\n    branches: [main]", "  push:")
        (workflows / "ci.yml").write_text(mutated, encoding="utf-8")
        assert any("unqualified push" in e for e in check_tree(root))
        (workflows / "ci.yml").write_text(ci, encoding="utf-8")

        mutated = ci.replace("branches: [main]", "branches: [main, develop]")
        (workflows / "ci.yml").write_text(mutated, encoding="utf-8")
        assert any("scoped to exactly" in e for e in check_tree(root))
        (workflows / "ci.yml").write_text(ci, encoding="utf-8")

        mutated = ci.replace("concurrency:\n", "")
        (workflows / "ci.yml").write_text(mutated, encoding="utf-8")
        assert any("concurrency" in e for e in check_tree(root))
        (workflows / "ci.yml").write_text(ci, encoding="utf-8")

        mutated = ci.replace("cancel-in-progress: true", "cancel-in-progress: false")
        (workflows / "ci.yml").write_text(mutated, encoding="utf-8")
        assert any("cancel-in-progress" in e for e in check_tree(root))
        (workflows / "ci.yml").write_text(ci, encoding="utf-8")

        mutated = ci.replace("  check:\n", "  checks:\n")
        (workflows / "ci.yml").write_text(mutated, encoding="utf-8")
        assert any("no longer exists" in e for e in check_tree(root))
        (workflows / "ci.yml").write_text(ci, encoding="utf-8")

        trimmed = dict(contract)
        trimmed["contexts"] = contract["contexts"][:1]
        (root / CONTRACT_REL).write_text(json.dumps(trimmed), encoding="utf-8")
        assert check_tree(root) == [], "a smaller contract is still coherent"
        (root / CONTRACT_REL).write_text(json.dumps(contract), encoding="utf-8")

        assert check_tree(root) == []
    print('{"ci_required_checks_fixture":"pass"}')


def main(argv):
    if "--fixture" in argv:
        run_fixture()
        return 0
    if "--check" in argv:
        errors = check_tree(REPO_ROOT)
        if errors:
            for error in errors:
                print("FAIL: " + error, file=sys.stderr)
            return 1
        print('{"ci_required_checks":"pass"}')
        return 0
    print("usage: check_ci_required_checks.py --check|--fixture", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
