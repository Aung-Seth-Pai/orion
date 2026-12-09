"""Zero-dependency YAML subset parser for GitHub Actions workflow contract tests.

Supports the YAML constructs used across Orion's workflow and Dependabot files:
block mappings, block sequences (including `- key: value` entries), flow
sequences (`[...]`), flow mappings (`{...}`), block scalars (`|`, `|-`, `|+`,
`>`, `>-`, `>+`), quoted and plain scalars, and `#` comments.

Mapping keys are always kept as strings (so YAML 1.1 `on:` stays `"on"`).
"""

from __future__ import annotations

import re
from pathlib import Path
from typing import Any

_BLOCK_SCALAR_RE = re.compile(r"^([|>])([+-])?(\d+)?$")
_INT_RE = re.compile(r"^-?(?:0|[1-9]\d*)$")


def strip_inline_comment(text: str) -> str:
    """Remove a trailing `# ...` comment outside single/double quotes."""
    in_single = False
    in_double = False
    i = 0
    while i < len(text):
        ch = text[i]
        if in_single:
            if ch == "'":
                if i + 1 < len(text) and text[i + 1] == "'":
                    i += 2
                    continue
                in_single = False
        elif in_double:
            if ch == "\\" and i + 1 < len(text):
                i += 2
                continue
            if ch == '"':
                in_double = False
        else:
            if ch == "'":
                in_single = True
            elif ch == '"':
                in_double = True
            elif ch == "#" and (i == 0 or text[i - 1].isspace()):
                return text[:i].rstrip()
        i += 1
    return text.rstrip()


def _find_mapping_colon(text: str) -> int:
    """Return index of key/value `:` separator outside quotes/brackets, or -1."""
    in_single = False
    in_double = False
    depth = 0
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if in_single:
            if ch == "'":
                if i + 1 < n and text[i + 1] == "'":
                    i += 2
                    continue
                in_single = False
        elif in_double:
            if ch == "\\" and i + 1 < n:
                i += 2
                continue
            if ch == '"':
                in_double = False
        else:
            if ch == "'":
                in_single = True
            elif ch == '"':
                in_double = True
            elif ch in "[{":
                depth += 1
            elif ch in "]}":
                depth = max(0, depth - 1)
            elif ch == ":" and depth == 0:
                if i + 1 == n or text[i + 1].isspace():
                    return i
        i += 1
    return -1


def _split_flow_items(text: str) -> list[str]:
    """Split comma-separated flow sequence/mapping items outside quotes/brackets."""
    items: list[str] = []
    buf: list[str] = []
    in_single = False
    in_double = False
    depth = 0
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if in_single:
            buf.append(ch)
            if ch == "'":
                if i + 1 < n and text[i + 1] == "'":
                    buf.append(text[i + 1])
                    i += 2
                    continue
                in_single = False
        elif in_double:
            buf.append(ch)
            if ch == "\\" and i + 1 < n:
                buf.append(text[i + 1])
                i += 2
                continue
            if ch == '"':
                in_double = False
        else:
            if ch == "'":
                in_single = True
                buf.append(ch)
            elif ch == '"':
                in_double = True
                buf.append(ch)
            elif ch in "[{":
                depth += 1
                buf.append(ch)
            elif ch in "]}":
                depth = max(0, depth - 1)
                buf.append(ch)
            elif ch == "," and depth == 0:
                items.append("".join(buf).strip())
                buf = []
            else:
                buf.append(ch)
        i += 1
    tail = "".join(buf).strip()
    if tail:
        items.append(tail)
    return items


def _unquote_key(raw: str) -> str:
    raw = raw.strip()
    if len(raw) >= 2 and raw[0] == "'" and raw[-1] == "'":
        return raw[1:-1].replace("''", "'")
    if len(raw) >= 2 and raw[0] == '"' and raw[-1] == '"':
        return _unescape_double_quoted(raw[1:-1])
    return raw


def _unescape_double_quoted(inner: str) -> str:
    out: list[str] = []
    i = 0
    while i < len(inner):
        if inner[i] == "\\" and i + 1 < len(inner):
            nxt = inner[i + 1]
            mapping = {"n": "\n", "r": "\r", "t": "\t", '"': '"', "\\": "\\"}
            out.append(mapping.get(nxt, nxt))
            i += 2
        else:
            out.append(inner[i])
            i += 1
    return "".join(out)


def _parse_single_quoted_scalar(s: str) -> str:
    """Parse a strict YAML single-quoted scalar, rejecting trailing characters."""
    out: list[str] = []
    i = 1
    n = len(s)
    while i < n:
        if s[i] == "'":
            if i + 1 < n and s[i + 1] == "'":
                out.append("'")
                i += 2
                continue
            if i == n - 1:
                return "".join(out)
            raise ValueError(
                f"Invalid single-quoted YAML scalar (trailing content after closing quote): {s!r}"
            )
        out.append(s[i])
        i += 1
    raise ValueError(f"Unterminated single-quoted YAML scalar: {s!r}")


def _parse_double_quoted_scalar(s: str) -> str:
    """Parse a strict YAML double-quoted scalar, rejecting trailing characters."""
    out: list[str] = []
    i = 1
    n = len(s)
    while i < n:
        ch = s[i]
        if ch == "\\" and i + 1 < n:
            nxt = s[i + 1]
            mapping = {"n": "\n", "r": "\r", "t": "\t", '"': '"', "\\": "\\"}
            out.append(mapping.get(nxt, nxt))
            i += 2
            continue
        if ch == '"':
            if i == n - 1:
                return "".join(out)
            raise ValueError(
                f"Invalid double-quoted YAML scalar (trailing content after closing quote): {s!r}"
            )
        out.append(ch)
        i += 1
    raise ValueError(f"Unterminated double-quoted YAML scalar: {s!r}")


def parse_scalar(raw: str) -> Any:
    """Parse a YAML scalar, flow sequence, or flow mapping."""
    s = raw.strip()
    if not s:
        return None
    if s[0] == "'":
        return _parse_single_quoted_scalar(s)
    if s[0] == '"':
        return _parse_double_quoted_scalar(s)
    if s.startswith("[") and s.endswith("]"):
        inner = s[1:-1].strip()
        if not inner:
            return []
        return [parse_scalar(item) for item in _split_flow_items(inner)]
    if s.startswith("{") and s.endswith("}"):
        inner = s[1:-1].strip()
        if not inner:
            return {}
        result: dict[str, Any] = {}
        for item in _split_flow_items(inner):
            colon = _find_mapping_colon(item)
            if colon < 0:
                raise ValueError(f"Invalid flow mapping entry: {item!r}")
            k = _unquote_key(item[:colon])
            v = parse_scalar(item[colon + 1 :])
            result[k] = v
        return result
    low = s.lower()
    if low == "true":
        return True
    if low == "false":
        return False
    if low in ("null", "~"):
        return None
    if _INT_RE.match(s):
        return int(s)
    return s


class _Parser:
    def __init__(self, text: str) -> None:
        self.lines = text.splitlines()
        self.n = len(self.lines)
        self.idx = 0

    def _skip_blank_and_comments(self) -> None:
        while self.idx < self.n:
            stripped = self.lines[self.idx].strip()
            if not stripped or stripped.startswith("#"):
                self.idx += 1
            else:
                break

    def _indent_of(self, line: str) -> int:
        return len(line) - len(line.lstrip(" "))

    def parse(self) -> Any:
        self._skip_blank_and_comments()
        if self.idx >= self.n:
            return {}
        return self._parse_block(self._indent_of(self.lines[self.idx]))

    def _parse_block(self, min_indent: int) -> Any:
        self._skip_blank_and_comments()
        if self.idx >= self.n:
            return None
        line = self.lines[self.idx]
        indent = self._indent_of(line)
        if indent < min_indent:
            return None
        content = line[indent:]
        if content == "-" or content.startswith("- "):
            return self._parse_sequence(indent)
        return self._parse_mapping(indent)

    def _parse_block_scalar(self, header: str, parent_indent: int) -> str:
        match = _BLOCK_SCALAR_RE.match(header)
        if not match:
            raise ValueError(f"Unsupported block scalar header: {header!r}")
        style, chomp = match.group(1), match.group(2) or ""
        collected: list[tuple[bool, str]] = []
        block_indent: int | None = None

        while self.idx < self.n:
            raw_line = self.lines[self.idx]
            if not raw_line.strip():
                collected.append((True, ""))
                self.idx += 1
                continue
            ind = self._indent_of(raw_line)
            if block_indent is None:
                if ind <= parent_indent:
                    break
                block_indent = ind
            if ind < block_indent:
                break
            collected.append((False, raw_line[block_indent:]))
            self.idx += 1

        trailing_blanks = 0
        while collected and collected[-1][0]:
            collected.pop()
            trailing_blanks += 1

        lines = [line for _, line in collected]
        if style == ">":
            text = self._fold_lines(lines)
        else:
            text = "\n".join(lines)

        if chomp == "-":
            return text
        if chomp == "+":
            return text + "\n" * (1 + trailing_blanks)
        return text + ("\n" if lines else "")

    @staticmethod
    def _fold_lines(lines: list[str]) -> str:
        if not lines:
            return ""
        parts: list[str] = []
        for i, line in enumerate(lines):
            if i == 0:
                parts.append(line)
            elif line == "" or lines[i - 1] == "":
                parts.append("\n" + line)
            else:
                parts.append(" " + line)
        return "".join(parts)

    def _parse_value(self, val_str: str, parent_indent: int) -> Any:
        val_str = strip_inline_comment(val_str).strip()
        if not val_str:
            self._skip_blank_and_comments()
            if self.idx < self.n and self._indent_of(self.lines[self.idx]) > parent_indent:
                return self._parse_block(self._indent_of(self.lines[self.idx]))
            return None
        if _BLOCK_SCALAR_RE.match(val_str):
            return self._parse_block_scalar(val_str, parent_indent)
        return parse_scalar(val_str)

    def _parse_mapping(self, base_indent: int) -> dict[str, Any]:
        mapping: dict[str, Any] = {}
        while True:
            self._skip_blank_and_comments()
            if self.idx >= self.n:
                break
            line = self.lines[self.idx]
            indent = self._indent_of(line)
            if indent < base_indent:
                break
            if indent > base_indent:
                raise ValueError(
                    f"Unexpected indentation at line {self.idx + 1}: {line!r}"
                )
            content = line[indent:]
            if content == "-" or content.startswith("- "):
                break
            colon = _find_mapping_colon(content)
            if colon < 0:
                raise ValueError(
                    f"Expected mapping entry at line {self.idx + 1}: {line!r}"
                )
            key = _unquote_key(content[:colon])
            rest = content[colon + 1 :]
            self.idx += 1
            mapping[key] = self._parse_value(rest, base_indent)
        return mapping

    def _parse_sequence(self, base_indent: int) -> list[Any]:
        seq: list[Any] = []
        while True:
            self._skip_blank_and_comments()
            if self.idx >= self.n:
                break
            line = self.lines[self.idx]
            indent = self._indent_of(line)
            if indent != base_indent:
                break
            content = line[indent:]
            if not (content == "-" or content.startswith("- ")):
                break
            after_dash = content[1:]
            stripped = after_dash.lstrip(" ")
            item_indent = indent + 1 + (len(after_dash) - len(stripped))
            self.idx += 1

            cleaned = strip_inline_comment(stripped).strip()
            if not cleaned:
                seq.append(self._parse_block(base_indent + 1))
                continue

            colon = _find_mapping_colon(stripped)
            if colon >= 0 and not (
                cleaned.startswith("{") and cleaned.endswith("}")
            ):
                key = _unquote_key(stripped[:colon])
                rest = stripped[colon + 1 :]
                item_map: dict[str, Any] = {}
                item_map[key] = self._parse_value(rest, item_indent)
                self._skip_blank_and_comments()
                if (
                    self.idx < self.n
                    and self._indent_of(self.lines[self.idx]) == item_indent
                ):
                    nxt_content = self.lines[self.idx][item_indent:]
                    if not (nxt_content == "-" or nxt_content.startswith("- ")):
                        more = self._parse_mapping(item_indent)
                        item_map.update(more)
                seq.append(item_map)
            elif _BLOCK_SCALAR_RE.match(cleaned):
                seq.append(self._parse_block_scalar(cleaned, base_indent))
            else:
                seq.append(parse_scalar(cleaned))
        return seq


def load_yaml_text(text: str) -> Any:
    """Parse a YAML document string into Python objects."""
    return _Parser(text).parse()


def load_yaml_file(path: Path) -> Any:
    """Read and parse a UTF-8 YAML file."""
    return load_yaml_text(path.read_text(encoding="utf-8"))
