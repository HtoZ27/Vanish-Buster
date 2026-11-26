(() => {
  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));
  const root = document.documentElement;
  const localText = (key, fallback) => root.getAttribute(`data-i18n-${key}`) || fallback;
  const localFill = (template, values) =>
    template.replace(/\{(\w+)\}/g, (match, key) =>
      Object.prototype.hasOwnProperty.call(values, key) ? String(values[key]) : match,
    );

  const themeToggle = $("[data-theme-toggle]");
  const themeKey = "vanishbuster-theme";
  const systemDark = window.matchMedia
    ? window.matchMedia("(prefers-color-scheme: dark)")
    : null;
  const readTheme = () => {
    try {
      const value = localStorage.getItem(themeKey);
      return value === "dark" || value === "light" ? value : null;
    } catch {
      return null;
    }
  };
  const themeLabel = (dark) =>
    localText(
      dark ? "theme-light" : "theme-dark",
      dark ? "Switch to light theme" : "Switch to dark theme",
    );
  const paintTheme = (mode) => {
    if (mode === "dark" || mode === "light") {
      root.dataset.theme = mode;
    } else {
      root.removeAttribute("data-theme");
    }
    const dark =
      mode === "dark" || (mode !== "light" && Boolean(systemDark?.matches));
    if (themeToggle) {
      themeToggle.setAttribute("aria-label", themeLabel(dark));
      themeToggle.setAttribute("title", themeLabel(dark));
      themeToggle.setAttribute("aria-pressed", String(dark));
      themeToggle.dataset.mode = dark ? "dark" : "light";
    }
  };
  paintTheme(readTheme());
  if (themeToggle) {
    themeToggle.addEventListener("click", () => {
      const dark = root.dataset.theme
        ? root.dataset.theme === "dark"
        : Boolean(systemDark?.matches);
      const next = dark ? "light" : "dark";
      try {
        localStorage.setItem(themeKey, next);
      } catch {
        void 0;
      }
      paintTheme(next);
    });
  }
  if (systemDark) {
    const onSystemTheme = () => {
      if (!root.dataset.theme) paintTheme(null);
    };
    if (typeof systemDark.addEventListener === "function") {
      systemDark.addEventListener("change", onSystemTheme);
    } else if (typeof systemDark.addListener === "function") {
      systemDark.addListener(onSystemTheme);
    }
  }

  const navToggle = $("[data-nav-toggle]");
  const nav = $("[data-nav]");
  if (navToggle && nav) {
    const setOpen = (open) => {
      nav.classList.toggle("is-open", open);
      navToggle.setAttribute("aria-expanded", String(open));
    };
    navToggle.addEventListener("click", () => setOpen(!nav.classList.contains("is-open")));
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && nav.classList.contains("is-open")) {
        setOpen(false);
        navToggle.focus();
      }
    });
    nav.addEventListener("click", (event) => {
      if (event.target instanceof Element && event.target.closest("a")) setOpen(false);
    });
    window.addEventListener("resize", () => {
      if (window.innerWidth > 860) setOpen(false);
    });
  }

  const header = $(".site-header");
  if (header) {
    const onScroll = () => header.classList.toggle("is-scrolled", window.scrollY > 8);
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
  }

  const copyText = async (text) => {
    if (navigator.clipboard && window.isSecureContext) {
      try {
        await navigator.clipboard.writeText(text);
        return;
      } catch {
        // Some browsers expose the clipboard but refuse it without a grant;
        // the selection path below still works there.
      }
    }
    const area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.className = "clipboard-helper";
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand("copy");
    area.remove();
    if (!ok) throw new Error("copy failed");
  };

  $$("[data-copy]").forEach((button) => {
    button.addEventListener("click", async () => {
      const target = document.getElementById(button.getAttribute("data-copy") || "");
      if (!target) return;
      const label = button.textContent;
      try {
        await copyText(target.textContent.trim());
        button.textContent = localText("copied", "Copied");
      } catch {
        button.textContent = localText("copy-failed", "Copy failed");
      }
      window.setTimeout(() => {
        button.textContent = label;
      }, 1500);
    });
  });

  const year = $("[data-year]");
  if (year) year.textContent = String(new Date().getFullYear());

  const versionPill = $("[data-version]");
  const releaseList = $("[data-releases]");
  if (releaseList) {
    const cacheKey = "vanishbuster-releases-v1";
    const releasesUrl = "https://github.com/HtoZ27/Vanish-Buster/releases";
    const isReleaseUrl = (value) => {
      if (typeof value !== "string") return false;
      try {
        const url = new URL(value);
        return (
          url.protocol === "https:" &&
          url.hostname === "github.com" &&
          url.pathname.toLowerCase().startsWith("/htoz27/vanish-buster/releases/")
        );
      } catch {
        return false;
      }
    };
    const isAssetUrl = (value) => {
      if (!isReleaseUrl(value)) return false;
      try {
        return new URL(value).pathname.toLowerCase().startsWith(
          "/htoz27/vanish-buster/releases/download/",
        );
      } catch {
        return false;
      }
    };
    const assetKind = (name) => {
      const lower = String(name).toLowerCase();
      if (lower.endsWith(".deb")) return "DEB";
      if (lower.endsWith(".opensuse.rpm")) return "SUSE RPM";
      if (lower.endsWith(".rpm")) return "RPM";
      if (lower.includes(".pkg.tar.")) return "Arch";
      if (lower.endsWith(".apk")) return "Alpine";
      if (lower.endsWith(".snap")) return "Snap";
      if (lower.endsWith(".appimage")) return "AppImage";
      if (lower.endsWith(".tar.gz") || lower.endsWith(".tgz")) return "tar.gz";
      if (
        lower === "sha256sums" ||
        lower.endsWith(".sha256") ||
        lower.endsWith(".sha256sum")
      ) {
        return "SHA256";
      }
      return "File";
    };
    const assetRank = (name) =>
      ({
        DEB: 0,
        RPM: 1,
        "SUSE RPM": 2,
        Arch: 3,
        Alpine: 4,
        Snap: 5,
        AppImage: 6,
        "tar.gz": 7,
        SHA256: 8,
      })[assetKind(name)] ?? 9;
    const formatSize = (bytes) => {
      if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes <= 0) {
        return "";
      }
      const units = ["B", "KB", "MB", "GB"];
      let value = bytes;
      let unit = 0;
      while (value >= 1024 && unit < units.length - 1) {
        value /= 1024;
        unit += 1;
      }
      const rounded = value >= 10 || unit === 0 ? Math.round(value) : value.toFixed(1);
      return `${rounded} ${units[unit]}`;
    };
    const releaseAssets = (item) =>
      (Array.isArray(item.assets) ? item.assets : [])
        .filter(
          (asset) =>
            asset &&
            typeof asset === "object" &&
            typeof asset.name === "string" &&
            isAssetUrl(asset.browser_download_url),
        )
        .sort(
          (a, b) =>
            assetRank(a.name) - assetRank(b.name) || a.name.localeCompare(b.name),
        );
    const applyDownloadLinks = (item) => {
      const cards = $$("[data-download-kind]");
      if (cards.length === 0) return;
      const files = releaseAssets(item);
      const byKind = new Map();
      for (const asset of files) {
        const kind = assetKind(asset.name);
        if (!byKind.has(kind)) byKind.set(kind, asset);
      }
      const downloadLabel = localText("download", "Download");
      for (const card of cards) {
        const asset = byKind.get(card.getAttribute("data-download-kind"));
        if (!asset) continue;
        card.href = asset.browser_download_url;
        card.classList.add("is-ready");
        card.title = asset.name;
        card.setAttribute("aria-label", `${downloadLabel} ${asset.name}`);
        const size = $("[data-download-size]", card);
        if (size) size.textContent = formatSize(asset.size);
      }
    };
    const fallback = () => {
      releaseList.hidden = false;
      const note = $("[data-releases-note]");
      if (note) note.hidden = false;
    };
    const readCache = () => {
      try {
        const raw = sessionStorage.getItem(cacheKey);
        if (!raw) return null;
        const cached = JSON.parse(raw);
        if (!cached || typeof cached.at !== "number" || Date.now() - cached.at > 600000) return null;
        return cached.items;
      } catch {
        return null;
      }
    };
    const render = (items) => {
      if (!Array.isArray(items) || items.length === 0) {
        fallback();
        return;
      }
      releaseList.textContent = "";
      for (const [index, item] of items.entries()) {
        if (!item || typeof item !== "object") continue;
        const article = document.createElement("article");
        article.className = "release";
        const head = document.createElement("div");
        head.className = "release-head";
        const body = document.createElement("div");
        const name = document.createElement("p");
        name.className = "release-name";
        name.textContent = item.name || item.tag_name || localText("release", "Release");
        if (item.tag_name) {
          const tag = document.createElement("span");
          tag.className = "pill pill--version";
          tag.textContent = item.tag_name;
          name.append(" ", tag);
        }
        if (item.prerelease) {
          const badge = document.createElement("span");
          badge.className = "badge";
          badge.textContent = localText("prerelease", "prerelease");
          name.append(" ", badge);
        }
        const meta = document.createElement("p");
        meta.className = "release-meta";
        const date = item.published_at ? new Date(item.published_at) : null;
        const when = date && !Number.isNaN(date.getTime())
          ? date.toISOString().slice(0, 10)
          : localText("undated", "undated");
        const assets = Array.isArray(item.assets) ? item.assets.length : 0;
        const assetTemplate = root.getAttribute("data-i18n-assets");
        meta.textContent = assetTemplate
          ? `${when} · ${localFill(assetTemplate, { n: assets })}`
          : `${when} · ${assets} asset${assets === 1 ? "" : "s"}`;
        body.append(name, meta);
        const link = document.createElement("a");
        link.className = "btn btn--ghost btn--small";
        link.href = isReleaseUrl(item.html_url) ? item.html_url : releasesUrl;
        link.textContent = localText("open", "Open");
        head.append(body, link);
        article.append(head);
        if (index === 0) {
          const files = releaseAssets(item);
          if (files.length > 0) {
            const grid = document.createElement("div");
            grid.className = "release-assets";
            grid.setAttribute("role", "group");
            grid.setAttribute(
              "aria-label",
              localText("downloads", "Direct downloads"),
            );
            for (const asset of files) {
              const chip = document.createElement("a");
              chip.className = "asset";
              chip.href = asset.browser_download_url;
              chip.title = asset.name;
              chip.setAttribute(
                "aria-label",
                `${localText("download", "Download")} ${asset.name}`,
              );
              const format = document.createElement("span");
              format.className = "asset-format";
              format.textContent = assetKind(asset.name);
              const size = document.createElement("span");
              size.className = "asset-size";
              size.textContent = formatSize(asset.size);
              const filename = document.createElement("span");
              filename.className = "asset-name";
              filename.textContent = asset.name;
              chip.append(format, size, filename);
              grid.append(chip);
            }
            article.append(grid);
          }
        }
        releaseList.append(article);
      }
      releaseList.hidden = false;
      const note = $("[data-releases-note]");
      if (note) note.hidden = true;
      const latest = items.find((item) => item && typeof item === "object");
      if (latest) applyDownloadLinks(latest);
      if (versionPill) {
        const first = items.find((item) => item && item.tag_name);
        if (first) versionPill.textContent = first.tag_name;
      }
    };
    const cached = readCache();
    if (cached) {
      render(cached);
    } else {
      const controller = new AbortController();
      const timer = window.setTimeout(() => controller.abort(), 8000);
      fetch("https://api.github.com/repos/HtoZ27/Vanish-Buster/releases?per_page=6", {
        headers: { Accept: "application/vnd.github+json" },
        signal: controller.signal,
      })
        .then((response) => {
          if (!response.ok) throw new Error(String(response.status));
          return response.json();
        })
        .then((items) => {
          render(items);
          try {
            sessionStorage.setItem(cacheKey, JSON.stringify({ at: Date.now(), items }));
          } catch {
            void 0;
          }
        })
        .catch(() => fallback())
        .finally(() => window.clearTimeout(timer));
    }
  }

  const search = $("[data-docs-search]");
  if (search) {
    const cards = $$("[data-doc-card]");
    const groups = $$("[data-doc-group]");
    const count = $("[data-docs-count]");
    const empty = $("[data-no-match]");
    const apply = () => {
      const query = search.value.trim().toLowerCase();
      let shown = 0;
      for (const card of cards) {
        const haystack = `${card.textContent} ${card.getAttribute("data-keywords") || ""}`.toLowerCase();
        const match = query.length === 0 || haystack.includes(query);
        card.hidden = !match;
        if (match) shown += 1;
      }
      for (const group of groups) {
        const visible = $$("[data-doc-card]", group).some((card) => !card.hidden);
        group.hidden = !visible;
      }
      if (count) count.textContent = localFill(localText("pages", "{shown} of {total} pages"), { shown, total: cards.length });
      if (empty) empty.classList.toggle("is-visible", shown === 0);
    };
    search.addEventListener("input", apply);
    apply();
  }

  const lightboxLinks = $$("[data-lightbox]");
  if (lightboxLinks.length > 0) {
    const dialog = document.createElement("dialog");
    dialog.className = "lightbox";
    dialog.setAttribute("aria-label", localText("lightbox", "Enlarged screenshot"));
    const image = document.createElement("img");
    const close = document.createElement("button");
    close.type = "button";
    close.textContent = localText("close", "Close");
    dialog.append(image, close);
    document.body.append(dialog);
    let opener = null;
    const open = (href, alt, trigger) => {
      opener = trigger;
      image.src = href;
      image.alt = alt;
      if (typeof dialog.showModal === "function") dialog.showModal();
      else dialog.setAttribute("open", "");
      close.focus();
    };
    const shut = () => {
      if (typeof dialog.close === "function") dialog.close();
      else dialog.removeAttribute("open");
      if (opener) opener.focus();
    };
    for (const link of lightboxLinks) {
      link.addEventListener("click", (event) => {
        if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
        const img = $("img", link);
        if (!img) return;
        event.preventDefault();
        open(link.href, img.alt, link);
      });
    }
    close.addEventListener("click", shut);
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) shut();
    });
    dialog.addEventListener("cancel", (event) => {
      event.preventDefault();
      shut();
    });
  }
})();
