// cotl.dev — Site-wide progressive enhancements:
// 1. 3-state theme cycle (Auto -> Light -> Dark) persisted in localStorage.
// 2. Instant client-side search modal (Cmd/Ctrl+K or `/`).
// 3. One-click copy buttons, Rosetta migration tabs, and TOC scrollspy.

(() => {
  "use strict";

  const root = document.documentElement;

  // --- 1. Theme Switcher ---
  const themeBtn = document.getElementById("theme-toggle");
  const themeIcon = document.getElementById("theme-icon");
  const themeText = document.getElementById("theme-text");

  const getSavedTheme = () => {
    try {
      const val = localStorage.getItem("cotl-theme");
      return val === "light" || val === "dark" ? val : "system";
    } catch {
      return "system";
    }
  };

  const applyThemeUI = (mode) => {
    if (mode === "light" || mode === "dark") {
      root.dataset.theme = mode;
    } else {
      delete root.dataset.theme;
    }
    if (!themeBtn || !themeIcon || !themeText) return;
    if (mode === "light") {
      themeIcon.textContent = "☀";
      themeText.textContent = themeBtn.dataset.labelLight || "Light";
    } else if (mode === "dark") {
      themeIcon.textContent = "☾";
      themeText.textContent = themeBtn.dataset.labelDark || "Dark";
    } else {
      themeIcon.textContent = "◐";
      themeText.textContent = themeBtn.dataset.labelSystem || "Auto";
    }
  };

  applyThemeUI(getSavedTheme());

  if (themeBtn) {
    themeBtn.addEventListener("click", () => {
      const current = getSavedTheme();
      const next =
        current === "system" ? "light" : current === "light" ? "dark" : "system";
      try {
        if (next === "system") {
          localStorage.removeItem("cotl-theme");
        } else {
          localStorage.setItem("cotl-theme", next);
        }
      } catch {}
      applyThemeUI(next);
    });
  }

  // --- 2. Copy Buttons ---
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

  // --- 3. Rosetta Migration Tablist (ARIA + Keyboard Arrows) ---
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

  // --- 4. Search Dialog (Cmd/Ctrl+K or `/`) ---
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

  // --- 5. Right Table-of-Contents Scrollspy ---
  const tocLinks = Array.from(document.querySelectorAll(".docs-toc nav a"));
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
