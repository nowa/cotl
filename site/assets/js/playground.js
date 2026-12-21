// cotl.dev — Obsidian Stage WebAssembly Multi-Lens Playground
// Loads `cotl_wasm.wasm` (zero-unsafe `cotl-core`), renders live syntax highlighting,
// scenario capsules, and five compiler lenses: Effects, Dry Run, Check, Format, and 20B IR.

(() => {
  "use strict";

  const presetSelect = document.getElementById("pg-preset");
  const scenarioBar = document.getElementById("pg-scenario-bar");
  const sourceInput = document.getElementById("pg-source");
  const highlightPre = document.getElementById("pg-highlight");
  const assumesInput = document.getElementById("pg-assumes");
  const gutter = document.getElementById("pg-gutter");
  const outputBox = document.getElementById("pg-output");
  const statusBadge = document.getElementById("pg-status-badge");
  const placePill = document.getElementById("pg-place-pill");
  const timePill = document.getElementById("pg-time-pill");
  const btnFix = document.getElementById("pg-btn-fix");
  const btnFmt = document.getElementById("pg-btn-fmt");

  if (!presetSelect || !sourceInput || !outputBox) return;

  const isZh = document.body.dataset.lang === "zh";
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  const PRESETS = [
    {
      id: "release",
      pillEn: "01 · Release Script",
      pillZh: "01 · 发布脚本",
      badge: "L3",
      labelEn: "1 · Everyday Release Script (Level 3 · cotl run)",
      labelZh: "1 · 日常构建发布脚本 (Level 3 · cotl run)",
      defaultLens: "effects",
      assumes:
        'proc.read = ""\nfile.glob = ["public/index.html", "public/why.html"]',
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
      pillEn: "02 · Parallel 4",
      pillZh: "02 · 多核并行",
      badge: "L3",
      labelEn: "2 · Multicore Batch Taskfile (Level 3 · parallel 4)",
      labelZh: "2 · 多核并行批处理与跨文件复用 (Level 3 · parallel 4)",
      defaultLens: "dry",
      assumes:
        'file.glob = ["photos/lattice.jpg", "photos/tape.jpg"]\nfile.exists = false',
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
      pillEn: "03 · Journal Daemon",
      pillZh: "03 · 常驻日志守护",
      badge: "L2+keeps",
      labelEn: "3 · Durable Systemd Journal & Clock Rules (Level 2 + keeps)",
      labelZh: "3 · 常驻日志监控与定时规则守护 (Level 2 + keeps · cotl serve)",
      defaultLens: "dry",
      assumes:
        'event = {PRIORITY: "2", SYSLOG_IDENTIFIER: "sshd", MESSAGE: "auth timeout"}',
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
      pillEn: "04 · cotty Agent",
      pillZh: "04 · cotty 规则",
      badge: "L2",
      labelEn: "4 · Interactive Terminal Action & Agent Rule (Level 2 · cotty)",
      labelZh: "4 · 终端交互动作与 Agent 阻塞提醒 (Level 2 · cotty)",
      defaultLens: "effects",
      assumes:
        'cwd = "/srv/cotty"\nask.text = "release-v0"\nagent.app = "claude"\nagent.state = "blocked"\nsession = "main/s1"\nevent = {session: "build/s4"}',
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
      pillEn: "05 · 40ns Key Policy",
      pillZh: "05 · 40ns 纯值条件",
      badge: "L1",
      labelEn: "5 · Sub-µs Key & Policy Predicate (Level 1 · Pure Value)",
      labelZh: "5 · 亚微秒纯值按键与策略判定 (Level 1 · 零副作用必停)",
      defaultLens: "dry",
      assumes: 'cwd = "/srv/cotty"\njob = ["zsh", "cargo"]\npanes = 2',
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
      pillEn: "06 · Auto-Fix Drift",
      pillZh: "06 · 一键纠偏",
      badge: "--fix",
      labelEn: "6 · Cross-Language Drift & Auto-Fix (cotl check --fix)",
      labelZh: "6 · 跨语言常见误写与一键自动纠偏 (cotl check --fix)",
      defaultLens: "check",
      assumes: "",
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

  // Safe DOM builder — zero innerHTML with untrusted strings.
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
  let activeMode = "auto";
  let activeLens = "effects";
  let latestReport = null;
  const scenarioPills = [];

  // Populate select + clickable scenario capsules
  PRESETS.forEach((preset, idx) => {
    presetSelect.appendChild(
      el("option", {
        value: String(idx),
        text: isZh ? preset.labelZh : preset.labelEn,
      }),
    );
    if (scenarioBar) {
      const pill = el(
        "button",
        {
          type: "button",
          className: "pg-scenario-pill",
          "aria-pressed": idx === 0 ? "true" : "false",
        },
        el("span", { text: isZh ? preset.pillZh : preset.pillEn }),
        el("small", { text: preset.badge }),
      );
      pill.addEventListener("click", () => {
        presetSelect.value = String(idx);
        loadPreset(idx);
      });
      scenarioPills.push(pill);
      scenarioBar.appendChild(pill);
    }
  });

  const syncEditorVisuals = () => {
    const text = sourceInput.value;
    if (gutter) {
      const count = Math.max(1, text.split("\n").length);
      let lines = "";
      for (let i = 1; i <= count; i++) {
        lines += i === count ? String(i) : `${i}\n`;
      }
      gutter.textContent = lines;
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
    const jsonText = decoder.decode(outSlice);
    return { report: JSON.parse(jsonText), elapsedMicros };
  };

  const renderEffectsLens = (report) => {
    if (!report.ok) {
      return el(
        "p",
        { className: "lens-empty" },
        isZh
          ? "当前源码存在静态错误（无法装载运行），请切至 Check 查看诊断或点击一键修复。"
          : "File has static errors and is not loaded. Switch to Check or click Auto-Fix.",
      );
    }
    if (report.effects.length === 0) {
      return el(
        "p",
        { className: "lens-empty" },
        isZh
          ? "∅ 零外部副作用 — 纯值计算，不启动外部程序、不写入或删除任何文件。"
          : "∅ Zero external side effects — pure computation only; starts, writes, and removes nothing.",
      );
    }
    const frag = document.createDocumentFragment();
    for (const eff of report.effects) {
      const bound =
        eff.times !== null
          ? isZh
            ? `≤ ${eff.times} 次`
            : `at most ${eff.times}×`
          : isZh
            ? "循环内按需"
            : "loop-bounded";
      const head = el(
        "div",
        { className: "effect-head" },
        el("span", { className: "tag-effect", text: eff.kinds }),
        el("span", {
          className: "tag-line",
          text: `line ${eff.line} · in ${eff.within} · ${bound}${eff.deferred ? " · deferred" : ""}`,
        }),
      );
      const body = el("div", { className: "effect-code", text: eff.use });
      frag.appendChild(el("div", { className: "effect-item" }, head, body));
    }
    return frag;
  };

  const renderDryRunLens = (report) => {
    const frag = document.createDocumentFragment();

    for (const err of report.assume_errors || []) {
      frag.appendChild(
        el(
          "div",
          { className: "finding-item is-error" },
          el("div", { text: `--assume: ${err}` }),
        ),
      );
    }

    if (!report.ok) {
      frag.appendChild(
        el(
          "p",
          { className: "lens-empty" },
          isZh
            ? "存在编译期错误，所有动作均不会启动。"
            : "Static errors refused the file before any step could run.",
        ),
      );
      return frag;
    }

    for (const item of report.lets || []) {
      frag.appendChild(
        el(
          "div",
          { className: "let-item" },
          el(
            "div",
            { className: "effect-head" },
            el("span", { className: "tag-value", text: "let" }),
            el("strong", { text: item.name }),
            el("span", {
              className: "tag-line",
              text: `${item.units} units`,
            }),
          ),
          el("div", {
            className: "effect-code",
            text: item.ok ? `= ${item.value}` : `failed: ${item.error}`,
          }),
        ),
      );
    }

    for (const tr of report.tried || []) {
      const statusPill =
        tr.kind === "rule"
          ? el("span", {
              className: tr.set_off ? "tag-value" : "tag-line",
              text: tr.set_off
                ? isZh
                  ? "触发 ✓"
                  : "set off ✓"
                : isZh
                  ? "未触发"
                  : "skipped",
            })
          : el("span", {
              className: tr.ok ? "tag-value" : "tag-effect",
              text: tr.ok ? `gives ${tr.gives}` : `failed (${tr.error_code})`,
            });

      const card = el(
        "div",
        { className: "try-card" },
        el(
          "div",
          { className: "effect-head" },
          el("strong", { text: tr.head }),
          statusPill,
        ),
      );

      if (tr.when) {
        const readsText = (tr.reads || [])
          .map((r) => `${r.name}=${r.value}`)
          .join(", ");
        card.appendChild(
          el("div", {
            className: "tag-line",
            text: `when ${tr.when}${readsText ? `  [${readsText}]` : ""}`,
          }),
        );
      }

      if (tr.calls && tr.calls.length > 0) {
        const list = el("ol", { className: "try-calls" });
        for (const call of tr.calls) {
          list.appendChild(
            el("li", {
              text: `L${call.line}: ${call.written}${call.deferred ? " (defer)" : ""}`,
            }),
          );
        }
        card.appendChild(list);
      }

      if (!tr.ok && tr.error_message) {
        card.appendChild(
          el("div", {
            className: "effect-code",
            text: `L${tr.error_line}: ${tr.error_code}: ${tr.error_message}`,
          }),
        );
      }

      frag.appendChild(card);
    }

    if (
      (report.lets || []).length === 0 &&
      (report.tried || []).length === 0
    ) {
      frag.appendChild(
        el(
          "p",
          { className: "lens-empty" },
          isZh
            ? "文件中没有可空跑的 let、action 或 on 规则。"
            : "No top-level let, action, or rule to dry-run.",
        ),
      );
    }

    return frag;
  };

  const renderCheckLens = (report) => {
    const frag = document.createDocumentFragment();

    if (report.stats.examples_total > 0) {
      frag.appendChild(
        el(
          "div",
          { className: "let-item" },
          el(
            "div",
            { className: "effect-head" },
            el("span", { className: "tag-value", text: "examples" }),
            el("strong", {
              text: `${report.stats.examples_passed} / ${report.stats.examples_total} passed`,
            }),
          ),
        ),
      );
    }

    if ((report.findings || []).length === 0) {
      frag.appendChild(
        el(
          "p",
          { className: "lens-empty" },
          isZh
            ? "✓ ok: 0 错误，0 警告 — 所有名称、类型与示例断言均通过编译期检验。"
            : "✓ ok: 0 errors, 0 warnings — every name, type, and inline example verified.",
        ),
      );
      return frag;
    }

    for (const f of report.findings) {
      const isErr = f.level === "error";
      const item = el(
        "div",
        { className: `finding-item${isErr ? " is-error" : ""}` },
        el(
          "div",
          { className: "effect-head" },
          el("span", {
            className: isErr ? "tag-effect" : "tag-value",
            text: `${f.level} · ${f.code}`,
          }),
          el("span", {
            className: "tag-line",
            text: `line ${f.line}:${f.column}`,
          }),
        ),
        el("div", { className: "effect-code", text: f.message }),
      );
      if (f.fix && f.fix.replacement !== undefined) {
        item.appendChild(
          el("div", {
            className: "tag-line",
            text: `fix → ${JSON.stringify(f.fix.replacement)}`,
          }),
        );
      }
      frag.appendChild(item);
    }
    return frag;
  };

  const renderFmtLens = (report) => {
    if (!report.fmt?.ok) {
      return el(
        "p",
        { className: "lens-empty" },
        isZh
          ? "存在语法错误，cotl fmt 保持原文件不动。"
          : "Syntax error present — cotl fmt leaves the source untouched.",
      );
    }
    const pre = el("pre", { className: "pg-pre" });
    if (typeof window.cotlHighlightNode === "function") {
      window.cotlHighlightNode(pre, report.fmt.text);
    } else {
      pre.textContent = report.fmt.text;
    }
    return el(
      "div",
      { className: "let-item" },
      el(
        "div",
        { className: "effect-head" },
        el("span", {
          className: report.fmt.changed ? "tag-effect" : "tag-value",
          text: report.fmt.changed ? "would reformat" : "canonical ✓",
        }),
      ),
      pre,
    );
  };

  const renderIrLens = (report) => {
    if (!report.ok || !report.rows) {
      return el(
        "p",
        { className: "lens-empty" },
        isZh
          ? "通过静态检查后在此显示 20 字节定长寄存器字节码指令序列。"
          : "Fix static errors to inspect the 20-byte fixed-width register VM instructions.",
      );
    }
    return el("pre", { className: "pg-pre", text: report.rows });
  };

  const renderCurrentLens = () => {
    if (!latestReport) return;
    outputBox.replaceChildren();
    let content;
    switch (activeLens) {
      case "effects":
        content = renderEffectsLens(latestReport);
        break;
      case "dry":
        content = renderDryRunLens(latestReport);
        break;
      case "check":
        content = renderCheckLens(latestReport);
        break;
      case "fmt":
        content = renderFmtLens(latestReport);
        break;
      case "ir":
        content = renderIrLens(latestReport);
        break;
      default:
        content = renderEffectsLens(latestReport);
    }
    outputBox.appendChild(content);
  };

  const refreshAnalysis = () => {
    syncEditorVisuals();
    const res = runWasmAnalyze(
      sourceInput.value,
      activeMode,
      assumesInput ? assumesInput.value : "",
    );
    if (!res) return;

    const { report, elapsedMicros } = res;
    latestReport = report;

    if (statusBadge) {
      statusBadge.className = report.ok ? "badge-ok" : "badge-err";
      statusBadge.textContent = report.ok
        ? isZh
          ? `✓ 就绪${report.stats.examples_total ? ` · ${report.stats.examples_passed}/${report.stats.examples_total} 示例` : ""}`
          : `✓ ok${report.stats.examples_total ? ` · ${report.stats.examples_passed}/${report.stats.examples_total} ex` : ""}`
        : isZh
          ? `${report.stats.errors} 处错误`
          : `${report.stats.errors} error${report.stats.errors === 1 ? "" : "s"}`;
    }
    if (placePill) placePill.textContent = report.place.label;
    if (timePill) timePill.textContent = `${elapsedMicros} µs`;

    const cntEffects = document.getElementById("cnt-effects");
    const cntDry = document.getElementById("cnt-dry");
    const cntCheck = document.getElementById("cnt-check");
    if (cntEffects) cntEffects.textContent = String(report.stats.effects);
    if (cntDry) {
      cntDry.textContent = String(
        (report.tried?.length || 0) + (report.lets?.length || 0),
      );
    }
    if (cntCheck) {
      cntCheck.textContent = String(
        report.stats.errors + report.stats.warnings,
      );
    }

    if (btnFix) {
      btnFix.hidden = !(report.stats.fixable > 0 && report.fixed);
    }

    renderCurrentLens();
  };

  // Lens tabs (ARIA + Keyboard Arrows)
  const lensTabs = Array.from(document.querySelectorAll(".pg-tab"));
  const selectLens = (lens, focusTab = false) => {
    activeLens = lens;
    lensTabs.forEach((tab) => {
      const selected = tab.dataset.lens === lens;
      tab.setAttribute("aria-selected", String(selected));
      tab.tabIndex = selected ? 0 : -1;
      if (selected && focusTab) tab.focus();
    });
    renderCurrentLens();
  };

  lensTabs.forEach((tab, idx) => {
    tab.addEventListener("click", () => selectLens(tab.dataset.lens));
    tab.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      e.preventDefault();
      const dir = e.key === "ArrowRight" ? 1 : -1;
      const next = lensTabs[(idx + dir + lensTabs.length) % lensTabs.length];
      selectLens(next.dataset.lens, true);
    });
  });

  // Level buttons
  const levelBtns = Array.from(document.querySelectorAll(".pg-level-btn"));
  levelBtns.forEach((btn) => {
    btn.addEventListener("click", () => {
      activeMode = btn.dataset.mode || "auto";
      levelBtns.forEach((b) =>
        b.setAttribute("aria-pressed", String(b === btn)),
      );
      refreshAnalysis();
      if (
        (activeMode === "level1" || activeMode === "level2") &&
        latestReport &&
        !latestReport.ok
      ) {
        selectLens("check");
      }
    });
  });

  const loadPreset = (idx) => {
    const preset = PRESETS[idx] || PRESETS[0];
    scenarioPills.forEach((pill, pIdx) => {
      pill.setAttribute("aria-pressed", String(pIdx === idx));
    });
    sourceInput.value = preset.code;
    if (assumesInput) assumesInput.value = preset.assumes;
    activeMode = "auto";
    levelBtns.forEach((b) =>
      b.setAttribute("aria-pressed", String(b.dataset.mode === "auto")),
    );
    selectLens(preset.defaultLens);
    refreshAnalysis();
  };

  presetSelect.addEventListener("change", () => {
    loadPreset(Number(presetSelect.value));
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

  loadPreset(0);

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
      if (statusBadge) {
        statusBadge.className = "badge-err";
        statusBadge.textContent = "WASM unavailable";
      }
      console.error("Failed to load cotl_wasm.wasm:", err);
    }
  };

  initWasm();
})();
