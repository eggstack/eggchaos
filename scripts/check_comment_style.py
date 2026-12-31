#!/usr/bin/env python3
"""Guard source comments against planning references and bloat.

Rejects planning references, oversized or over-wide comment blocks, banner
comments, and trailing whitespace on comment lines. Stdlib only.
Usage: python3 scripts/check_comment_style.py --check | --fixture
"""

from __future__ import annotations

import ast
import io
import re
import sys
import tempfile
import tokenize
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
SCAN_SUFFIXES = {".rs", ".py", ".sh", ".ts", ".js", ".yml", ".yaml", ".toml"}
SKIP_DIRS = {".git", "target", "node_modules", "__pycache__", "dist"}
MAX_BLOCK_LINES = 8
MAX_COMMENT_WIDTH = 100

PLANNING_PATTERNS = (
    ("milestone-reference", re.compile(r"\bM\d{3}\b")),
    ("adr-reference", re.compile(r"\bADR\s*\d+\b")),
    ("plan-document-reference", re.compile(r"\bplans/")),
    ("work-package-reference", re.compile(r"\bWP\d+\b")),
    ("closure-reference", re.compile(r"\bclosure/")),
)
BANNER_RE = re.compile(r"^[\s\-=*_~#]{4,}$")


@dataclass(frozen=True)
class CommentLine:
    line: int
    text: str
    full_line: bool
    raw: str


def _record(out: list[CommentLine], line_no: int, text: str, raw: str, col: int) -> None:
    out.append(CommentLine(line_no, text, raw[:col].strip() == "", raw))


def _rust_record_block(out: list[CommentLine], text: str, start: int, end: int) -> None:
    raw = text[start:end]
    first_line = text.count("\n", 0, start) + 1
    source_lines = text.splitlines()
    raw_lines = raw.splitlines() or [""]
    for offset, raw_line in enumerate(raw_lines):
        line_no = first_line + offset
        source = source_lines[line_no - 1] if 0 < line_no <= len(source_lines) else raw_line
        col = len(source) - len(source.lstrip())
        _record(out, line_no, raw_line, source, col)


def rust_comment_lines(text: str) -> list[CommentLine]:
    out: list[CommentLine] = []
    source_lines = text.splitlines()
    i = 0
    n = len(text)

    def line_of(pos: int) -> int:
        return text.count("\n", 0, pos) + 1

    def record_line_comment(start: int, end: int) -> None:
        line_no = line_of(start)
        raw = text[start:end]
        source = source_lines[line_no - 1] if line_no <= len(source_lines) else raw
        col = start - (text.rfind("\n", 0, start) + 1)
        _record(out, line_no, raw, source, col)

    def raw_string_start(pos: int) -> int | None:
        prev = text[pos - 1] if pos > 0 else ""
        if prev.isalnum() or prev == "_":
            return None
        if text[pos] == "r":
            j = pos + 1
        elif pos + 1 < n and text[pos] in "bc" and text[pos + 1] == "r":
            j = pos + 2
        else:
            return None
        while j < n and text[j] == "#":
            j += 1
        return j if j < n and text[j] == '"' else None

    while i < n:
        ch = text[i]
        if ch == "\n":
            i += 1
            continue
        raw_quote = raw_string_start(i)
        if raw_quote is not None:
            hashes = raw_quote - i - (2 if ch in "bc" else 1)
            close = '"' + "#" * hashes
            end = text.find(close, raw_quote + 1)
            i = n if end == -1 else end + len(close)
            continue
        if ch == '"':
            i += 1
            while i < n:
                if text[i] == "\\":
                    i += 2
                    continue
                if text[i] == '"':
                    i += 1
                    break
                i += 1
            continue
        if ch == "'":
            if i + 1 < n and text[i + 1] == "\\":
                j = i + 3 if i + 2 < n else n
                while j < n and text[j] != "'":
                    j += 1
                i = min(j + 1, n)
                continue
            if i + 2 < n and text[i + 2] == "'":
                i += 3
                continue
            i += 1
            continue
        if ch == "/" and i + 1 < n and text[i + 1] == "/":
            end = text.find("\n", i)
            if end == -1:
                end = n
            record_line_comment(i, end)
            i = end
            continue
        if ch == "/" and i + 1 < n and text[i + 1] == "*":
            depth = 1
            start = i
            i += 2
            while i < n and depth:
                if text.startswith("/*", i):
                    depth += 1
                    i += 2
                elif text.startswith("*/", i):
                    depth -= 1
                    i += 2
                else:
                    i += 1
            _rust_record_block(out, text, start, i)
            continue
        i += 1
    return out


def python_comment_lines(text: str) -> list[CommentLine]:
    out: list[CommentLine] = []
    source_lines = text.splitlines()
    try:
        for tok in tokenize.generate_tokens(io.StringIO(text).readline):
            if tok.type == tokenize.COMMENT:
                row = tok.start[0]
                raw = source_lines[row - 1] if row <= len(source_lines) else tok.line.rstrip("\n")
                _record(out, row, tok.string, raw, tok.start[1])
    except (tokenize.TokenError, IndentationError):
        pass
    try:
        tree = ast.parse(text)
    except SyntaxError:
        tree = None
    if tree is not None:
        for node in ast.walk(tree):
            if not isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
                continue
            body = getattr(node, "body", [])
            if not body:
                continue
            first = body[0]
            if (
                isinstance(first, ast.Expr)
                and isinstance(first.value, ast.Constant)
                and isinstance(first.value.value, str)
            ):
                doc = first.value
                start = getattr(doc, "lineno", first.lineno)
                raw_lines = doc.value.splitlines()
                while raw_lines and not raw_lines[0].strip():
                    raw_lines.pop(0)
                while raw_lines and not raw_lines[-1].strip():
                    raw_lines.pop()
                for offset, raw_line in enumerate(raw_lines):
                    ln = start + offset
                    source = source_lines[ln - 1] if 0 < ln <= len(source_lines) else raw_line
                    _record(out, ln, raw_line, source, 0)
    return out


def hash_comment_lines(text: str, skip_shebang: bool) -> list[CommentLine]:
    out: list[CommentLine] = []
    for idx, raw in enumerate(text.splitlines(), start=1):
        if skip_shebang and idx == 1 and raw.startswith("#!"):
            continue
        quote = ""
        escaped = False
        cut = -1
        for pos, ch in enumerate(raw):
            if escaped:
                escaped = False
                continue
            if ch == "\\" and quote != "'":
                escaped = True
                continue
            if quote:
                if ch == quote:
                    quote = ""
                continue
            if ch in "'\"":
                quote = ch
                continue
            if ch == "#" and (pos == 0 or raw[pos - 1].isspace()):
                cut = pos
                break
        if cut != -1:
            _record(out, idx, raw[cut:], raw, cut)
    return out


def c_style_comment_lines(text: str) -> list[CommentLine]:
    out: list[CommentLine] = []
    source_lines = text.splitlines()
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if ch == "\n":
            i += 1
            continue
        if ch in "'\"`":
            quote = ch
            i += 1
            while i < n:
                if text[i] == "\\":
                    i += 2
                    continue
                if text[i] == "\n" and quote != "`":
                    i += 1
                    break
                if text[i] == quote:
                    i += 1
                    break
                i += 1
            continue
        if ch == "/" and i + 1 < n and text[i + 1] == "/":
            end = text.find("\n", i)
            if end == -1:
                end = n
            line_no = text.count("\n", 0, i) + 1
            col = i - (text.rfind("\n", 0, i) + 1)
            source = source_lines[line_no - 1] if line_no <= len(source_lines) else text[i:end]
            _record(out, line_no, text[i:end], source, col)
            i = end
            continue
        if ch == "/" and i + 1 < n and text[i + 1] == "*":
            start = i
            i += 2
            while i < n and not text.startswith("*/", i):
                i += 1
            i = min(i + 2, n)
            raw = text[start:i]
            first_line = text.count("\n", 0, start) + 1
            raw_lines = raw.splitlines() or [""]
            for offset, raw_line in enumerate(raw_lines):
                line_no = first_line + offset
                source = source_lines[line_no - 1] if 0 < line_no <= len(source_lines) else raw_line
                stripped = source.lstrip()
                col = len(source) - len(stripped)
                _record(out, line_no, raw_line.strip(), source, col)
            continue
        i += 1
    return out


def comment_lines_for(path: Path, text: str) -> list[CommentLine]:
    suffix = path.suffix
    if suffix == ".rs":
        return rust_comment_lines(text)
    if suffix == ".py":
        return python_comment_lines(text)
    if suffix == ".sh":
        return hash_comment_lines(text, skip_shebang=True)
    if suffix in {".ts", ".js"}:
        return c_style_comment_lines(text)
    return hash_comment_lines(text, skip_shebang=False)


def check_file(path: Path, root: Path) -> list[str]:
    try:
        text = path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return []
    comments = comment_lines_for(path, text)
    rel = path.relative_to(root)
    errors: list[str] = []
    seen: set[tuple[int, str, str]] = set()
    for item in comments:
        for kind, pattern in PLANNING_PATTERNS:
            m = pattern.search(item.text)
            if m:
                key = (item.line, kind, m.group(0))
                if key not in seen:
                    seen.add(key)
                    errors.append(f"{rel}:{item.line}: {kind}: {m.group(0)!r}")
        stripped = item.raw.rstrip()
        if item.full_line and stripped != item.raw:
            key = (item.line, "trailing-whitespace", "")
            if key not in seen:
                seen.add(key)
                errors.append(f"{rel}:{item.line}: trailing-whitespace")
        if item.full_line and len(stripped) > MAX_COMMENT_WIDTH:
            if "http://" not in item.text and "https://" not in item.text:
                key = (item.line, "comment-too-wide", "")
                if key not in seen:
                    seen.add(key)
                    errors.append(
                        f"{rel}:{item.line}: comment-too-wide: "
                        f"{len(stripped)} > {MAX_COMMENT_WIDTH}"
                    )
        body = re.sub(r"^(//+!?|/\*+|\*+|#+)", "", item.text).strip().rstrip("*/").strip()
        if BANNER_RE.fullmatch(body or ""):
            key = (item.line, "banner-comment", "")
            if key not in seen:
                seen.add(key)
                errors.append(f"{rel}:{item.line}: banner-comment")
    full = sorted((c for c in comments if c.full_line), key=lambda c: c.line)
    run: list[CommentLine] = []
    for item in full + [CommentLine(-1, "", False, "")]:
        if run and item.line == run[-1].line + 1:
            run.append(item)
            continue
        if len(run) > MAX_BLOCK_LINES:
            errors.append(
                f"{rel}:{run[0].line}: comment-block-too-long: "
                f"{len(run)} > {MAX_BLOCK_LINES}"
            )
        run = [item] if item.line != -1 else []
    return errors


def check_tree(root: Path) -> list[str]:
    errors: list[str] = []
    for path in sorted(root.rglob("*")):
        if not path.is_file() or path.suffix not in SCAN_SUFFIXES:
            continue
        if any(part in SKIP_DIRS for part in path.relative_to(root).parts):
            continue
        errors.extend(check_file(path, root))
    return errors


def run_fixture() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        good = root / "good.rs"
        good.write_text(
            "/// Summary.\n"
            "/// See https://doc.rust-lang.org/style-guide/index.html for the style guide.\n"
            "pub fn good() {}\n\n"
            "// Why this ordering matters: one line.\n"
            "pub fn ordered() {}\n",
            encoding="utf-8",
        )
        assert check_tree(root) == [], check_tree(root)

        bad = root / "bad.rs"
        cases = {
            "/// Old M049 behavior.\npub fn a() {}\n": "milestone-reference",
            "// See ADR 007 for details.\npub fn b() {}\n": "adr-reference",
            "// plans/roadmap.md\npub fn c() {}\n": "plan-document-reference",
            "// WP3 note\npub fn d() {}\n": "work-package-reference",
            "// closure/record\npub fn e() {}\n": "closure-reference",
            "// ----------------\npub fn f() {}\n": "banner-comment",
            "// " + "x" * 110 + "\npub fn g() {}\n": "comment-too-wide",
        }
        for body, expected in cases.items():
            bad.write_text(body, encoding="utf-8")
            errs = check_tree(root)
            assert any(expected in e for e in errs), (expected, errs)
        bad.write_text("".join(f"// line {i}\n" for i in range(9)) + "pub fn many() {}\n", encoding="utf-8")
        assert any("comment-block-too-long" in e for e in check_tree(root))
        bad.unlink()

        py = root / "bad.py"
        py.write_text('"""Module docstring from M053."""\n\n# plans/note\nx = 1\n', encoding="utf-8")
        py_errs = check_tree(root)
        assert any("milestone-reference" in e for e in py_errs), py_errs
        assert any("plan-document-reference" in e for e in py_errs), py_errs
        py.unlink()

        sh = root / "bad.sh"
        sh.write_text("#!/usr/bin/env sh\n# ADR 003 rationale\n\necho ok\n", encoding="utf-8")
        assert any("adr-reference" in e for e in check_tree(root))
        sh.unlink()

        yml = root / "bad.yml"
        yml.write_text("# M059 guard\nname: test\n", encoding="utf-8")
        assert any("milestone-reference" in e for e in check_tree(root))
        yml.unlink()

    print("comment-style fixture ok")


def main(argv: list[str]) -> int:
    if "--fixture" in argv:
        run_fixture()
        return 0
    if "--check" in argv:
        errors = check_tree(REPO_ROOT)
        if errors:
            for error in errors:
                print(f"FAIL: {error}", file=sys.stderr)
            return 1
        print('{"comment_style":"pass"}')
        return 0
    print("usage: check_comment_style.py (--check | --fixture)", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
