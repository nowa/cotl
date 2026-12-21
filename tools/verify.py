"""End-to-end verification suite for cotl and cotl.dev.

Checks:
1. Bilingual parity between `docs/en/` and `docs/zh/` (matching page tree,
   heading-level sequence, RFC `## Specification` -> `## 规范`, and fenced
   code-block counts).
2. Chinese prose guardrails (`docs/zh/` and `README.zh.md`: rejects literal
   English calques and mistranslated technical terms).
3. WCAG 2.1 AA contrast ratios (>= 4.5:1) for all semantic text and signal
   tokens across both Light (Warm Paper) and Dark (Obsidian Glass) themes in
   `site/assets/css/site.css`.
4. Compiler & canonical layout verification: runs the real `cotl` binary
   (`cotl check` and `cotl fmt --check`) against every ```cotl block in the
   authored `cotl.dev` documentation and every preset in `playground.js`.
5. Built site integrity (`site/public/`): WASM magic & stripped size budget,
   Cloudflare Pages `_headers`, JSON search indexes, `llms.txt`, and zero broken
   internal links or `#anchor` fragments across every generated HTML page.
"""

from __future__ import annotations

import gzip
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parent.parent
DOCS_EN = ROOT / "docs" / "en"
DOCS_ZH = ROOT / "docs" / "zh"
SITE_CSS = ROOT / "site" / "assets" / "css" / "site.css"
PLAYGROUND_JS = ROOT / "site" / "assets" / "js" / "playground.js"
PUBLIC_DIR = ROOT / "site" / "public"

BANNED_ZH_PHRASES: tuple[tuple[str, str], ...] = (
    ("持有者的计数", "引用计数"),
    ("一行指令", "字节码指令序列"),
    ("运行的形态", "可执行的中间表示（IR）"),
    ("把每个名字显示成它是的东西", "按标识符的实际语义高亮着色"),
    ("不收走它", "不回收子进程"),
    ("按八个八个读", "按八进制解析"),
    ("按八来读", "按八进制解析"),
    ("把运行放下来", "挂起运行状态"),
    ("宿主保留的地方", "开启状态持久化时"),
    ("构建时做出来的包", "构建期预生成宿主能力包"),
    ("备用屏幕", "alternate screen"),
    ("拉取请求", "pull request"),
    ("套接字", "socket"),
)

COTTY_PACK_JSON = json.dumps(
    {
        "pack": "cotty",
        "version": 0,
        "facts": [
            {"name": "cwd", "type": {"type": "string"}},
            {"name": "session", "type": {"type": "string"}},
            {"name": "state", "type": {"type": "string"}},
            {"name": "program", "type": {"type": "string"}},
            {"name": "job", "type": {"type": "array", "items": {"type": "string"}}},
            {"name": "panes", "type": {"type": "integer"}},
            {"name": "zoomed", "type": {"type": "boolean"}},
            {"name": "alt_screen", "type": {"type": "boolean"}},
            {"name": "pane.left", "type": {"type": "boolean"}},
            {"name": "pane.right", "type": {"type": "boolean"}},
            {"name": "agent.app", "type": {"type": "string"}},
            {"name": "agent.state", "type": {"type": "string"}},
            {"name": "var.*", "type": {"type": "string"}},
        ],
        "actions": [
            {
                "name": "ask.text",
                "effect": ["asks"],
                "params": {
                    "type": "object",
                    "properties": {
                        "title": {"type": "string"},
                        "initial": {"type": "string"},
                    },
                    "required": ["title"],
                },
                "returns": {"type": "string"},
            },
            {
                "name": "ask.pick",
                "effect": ["asks", "starts"],
                "params": {
                    "type": "object",
                    "properties": {
                        "title": {"type": "string"},
                        "options": {"type": "array"},
                        "command": {"type": "array", "items": {"type": "string"}},
                    },
                    "required": ["title"],
                },
                "returns": {"type": "string"},
            },
            {
                "name": "tab.new",
                "params": {
                    "type": "object",
                    "properties": {
                        "folder": {"type": "string"},
                        "name": {"type": "string"},
                        "on": {"type": "string"},
                        "command": {"type": "array", "items": {"type": "string"}},
                    },
                },
            },
            {
                "name": "tab.rename",
                "params": {
                    "type": "object",
                    "properties": {"name": {"type": "string"}},
                    "required": ["name"],
                },
            },
            {
                "name": "pane.focus",
                "params": {
                    "type": "object",
                    "properties": {
                        "to": {"type": "string"},
                        "wrap": {"type": "boolean"},
                    },
                    "required": ["to"],
                },
            },
            {
                "name": "pane.split",
                "effect": ["starts"],
                "params": {
                    "type": "object",
                    "properties": {
                        "direction": {"type": "string"},
                        "on": {"type": "string"},
                        "command": {"type": "array", "items": {"type": "string"}},
                    },
                },
            },
            {
                "name": "popup.open",
                "effect": ["starts"],
                "params": {
                    "type": "object",
                    "properties": {
                        "command": {"type": "array", "items": {"type": "string"}},
                        "width": {"type": "string"},
                        "height": {"type": "string"},
                    },
                    "required": ["command"],
                },
            },
            {
                "name": "notice.show",
                "params": {
                    "type": "object",
                    "properties": {"text": {"type": "string"}},
                    "required": ["text"],
                },
            },
            {
                "name": "text.send",
                "effect": ["types"],
                "main": "text",
                "params": {
                    "type": "object",
                    "properties": {"text": {"type": "string"}},
                    "required": ["text"],
                },
            },
            {"name": "inbox.open"},
        ],
        "events": [
            {"name": "agent", "fields": {"type": "object"}},
            {"name": "command", "fields": {"type": "object"}},
            {
                "name": "request",
                "fields": {"type": "object"},
                "combine": ["deny", "allow"],
                "answers": [
                    {
                        "name": "deny",
                        "main": "text",
                        "params": {
                            "type": "object",
                            "properties": {"text": {"type": "string"}},
                            "required": ["text"],
                        },
                    },
                    {"name": "allow"},
                ],
            },
        ],
    }
)

PLACE_KEY_JSON = json.dumps(
    {
        "place": "key",
        "level": 1,
        "packs": ["clock", "env", "file", "cotty"],
        "only": [
            "clock.now",
            "env",
            "file.exists",
            "cwd",
            "session",
            "state",
            "program",
            "job",
            "panes",
            "zoomed",
            "alt_screen",
            "pane.*",
            "agent.*",
            "var.*",
        ],
        "keeps": False,
        "units": 10000,
    }
)

PLACE_COTTY_JSON = json.dumps(
    {
        "place": "cotty",
        "level": 2,
        "packs": ["clock", "env", "file", "cotty"],
        "keeps": True,
        "units": 1000000,
        "calls": 1000,
    }
)


@dataclass(frozen=True)
class FencedBlock:
    lang: str
    line: int
    code: str


@dataclass(frozen=True)
class ParsedMarkdown:
    headings: list[tuple[int, str]]
    blocks: list[FencedBlock]
    prose_lines: list[tuple[int, str]]


def parse_markdown(text: str) -> ParsedMarkdown:
    lines = text.splitlines()
    idx = 0
    if lines and lines[0].strip() == "---":
        idx = 1
        while idx < len(lines) and lines[idx].strip() != "---":
            idx += 1
        idx += 1

    headings: list[tuple[int, str]] = []
    blocks: list[FencedBlock] = []
    prose_lines: list[tuple[int, str]] = []

    in_fence = False
    fence_char = ""
    fence_len = 0
    block_lang = ""
    block_start = 0
    block_buf: list[str] = []

    for line_no in range(idx + 1, len(lines) + 1):
        raw = lines[line_no - 1]
        stripped = raw.lstrip()
        m_fence = re.match(r"^(`{3,}|~{3,})(.*)$", stripped)
        if m_fence:
            marker, info = m_fence.group(1), m_fence.group(2).strip()
            if not in_fence:
                in_fence = True
                fence_char = marker[0]
                fence_len = len(marker)
                block_lang = info.split()[0] if info else ""
                block_start = line_no
                block_buf = []
                continue
            if marker[0] == fence_char and len(marker) >= fence_len and not info:
                in_fence = False
                blocks.append(
                    FencedBlock(
                        lang=block_lang,
                        line=block_start,
                        code="\n".join(block_buf) + "\n",
                    )
                )
                continue

        if in_fence:
            block_buf.append(raw)
            continue

        m_head = re.match(r"^(#{1,6})\s+(.+?)\s*$", raw)
        if m_head:
            headings.append((len(m_head.group(1)), m_head.group(2)))
        prose_lines.append((line_no, raw))

    return ParsedMarkdown(headings=headings, blocks=blocks, prose_lines=prose_lines)


def check_bilingual_and_prose(errors: list[str]) -> list[tuple[str, FencedBlock]]:
    en_pages = {p.relative_to(DOCS_EN).as_posix() for p in DOCS_EN.rglob("*.md")}
    zh_pages = {p.relative_to(DOCS_ZH).as_posix() for p in DOCS_ZH.rglob("*.md")}

    only_en = sorted(en_pages - zh_pages)
    only_zh = sorted(zh_pages - en_pages)
    if only_en:
        errors.append(f"Pages missing in docs/zh/: {only_en}")
    if only_zh:
        errors.append(f"Pages missing in docs/en/: {only_zh}")

    cotl_snippets: list[tuple[str, FencedBlock]] = []

    for rel in sorted(en_pages & zh_pages):
        en_md = parse_markdown((DOCS_EN / rel).read_text(encoding="utf-8"))
        zh_md = parse_markdown((DOCS_ZH / rel).read_text(encoding="utf-8"))

        en_levels = [lvl for lvl, _ in en_md.headings]
        zh_levels = [lvl for lvl, _ in zh_md.headings]
        if en_levels != zh_levels:
            errors.append(
                f"Heading level mismatch in {rel}: en={en_levels} vs zh={zh_levels}"
            )

        if len(en_md.blocks) != len(zh_md.blocks):
            errors.append(
                f"Code block count mismatch in {rel}: en={len(en_md.blocks)} vs zh={len(zh_md.blocks)}"
            )

        if rel.startswith("rfcs/00"):
            has_en_spec = (2, "Specification") in en_md.headings
            has_zh_spec = (2, "规范") in zh_md.headings
            if has_en_spec and not has_zh_spec:
                errors.append(
                    f"RFC {rel}: `## Specification` must map to `## 规范` in zh"
                )

        for line_no, text in zh_md.prose_lines:
            no_code = re.sub(r"`[^`]*`", "", text)
            for banned, replacement in BANNED_ZH_PHRASES:
                if banned in no_code:
                    errors.append(
                        f"docs/zh/{rel}:{line_no}: banned literal calque `{banned}` (use `{replacement}`)"
                    )

        if not rel.startswith("rfcs/00"):
            for blk in en_md.blocks:
                if blk.lang == "cotl":
                    cotl_snippets.append((f"docs/en/{rel}:{blk.line}", blk))
            for blk in zh_md.blocks:
                if blk.lang == "cotl":
                    cotl_snippets.append((f"docs/zh/{rel}:{blk.line}", blk))

    readme_zh = parse_markdown((ROOT / "README.zh.md").read_text(encoding="utf-8"))
    for line_no, text in readme_zh.prose_lines:
        no_code = re.sub(r"`[^`]*`", "", text)
        for banned, replacement in BANNED_ZH_PHRASES:
            if banned in no_code:
                errors.append(
                    f"README.zh.md:{line_no}: banned literal calque `{banned}` (use `{replacement}`)"
                )

    return cotl_snippets


def srgb_luminance(hex_color: str) -> float:
    raw = hex_color.lstrip("#")
    if len(raw) == 3:
        raw = "".join(ch * 2 for ch in raw)
    channels: list[float] = []
    for offset in (0, 2, 4):
        c = int(raw[offset : offset + 2], 16) / 255.0
        channels.append(c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4)
    return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2]


def contrast_ratio(fg: str, bg: str) -> float:
    l1 = srgb_luminance(fg)
    l2 = srgb_luminance(bg)
    hi, lo = (l1, l2) if l1 >= l2 else (l2, l1)
    return (hi + 0.05) / (lo + 0.05)


def extract_theme_vars(css: str, selector: str) -> dict[str, str]:
    pattern = re.escape(selector) + r"\s*\{([^}]*)\}"
    m = re.search(pattern, css, flags=re.DOTALL)
    if not m:
        return {}
    return dict(re.findall(r"(--[a-z0-9-]+)\s*:\s*(#[0-9a-fA-F]{3,6})\b", m.group(1)))


def check_wcag_contrast(errors: list[str]) -> None:
    css = SITE_CSS.read_text(encoding="utf-8")
    themes = {
        "light": extract_theme_vars(css, ":root"),
        "dark": extract_theme_vars(css, ':root[data-theme="dark"]'),
    }
    fg_tokens = ("--ink", "--ink-2", "--ink-3", "--blue", "--rose")
    bg_tokens = ("--paper", "--surface")

    for theme_name, palette in themes.items():
        for key in (*fg_tokens, *bg_tokens):
            if key not in palette:
                errors.append(f"site.css ({theme_name}): missing color token `{key}`")
        if any(k not in palette for k in (*fg_tokens, *bg_tokens)):
            continue
        for bg_key in bg_tokens:
            for fg_key in fg_tokens:
                ratio = contrast_ratio(palette[fg_key], palette[bg_key])
                if ratio < 4.5:
                    errors.append(
                        f"WCAG AA failure in {theme_name} theme: {fg_key} ({palette[fg_key]}) "
                        f"on {bg_key} ({palette[bg_key]}) = {ratio:.2f}:1 (< 4.5:1)"
                    )


def find_cotl_binary() -> Path | None:
    if env_bin := os.environ.get("COTL_BIN"):
        p = Path(env_bin)
        if p.is_file():
            return p
    for candidate in (
        ROOT / "target" / "release" / "cotl",
        ROOT / "target" / "debug" / "cotl",
    ):
        if candidate.is_file():
            return candidate
    if which := shutil.which("cotl"):
        return Path(which)
    if cargo_target := os.environ.get("CARGO_TARGET_DIR"):
        for profile in ("release", "debug"):
            p = Path(cargo_target) / profile / "cotl"
            if p.is_file():
                return p
    return None


def extract_playground_presets() -> list[tuple[str, str]]:
    js = PLAYGROUND_JS.read_text(encoding="utf-8")
    presets: list[tuple[str, str]] = []
    for idx, m in enumerate(
        re.finditer(r"id:\s*\"([^\"]+)\".*?code:\s*`([^`]*)`", js, flags=re.DOTALL),
        start=1,
    ):
        preset_id = m.group(1)
        code = m.group(2).replace("\\`", "`").replace("\\${", "${")
        if not code.endswith("\n"):
            code += "\n"
        presets.append((f"playground.js:{preset_id}#{idx}", code))
    return presets


def check_cotl_snippets(
    snippets: list[tuple[str, FencedBlock]], errors: list[str]
) -> int:
    cotl_bin = find_cotl_binary()
    if cotl_bin is None:
        errors.append("Could not locate built `cotl` binary to verify code blocks")
        return 0

    presets = extract_playground_presets()
    if len(presets) < 6:
        errors.append(
            f"Expected at least 6 playground presets in playground.js, found {len(presets)}"
        )
    all_items: list[tuple[str, str]] = [
        (origin, blk.code) for origin, blk in snippets
    ] + presets

    with tempfile.TemporaryDirectory(prefix="cotl-verify-") as tmp_str:
        tmp = Path(tmp_str)
        (tmp / "lib").mkdir()
        (tmp / "lib" / "pictures.cotl").write_text(
            'fn small(p) = f"{path.parent(p)}/{path.stem(p)}.small.{path.ext(p)}"\n'
            'example small("img/cat.jpg") gives "img/cat.small.jpg"\n',
            encoding="utf-8",
        )
        (tmp / "lib" / "ver.cotl").write_text(
            'fn clean(tag) = if tag starts "v" then slice(tag, 1, len(tag)) else tag\n'
            'example clean("v1.4.0") gives "1.4.0"\n',
            encoding="utf-8",
        )
        cotty_pack = tmp / "cotty.pack.json"
        cotty_pack.write_text(COTTY_PACK_JSON, encoding="utf-8")
        place_key = tmp / "key.place.json"
        place_key.write_text(PLACE_KEY_JSON, encoding="utf-8")
        place_cotty = tmp / "cotty.place.json"
        place_cotty.write_text(PLACE_COTTY_JSON, encoding="utf-8")

        for idx, (origin, code) in enumerate(all_items):
            sample = tmp / f"sample_{idx}.cotl"
            check_code = code
            extra_args: list[str] = []

            first_non_comment = ""
            for raw_line in code.splitlines():
                s = raw_line.strip()
                if not s or s.startswith("#"):
                    continue
                first_non_comment = s
                break

            base_packs = [
                "--pack",
                str(ROOT / "std" / "packs" / "clock.json"),
                "--pack",
                str(ROOT / "std" / "packs" / "env.json"),
                "--pack",
                str(ROOT / "std" / "packs" / "file.json"),
                "--pack",
                str(cotty_pack),
            ]
            if first_non_comment == "place key":
                check_code = code.replace("place key\n", "", 1)
                extra_args = ["--place", str(place_key), *base_packs]
            elif first_non_comment == "place cotty":
                check_code = code.replace("place cotty\n", "", 1)
                extra_args = ["--place", str(place_cotty), *base_packs]

            sample.write_text(code, encoding="utf-8")
            if origin.startswith("playground.js:autofix#"):
                fix_proc = subprocess.run(
                    [str(cotl_bin), "check", "--fix", str(sample)],
                    cwd=tmp,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                if fix_proc.returncode != 0:
                    detail = (fix_proc.stderr + fix_proc.stdout).strip()
                    errors.append(
                        f"{origin}: `cotl check --fix` did not repair preset:\n{detail}"
                    )
                continue

            fmt_proc = subprocess.run(
                [str(cotl_bin), "fmt", "--check", str(sample)],
                capture_output=True,
                text=True,
                check=False,
            )
            if fmt_proc.returncode != 0:
                errors.append(
                    f"{origin}: failed `cotl fmt --check`: {fmt_proc.stderr.strip() or fmt_proc.stdout.strip()}"
                )

            sample.write_text(check_code, encoding="utf-8")
            chk_proc = subprocess.run(
                [str(cotl_bin), "check", *extra_args, str(sample)],
                cwd=tmp,
                capture_output=True,
                text=True,
                check=False,
            )
            if chk_proc.returncode != 0:
                detail = (chk_proc.stderr + chk_proc.stdout).strip()
                errors.append(f"{origin}: failed `cotl check`:\n{detail}")

    return len(all_items)


class PageInspector(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.ids: set[str] = set()
        self.refs: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        attr_map = dict(attrs)
        if elem_id := attr_map.get("id"):
            self.ids.add(elem_id)
        if tag in ("a", "link") and (href := attr_map.get("href")):
            self.refs.append(href)
        if tag in ("script", "img") and (src := attr_map.get("src")):
            self.refs.append(src)


def resolve_public_target(from_html: Path, url_path: str) -> Path | None:
    if url_path.startswith("/"):
        rel = url_path.lstrip("/")
        base = PUBLIC_DIR / rel
    else:
        base = (from_html.parent / url_path).resolve()
        if not str(base).startswith(str(PUBLIC_DIR.resolve())):
            return None

    if base.is_file():
        return base
    if base.is_dir() and (base / "index.html").is_file():
        return base / "index.html"
    if not url_path.endswith("/") and (base / "index.html").is_file():
        return base / "index.html"
    return None


def check_built_site(errors: list[str]) -> int:
    if not PUBLIC_DIR.is_dir():
        errors.append(f"Missing Hugo output directory `{PUBLIC_DIR}`")
        return 0

    wrangler = ROOT / "wrangler.jsonc"
    if not wrangler.is_file():
        errors.append("Missing `wrangler.jsonc` at repository root")
    else:
        wrangler_body = "\n".join(
            line
            for line in wrangler.read_text(encoding="utf-8").splitlines()
            if not line.lstrip().startswith("//")
        )
        try:
            cfg = json.loads(wrangler_body)
            if (
                cfg.get("name") != "cotl"
                or cfg.get("assets", {}).get("directory") != "./site/public"
            ):
                errors.append(
                    "wrangler.jsonc must configure `name: cotl` and `assets.directory: ./site/public`"
                )
        except json.JSONDecodeError as exc:
            errors.append(f"Invalid JSONC in wrangler.jsonc: {exc}")

    headers = PUBLIC_DIR / "_headers"
    has_wasm_mime = (
        headers.is_file()
        and "Content-Type: application/wasm" in headers.read_text(encoding="utf-8")
    )
    if not has_wasm_mime:
        errors.append(
            "site/public/_headers must exist and declare `Content-Type: application/wasm`"
        )

    wasm = PUBLIC_DIR / "wasm" / "cotl_wasm.wasm"
    if not wasm.is_file():
        errors.append("Missing `site/public/wasm/cotl_wasm.wasm`")
    else:
        head = wasm.read_bytes()[:8]
        raw_bytes = wasm.read_bytes()
        size = len(raw_bytes)
        gz_size = len(gzip.compress(raw_bytes, compresslevel=9))
        if head != b"\x00asm\x01\x00\x00\x00":
            errors.append(f"Invalid core WebAssembly header in {wasm}: {head!r}")
        if size > 1_258_291:
            errors.append(f"cotl_wasm.wasm exceeds 1.2 MiB raw budget ({size} bytes)")
        if gz_size > 524_288:
            errors.append(
                f"cotl_wasm.wasm exceeds 512 KiB gzip budget ({gz_size} bytes)"
            )

    for idx_rel in ("search.json", "zh/search.json"):
        idx_path = PUBLIC_DIR / idx_rel
        if not idx_path.is_file():
            errors.append(f"Missing search index `{idx_rel}`")
        else:
            try:
                entries = json.loads(idx_path.read_text(encoding="utf-8"))
                if not isinstance(entries, list) or len(entries) < 10:
                    errors.append(f"Search index `{idx_rel}` has too few entries")
            except json.JSONDecodeError as exc:
                errors.append(f"Invalid JSON in `{idx_rel}`: {exc}")

    for txt_rel in ("llms.txt", "llms-full.txt"):
        if not (PUBLIC_DIR / txt_rel).is_file():
            errors.append(f"Missing LLM documentation export `{txt_rel}`")

    html_files = sorted(PUBLIC_DIR.rglob("*.html"))
    parsed_pages: dict[Path, PageInspector] = {}
    for html_file in html_files:
        inspector = PageInspector()
        inspector.feed(html_file.read_text(encoding="utf-8"))
        parsed_pages[html_file.resolve()] = inspector

    for html_file, inspector in parsed_pages.items():
        rel_from = html_file.relative_to(PUBLIC_DIR).as_posix()
        for ref in inspector.refs:
            if ref.startswith(
                ("http://", "https://", "mailto:", "data:", "javascript:")
            ):
                continue
            parts = urlsplit(ref)
            path_str = unquote(parts.path)
            frag = unquote(parts.fragment)

            if not path_str:
                if frag and frag not in inspector.ids:
                    errors.append(f"{rel_from}: broken same-page anchor `#{frag}`")
                continue

            target = resolve_public_target(html_file, path_str)
            if target is None:
                errors.append(f"{rel_from}: broken internal link `{ref}`")
                continue

            if frag and target.suffix == ".html":
                target_inspector = parsed_pages.get(target.resolve())
                if target_inspector and frag not in target_inspector.ids:
                    target_rel = target.relative_to(PUBLIC_DIR).as_posix()
                    errors.append(
                        f"{rel_from}: broken fragment `{ref}` (missing id `{frag}` in {target_rel})"
                    )

    return len(html_files)


def main() -> int:
    errors: list[str] = []

    snippets = check_bilingual_and_prose(errors)
    check_wcag_contrast(errors)
    checked_snippets = check_cotl_snippets(snippets, errors)
    checked_html = check_built_site(errors)

    if errors:
        print(f"verify.py: {len(errors)} failure(s):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1

    wasm_bytes = (PUBLIC_DIR / "wasm" / "cotl_wasm.wasm").read_bytes()
    wasm_kb = len(wasm_bytes) / 1024.0
    wasm_gz_kb = len(gzip.compress(wasm_bytes, compresslevel=9)) / 1024.0
    print(
        f"ok: {checked_html} HTML pages, {checked_snippets} cotl snippets/presets, "
        f"WCAG AA contrast, bilingual parity, wasm={wasm_kb:.1f} KiB ({wasm_gz_kb:.1f} KiB gzip)"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
