// cotl.dev — Core Interactive Behavior & Zero-XSS Semantic Highlighter
// Icon dropdown menus (Language & Theme), kinetic phrase cycler, static cotl syntax
// coloring, Rosetta tabs, Cmd/Ctrl+K search modal, and TOC scrollspy.

(() => {
  "use strict";

  // --- 0. Shared Zero-XSS `cotl` Semantic Tokenizer ---
  const KEYWORDS = new Set([
    "action", "fn", "on", "let", "keep", "set", "place", "use",
    "example", "given", "gives", "fails", "keeps", "when", "if", "then", "else",
    "for", "in", "where", "take", "while", "each", "parallel",
    "concurrent", "retry", "wait", "until", "up", "to", "within",
    "defer", "return", "stop", "break", "continue", "fail", "pass", "mode", "held",
    "every", "lines", "pack", "as", "and", "or", "not", "starts",
    "ends", "matches",
  ]);
  const LITERALS = new Set(["true", "false", "none"]);
  // A type is one where a parameter is given it: `text` and `words` are names elsewhere.
  const TYPES = new Set([
    "text", "int", "num", "duration", "time", "bool", "list", "words", "record",
  ]);

  const TOKEN_RE =
    /(#[^\n]*)|((?:f\b)?(?:"""|''')|(?:f|re)?"(?:\\.|[^"\\\n])*"|(?:f|re)?'(?:[^'\n])*')|\b(0x[\dA-Fa-f]+(?:_[\dA-Fa-f]+)*|0o[0-7]+(?:_[0-7]+)*|0b[01]+(?:_[01]+)*|\d+(?:_\d+)*(?:\.\d+(?:_\d+)*)?(?:ms|s|m|h|d)?)\b|\b([A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)?)\b/g;

  // Where the text block that `quotes` ends is over in a line, from a place on, or -1 where
  // it goes on. A backslash keeps the quote behind it in double quotes alone.
  const endOfBlock = (line, from, quotes) => {
    for (let at = from; at < line.length; at++) {
      if (line[at] === "\\" && quotes === '"""') at++;
      else if (line.startsWith(quotes, at)) return at + quotes.length;
    }
    return -1;
  };

  // The pieces of a line, one after another, each with its class or with none. `block` has
  // the quotes that end the text block that is open at the head of the line, and is left
  // with those of the one that is open at its end.
  const tokenizeLine = (line, block = { quotes: "" }) => {
    const segs = [];
    let last = 0;
    let firstToken = true;
    let before = "";
    const intoBlock = (from, inside, quotes) => {
      const end = endOfBlock(line, inside, quotes);
      block.quotes = end < 0 ? quotes : "";
      last = end < 0 ? line.length : end;
      if (last > from) segs.push({ text: line.slice(from, last), cls: "hl-str" });
      firstToken = false;
      TOKEN_RE.lastIndex = last;
    };
    TOKEN_RE.lastIndex = 0;
    if (block.quotes) intoBlock(0, 0, block.quotes);
    let m;
    while ((m = TOKEN_RE.exec(line)) !== null) {
      before = line.slice(last, m.index);
      if (before) {
        segs.push({ text: before, cls: "" });
        if (before.trim().length > 0) firstToken = false;
      }
      const [full, cmt, str, num, ident] = m;
      if (str !== undefined && /^f?(?:"""|''')$/.test(str)) {
        intoBlock(m.index, m.index + full.length, full.slice(-3));
        continue;
      }
      let cls = "";
      if (cmt !== undefined) cls = "hl-cmt";
      else if (str !== undefined) cls = "hl-str";
      else if (num !== undefined) cls = "hl-num";
      else if (ident !== undefined) {
        const afterChar = line[m.index + full.length] || "";
        if (KEYWORDS.has(ident)) cls = "hl-kw";
        // A word of the language after a `use` alone.
        else if (ident === "only" && /^\s*use\b/.test(line)) cls = "hl-kw";
        else if (LITERALS.has(ident)) cls = "hl-num";
        else if (TYPES.has(ident) && before.trimEnd().endsWith(":")) cls = "hl-num";
        else if (afterChar === "(") cls = "hl-fn";
        else if (firstToken && ident.includes(".")) cls = "hl-act";
        else if (ident.includes(".")) cls = "hl-fn";
      }
      segs.push({ text: full, cls });
      firstToken = false;
      last = m.index + full.length;
    }
    if (last < line.length) segs.push({ text: line.slice(last), cls: "" });
    return segs;
  };
  // The editor of the playground takes the pieces as they are.
  window.cotlTokenizeLine = tokenizeLine;

  const highlightCotlLine = (frag, line, block) => {
    for (const { text, cls } of tokenizeLine(line, block)) {
      if (cls) {
        const span = document.createElement("span");
        span.className = cls;
        span.textContent = text;
        frag.appendChild(span);
      } else {
        frag.appendChild(document.createTextNode(text));
      }
    }
  };

  window.cotlHighlightNode = (targetEl, sourceText) => {
    if (!targetEl) return;
    const frag = document.createDocumentFragment();
    const lines = sourceText.split("\n");
    const block = { quotes: "" };
    lines.forEach((line, idx) => {
      highlightCotlLine(frag, line, block);
      if (idx < lines.length - 1) {
        frag.appendChild(document.createTextNode("\n"));
      }
    });
    if (sourceText.endsWith("\n")) {
      frag.appendChild(document.createTextNode(" "));
    }
    targetEl.replaceChildren(frag);
  };

  // --- 0b. Article Code-Block DX Toolbar (Copy + 1-Click `▶ Try` in Playground) ---
  const isZhDoc = document.body.dataset.lang === "zh";
  const playgroundUrl = document.body.dataset.playgroundUrl || "/playground/";
  const inRfcs = window.location.pathname.includes("/reference/");

  // Capture raw code strings BEFORE syntax highlighting alters DOM children
  const rawCodeMap = new WeakMap();
  document.querySelectorAll(".article pre code").forEach((codeEl) => {
    rawCodeMap.set(codeEl, (codeEl.textContent || "").replace(/\s+$/, "") + "\n");
  });

  document
    .querySelectorAll("pre.cotl-static code, pre code.language-cotl")
    .forEach((codeEl) => {
      window.cotlHighlightNode(codeEl, codeEl.textContent || "");
    });

  document.querySelectorAll(".article pre").forEach((preEl) => {
    const codeEl = preEl.querySelector("code");
    if (!codeEl) return;
    const rawCode = rawCodeMap.get(codeEl) || codeEl.textContent || "";
    const langAttr =
      codeEl.dataset.lang ||
      (codeEl.className.match(/language-([a-z0-9_-]+)/i)?.[1] ?? "");
    const lang = langAttr.toLowerCase();

    const targetBox = preEl.parentElement?.classList.contains("highlight")
      ? preEl.parentElement
      : preEl;
    if (targetBox.parentElement?.classList.contains("code-frame")) return;

    const frame = document.createElement("div");
    frame.className = "code-frame";
    targetBox.parentNode.insertBefore(frame, targetBox);
    frame.appendChild(targetBox);

    const bar = document.createElement("div");
    bar.className = "code-toolbar";

    if (lang && lang !== "text" && lang !== "fallback") {
      const tag = document.createElement("span");
      tag.className = "code-lang-tag";
      tag.textContent = lang;
      bar.appendChild(tag);
    }

    const copyBtn = document.createElement("button");
    copyBtn.type = "button";
    copyBtn.className = "code-act-btn";
    const copyLabel = isZhDoc ? "复制" : "Copy";
    copyBtn.textContent = copyLabel;
    copyBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(rawCode.trimEnd());
        copyBtn.textContent = "✓";
        setTimeout(() => {
          copyBtn.textContent = copyLabel;
        }, 1200);
      } catch {}
    });
    bar.appendChild(copyBtn);

    if (lang === "cotl" && !inRfcs) {
      const tryBtn = document.createElement("button");
      tryBtn.type = "button";
      tryBtn.className = "code-act-btn is-try";
      tryBtn.textContent = isZhDoc ? "▶ 试跑" : "▶ Try";
      tryBtn.addEventListener("click", () => {
        try {
          sessionStorage.setItem(
            "cotl-try-snippet",
            JSON.stringify({ code: rawCode, from: document.title }),
          );
        } catch {}
        window.location.href = `${playgroundUrl}?try=1`;
      });
      bar.appendChild(tryBtn);
    }

    frame.appendChild(bar);
  });

  // --- 0c. Mobile Documentation Drawer Toggle ---
  const mobileNavBtn = document.getElementById("mobile-nav-toggle");
  const sidebarPanel = document.getElementById("docs-sidebar-panel");
  if (mobileNavBtn && sidebarPanel) {
    mobileNavBtn.addEventListener("click", () => {
      const open = sidebarPanel.classList.toggle("is-open");
      mobileNavBtn.setAttribute("aria-expanded", String(open));
    });
  }

  // --- 1. Header Icon Dropdown Menus (Language & Theme) ---
  const dropdowns = Array.from(document.querySelectorAll("[data-dropdown]"));

  const closeAllDropdowns = (except = null) => {
    for (const dd of dropdowns) {
      if (dd === except) continue;
      const btn = dd.querySelector("[data-dropdown-trigger]");
      const menu = dd.querySelector(".dropdown-menu");
      if (btn) btn.setAttribute("aria-expanded", "false");
      if (menu) menu.hidden = true;
    }
  };

  for (const dd of dropdowns) {
    const btn = dd.querySelector("[data-dropdown-trigger]");
    const menu = dd.querySelector(".dropdown-menu");
    if (!btn || !menu) continue;

    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const willOpen = menu.hidden;
      closeAllDropdowns(dd);
      menu.hidden = !willOpen;
      btn.setAttribute("aria-expanded", String(willOpen));
    });

    dd.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        menu.hidden = true;
        btn.setAttribute("aria-expanded", "false");
        btn.focus();
      } else if (
        (e.key === "ArrowDown" || e.key === "ArrowUp") &&
        !menu.hidden
      ) {
        e.preventDefault();
        const items = Array.from(menu.querySelectorAll(".dropdown-item"));
        if (!items.length) return;
        const cur = items.indexOf(document.activeElement);
        const dir = e.key === "ArrowDown" ? 1 : -1;
        const next =
          cur === -1
            ? items[0]
            : items[(cur + dir + items.length) % items.length];
        next.focus();
      }
    });
  }

  document.addEventListener("click", (e) => {
    if (!e.target.closest?.("[data-dropdown]")) {
      closeAllDropdowns();
    }
  });

  // --- 2. Theme Selection Menu (light | dark | system) ---
  const themeChoices = Array.from(
    document.querySelectorAll("[data-theme-choice]"),
  );
  const themeGlyphs = Array.from(document.querySelectorAll(".theme-glyph"));

  const getStoredTheme = () => {
    try {
      const val = localStorage.getItem("cotl-theme");
      return val === "light" || val === "dark" ? val : "system";
    } catch {
      return "system";
    }
  };

  const applyThemeUI = (mode) => {
    if (mode === "light" || mode === "dark") {
      document.documentElement.dataset.theme = mode;
    } else {
      delete document.documentElement.dataset.theme;
    }
    for (const glyph of themeGlyphs) {
      glyph.hidden = glyph.dataset.glyph !== mode;
    }
    for (const item of themeChoices) {
      const active = item.dataset.themeChoice === mode;
      item.setAttribute("aria-checked", String(active));
      item.classList.toggle("is-active", active);
      const check = item.querySelector(".dropdown-check");
      if (check) check.textContent = active ? "✓" : "";
    }
  };

  applyThemeUI(getStoredTheme());

  for (const item of themeChoices) {
    item.addEventListener("click", () => {
      const next = item.dataset.themeChoice || "system";
      try {
        if (next === "system") {
          localStorage.removeItem("cotl-theme");
        } else {
          localStorage.setItem("cotl-theme", next);
        }
      } catch {}
      applyThemeUI(next);
      closeAllDropdowns();
    });
  }

  // --- 3. Kinetic Masthead Phrase Slot ---
  const phraseSlot = document.getElementById("phrase-slot");
  if (phraseSlot) {
    let phrases = [];
    try {
      phrases = JSON.parse(phraseSlot.dataset.phrases || "[]");
    } catch {}
    if (phrases.length > 1) {
      let idx = 0;
      const stepPhrase = () => {
        idx = (idx + 1) % phrases.length;
        phraseSlot.classList.add("is-stepping");
        setTimeout(() => {
          phraseSlot.textContent = phrases[idx];
          phraseSlot.classList.remove("is-stepping");
        }, 170);
      };
      phraseSlot.addEventListener("click", stepPhrase);
      phraseSlot.addEventListener("keydown", (e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          stepPhrase();
        }
      });

      const reduceMotion = window.matchMedia?.(
        "(prefers-reduced-motion: reduce)",
      ).matches;
      if (!reduceMotion) {
        let ticks = 0;
        const timer = setInterval(() => {
          ticks += 1;
          stepPhrase();
          if (ticks >= phrases.length) clearInterval(timer);
        }, 2400);
      }
    }
  }

  // --- 4. Copy Buttons ---
  document.querySelectorAll("[data-copy]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const text = btn.getAttribute("data-copy") || "";
      const original = btn.textContent;
      try {
        await navigator.clipboard.writeText(text);
        btn.textContent = "✓";
        setTimeout(() => {
          btn.textContent = original;
        }, 1300);
      } catch {}
    });
  });

  // --- 5. Rosetta Migration Tablist (ARIA + Keyboard Arrows) ---
  const rosettaTabs = Array.from(document.querySelectorAll(".rosetta-tab"));
  const rosettaPanels = Array.from(
    document.querySelectorAll("[data-rosetta-panel]"),
  );

  const selectRosetta = (targetKey, focusTab = false) => {
    rosettaTabs.forEach((tab) => {
      const active = tab.dataset.rosetta === targetKey;
      tab.setAttribute("aria-selected", String(active));
      tab.tabIndex = active ? 0 : -1;
      if (active && focusTab) tab.focus();
    });
    rosettaPanels.forEach((panel) => {
      panel.hidden = panel.dataset.rosettaPanel !== targetKey;
    });
  };

  rosettaTabs.forEach((tab, idx) => {
    tab.addEventListener("click", () => selectRosetta(tab.dataset.rosetta));
    tab.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      e.preventDefault();
      const dir = e.key === "ArrowRight" ? 1 : -1;
      const next =
        rosettaTabs[(idx + dir + rosettaTabs.length) % rosettaTabs.length];
      selectRosetta(next.dataset.rosetta, true);
    });
  });

  // --- 5b. Homepage 3-Level Split Workbench ---
  const railItems = Array.from(document.querySelectorAll("[data-level-select]"));
  const wbPanels = Array.from(document.querySelectorAll("[data-wb-level]"));

  const selectLevel = (lvl, focusRail = false) => {
    railItems.forEach((item) => {
      const active = item.dataset.levelSelect === lvl;
      item.classList.toggle("is-active", active);
      item.setAttribute("aria-selected", String(active));
      item.tabIndex = active ? 0 : -1;
      if (active && focusRail) item.focus();
    });
    wbPanels.forEach((panel) => {
      panel.hidden = panel.dataset.wbLevel !== lvl;
    });
  };

  railItems.forEach((item, idx) => {
    item.addEventListener("click", () => selectLevel(item.dataset.levelSelect));
    item.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      e.preventDefault();
      const dir = e.key === "ArrowDown" ? 1 : -1;
      const next =
        railItems[(idx + dir + railItems.length) % railItems.length];
      selectLevel(next.dataset.levelSelect, true);
    });
  });

  // --- 6. Search Dialog (Cmd/Ctrl+K or `/`) ---
  const dialog = document.getElementById("search-dialog");
  const openBtn = document.getElementById("search-open");
  const closeBtn = document.getElementById("search-close");
  const input = document.getElementById("search-input");
  const hitsBox = document.getElementById("search-hits");
  let searchIndex = null;

  const ensureIndex = async () => {
    if (searchIndex) return searchIndex;
    const url = document.body.dataset.searchIndex;
    if (!url) return [];
    try {
      const res = await fetch(url);
      searchIndex = res.ok ? await res.json() : [];
    } catch {
      searchIndex = [];
    }
    return searchIndex;
  };

  const renderHits = (items, query) => {
    if (!hitsBox) return;
    hitsBox.replaceChildren();
    const q = query.trim().toLowerCase();
    const matched = !q
      ? items.slice(0, 8)
      : items
          .filter(
            (it) =>
              (it.title && it.title.toLowerCase().includes(q)) ||
              (it.summary && it.summary.toLowerCase().includes(q)) ||
              (it.body && it.body.toLowerCase().includes(q)),
          )
          .slice(0, 12);

    if (matched.length === 0) {
      const empty = document.createElement("p");
      empty.style.padding = "0.75rem";
      empty.style.margin = "0";
      empty.style.color = "var(--ink-3)";
      empty.textContent = hitsBox.dataset.empty || "No matching pages.";
      hitsBox.appendChild(empty);
      return;
    }

    for (const item of matched) {
      const link = document.createElement("a");
      link.className = "search-hit";
      link.href = item.url;

      const title = document.createElement("strong");
      title.textContent = item.title;
      link.appendChild(title);

      if (item.section) {
        const sec = document.createElement("span");
        sec.className = "search-hit-sec";
        sec.textContent = item.section;
        link.appendChild(sec);
      }

      if (item.summary) {
        const sum = document.createElement("p");
        sum.className = "search-hit-sum";
        sum.textContent = item.summary;
        link.appendChild(sum);
      }

      hitsBox.appendChild(link);
    }
  };

  const openSearch = async () => {
    closeAllDropdowns();
    if (!dialog || typeof dialog.showModal !== "function") return;
    if (!dialog.open) dialog.showModal();
    if (input) {
      input.value = "";
      input.focus();
    }
    const items = await ensureIndex();
    renderHits(items, "");
  };

  if (openBtn) openBtn.addEventListener("click", openSearch);
  if (closeBtn && dialog) {
    closeBtn.addEventListener("click", () => dialog.close());
  }
  if (dialog) {
    dialog.addEventListener("click", (e) => {
      if (e.target === dialog) dialog.close();
    });
  }
  if (input) {
    input.addEventListener("input", async () => {
      const items = await ensureIndex();
      renderHits(items, input.value);
    });
  }

  document.addEventListener("keydown", (e) => {
    const tag = document.activeElement?.tagName;
    const editable =
      tag === "INPUT" ||
      tag === "TEXTAREA" ||
      tag === "SELECT" ||
      document.activeElement?.isContentEditable;
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      openSearch();
    } else if (e.key === "/" && !editable && dialog && !dialog.open) {
      e.preventDefault();
      openSearch();
    }
  });

  // --- 7. Active Document H2/H3 Outline Scrollspy ---
  const tocLinks = Array.from(
    document.querySelectorAll(".sidebar-subtoc nav a, .docs-toc nav a"),
  );
  if (tocLinks.length > 0 && "IntersectionObserver" in window) {
    const map = new Map();
    for (const link of tocLinks) {
      const id = decodeURIComponent(link.getAttribute("href") || "").replace(
        /^#/,
        "",
      );
      const heading = id ? document.getElementById(id) : null;
      if (heading) map.set(heading, link);
    }
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            tocLinks.forEach((l) => l.classList.remove("is-active"));
            map.get(entry.target)?.classList.add("is-active");
          }
        }
      },
      { rootMargin: "-80px 0px -70% 0px" },
    );
    for (const heading of map.keys()) observer.observe(heading);
  }
})();
