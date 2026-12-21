// cotl.dev — Dedicated Immersive WebAssembly Playground Studio
// Zero tabs, curated real-world chapters with 1-click "Simulate world" toggles,
// live syntax-highlighted editor with Tab indentation & click-to-error-line,
// unified Simulated Run + Pre-Flight Effects stream, and collapsible VM internals.

(() => {
  "use strict";

  const presetSelect = document.getElementById("pg-preset");
  const chaptersBox = document.getElementById("pg-chapters");
  const filenameEl = document.getElementById("pg-filename");
  const storyEl = document.getElementById("pg-story");
  const sourceInput = document.getElementById("pg-source");
  const highlightPre = document.getElementById("pg-highlight");
  const gutter = document.getElementById("pg-gutter");
  const worldLabel = document.getElementById("pg-world-label");
  const worldPills = document.getElementById("pg-world-pills");
  const toggleAssumesBtn = document.getElementById("pg-toggle-assumes");
  const assumesDrawer = document.getElementById("pg-assumes-drawer");
  const assumesInput = document.getElementById("pg-assumes");
  const outputBox = document.getElementById("pg-output");
  const statusDot = document.getElementById("pg-status-dot");
  const statusSummary = document.getElementById("pg-status-summary");
  const placePill = document.getElementById("pg-place-pill");
  const timePill = document.getElementById("pg-time-pill");
  const irPre = document.getElementById("pg-ir-pre");
  const btnFix = document.getElementById("pg-btn-fix");
  const btnFmt = document.getElementById("pg-btn-fmt");
  const btnReset = document.getElementById("pg-btn-reset");

  if (!presetSelect || !sourceInput || !outputBox) return;

  const isZh = document.body.dataset.lang === "zh";
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  const PRESETS = [
    {
      id: "release",
      file: "release.cotl",
      titleEn: "Safe Release Script",
      titleZh: "安全构建与发布脚本",
      subEn: "Everyday CLI script · cotl run",
      subZh: "日常命令行脚本 · cotl run",
      storyEn: "Aborts on dirty git trees unless --force is passed; builds and deploys clean URLs.",
      storyZh: "工作区有未提交改动时自动拦截，干净时编译并按路由规则部署静态页面。",
      worldPromptEn: "Git tree",
      worldPromptZh: "模拟工作区",
      worlds: [
        {
          labelEn: "Clean repo",
          labelZh: "工作区干净",
          assumes:
            'proc.read = ""\nfile.glob = ["public/index.html", "public/why.html"]',
        },
        {
          labelEn: "Uncommitted edit",
          labelZh: "存在未提交修改",
          assumes:
            'proc.read = " M docs/why.md"\nfile.glob = ["public/index.html", "public/why.html"]',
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
      titleEn: "4-Core Batch Taskfile",
      titleZh: "多核并行批处理任务集",
      subEn: "Multicore taskfile · parallel 4",
      subZh: "替代 justfile 与 xargs · parallel 4",
      storyEn: "Imports a pure helper module and resizes missing thumbnails across 4 worker threads.",
      storyZh: "跨文件复用纯函数模块，自动过滤未生成缩略图的图片并开启 4 核并行处理。",
      worldPromptEn: "Disk state",
      worldPromptZh: "模拟磁盘",
      worlds: [
        {
          labelEn: "2 new photos",
          labelZh: "2 张新图片",
          assumes:
            'file.glob = ["photos/lattice.jpg", "photos/tape.jpg"]\nfile.exists = false',
        },
        {
          labelEn: "All cached",
          labelZh: "缩略图均已存在",
          assumes:
            'file.glob = ["photos/lattice.jpg", "photos/tape.jpg"]\nfile.exists = true',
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
      titleEn: "Systemd Journal Daemon",
      titleZh: "常驻日志与定时规则守护",
      subEn: "Guaranteed termination · cotl serve",
      subZh: "结构性必停 + 状态持久化 · cotl serve",
      storyEn: "Watches journalctl JSON lines and hourly clock ticks; persisted state survives restarts.",
      storyZh: "实时消费 journalctl JSON 事件流与整点时钟，计数与等待现场跨重启不丢失。",
      worldPromptEn: "Incoming event",
      worldPromptZh: "模拟到达事件",
      worlds: [
        {
          labelEn: "sshd error (P2)",
          labelZh: "sshd 告警 (优先级 2)",
          assumes:
            'event = {PRIORITY: "2", SYSLOG_IDENTIFIER: "sshd", MESSAGE: "auth timeout"}',
        },
        {
          labelEn: "Routine info (P6)",
          labelZh: "普通日志 (优先级 6)",
          assumes:
            'event = {PRIORITY: "6", SYSLOG_IDENTIFIER: "systemd", MESSAGE: "started timer"}',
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
      file: "cotty.cotl",
      titleEn: "cotty Agent & Tab Workflow",
      titleZh: "cotty 终端交互与 Agent 提醒",
      subEn: "Embedded Level 2 host · cotty",
      subZh: "终端内嵌 Level 2 宿主 · cotty",
      storyEn: "Combines interactive modal prompts with debounced background-agent notifications.",
      storyZh: "组合终端模态输入框与后台 Agent 持续阻塞 2 分钟（held 2m）自动提醒规则。",
      worldPromptEn: "Session state",
      worldPromptZh: "模拟终端交互",
      worlds: [
        {
          labelEn: "Agent blocked",
          labelZh: "后台 Agent 等待拍板",
          assumes:
            'cwd = "/srv/cotty"\nask.text = "release-v0"\nagent.app = "claude"\nagent.state = "blocked"\nsession = "main/s1"\nevent = {session: "build/s4"}',
        },
        {
          labelEn: "Agent working",
          labelZh: "Agent 正常运行中",
          assumes:
            'cwd = "/srv/cotty"\nask.text = "release-v0"\nagent.app = "claude"\nagent.state = "working"\nsession = "main/s1"\nevent = {session: "build/s4"}',
        },
      ],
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
      file: "key.cotl",
      titleEn: "38ns Keybinding Policy",
      titleZh: "38 纳秒纯值按键策略",
      subEn: "Zero I/O pure value · Level 1",
      subZh: "零副作用有界纯值层 · Level 1",
      storyEn: "Runs on every keystroke against cached terminal facts with zero syscalls or hangs.",
      storyZh: "在每次敲击键盘时基于客户端本地缓存事实瞬时求值，从语法上杜绝外部调用与卡顿。",
      worldPromptEn: "Active pane",
      worldPromptZh: "模拟当前窗格",
      worlds: [
        {
          labelEn: "In /srv/cotty (zsh)",
          labelZh: "位于 /srv/cotty (zsh)",
          assumes: 'cwd = "/srv/cotty"\njob = ["zsh", "cargo"]\npanes = 2',
        },
        {
          labelEn: "Inside vim zoomed",
          labelZh: "正在 vim 中且已全屏",
          assumes:
            'cwd = "/srv/cotty"\njob = ["zsh", "vim"]\npanes = 2\nzoomed = true',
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
      titleEn: "AI Syntax Drift Auto-Fix",
      titleZh: "跨语言常见误写一键纠偏",
      subEn: "Mechanical repair · cotl check --fix",
      subZh: "编译器确定性修复 · cotl check --fix",
      storyEn: "Click Auto-Fix to repair Python, JS, and C habits (def, null, &&, True, +=, elif) in one pass.",
      storyZh: "当用户或大模型误写出 Python/JS 习惯语法时，点击一键修复即可自动纠偏为合法 cotl。",
      worldPromptEn: "Scenario",
      worldPromptZh: "修复演示",
      worlds: [
        {
          labelEn: "Default args",
          labelZh: "默认参数运行",
          assumes: "",
        },
      ],
      code: `# Click "Auto-Fix (--fix)" to repair Python/JS/C habits in one pass.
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

  // Safe DOM helper — zero untrusted innerHTML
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
  let activeMode = "auto";
  let latestReport = null;
  const chapterButtons = [];

  // Populate left chapters + hidden select
  PRESETS.forEach((preset, idx) => {
    presetSelect.appendChild(
      el("option", {
        value: String(idx),
        text: isZh ? preset.titleZh : preset.titleEn,
      }),
    );
    if (chaptersBox) {
      const btn = el(
        "button",
        {
          type: "button",
          id: preset.id,
          className: "studio-chapter",
          role: "option",
          "aria-selected": idx === 0 ? "true" : "false",
        },
        el(
          "div",
          { className: "studio-chapter-top" },
          el("span", {
            className: "studio-chapter-num",
            text: String(idx + 1).padStart(2, "0"),
          }),
          el("strong", { text: isZh ? preset.titleZh : preset.titleEn }),
        ),
        el("span", {
          className: "studio-chapter-sub",
          text: isZh ? preset.subZh : preset.subEn,
        }),
      );
      btn.addEventListener("click", () => selectChapter(idx, true));
      chapterButtons.push(btn);
      chaptersBox.appendChild(btn);
    }
  });

  // Jump editor cursor to a 1-based line number when clicking a diagnostic
  const jumpToLine = (lineNo) => {
    const lines = sourceInput.value.split("\n");
    const target = Math.max(1, Math.min(lineNo, lines.length));
    let start = 0;
    for (let i = 0; i < target - 1; i++) {
      start += lines[i].length + 1;
    }
    const end = start + lines[target - 1].length;
    sourceInput.focus();
    sourceInput.setSelectionRange(start, end);
    const lineHeight = 22;
    sourceInput.scrollTop = Math.max(0, (target - 4) * lineHeight);
  };

  // Sync line numbers (marking error lines!) and live syntax colors
  const syncEditorVisuals = (errorLines = new Set()) => {
    const text = sourceInput.value;
    if (gutter) {
      const count = Math.max(1, text.split("\n").length);
      const frag = document.createDocumentFragment();
      for (let i = 1; i <= count; i++) {
        const lineSpan = el("span", {
          className: errorLines.has(i) ? "gutter-line is-err" : "gutter-line",
          text: String(i),
        });
        frag.appendChild(lineSpan);
      }
      gutter.replaceChildren(frag);
      gutter.scrollTop = sourceInput.scrollTop;
    }
    if (highlightPre && typeof window.cotlHighlightNode === "function") {
      window.cotlHighlightNode(highlightPre, text);
      highlightPre.scrollTop = sourceInput.scrollTop;
      highlightPre.scrollLeft = sourceInput.scrollLeft;
    }
  };

  sourceInput.addEventListener("scroll", () => {
    if (highlightPre) {
      highlightPre.scrollTop = sourceInput.scrollTop;
      highlightPre.scrollLeft = sourceInput.scrollLeft;
    }
    if (gutter) {
      gutter.scrollTop = sourceInput.scrollTop;
    }
  });

  // Support Tab key 2-space indentation in editor
  sourceInput.addEventListener("keydown", (e) => {
    if (e.key === "Tab") {
      e.preventDefault();
      const start = sourceInput.selectionStart;
      const end = sourceInput.selectionEnd;
      const val = sourceInput.value;
      sourceInput.value = `${val.slice(0, start)}  ${val.slice(end)}`;
      sourceInput.selectionStart = sourceInput.selectionEnd = start + 2;
      refreshAnalysis();
    }
  });

  if (toggleAssumesBtn && assumesDrawer) {
    toggleAssumesBtn.addEventListener("click", () => {
      const nextOpen = assumesDrawer.hidden;
      assumesDrawer.hidden = !nextOpen;
      toggleAssumesBtn.setAttribute("aria-expanded", String(nextOpen));
    });
  }

  const runWasmAnalyze = (source, mode, assumes) => {
    if (!wasmExports) return null;
    const srcBytes = encoder.encode(source);
    const modeBytes = encoder.encode(mode);
    const assumeBytes = encoder.encode(assumes);
    const total = srcBytes.length + modeBytes.length + assumeBytes.length;

    const t0 = performance.now();
    const inPtr = wasmExports.wasm_input_ptr(total);
    const mem = new Uint8Array(wasmExports.memory.buffer);
    mem.set(srcBytes, inPtr);
    mem.set(modeBytes, inPtr + srcBytes.length);
    mem.set(assumeBytes, inPtr + srcBytes.length + modeBytes.length);

    const outLen = wasmExports.wasm_analyze_buffered(
      srcBytes.length,
      modeBytes.length,
      assumeBytes.length,
    );
    const outPtr = wasmExports.wasm_output_ptr();
    const elapsedMicros = Math.round((performance.now() - t0) * 1000);

    const outSlice = new Uint8Array(
      wasmExports.memory.buffer,
      outPtr,
      outLen,
    );
    return {
      report: JSON.parse(decoder.decode(outSlice)),
      elapsedMicros,
    };
  };

  // Render Unified Stream: Diagnostics (if any) -> Simulated Run -> Pre-Flight Effects
  const renderUnifiedStream = (report) => {
    outputBox.replaceChildren();
    const frag = document.createDocumentFragment();

    // 1. Assume parse errors (if user typed invalid custom inputs)
    for (const err of report.assume_errors || []) {
      frag.appendChild(
        el(
          "div",
          { className: "stream-diag is-error" },
          el("strong", { text: "Input error: " }),
          el("span", { text: err }),
        ),
      );
    }

    // 2. Static Findings (shown prominently ONLY when findings exist!)
    if ((report.findings || []).length > 0) {
      const diagSection = el("div", { className: "stream-block" });
      const headRow = el(
        "div",
        { className: "stream-heading" },
        el("span", {
          text: isZh
            ? `编译期检查 (${report.findings.length})`
            : `Static Check (${report.findings.length})`,
        }),
      );
      if (report.stats.fixable > 0 && report.fixed) {
        const inlineFix = el("button", {
          type: "button",
          className: "studio-btn is-fix",
          text: isZh
            ? `一键自动修复 ${report.stats.fixable} 处问题`
            : `Repair ${report.stats.fixable} issue${report.stats.fixable > 1 ? "s" : ""} (--fix)`,
        });
        inlineFix.addEventListener("click", () => {
          sourceInput.value = report.fixed;
          refreshAnalysis();
        });
        headRow.appendChild(inlineFix);
      }
      diagSection.appendChild(headRow);

      for (const f of report.findings) {
        const isErr = f.level === "error";
        const jumpBtn = el("button", {
          type: "button",
          className: "diag-loc",
          text: `L${f.line}:${f.column}`,
        });
        jumpBtn.addEventListener("click", () => jumpToLine(f.line));

        const card = el(
          "div",
          { className: `stream-diag${isErr ? " is-error" : ""}` },
          el(
            "div",
            { className: "stream-diag-top" },
            jumpBtn,
            el("span", { className: "diag-code", text: f.code }),
          ),
          el("div", { className: "diag-msg", text: f.message }),
        );
        diagSection.appendChild(card);
      }
      frag.appendChild(diagSection);
    }

    if (!report.ok) {
      outputBox.appendChild(frag);
      return;
    }

    // 3. Simulated Execution (`cotl run --dry` / `cotl try` / `let` evaluation)
    const simBlock = el("div", { className: "stream-block" });
    simBlock.appendChild(
      el(
        "div",
        { className: "stream-heading" },
        el("span", {
          text: isZh ? "模拟运行轨迹 (Dry Run)" : "Simulated Run (--dry)",
        }),
        report.stats.examples_total > 0
          ? el("span", {
              className: "stream-note-ok",
              text: isZh
                ? `✓ ${report.stats.examples_passed}/${report.stats.examples_total} 内联示例通过`
                : `✓ ${report.stats.examples_passed}/${report.stats.examples_total} examples passed`,
            })
          : null,
      ),
    );

    for (const item of report.lets || []) {
      simBlock.appendChild(
        el(
          "div",
          { className: "trace-card" },
          el(
            "div",
            { className: "trace-head" },
            el("code", { className: "trace-title", text: `let ${item.name}` }),
            el("span", {
              className: "trace-meta",
              text: `${item.units} steps`,
            }),
          ),
          el("div", {
            className: "trace-result is-val",
            text: item.ok ? `→ ${item.value}` : `✗ ${item.error}`,
          }),
        ),
      );
    }

    for (const tr of report.tried || []) {
      const outcomeText =
        tr.kind === "rule"
          ? tr.set_off
            ? isZh
              ? "✓ 条件满足，触发执行"
              : "✓ Triggered"
            : isZh
              ? "— 条件未满足，跳过"
              : "— Guard false · skipped"
          : tr.ok
            ? isZh
              ? "✓ 执行完毕"
              : "✓ Completed"
            : isZh
              ? `✗ 中止 (${tr.error_code})`
              : `✗ Aborted (${tr.error_code})`;

      const outcomeCls =
        tr.kind === "rule"
          ? tr.set_off
            ? "is-ok"
            : "is-muted"
          : tr.ok
            ? "is-ok"
            : "is-err";

      const card = el(
        "div",
        { className: "trace-card" },
        el(
          "div",
          { className: "trace-head" },
          el("code", { className: "trace-title", text: tr.head }),
          el("span", { className: `trace-outcome ${outcomeCls}`, text: outcomeText }),
        ),
      );

      if (tr.when && (tr.reads || []).length > 0) {
        card.appendChild(
          el("div", {
            className: "trace-reads",
            text: tr.reads.map((r) => `${r.name} = ${r.value}`).join("  ·  "),
          }),
        );
      }

      if (tr.calls && tr.calls.length > 0) {
        const list = el("div", { className: "trace-steps" });
        for (const call of tr.calls) {
          list.appendChild(
            el(
              "div",
              { className: "trace-step-line" },
              el("span", { className: "trace-ln", text: `${call.line}` }),
              el("code", {
                text: `${call.written}${call.deferred ? "  # defer" : ""}`,
              }),
            ),
          );
        }
        card.appendChild(list);
      }

      if (tr.kept && tr.kept.length > 0) {
        card.appendChild(
          el("div", {
            className: "trace-reads",
            text: `keep → ${tr.kept.map((k) => `${k.name} = ${k.value}`).join(", ")}`,
          }),
        );
      }

      if (!tr.ok && tr.error_message) {
        card.appendChild(
          el("div", {
            className: "trace-fail-line",
            text: `L${tr.error_line}: ${tr.error_message}`,
          }),
        );
      }

      simBlock.appendChild(card);
    }

    frag.appendChild(simBlock);

    // 4. Pre-Flight Static Effects (`cotl effects`)
    const effBlock = el("div", { className: "stream-block" });
    effBlock.appendChild(
      el(
        "div",
        { className: "stream-heading" },
        el("span", {
          text: isZh
            ? `运行前副作用上界 (cotl effects · ${report.effects.length})`
            : `Pre-Flight Effect Bound (cotl effects · ${report.effects.length})`,
        }),
      ),
    );

    if (report.effects.length === 0) {
      effBlock.appendChild(
        el(
          "div",
          { className: "trace-empty" },
          isZh
            ? "∅ 零外部副作用 — 不会启动子进程，也不会写入或删除任何文件。"
            : "∅ Zero external side effects — touches no processes and writes no files.",
        ),
      );
    } else {
      const effList = el("div", { className: "eff-table" });
      for (const eff of report.effects) {
        const cap =
          eff.times !== null
            ? isZh
              ? `≤ ${eff.times}×`
              : `≤ ${eff.times}×`
            : isZh
              ? "循环"
              : "loop";
        effList.appendChild(
          el(
            "div",
            { className: "eff-row" },
            el("span", { className: "eff-kind", text: eff.kinds }),
            el("code", { className: "eff-call", text: eff.use }),
            el("span", { className: "eff-cap", text: cap }),
          ),
        );
      }
      effBlock.appendChild(effList);
    }

    frag.appendChild(effBlock);
    outputBox.appendChild(frag);
  };

  const refreshAnalysis = () => {
    const res = runWasmAnalyze(
      sourceInput.value,
      activeMode,
      assumesInput ? assumesInput.value : "",
    );

    if (!res) {
      syncEditorVisuals();
      return;
    }

    const { report, elapsedMicros } = res;
    latestReport = report;

    const errLines = new Set(
      (report.findings || [])
        .filter((f) => f.level === "error")
        .map((f) => f.line),
    );
    syncEditorVisuals(errLines);

    if (statusDot) {
      statusDot.className = report.ok
        ? "studio-status-ok"
        : "studio-status-err";
    }
    if (statusSummary) {
      statusSummary.textContent = report.ok
        ? isZh
          ? "编译通过 · 静态分析就绪"
          : "Checked · 0 static errors"
        : isZh
          ? `${report.stats.errors} 处编译错误`
          : `${report.stats.errors} static error${report.stats.errors === 1 ? "" : "s"}`;
    }
    if (placePill) placePill.textContent = report.place.label;
    if (timePill) timePill.textContent = `${elapsedMicros} µs`;
    if (irPre) {
      irPre.textContent =
        report.rows ||
        (isZh ? "修复静态错误后显示字节码。" : "Fix errors to inspect VM rows.");
    }
    if (btnFix) {
      btnFix.hidden = !(report.stats.fixable > 0 && report.fixed);
    }

    renderUnifiedStream(report);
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
        className: "world-pill",
        "aria-pressed": String(wIdx === currentWorldIdx),
        text: isZh ? w.labelZh : w.labelEn,
      });
      btn.addEventListener("click", () => {
        currentWorldIdx = wIdx;
        Array.from(worldPills.children).forEach((c, cIdx) =>
          c.setAttribute("aria-pressed", String(cIdx === wIdx)),
        );
        if (assumesInput) assumesInput.value = w.assumes;
        refreshAnalysis();
      });
      worldPills.appendChild(btn);
    });
  };

  const levelBtns = Array.from(document.querySelectorAll(".pg-level-btn"));
  levelBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      activeMode = btn.dataset.mode || "auto";
      levelBtns.forEach((b) =>
        b.setAttribute("aria-pressed", String(b === btn)),
      );
      refreshAnalysis();
    });
  });

  const selectChapter = (idx, updateUrl = false) => {
    const safeIdx = idx >= 0 && idx < PRESETS.length ? idx : 0;
    currentIdx = safeIdx;
    currentWorldIdx = 0;
    const preset = PRESETS[safeIdx];

    presetSelect.value = String(safeIdx);
    chapterButtons.forEach((btn, bIdx) => {
      btn.setAttribute("aria-selected", String(bIdx === safeIdx));
    });

    if (filenameEl) filenameEl.textContent = preset.file;
    if (storyEl) {
      storyEl.textContent = isZh ? preset.storyZh : preset.storyEn;
    }

    sourceInput.value = preset.code;
    if (assumesInput) {
      assumesInput.value = preset.worlds[0]?.assumes || "";
    }
    renderWorldBar(preset);

    activeMode = "auto";
    levelBtns.forEach((b) =>
      b.setAttribute("aria-pressed", String(b.dataset.mode === "auto")),
    );

    if (updateUrl && window.history?.replaceState) {
      const url = new URL(window.location.href);
      url.searchParams.set("ex", preset.id);
      window.history.replaceState(null, "", url.toString());
    }

    refreshAnalysis();
  };

  presetSelect.addEventListener("change", () => {
    selectChapter(Number(presetSelect.value), true);
  });

  sourceInput.addEventListener("input", refreshAnalysis);
  if (assumesInput) assumesInput.addEventListener("input", refreshAnalysis);

  if (btnFmt) {
    btnFmt.addEventListener("click", () => {
      if (latestReport?.fmt?.ok) {
        sourceInput.value = latestReport.fmt.text;
        refreshAnalysis();
      }
    });
  }

  if (btnFix) {
    btnFix.addEventListener("click", () => {
      if (latestReport?.fixed) {
        sourceInput.value = latestReport.fixed;
        refreshAnalysis();
      }
    });
  }

  if (btnReset) {
    btnReset.addEventListener("click", () => {
      selectChapter(currentIdx, false);
    });
  }

  // Deep-link initial preset via `?ex=journal` or `#journal`
  const params = new URLSearchParams(window.location.search);
  const hashId = window.location.hash.replace(/^#/, "");
  const requestedId = params.get("ex") || hashId;
  const initialIdx = Math.max(
    0,
    PRESETS.findIndex((p) => p.id === requestedId),
  );
  selectChapter(initialIdx, false);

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
      refreshAnalysis();
    } catch (err) {
      if (statusSummary) statusSummary.textContent = "WASM unavailable";
      console.error("Failed to load cotl_wasm.wasm:", err);
    }
  };

  initWasm();
})();
