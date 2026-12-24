// cotl.dev — Developer IDE Playground (Powered by cotl-core + cotl-lsp in WebAssembly)
// Features:
// - Exact token-span red/amber wavy squiggly underlines + inline Error Lens hints
// - Real `cotl-lsp` autocomplete popup on `.` or `Ctrl+Space`
// - Real `cotl-lsp` hover signature & documentation inspector as cursor moves
// - Single-issue `💡 Quick Fix` (via `Finding::fixed`) and `Fix All (--fix)`
// - Guided "Try it yourself" interactive chips so developers feel compiler feedback
// - Integrated Terminal (`$ cotl check && cotl run --dry-run`) + IDE Problems/Effects panel

(() => {
  "use strict";

  const presetSelect = document.getElementById("pg-preset");
  const hostModeSelect = document.getElementById("pg-host-mode");
  const filenameEl = document.getElementById("pg-filename");
  const dirtyDot = document.getElementById("pg-dirty-dot");
  const storyEl = document.getElementById("pg-story");
  const tryChipsBox = document.getElementById("pg-try-chips");
  const sourceInput = document.getElementById("pg-source");
  const highlightPre = document.getElementById("pg-highlight");
  const gutter = document.getElementById("pg-gutter");
  const acBox = document.getElementById("pg-autocomplete");
  const hoverText = document.getElementById("pg-hover-text");
  const inlineFixBtn = document.getElementById("pg-inline-fix");
  const cursorPosEl = document.getElementById("pg-cursor-pos");
  const placePill = document.getElementById("pg-place-pill");
  const timePill = document.getElementById("pg-time-pill");
  const worldLabel = document.getElementById("pg-world-label");
  const worldPills = document.getElementById("pg-world-pills");
  const toggleAssumesBtn = document.getElementById("pg-toggle-assumes");
  const assumesDrawer = document.getElementById("pg-assumes-drawer");
  const assumesInput = document.getElementById("pg-assumes");
  const terminalBox = document.getElementById("pg-terminal");
  const panelBody = document.getElementById("pg-panel-body");
  const cntProblems = document.getElementById("cnt-problems");
  const cntEffects = document.getElementById("cnt-effects");
  const btnRun = document.getElementById("pg-btn-run");
  const btnFmt = document.getElementById("pg-btn-fmt");
  const btnReset = document.getElementById("pg-btn-reset");
  const btnFixAll = document.getElementById("pg-btn-fix");

  if (!presetSelect || !sourceInput || !terminalBox || !panelBody) return;

  const isZh = document.body.dataset.lang === "zh";
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  const PRESETS = [
    {
      id: "release",
      file: "release.cotl",
      labelEn: "01 · Safe Release Script (cotl run · Level 3)",
      labelZh: "01 · 安全构建发布脚本 (cotl run · 日常脚本)",
      storyEn: "Checks git status, runs make build, and deploys pages with inline unit tests.",
      storyZh: "检查 Git 状态、执行构建并按路由复制静态文件，自带 --help 与内联测试。",
      worldPromptEn: "Git status:",
      worldPromptZh: "模拟 Git：",
      worlds: [
        {
          labelEn: "Clean",
          labelZh: "干净",
          assumes:
            'proc.read = ""\nfile.glob = ["public/index.html", "public/why.html"]',
        },
        {
          labelEn: "Dirty (M a.md)",
          labelZh: "未提交改动",
          assumes:
            'proc.read = " M docs/why.md"\nfile.glob = ["public/index.html", "public/why.html"]',
        },
      ],
      experiments: [
        {
          labelEn: "🧪 Try: Inject && and typo bug",
          labelZh: "🧪 试一试：故意写错变量与 &&",
          action: "mutate",
          mutate: (code) =>
            code.replace(
              'if changed != "" and not force {',
              'if changd != "" && !force {',
            ),
        },
        {
          labelEn: "🔒 Try: Restrict Host to Level 1",
          labelZh: "🔒 试一试：切到 Level 1 看编译器拦截动作",
          action: "mode",
          mode: "level1",
        },
      ],
      code: `# Builds the static pages and copies them to the target directory.
action main(to: text = "/srv/site", force: bool = false) {
  proc.read ["git", "status", "--porcelain"] as changed
  if changed != "" and not force {
    script.fail "there are uncommitted changes (pass --force to override)"
  }
  proc.run ["make", "build"]
  for page in file.glob("public/*.html") {
    file.copy from=page to=path.join(to, served(page))
  }
  out.print f"deployed to {to}"
}

# Keeps index.html intact and strips .html from clean routes.
fn served(page) =
  if path.stem(page) == "index" then "index.html" else path.stem(page)

example served("public/why.html") gives "why"
example served("public/index.html") gives "index.html"
`,
    },
    {
      id: "parallel",
      file: "thumbnails.cotl",
      labelEn: "02 · 4-Core Batch Taskfile (parallel 4 · Level 3)",
      labelZh: "02 · 多核并行批处理任务集 (替代 justfile / xargs)",
      storyEn: "Imports a pure helper module and runs ImageMagick across 4 parallel workers.",
      storyZh: "跨文件引入纯函数模块，过滤缺失缩略图并开启 parallel 4 多核并行处理。",
      worldPromptEn: "Cache:",
      worldPromptZh: "模拟磁盘：",
      worlds: [
        {
          labelEn: "2 missing",
          labelZh: "2 张待生成",
          assumes:
            'file.glob = ["photos/lattice.jpg", "photos/tape.jpg"]\nfile.exists = false',
        },
        {
          labelEn: "All cached",
          labelZh: "已全部缓存",
          assumes:
            'file.glob = ["photos/lattice.jpg", "photos/tape.jpg"]\nfile.exists = true',
        },
      ],
      experiments: [
        {
          labelEn: "🧪 Try: Inject shell -c injection trap",
          labelZh: "🧪 试一试：写入 sh -c 字符串拼接看编译器拦截",
          action: "mutate",
          mutate: (code) =>
            code.replace(
              '  out.print f"{len(todo)} thumbnails generated"',
              '  proc.run ["sh", "-c", f"rm -rf {folder}"]\n  out.print f"{len(todo)} thumbnails generated"',
            ),
        },
      ],
      code: `use "lib/pictures.cotl" as pictures

# Resizes pictures that have no thumbnail yet, four at a time.
action thumbnails(folder = "photos", width: int = 800) {
  let todo = [
    p for p in file.glob(path.join(folder, "*.jpg"))
    where not file.exists(pictures.small(p))
  ]
  proc.run ["convert", p, "-resize", text(width), pictures.small(p)] each p in todo parallel 4
  out.print f"{len(todo)} thumbnails generated"
}
`,
    },
    {
      id: "journal",
      file: "journal.cotl",
      labelEn: "03 · Systemd Journal Daemon (cotl serve · Level 2 + keeps)",
      labelZh: "03 · 常驻日志与定时规则守护 (cotl serve · 结构性必停)",
      storyEn: "Consumes journalctl JSON lines and hourly ticks; forbids unbounded while loops.",
      storyZh: "监听 journalctl 实时流与整点时钟，从语法上保证单次触发必停且状态跨重启保留。",
      worldPromptEn: "Event:",
      worldPromptZh: "输入事件：",
      worlds: [
        {
          labelEn: "sshd error (P2)",
          labelZh: "sshd 告警 (P2)",
          assumes:
            'event = {PRIORITY: "2", SYSLOG_IDENTIFIER: "sshd", MESSAGE: "auth timeout"}',
        },
        {
          labelEn: "Routine log (P6)",
          labelZh: "普通日志 (P6)",
          assumes:
            'event = {PRIORITY: "6", SYSLOG_IDENTIFIER: "systemd", MESSAGE: "timer ok"}',
        },
      ],
      experiments: [
        {
          labelEn: "🔒 Try: Add unbounded while loop in Level 2",
          labelZh: "🔒 试一试：在守护规则里写 while true 死循环",
          action: "mutate",
          mutate: (code) =>
            code.replace(
              "  set alerts = alerts + 1",
              "  while true { set alerts = alerts + 1 }",
            ),
        },
      ],
      code: `place serve lines journal

keep alerts = 0

# Sends a desktop alert on priority 0..3 journal lines (at most 20 queued).
on journal mode queue 20 when event.PRIORITY in ["0", "1", "2", "3"] {
  set alerts = alerts + 1
  proc.run ["notify-send", "--", event.SYSLOG_IDENTIFIER ?? "journal", event.MESSAGE]
}

# Prints a heartbeat every hour.
on clock.tick 1h {
  out.print f"{clock.now}: watching journal ({alerts} alerts)"
}
`,
    },
    {
      id: "cotty",
      file: "plugin.cotl",
      labelEn: "04 · App Plugin & Agent Hook (Level 2 · Replaces Embedded Lua)",
      labelZh: "04 · 应用插件与 Agent 护栏规则 (Level 2 · 替代内嵌 Lua 插件)",
      storyEn: "Sandboxed inside a host app via JSON packs: interactive prompt + held-2m notification, zero os.execute.",
      storyZh: "嵌入宿主应用的沙箱扩展（无 os.execute 越权）：交互输入框 + Agent 阻塞 2 分钟自动提醒。",
      worldPromptEn: "Agent:",
      worldPromptZh: "模拟状态：",
      worlds: [
        {
          labelEn: "Blocked 2m",
          labelZh: "Agent 等待拍板",
          assumes:
            'cwd = "/srv/cotty"\nask.text = "release-v0"\nagent.app = "claude"\nagent.state = "blocked"\nsession = "main/s1"\nevent = {session: "build/s4"}',
        },
        {
          labelEn: "Working",
          labelZh: "Agent 正常工作中",
          assumes:
            'cwd = "/srv/cotty"\nask.text = "release-v0"\nagent.app = "claude"\nagent.state = "working"\nsession = "main/s1"\nevent = {session: "build/s4"}',
        },
      ],
      experiments: [],
      code: `place cotty

# Prompts for a name and renames the focused tab; exits quietly on Esc.
action name_tab() {
  ask.text title="Name of the tab" initial=path.name(cwd) as chosen else { stop }
  tab.rename name=chosen
}

# Notifies when a background agent has waited for 2 minutes uninterrupted.
on agent held 2m every 15m when agent.state == "blocked" and session != event.session {
  notice.show text=f"{agent.app} in {path.name(cwd)} needs your decision"
}
`,
    },
    {
      id: "level1",
      file: "policy.cotl",
      labelEn: "05 · 38ns Embedded Predicate (Level 1 · Pure Compute, 0 I/O)",
      labelZh: "05 · 38 纳秒内嵌纯计算条件 (Level 1 · 零 I/O，替代 Lua 条件)",
      storyEn: "Evaluates in tens of nanoseconds inside a host hot path; compiler forbids all external I/O and loops.",
      storyZh: "嵌入宿主高频热路径在数十纳秒内完成纯计算，编译器从语法层彻底禁止一切外部 I/O 与循环。",
      worldPromptEn: "Pane:",
      worldPromptZh: "当前环境：",
      worlds: [
        {
          labelEn: "zsh in /srv",
          labelZh: "/srv 下运行 zsh",
          assumes: 'cwd = "/srv/cotty"\njob = ["zsh", "cargo"]\npanes = 2',
        },
        {
          labelEn: "vim + zoomed",
          labelZh: "正在 vim 且全屏",
          assumes:
            'cwd = "/srv/cotty"\njob = ["zsh", "vim"]\npanes = 2\nzoomed = true',
        },
      ],
      experiments: [
        {
          labelEn: "🧪 Try: Break example assertion",
          labelZh: "🧪 试一试：把 example 断言结果改成 true 看报错",
          action: "mutate",
          mutate: (code) =>
            code.replace(
              'example is_source("notes.txt") gives false',
              'example is_source("notes.txt") gives true',
            ),
        },
      ],
      code: `place key

fn is_source(name) = path.ext(name) in ["rs", "toml", "cotl"]

let open_test_popup =
  cwd starts "/srv/" and "vim" not in job and is_source(var.file)

let can_move_pane = panes > 1 and not zoomed

example is_source("core/lib.rs") gives true
example is_source("notes.txt") gives false
`,
    },
    {
      id: "autofix",
      file: "drift.cotl",
      labelEn: "06 · AI / Python / JS Syntax Drift (Quick Fix Demo)",
      labelZh: "06 · Python / JS 常见误写一键修复 (Quick Fix 演示)",
      storyEn: "Notice the wavy squiggles on def, null, &&, True, +=, and elif — fix them one by one or all at once!",
      storyZh: "观察编辑器中 def、null、&&、True、+=、elif 下方的红色波浪线，点击 Quick Fix 逐个或一键修复！",
      worldPromptEn: "Args:",
      worldPromptZh: "运行参数：",
      worlds: [{ labelEn: "Default", labelZh: "默认参数", assumes: "" }],
      experiments: [
        {
          labelEn: "💡 Click to Auto-Fix all 7 issues",
          labelZh: "💡 点此一键修复全部 7 处语法漂移",
          action: "fixall",
        },
      ],
      code: `# Click "Quick Fix" below to repair Python/JS/C habits in one pass.
def ready(tag, clean) =
  tag != null && clean == True

action main(tag = "v0.1.0") {
  let tries = 0
  tries += 1
  if ready(tag, True) {
    out.print f"shipping {tag} (attempt {tries})"
  } elif tag == "" {
    script.fail "empty tag"
  }
}
`,
    },
  ];

  const el = (tag, attrs = {}, ...children) => {
    const node = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (v === null || v === undefined) continue;
      if (k === "className") node.className = v;
      else if (k === "text") node.textContent = v;
      else node.setAttribute(k, String(v));
    }
    for (const child of children) {
      if (child === null || child === undefined) continue;
      node.appendChild(
        typeof child === "string" ? document.createTextNode(child) : child,
      );
    }
    return node;
  };

  let wasmExports = null;
  let currentIdx = 0;
  let currentWorldIdx = 0;
  let activePanelTab = "problems";
  let latestReport = null;

  // Autocomplete state
  let acItems = [];
  let acSelected = 0;
  let acReplaceFrom = 0;

  PRESETS.forEach((preset, idx) => {
    presetSelect.appendChild(
      el("option", {
        value: String(idx),
        text: isZh ? preset.labelZh : preset.labelEn,
      }),
    );
  });

  // ---Syntax Highlighter with Exact Diagnostic Wavy Squiggles + Inline Error Lens---
  const KEYWORDS = new Set([
    "action", "fn", "on", "let", "keep", "set", "place", "use",
    "example", "given", "gives", "when", "if", "then", "else",
    "for", "in", "where", "take", "while", "each", "parallel",
    "concurrent", "retry", "wait", "until", "up", "to", "within",
    "defer", "return", "stop", "fail", "pass", "mode", "held",
    "every", "lines", "pack", "as", "and", "or", "not", "starts",
    "ends", "matches",
  ]);
  const LITERALS = new Set([
    "true", "false", "none", "int", "num", "bool", "text", "list", "record",
  ]);
  const TOKEN_RE =
    /(#[^\n]*)|((?:f|re)?"(?:\\.|[^"\\\n])*"|'(?:[^'\n])*')|\b(\d+(?:\.\d+)?(?:ms|s|m|h|d)?)\b|\b([A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)?)\b/g;

  const tokenizeLine = (line) => {
    const segs = [];
    let last = 0;
    let firstToken = true;
    TOKEN_RE.lastIndex = 0;
    let m;
    while ((m = TOKEN_RE.exec(line)) !== null) {
      if (m.index > last) {
        const before = line.slice(last, m.index);
        segs.push({ text: before, cls: "" });
        if (before.trim().length > 0) firstToken = false;
      }
      const [full, cmt, str, num, ident] = m;
      let cls = "";
      if (cmt !== undefined) cls = "hl-cmt";
      else if (str !== undefined) cls = "hl-str";
      else if (num !== undefined) cls = "hl-num";
      else if (ident !== undefined) {
        const afterChar = line[m.index + full.length] || "";
        if (KEYWORDS.has(ident)) cls = "hl-kw";
        else if (LITERALS.has(ident)) cls = "hl-num";
        else if (afterChar === "(") cls = "hl-fn";
        else if (firstToken && ident.includes(".")) cls = "hl-act";
        else if (ident.includes(".")) cls = "hl-fn";
      }
      segs.push({ text: full, cls });
      firstToken = false;
      last = m.index + full.length;
    }
    if (last < line.length) {
      segs.push({ text: line.slice(last), cls: "" });
    }
    return segs;
  };

  const renderHighlightedEditor = (findings = [], activeLine1 = 1) => {
    const text = sourceInput.value;
    const lines = text.split("\n");

    // Map 1-based line -> diagnostics on that line
    const lineDiags = new Map();
    for (const f of findings) {
      if (!lineDiags.has(f.line)) lineDiags.set(f.line, []);
      lineDiags.get(f.line).push(f);
    }

    // 1. Gutter with active line + error dot indicator
    if (gutter) {
      const gFrag = document.createDocumentFragment();
      for (let ln = 1; ln <= lines.length; ln++) {
        const diags = lineDiags.get(ln);
        const hasErr = diags?.some((d) => d.level === "error");
        const hasWarn = !hasErr && diags?.length > 0;
        const cls = [
          "ide-gutter-ln",
          ln === activeLine1 ? "is-active" : "",
          hasErr ? "is-err" : hasWarn ? "is-warn" : "",
        ]
          .filter(Boolean)
          .join(" ");
        gFrag.appendChild(el("span", { className: cls, text: String(ln) }));
      }
      gutter.replaceChildren(gFrag);
      gutter.scrollTop = sourceInput.scrollTop;
    }

    // 2. Highlight layer with wavy squiggles + Error Lens end-of-line hint
    if (!highlightPre) return;
    const hFrag = document.createDocumentFragment();

    lines.forEach((line, idx) => {
      const ln = idx + 1;
      const diags = lineDiags.get(ln) || [];
      const segs = tokenizeLine(line);

      // Build per-character diagnostic severity mask for exact wavy squiggle ranges
      const mask = new Array(line.length).fill("");
      for (const d of diags) {
        const cStart = Math.max(0, (d.column || 1) - 1);
        const cEnd =
          d.end_line === ln && d.end_column > d.column
            ? Math.min(line.length, d.end_column - 1)
            : Math.min(line.length, cStart + 1);
        const sqCls = d.level === "error" ? "hl-squiggle-err" : "hl-squiggle-warn";
        for (let k = cStart; k < cEnd; k++) {
          if (mask[k] !== "hl-squiggle-err") mask[k] = sqCls;
        }
      }

      let pos = 0;
      for (const seg of segs) {
        let i = 0;
        while (i < seg.text.length) {
          const sq = mask[pos + i] || "";
          let j = i + 1;
          while (j < seg.text.length && (mask[pos + j] || "") === sq) j++;
          const chunk = seg.text.slice(i, j);
          const combined = [seg.cls, sq].filter(Boolean).join(" ");
          if (combined) {
            hFrag.appendChild(el("span", { className: combined, text: chunk }));
          } else {
            hFrag.appendChild(document.createTextNode(chunk));
          }
          i = j;
        }
        pos += seg.text.length;
      }

      // If error starts at/past EOL, place a visible 1-space squiggle marker
      if (diags.length > 0 && line.length === 0) {
        hFrag.appendChild(el("span", { className: "hl-squiggle-err", text: " " }));
      }

      // Inline Error Lens ghost annotation (first diagnostic on this line)
      if (diags.length > 0) {
        const primary = diags[0];
        const fixHint =
          typeof primary.fix === "string" && primary.fix.length > 0
            ? ` (fix → ${JSON.stringify(primary.fix)})`
            : "";
        hFrag.appendChild(
          el("span", {
            className:
              primary.level === "error" ? "hl-error-lens" : "hl-warn-lens",
            text: `   // ${primary.level === "error" ? "⊗" : "⚠"} ${primary.message.split("\n")[0]}${fixHint}`,
          }),
        );
      }

      if (idx < lines.length - 1) {
        hFrag.appendChild(document.createTextNode("\n"));
      }
    });

    if (text.endsWith("\n")) {
      hFrag.appendChild(document.createTextNode(" "));
    }

    highlightPre.replaceChildren(hFrag);
    highlightPre.scrollTop = sourceInput.scrollTop;
    highlightPre.scrollLeft = sourceInput.scrollLeft;
  };

  // Cursor line & 0-based (line0, col0)
  const getCaretPosition = () => {
    const offset = sourceInput.selectionStart || 0;
    const before = sourceInput.value.slice(0, offset);
    const lines = before.split("\n");
    const line0 = lines.length - 1;
    const col0 = lines[line0].length;
    return { offset, line0, col0, line1: line0 + 1, col1: col0 + 1 };
  };

  const jumpToLocation = (line1, col1 = 1, endCol1 = col1) => {
    const lines = sourceInput.value.split("\n");
    const safeLine = Math.max(1, Math.min(line1, lines.length));
    let start = 0;
    for (let i = 0; i < safeLine - 1; i++) start += lines[i].length + 1;
    const sPos = start + Math.max(0, col1 - 1);
    const ePos = start + Math.max(col1 - 1, endCol1 - 1);
    sourceInput.focus();
    sourceInput.setSelectionRange(sPos, ePos);
    sourceInput.scrollTop = Math.max(0, (safeLine - 5) * 22);
    updateCursorAndLsp(false);
  };

  // --- WASM Calls (`wasm_analyze_buffered` & `wasm_lsp_buffered`) ---
  const runWasmAnalyze = (source, mode, assumes) => {
    if (!wasmExports) return null;
    const s = encoder.encode(source);
    const m = encoder.encode(mode);
    const a = encoder.encode(assumes);
    const ptr = wasmExports.wasm_input_ptr(s.length + m.length + a.length);
    const mem = new Uint8Array(wasmExports.memory.buffer);
    mem.set(s, ptr);
    mem.set(m, ptr + s.length);
    mem.set(a, ptr + s.length + m.length);

    const t0 = performance.now();
    const outLen = wasmExports.wasm_analyze_buffered(
      s.length,
      m.length,
      a.length,
    );
    const elapsedMicros = Math.round((performance.now() - t0) * 1000);
    const outPtr = wasmExports.wasm_output_ptr();
    const json = decoder.decode(
      new Uint8Array(wasmExports.memory.buffer, outPtr, outLen),
    );
    return { report: JSON.parse(json), elapsedMicros };
  };

  const runWasmLsp = (source, mode, line0, col0, wantCompletion) => {
    if (!wasmExports || typeof wasmExports.wasm_lsp_buffered !== "function") {
      return null;
    }
    const s = encoder.encode(source);
    const m = encoder.encode(mode);
    const ptr = wasmExports.wasm_input_ptr(s.length + m.length);
    const mem = new Uint8Array(wasmExports.memory.buffer);
    mem.set(s, ptr);
    mem.set(m, ptr + s.length);
    const outLen = wasmExports.wasm_lsp_buffered(
      s.length,
      m.length,
      line0,
      col0,
      wantCompletion ? 1 : 0,
    );
    const outPtr = wasmExports.wasm_output_ptr();
    return JSON.parse(
      decoder.decode(new Uint8Array(wasmExports.memory.buffer, outPtr, outLen)),
    );
  };

  // --- LSP Hover Bar & Inline Quick-Fix Button ---
  const updateCursorAndLsp = (triggerCompletion = false) => {
    const { offset, line0, col0, line1, col1 } = getCaretPosition();
    if (cursorPosEl) cursorPosEl.textContent = `Ln ${line1}, Col ${col1}`;

    renderHighlightedEditor(latestReport?.findings || [], line1);

    // Check if cursor is on a diagnostic with a single-span Quick Fix
    let matchedFixIdx = -1;
    if (latestReport?.findings) {
      matchedFixIdx = latestReport.findings.findIndex(
        (f, idx) =>
          f.line === line1 &&
          latestReport.single_fixes &&
          typeof latestReport.single_fixes[idx] === "string",
      );
    }

    if (inlineFixBtn) {
      if (matchedFixIdx >= 0) {
        const f = latestReport.findings[matchedFixIdx];
        const patched = latestReport.single_fixes[matchedFixIdx];
        inlineFixBtn.hidden = false;
        inlineFixBtn.textContent = isZh
          ? `💡 快速修复: 替换为 ${JSON.stringify(f.fix)}`
          : `💡 Quick Fix: Replace with ${JSON.stringify(f.fix)}`;
        inlineFixBtn.onclick = () => {
          sourceInput.value = patched;
          refreshAll(false);
        };
      } else {
        inlineFixBtn.hidden = true;
      }
    }

    const mode = hostModeSelect ? hostModeSelect.value : "auto";
    const lsp = runWasmLsp(
      sourceInput.value,
      mode,
      line0,
      col0,
      triggerCompletion,
    );
    if (!lsp) return;

    // 1. Hover text in bottom bar
    const hoverVal = lsp.hover?.result?.contents?.value;
    if (hoverText) {
      if (hoverVal) {
        const cleaned = hoverVal
          .replace(/```[a-z]*\n?/g, "")
          .replace(/\n+/g, "  —  ")
          .trim();
        hoverText.textContent = cleaned;
      } else if (matchedFixIdx >= 0) {
        hoverText.textContent = latestReport.findings[matchedFixIdx].message;
      } else {
        hoverText.textContent = isZh
          ? "点击任意标识符查看签名与说明；输入 . 或按 Ctrl+Space 触发补全"
          : "Click any identifier for its signature; type . or press Ctrl+Space for completion";
      }
    }

    // 2. Autocomplete popup
    if (triggerCompletion && Array.isArray(lsp.completion?.result)) {
      const before = sourceInput.value.slice(0, offset);
      const wordMatch = before.match(/[A-Za-z0-9_]*$/);
      const prefix = wordMatch ? wordMatch[0] : "";
      acReplaceFrom = offset - prefix.length;

      const items = lsp.completion.result
        .filter((it) =>
          !prefix ? true : it.label.toLowerCase().startsWith(prefix.toLowerCase()),
        )
        .slice(0, 10);

      if (items.length > 0) {
        acItems = items;
        acSelected = 0;
        renderAutocomplete(line0, col0);
        return;
      }
    }
    if (!triggerCompletion) closeAutocomplete();
  };

  const closeAutocomplete = () => {
    acItems = [];
    if (acBox) acBox.hidden = true;
  };

  const acceptAutocomplete = (item) => {
    if (!item) return;
    const caret = sourceInput.selectionStart || 0;
    const val = sourceInput.value;
    const insert = item.insertText || item.label;
    sourceInput.value = `${val.slice(0, acReplaceFrom)}${insert}${val.slice(caret)}`;
    const nextPos = acReplaceFrom + insert.length;
    sourceInput.focus();
    sourceInput.setSelectionRange(nextPos, nextPos);
    closeAutocomplete();
    refreshAll(false);
  };

  const renderAutocomplete = (line0, col0) => {
    if (!acBox || acItems.length === 0) return;
    acBox.replaceChildren();
    const topPx = Math.min(260, (line0 + 1) * 22 - sourceInput.scrollTop + 16);
    const leftPx = Math.min(340, Math.max(12, col0 * 7.8 + 14));
    acBox.style.top = `${Math.max(24, topPx)}px`;
    acBox.style.left = `${leftPx}px`;

    acItems.forEach((item, idx) => {
      const row = el(
        "button",
        {
          type: "button",
          role: "option",
          className: `ide-ac-item${idx === acSelected ? " is-selected" : ""}`,
          "aria-selected": String(idx === acSelected),
        },
        el("strong", { className: "ide-ac-label", text: item.label }),
        el("span", { className: "ide-ac-detail", text: item.detail || "" }),
      );
      row.addEventListener("mousedown", (e) => {
        e.preventDefault();
        acceptAutocomplete(item);
      });
      acBox.appendChild(row);
    });
    acBox.hidden = false;
  };

  // --- Integrated Terminal Renderer (`$ cotl check && cotl run --dry-run`) ---
  const renderTerminal = (report, elapsedMicros, flash = false) => {
    terminalBox.replaceChildren();
    if (flash) {
      terminalBox.classList.remove("is-flashing");
      void terminalBox.offsetWidth;
      terminalBox.classList.add("is-flashing");
    }

    const file = PRESETS[currentIdx]?.file || "playground.cotl";
    const frag = document.createDocumentFragment();

    // Command 1: cotl check
    frag.appendChild(
      el(
        "div",
        { className: "term-cmd" },
        el("span", { className: "term-prompt", text: "$ " }),
        el("span", { text: `cotl check ${file}` }),
      ),
    );

    if (!report.ok) {
      for (const f of report.findings) {
        frag.appendChild(
          el("div", {
            className: f.level === "error" ? "term-err" : "term-warn",
            text: `${file}:${f.line}:${f.column}: ${f.level} ${f.code}: ${f.message}`,
          }),
        );
      }
      frag.appendChild(
        el("div", {
          className: "term-exit is-err",
          text: isZh
            ? `→ 退出码 2：运行前静态拦截（0 项外部操作被执行）`
            : `→ exit 2: refused before execution (0 external actions touched)`,
        }),
      );
      terminalBox.appendChild(frag);
      return;
    }

    const exNote =
      report.stats.examples_total > 0
        ? ` (${report.stats.examples_passed}/${report.stats.examples_total} inline examples passed)`
        : "";
    frag.appendChild(
      el("div", { className: "term-ok", text: `ok: 1 file${exNote}` }),
    );

    // Command 2: Dry-run execution
    const isServe = report.place.level === 2;
    const isPure = report.place.level === 1;
    const runCmd = isPure
      ? `cotl try ${file}  # evaluate pure Level 1 values`
      : isServe
        ? `cotl try ${file}`
        : `cotl run --dry-run ${file}`;

    frag.appendChild(
      el(
        "div",
        { className: "term-cmd", style: "margin-top:0.75rem" },
        el("span", { className: "term-prompt", text: "$ " }),
        el("span", { text: runCmd }),
      ),
    );

    for (const aErr of report.assume_errors || []) {
      frag.appendChild(
        el("div", { className: "term-err", text: `--assume error: ${aErr}` }),
      );
    }

    for (const item of report.lets || []) {
      frag.appendChild(
        el("div", {
          className: item.ok ? "term-line" : "term-err",
          text: item.ok
            ? `${item.name} = ${item.value}   # ${item.units} steps · 0 syscalls`
            : `${item.name}: failed (${item.error})`,
        }),
      );
    }

    let anyFailed = false;
    for (const tr of report.tried || []) {
      if (tr.kind === "rule") {
        const header = tr.set_off
          ? `[rule ${tr.head}] → TRIGGERED`
          : `[rule ${tr.head}] → skipped (when condition is false)`;
        frag.appendChild(
          el("div", {
            className: tr.set_off ? "term-ok" : "term-muted",
            text: header,
          }),
        );
      } else {
        frag.appendChild(
          el("div", {
            className: "term-muted",
            text: `[action ${tr.head}]`,
          }),
        );
      }

      for (const call of tr.calls || []) {
        frag.appendChild(
          el("div", {
            className: "term-line",
            text: `  ${file}:${call.line}: ${call.written}${call.deferred ? "  # defer" : ""}`,
          }),
        );
      }

      for (const k of tr.kept || []) {
        frag.appendChild(
          el("div", {
            className: "term-ok",
            text: `  keep ${k.name} = ${k.value}`,
          }),
        );
      }

      if (!tr.ok && tr.error_message) {
        anyFailed = true;
        frag.appendChild(
          el("div", {
            className: "term-err",
            text: `  ${file}:${tr.error_line}: failed (${tr.error_code}): ${tr.error_message}`,
          }),
        );
      }
    }

    frag.appendChild(
      el("div", {
        className: `term-exit ${anyFailed ? "is-err" : "is-ok"}`,
        text: anyFailed
          ? `→ exit 1 (aborted cleanly in dry-run · ${elapsedMicros} µs)`
          : `→ exit 0 (dry-run complete · 0 real syscalls · ${elapsedMicros} µs)`,
      }),
    );

    terminalBox.appendChild(frag);
  };

  // --- Bottom IDE Panel (`Problems` | `Effects Manifest` | `VM Bytecode`) ---
  const renderBottomPanel = (report) => {
    panelBody.replaceChildren();
    if (!report) return;

    if (activePanelTab === "problems") {
      if ((report.findings || []).length === 0) {
        panelBody.appendChild(
          el(
            "div",
            { className: "ide-empty-state" },
            isZh
              ? "✓ 当前文件无任何语法、名称或类型问题。试着在编辑器里改错一个变量名或输入 && 感受实时诊断！"
              : "✓ No problems detected. Try introducing a typo or typing `&&` in the editor to test live diagnostics & Quick Fix!",
          ),
        );
        return;
      }

      const list = el("div", { className: "ide-prob-list" });
      report.findings.forEach((f, idx) => {
        const isErr = f.level === "error";
        const row = el("div", { className: "ide-prob-row" });

        const mainBtn = el(
          "button",
          { type: "button", className: "ide-prob-jump" },
          el("span", {
            className: isErr ? "prob-icon is-err" : "prob-icon is-warn",
            text: isErr ? "⊗" : "⚠",
          }),
          el("span", { className: "prob-msg", text: f.message }),
          el("span", { className: "prob-code", text: f.code }),
          el("span", {
            className: "prob-loc",
            text: `[Ln ${f.line}, Col ${f.column}]`,
          }),
        );
        mainBtn.addEventListener("click", () =>
          jumpToLocation(f.line, f.column, f.end_column || f.column + 1),
        );
        row.appendChild(mainBtn);

        const singlePatched = report.single_fixes?.[idx];
        if (typeof singlePatched === "string") {
          const fixBtn = el("button", {
            type: "button",
            className: "ide-prob-fixbtn",
            text: isZh
              ? `💡 修复 → ${JSON.stringify(f.fix)}`
              : `💡 Quick Fix → ${JSON.stringify(f.fix)}`,
          });
          fixBtn.addEventListener("click", () => {
            sourceInput.value = singlePatched;
            refreshAll(false);
          });
          row.appendChild(fixBtn);
        }

        list.appendChild(row);
      });
      panelBody.appendChild(list);
      return;
    }

    if (activePanelTab === "effects") {
      if (!report.ok) {
        panelBody.appendChild(
          el(
            "div",
            { className: "ide-empty-state" },
            isZh
              ? "请先在“问题”面板中修复编译错误以生成静态副作用清单。"
              : "Fix static errors in Problems first to compute the effect manifest.",
          ),
        );
        return;
      }
      if ((report.effects || []).length === 0) {
        panelBody.appendChild(
          el(
            "div",
            { className: "ide-empty-state" },
            isZh
              ? "∅ 零外部副作用 — 编译器静态证明此文件不启动外部进程、不写磁盘。"
              : "∅ Zero external side effects — statically proven pure computation.",
          ),
        );
        return;
      }
      const list = el("div", { className: "ide-eff-list" });
      for (const eff of report.effects) {
        const bound =
          eff.times !== null
            ? `at most ${eff.times}×`
            : isZh
              ? "循环内"
              : "in loop";
        const row = el(
          "button",
          { type: "button", className: "ide-eff-row" },
          el("span", { className: "eff-badge", text: eff.kinds }),
          el("code", { className: "eff-expr", text: eff.use }),
          el("span", {
            className: "eff-meta",
            text: `in ${eff.within} · ${bound} · [Ln ${eff.line}]`,
          }),
        );
        row.addEventListener("click", () => jumpToLocation(eff.line, 1, 1));
        list.appendChild(row);
      }
      panelBody.appendChild(list);
      return;
    }

    // Bytecode IR
    panelBody.appendChild(
      el("pre", {
        className: "ide-ir-dump",
        text:
          report.rows ||
          (isZh ? "修复静态错误后显示字节码。" : "Fix errors to view VM rows."),
      }),
    );
  };

  const panelTabs = Array.from(document.querySelectorAll(".ide-ptab"));
  const selectPanelTab = (tabName) => {
    activePanelTab = tabName;
    panelTabs.forEach((t) => {
      t.setAttribute("aria-selected", String(t.dataset.ptab === tabName));
    });
    renderBottomPanel(latestReport);
  };
  panelTabs.forEach((t) => {
    t.addEventListener("click", () => selectPanelTab(t.dataset.ptab));
  });

  const refreshAll = (flashTerminal = false, prevErrors = 0) => {
    const preset = PRESETS[currentIdx];
    if (dirtyDot && preset) {
      dirtyDot.hidden = sourceInput.value === preset.code;
    }

    const mode = hostModeSelect ? hostModeSelect.value : "auto";
    const assumes = assumesInput ? assumesInput.value : "";
    const res = runWasmAnalyze(sourceInput.value, mode, assumes);

    if (!res) {
      renderHighlightedEditor([], getCaretPosition().line1);
      return;
    }

    const { report, elapsedMicros } = res;
    const hadNoErrors = prevErrors === 0;
    latestReport = report;

    if (placePill) placePill.textContent = report.place.label;
    if (timePill) timePill.textContent = `${elapsedMicros} µs`;

    const totalProbs = report.stats.errors + report.stats.warnings;
    if (cntProblems) {
      cntProblems.textContent = String(totalProbs);
      cntProblems.classList.toggle("has-err", report.stats.errors > 0);
    }
    if (cntEffects) cntEffects.textContent = String(report.stats.effects);

    if (btnFixAll) {
      btnFixAll.hidden = !(report.stats.fixable > 0 && report.fixed);
    }

    // Auto-focus Problems tab whenever a new error appears so developer gets instant feedback
    if (report.stats.errors > 0 && hadNoErrors && activePanelTab !== "problems") {
      activePanelTab = "problems";
      panelTabs.forEach((t) =>
        t.setAttribute("aria-selected", String(t.dataset.ptab === "problems")),
      );
    }

    renderTerminal(report, elapsedMicros, flashTerminal);
    renderBottomPanel(report);
    updateCursorAndLsp(false);
  };

  // --- Guided Hands-On Experiment Chips & World Switcher ---
  const renderGuidedBar = (preset) => {
    if (storyEl) storyEl.textContent = isZh ? preset.storyZh : preset.storyEn;
    if (!tryChipsBox) return;
    tryChipsBox.replaceChildren();

    for (const exp of preset.experiments || []) {
      const chip = el("button", {
        type: "button",
        className: "ide-try-chip",
        text: isZh ? exp.labelZh : exp.labelEn,
      });
      chip.addEventListener("click", () => {
        if (exp.action === "mutate") {
          sourceInput.value = exp.mutate(preset.code);
          selectPanelTab("problems");
          refreshAll(true, 0);
        } else if (exp.action === "mode" && hostModeSelect) {
          hostModeSelect.value = exp.mode;
          selectPanelTab("problems");
          refreshAll(true, 0);
        } else if (exp.action === "fixall" && latestReport?.fixed) {
          sourceInput.value = latestReport.fixed;
          refreshAll(true, latestReport.stats.errors);
        }
      });
      tryChipsBox.appendChild(chip);
    }
  };

  const renderWorldBar = (preset) => {
    if (worldLabel) {
      worldLabel.textContent = isZh
        ? preset.worldPromptZh
        : preset.worldPromptEn;
    }
    if (!worldPills) return;
    worldPills.replaceChildren();
    preset.worlds.forEach((w, wIdx) => {
      const btn = el("button", {
        type: "button",
        className: "ide-wpill",
        "aria-pressed": String(wIdx === currentWorldIdx),
        text: isZh ? w.labelZh : w.labelEn,
      });
      btn.addEventListener("click", () => {
        currentWorldIdx = wIdx;
        Array.from(worldPills.children).forEach((c, cIdx) =>
          c.setAttribute("aria-pressed", String(cIdx === wIdx)),
        );
        if (assumesInput) assumesInput.value = w.assumes;
        refreshAll(true, latestReport?.stats?.errors || 0);
      });
      worldPills.appendChild(btn);
    });
  };

  const loadExample = (idx, updateUrl = false) => {
    const safeIdx = idx >= 0 && idx < PRESETS.length ? idx : 0;
    currentIdx = safeIdx;
    currentWorldIdx = 0;
    const preset = PRESETS[safeIdx];

    presetSelect.value = String(safeIdx);
    if (filenameEl) filenameEl.textContent = preset.file;
    if (hostModeSelect) hostModeSelect.value = "auto";

    sourceInput.value = preset.code;
    if (assumesInput) assumesInput.value = preset.worlds[0]?.assumes || "";

    renderGuidedBar(preset);
    renderWorldBar(preset);
    closeAutocomplete();

    // Default bottom panel: Problems for autofix demo, Effects Manifest for valid scripts
    selectPanelTab(preset.id === "autofix" ? "problems" : "effects");

    if (updateUrl && window.history?.replaceState) {
      const url = new URL(window.location.href);
      url.searchParams.set("ex", preset.id);
      window.history.replaceState(null, "", url.toString());
    }

    refreshAll(false, 0);
  };

  // --- Editor Keyboard, Scroll & Mouse Listeners ---
  sourceInput.addEventListener("scroll", () => {
    if (highlightPre) {
      highlightPre.scrollTop = sourceInput.scrollTop;
      highlightPre.scrollLeft = sourceInput.scrollLeft;
    }
    if (gutter) gutter.scrollTop = sourceInput.scrollTop;
    closeAutocomplete();
  });

  sourceInput.addEventListener("keydown", (e) => {
    // Autocomplete keyboard navigation
    if (acBox && !acBox.hidden && acItems.length > 0) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const dir = e.key === "ArrowDown" ? 1 : -1;
        acSelected = (acSelected + dir + acItems.length) % acItems.length;
        const { line0, col0 } = getCaretPosition();
        renderAutocomplete(line0, col0);
        return;
      }
      if (e.key === "Enter" || e.key === "Tab") {
        e.preventDefault();
        acceptAutocomplete(acItems[acSelected]);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        closeAutocomplete();
        return;
      }
    }

    // Ctrl/Cmd + Enter -> Run
    if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
      e.preventDefault();
      refreshAll(true, latestReport?.stats?.errors || 0);
      return;
    }

    // Shift + Alt + F -> Format
    if (e.shiftKey && e.altKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      if (latestReport?.fmt?.ok) {
        sourceInput.value = latestReport.fmt.text;
        refreshAll(false, latestReport?.stats?.errors || 0);
      }
      return;
    }

    // Ctrl + Space -> Trigger LSP completion
    if (e.ctrlKey && e.code === "Space") {
      e.preventDefault();
      updateCursorAndLsp(true);
      return;
    }

    // Tab -> 2 spaces
    if (e.key === "Tab") {
      e.preventDefault();
      const s = sourceInput.selectionStart;
      const end = sourceInput.selectionEnd;
      const val = sourceInput.value;
      sourceInput.value = `${val.slice(0, s)}  ${val.slice(end)}`;
      sourceInput.selectionStart = sourceInput.selectionEnd = s + 2;
      refreshAll(false, latestReport?.stats?.errors || 0);
    }
  });

  sourceInput.addEventListener("input", (e) => {
    const prevErrs = latestReport?.stats?.errors || 0;
    refreshAll(false, prevErrs);
    const ch = e.data || "";
    const before = sourceInput.value.slice(0, sourceInput.selectionStart || 0);
    if (ch === "." || /\.[A-Za-z_]*$/.test(before)) {
      updateCursorAndLsp(true);
    } else {
      closeAutocomplete();
    }
  });

  sourceInput.addEventListener("click", () => updateCursorAndLsp(false));
  sourceInput.addEventListener("keyup", (e) => {
    if (
      ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(
        e.key,
      )
    ) {
      updateCursorAndLsp(false);
    }
  });

  presetSelect.addEventListener("change", () =>
    loadExample(Number(presetSelect.value), true),
  );
  if (hostModeSelect) {
    hostModeSelect.addEventListener("change", () =>
      refreshAll(true, latestReport?.stats?.errors || 0),
    );
  }
  if (assumesInput) {
    assumesInput.addEventListener("input", () =>
      refreshAll(false, latestReport?.stats?.errors || 0),
    );
  }
  if (toggleAssumesBtn && assumesDrawer) {
    toggleAssumesBtn.addEventListener("click", () => {
      const open = assumesDrawer.hidden;
      assumesDrawer.hidden = !open;
      toggleAssumesBtn.setAttribute("aria-expanded", String(open));
    });
  }
  if (btnRun) {
    btnRun.addEventListener("click", () =>
      refreshAll(true, latestReport?.stats?.errors || 0),
    );
  }
  if (btnFmt) {
    btnFmt.addEventListener("click", () => {
      if (latestReport?.fmt?.ok) {
        sourceInput.value = latestReport.fmt.text;
        refreshAll(false, latestReport?.stats?.errors || 0);
      }
    });
  }
  if (btnFixAll) {
    btnFixAll.addEventListener("click", () => {
      if (latestReport?.fixed) {
        sourceInput.value = latestReport.fixed;
        refreshAll(true, latestReport?.stats?.errors || 0);
      }
    });
  }
  if (btnReset) {
    btnReset.addEventListener("click", () => loadExample(currentIdx, false));
  }

  // Deep-link initial example (or load custom snippet sent via `▶ Try` from Docs)
  const params = new URLSearchParams(window.location.search);
  let initIdx = 0;
  if (params.get("try") === "1") {
    try {
      const stored = JSON.parse(
        sessionStorage.getItem("cotl-try-snippet") || "null",
      );
      if (stored && typeof stored.code === "string" && stored.code.trim()) {
        const customIdx = PRESETS.length;
        PRESETS.push({
          id: "docs-snippet",
          file: "snippet.cotl",
          labelEn: "★ From Docs · Custom Snippet",
          labelZh: "★ 来自文档 · 当前代码片段",
          storyEn:
            "Loaded directly from documentation — edit freely, inspect effects, or dry-run!",
          storyZh:
            "已从文档代码块直接载入 —— 可自由修改代码、查看静态副作用清单或模拟空跑！",
          worldPromptEn: "Assumes:",
          worldPromptZh: "模拟环境：",
          worlds: [{ labelEn: "Default", labelZh: "默认环境", assumes: "" }],
          experiments: [],
          code: stored.code,
        });
        presetSelect.appendChild(
          el("option", {
            value: String(customIdx),
            text: isZh
              ? "★ 来自文档 · 当前代码片段"
              : "★ From Docs · Custom Snippet",
          }),
        );
        initIdx = customIdx;
      }
    } catch {}
  } else {
    const reqId = params.get("ex") || window.location.hash.replace(/^#/, "");
    initIdx = Math.max(
      0,
      PRESETS.findIndex((p) => p.id === reqId),
    );
  }
  loadExample(initIdx, false);

  const initWasm = async () => {
    const url = document.body.dataset.wasmUrl;
    if (!url) return;
    try {
      let instance;
      if ("instantiateStreaming" in WebAssembly) {
        try {
          const res = await WebAssembly.instantiateStreaming(fetch(url), {});
          instance = res.instance;
        } catch {
          const bytes = await (await fetch(url)).arrayBuffer();
          instance = (await WebAssembly.instantiate(bytes, {})).instance;
        }
      } else {
        const bytes = await (await fetch(url)).arrayBuffer();
        instance = (await WebAssembly.instantiate(bytes, {})).instance;
      }
      wasmExports = instance.exports;
      refreshAll(false, 0);
    } catch (err) {
      if (terminalBox) {
        terminalBox.textContent = "Failed to initialize cotl_wasm.wasm.";
      }
      console.error("Failed to load cotl_wasm.wasm:", err);
    }
  };

  initWasm();
})();
