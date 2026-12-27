"use strict";
// Free Config finder UI + Offline kadooberry:// Protected Link Creator & Inspector.
(() => {
  let freeResults = [];
  let freeScanning = false;

  async function refreshDeadCount() {
    const el = $("free-dead-count");
    if (!el) return;
    try {
      const n = await invoke("free_dead_count");
      el.textContent = i18n.tr("Blocked dead hosts: ") + n;
      $("free-clear-dead").disabled = !n || freeScanning;
    } catch {}
  }

  function renderFreeList() {
    const list = $("free-list");
    if (!list) return;
    const frag = document.createDocumentFragment();
    if (!freeResults.length) {
      const empty = node("div", "empty");
      const medal = node("span", "medal");
      medal.append(icon("bolt"));
      empty.append(medal, node("span", "", freeScanning ? "Scanning low-bandwidth sources…" : "Tap Find servers to scan for working free configs"));
      frag.append(empty);
    } else {
      for (const item of freeResults) {
        const row = node("div", "row");
        const badge = node("span", "badge");
        const flag = serverFlag(item.name);
        if (flag) badge.append(flag);
        else badge.textContent = protocolMark(item.protocol);
        const main = node("div", "select-server");
        main.append(badge, verbatim(info(cleanLabel(item.name), item.protocol + " · " + item.host + ":" + item.port)));
        const ms = node("span", "pill");
        showLatency(ms, item.pingMs + " ms");
        const saveBtn = button("secondary", "plus", "Save " + item.name, async () => {
          saveBtn.disabled = true;
          try {
            if (await change("import", { text: item.link, group: "Free" })) {
              notice("Server saved");
            }
          } finally {
            saveBtn.disabled = false;
          }
        });
        saveBtn.append(i18n.tr("Save"));
        const connBtn = button("primary", "play", "Connect " + item.name, async () => {
          connBtn.disabled = true;
          try {
            const before = new Set(model.servers.map(s => s.id));
            if (await change("import", { text: item.link, group: "Free" })) {
              const added = model.servers.find(s => !before.has(s.id)) || model.servers.find(s => s.host === item.host && s.port === item.port);
              if (added) {
                await change("select", { id: added.id });
                await change("connect", {});
                go("home");
              }
            }
          } finally {
            connBtn.disabled = false;
          }
        });
        connBtn.append(i18n.tr("Connect"));
        row.append(main, ms, saveBtn, connBtn);
        frag.append(row);
      }
    }
    list.replaceChildren(frag);
  }

  window.renderFreePage = () => {
    refreshDeadCount();
    renderFreeList();
  };

  async function initFreeSources() {
    const box = $("free-sources");
    if (!box) return;
    try {
      const saved = localStorage.getItem("freeSources");
      if (saved) {
        box.value = saved;
      } else {
        const defaults = await invoke("free_sources");
        box.value = defaults.join("\n");
      }
    } catch {}
    box.onchange = () => {
      try { localStorage.setItem("freeSources", box.value); } catch {}
    };
  }

  const scanBtn = $("free-scan");
  if (scanBtn) {
    scanBtn.onclick = async () => {
      if (freeScanning) return;
      freeScanning = true;
      scanBtn.disabled = true;
      $("free-clear-dead").disabled = true;
      $("free-status").textContent = i18n.tr("Fetching and testing with minimal data…");
      renderFreeList();
      try {
        const rawSources = ($("free-sources")?.value || "")
          .split(/\r?\n/)
          .map(s => s.trim())
          .filter(s => s.startsWith("https://"));
        const report = await invoke("free_scan", { sources: rawSources.length ? rawSources : null });
        freeResults = report.working || [];
        $("free-status").textContent =
          `${i18n.tr("Working")}: ${freeResults.length} · ${i18n.tr("Tested")}: ${report.tested} · ${i18n.tr("Skipped dead")}: ${report.skippedDead} · ${i18n.tr("New dead")}: ${report.newlyDead}`;
        if (!freeResults.length) notice("No working free servers found in this batch. Try again to test the next batch.");
      } catch (e) {
        $("free-status").textContent = String(e);
        notice(String(e));
      } finally {
        freeScanning = false;
        scanBtn.disabled = false;
        refreshDeadCount();
        renderFreeList();
      }
    };
  }

  const clearBtn = $("free-clear-dead");
  if (clearBtn) {
    clearBtn.onclick = async () => {
      if (!await ask("Clear the local dead-host blocklist so previously failed servers can be tested again?", "Clear")) return;
      await invoke("free_clear_dead");
      refreshDeadCount();
      notice("Dead-host list cleared");
    };
  }

  // Auto-detect configs and subscription URLs with name/protocol extraction.
  const CONFIG_SCHEME = /^(vless|vmess|trojan|ss|ssr|hy2|hysteria2|tuic|wireguard|wg|socks|socks5):\/\//i;
  function decodeSafe(s) {
    try { return decodeURIComponent(s.replace(/\+/g, "%20")); } catch { return s; }
  }
  function detectItem(raw, forcedKind, idx) {
    const line = raw.trim();
    if (!line) return null;
    if (line.startsWith("{")) {
      let proto = "JSON", name = "Config #" + (idx + 1);
      try {
        const j = JSON.parse(line);
        if (j.protocol) proto = String(j.protocol).toUpperCase();
        if (j.tag) name = String(j.tag);
      } catch {}
      return { kind: forcedKind === "subscription" ? "subscription" : "config", protocol: proto, name, payload: line };
    }
    const cfgMatch = line.match(CONFIG_SCHEME);
    if (cfgMatch) {
      let proto = cfgMatch[1].toUpperCase();
      if (proto === "HY2") proto = "HYSTERIA2";
      if (proto === "WG") proto = "WIREGUARD";
      let name = "";
      if (proto === "VMESS") {
        try {
          const b64 = line.slice(8).trim().replace(/-/g, "+").replace(/_/g, "/");
          const pad = b64 + "=".repeat((4 - (b64.length % 4)) % 4);
          const bytes = Uint8Array.from(atob(pad), c => c.charCodeAt(0));
          const j = JSON.parse(new TextDecoder().decode(bytes));
          name = String(j.ps || j.add || "").trim();
        } catch {}
      } else {
        const hash = line.indexOf("#");
        if (hash >= 0) name = decodeSafe(line.slice(hash + 1)).trim();
        if (!name) {
          try {
            const u = new URL(line);
            name = u.hostname || "";
          } catch {}
        }
      }
      return {
        kind: forcedKind === "subscription" ? "subscription" : "config",
        protocol: proto,
        name: name || `${proto} #${idx + 1}`,
        payload: line,
      };
    }
    if (/^https?:\/\//i.test(line)) {
      let name = "";
      let kind = forcedKind === "auto" ? "subscription" : forcedKind;
      try {
        const u = new URL(line);
        if (forcedKind === "auto" && (u.username || u.password)) kind = "config";
        const hash = u.hash ? decodeSafe(u.hash.slice(1)).trim() : "";
        const seg = u.pathname.split("/").filter(Boolean).slice(-1)[0] || "";
        name = hash || (seg ? `${u.hostname} / ${seg.slice(0, 18)}` : u.hostname);
      } catch {
        name = `Subscription #${idx + 1}`;
      }
      return {
        kind,
        protocol: kind === "subscription" ? "SUB" : "HTTP",
        name: name || `Subscription #${idx + 1}`,
        payload: line,
      };
    }
    return {
      kind: forcedKind === "subscription" ? "subscription" : "config",
      protocol: "RAW",
      name: `Item #${idx + 1}`,
      payload: line,
    };
  }

  function parseSealItems(text, forcedKind) {
    const trimmed = (text || "").trim();
    if (!trimmed) return [];
    if (trimmed.startsWith("{") && trimmed.endsWith("}")) {
      try {
        JSON.parse(trimmed);
        return [detectItem(trimmed, forcedKind, 0)].filter(Boolean);
      } catch {}
    }
    const lines = trimmed.split(/\r?\n/).map(s => s.trim()).filter(s => s && !s.startsWith("#") && !s.startsWith("//"));
    return lines.map((line, i) => detectItem(line, forcedKind, i)).filter(Boolean);
  }

  // Protected kadooberry:// Link Creator & Creator Inspector (100% offline).
  window.openSealTool = () => {
    const area = panel("Protected link (kadooberry://)", "Encrypt configs or subscriptions offline so they cannot be viewed or shared.");
    const tabs = node("div", "segments seal-seg");
    const tCreate = button("", null, "Create", () => showTab("create"));
    tCreate.textContent = i18n.tr("Create");
    const tInspect = button("", null, "Decrypt / Inspect", () => showTab("inspect"));
    tInspect.textContent = i18n.tr("Decrypt / Inspect");
    tabs.append(tCreate, tInspect);
    const body = node("div", "stack seal-body");
    area.append(tabs, body);

    function showTab(which) {
      tCreate.setAttribute("aria-pressed", String(which === "create"));
      tInspect.setAttribute("aria-pressed", String(which === "inspect"));
      $("sheet-error").textContent = "";
      body.replaceChildren();
      if (which === "create") {
        let forcedKind = "auto";
        const kindBar = node("div", "segments seal-seg");
        const kindButtons = [
          ["auto", "Auto-detect"],
          ["config", "Config(s)"],
          ["subscription", "Subscription(s)"],
        ].map(([val, label]) => {
          const b = button("", null, label, () => {
            forcedKind = val;
            updateKinds();
            updatePreview();
          });
          b.textContent = i18n.tr(label);
          b.dataset.val = val;
          return b;
        });
        kindBar.append(...kindButtons);
        function updateKinds() {
          for (const b of kindButtons) b.setAttribute("aria-pressed", String(b.dataset.val === forcedKind));
        }
        updateKinds();

        const typeWrap = node("div", "seal-group");
        typeWrap.append(node("span", "seal-label", "Type"), kindBar);
        body.append(typeWrap);

        const providerIn = field(body, "Provider brand (optional)", "", "text");
        providerIn.maxLength = 48;
        const nameIn = field(body, "Group / Subscription name (optional)", "", "text");
        nameIn.maxLength = 64;

        const payloadIn = node("textarea", "wide");
        payloadIn.rows = 5;
        payloadIn.dir = "ltr";
        payloadIn.spellcheck = false;
        payloadIn.placeholder = "vless://...\ntrojan://...\nhttps://panel.example/sub/...";
        const pWrap = node("label", "entry", i18n.tr("Config(s) or Subscription URL(s) — one per line"));
        pWrap.append(payloadIn);
        body.append(pWrap);

        const detectedBar = node("p", "note seal-summary", "");
        body.append(detectedBar);

        const bundleRow = node("label", "tools switch");
        const bundleBox = node("input");
        bundleBox.type = "checkbox";
        bundleRow.append(bundleBox, node("span", "", "Bundle all configs into one link"));
        bundleRow.hidden = true;
        body.append(bundleRow);

        function updatePreview() {
          const items = parseSealItems(payloadIn.value, forcedKind);
          if (!items.length) {
            detectedBar.textContent = "";
            bundleRow.hidden = true;
            return;
          }
          const cfgCount = items.filter(x => x.kind === "config").length;
          const subCount = items.filter(x => x.kind === "subscription").length;
          const parts = [];
          if (cfgCount) parts.push(`${cfgCount} ${i18n.tr("config(s)")}`);
          if (subCount) parts.push(`${subCount} ${i18n.tr("subscription(s)")}`);
          detectedBar.textContent = `${i18n.tr("Detected")}: ${items.length} (${parts.join(" · ")})`;
          bundleRow.hidden = !(cfgCount > 1 && subCount === 0);
          if (bundleRow.hidden) bundleBox.checked = false;
        }
        payloadIn.oninput = updatePreview;

        const userPass = field(body, "User password (optional — leave empty for 1-click)", "", "password");
        const creatorPass = field(body, "Creator password (optional — lets you inspect later)", "", "password");

        const resultsBox = node("div", "stack seal-results");
        resultsBox.hidden = true;

        const gen = action("Generate kadooberry:// link(s)", async () => {
          $("sheet-error").textContent = "";
          const items = parseSealItems(payloadIn.value, forcedKind);
          if (!items.length) {
            $("sheet-error").textContent = i18n.tr("Paste at least one config or subscription URL.");
            return;
          }
          gen.disabled = true;
          resultsBox.replaceChildren();
          resultsBox.hidden = true;
          try {
            const sealed = [];
            if (bundleBox.checked && items.every(x => x.kind === "config")) {
              const link = await invoke("seal_create", {
                kind: "config",
                payload: items.map(x => x.payload).join("\n"),
                name: nameIn.value.trim(),
                provider: providerIn.value.trim(),
                userPassword: userPass.value || null,
                creatorPassword: creatorPass.value || null,
              });
              sealed.push({
                index: 1,
                name: nameIn.value.trim() || `${items.length} ${i18n.tr("config(s)")}`,
                protocol: "BUNDLE",
                kind: "config",
                link,
              });
            } else {
              for (let i = 0; i < items.length; i++) {
                const it = items[i];
                const effectiveName = nameIn.value.trim()
                  ? (items.length > 1 ? `${nameIn.value.trim()} · ${it.name}` : nameIn.value.trim())
                  : it.name;
                const link = await invoke("seal_create", {
                  kind: it.kind,
                  payload: it.payload,
                  name: effectiveName,
                  provider: providerIn.value.trim(),
                  userPassword: userPass.value || null,
                  creatorPassword: creatorPass.value || null,
                });
                sealed.push({ index: i + 1, name: it.name, protocol: it.protocol, kind: it.kind, link });
              }
            }

            if (sealed.length > 1) {
              const topTools = node("div", "tools");
              topTools.append(
                action("Copy all links", async () => {
                  await navigator.clipboard.writeText(sealed.map(s => s.link).join("\n"));
                  notice("Copied");
                }, "secondary"),
                action("Copy mapped list", async () => {
                  const mapped = sealed.map(s => `#${s.index} ${s.name} (${s.protocol})\n${s.link}`).join("\n\n");
                  await navigator.clipboard.writeText(mapped);
                  notice("Copied");
                }, "plain")
              );
              resultsBox.append(topTools);
            }

            for (const entry of sealed) {
              const card = node("div", "seal-card");
              const head = node("div", "seal-card-head");
              const num = node("span", "seal-num", "#" + entry.index);
              const title = verbatim(node("strong", "seal-name", entry.name));
              const badge = node("span", "pill", entry.protocol);
              const copyOne = action("Copy", async () => {
                await navigator.clipboard.writeText(entry.link);
                notice("Copied");
              }, "secondary");
              head.append(num, title, badge, copyOne);
              const code = node("textarea", "wide seal-out");
              code.rows = 2;
              code.dir = "ltr";
              code.readOnly = true;
              code.value = entry.link;
              code.onclick = () => code.select();
              card.append(head, code);
              resultsBox.append(card);
            }
            resultsBox.hidden = false;
            notice(sealed.length > 1 ? `${sealed.length} ${i18n.tr("protected links created")}` : "Protected link created");
          } catch (e) {
            $("sheet-error").textContent = String(e);
          } finally {
            gen.disabled = false;
          }
        }, "primary");
        body.append(gen, resultsBox);
      } else {
        const linkIn = node("textarea", "wide");
        linkIn.rows = 3;
        linkIn.dir = "ltr";
        linkIn.spellcheck = false;
        linkIn.placeholder = "kadooberry://v1/...";
        const lWrap = node("label", "entry", i18n.tr("Protected link"));
        lWrap.append(linkIn);
        body.append(lWrap);
        const passIn = field(body, "Creator password", "", "password");
        const out = node("textarea", "wide");
        out.rows = 5;
        out.dir = "ltr";
        out.readOnly = true;
        out.hidden = true;
        const meta = node("p", "note", "");
        const dec = action("Decrypt offline", async () => {
          $("sheet-error").textContent = "";
          dec.disabled = true;
          try {
            const res = await invoke("seal_inspect", { link: linkIn.value, creatorPassword: passIn.value });
            meta.textContent = `${res.kind} · ${res.provider || "—"} · ${res.name || "—"}`;
            out.value = res.payload;
            out.hidden = false;
          } catch (e) {
            $("sheet-error").textContent = String(e);
            out.hidden = true;
            meta.textContent = "";
          } finally {
            dec.disabled = false;
          }
        }, "primary");
        body.append(dec, meta, out);
      }
    }
    showTab("create");
  };

  const sealOpen = $("seal-open");
  if (sealOpen) sealOpen.onclick = () => { $("server-menu").open = false; openSealTool(); };
  const sealBtn = $("seal-btn");
  if (sealBtn) sealBtn.onclick = openSealTool;

  function setServerView(view) {
    const isFree = view === "free";
    if ($("servers-mine")) $("servers-mine").hidden = isFree;
    if ($("free")) $("free").hidden = !isFree;
    document.querySelectorAll("[data-server-view]").forEach(b => {
      b.setAttribute("aria-pressed", String(b.dataset.serverView === view));
    });
    if (isFree) window.renderFreePage();
    if (window.syncThumbs) syncThumbs();
  }
  document.querySelectorAll("[data-server-view]").forEach(b => {
    b.onclick = () => setServerView(b.dataset.serverView);
  });

  initFreeSources();
})();
