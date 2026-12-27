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

  // Protected kadooberry:// Link Creator & Creator Inspector (100% offline).
  window.openSealTool = () => {
    const area = panel("Protected link (kadooberry://)", "Encrypt configs or subscriptions offline so they cannot be viewed or shared.");
    const tabs = node("div", "segments tabs");
    const tCreate = button("", null, "Create", () => showTab("create"));
    tCreate.textContent = i18n.tr("Create");
    const tInspect = button("", null, "Inspect", () => showTab("inspect"));
    tInspect.textContent = i18n.tr("Decrypt / Inspect");
    tabs.append(tCreate, tInspect);
    const body = node("div", "stack");
    area.append(tabs, body);

    function showTab(which) {
      tCreate.setAttribute("aria-pressed", String(which === "create"));
      tInspect.setAttribute("aria-pressed", String(which === "inspect"));
      $("sheet-error").textContent = "";
      body.replaceChildren();
      if (which === "create") {
        const kindSel = node("select", "wide");
        kindSel.append(new Option(i18n.tr("Config link(s)"), "config"), new Option(i18n.tr("Subscription URL (HTTPS)"), "subscription"));
        const providerIn = field(body, "Provider brand (optional)");
        providerIn.maxLength = 48;
        const nameIn = field(body, "Group / Subscription name (optional)");
        nameIn.maxLength = 64;
        const payloadLabel = node("label", "entry", i18n.tr("Type"));
        payloadLabel.append(kindSel);
        body.prepend(payloadLabel);
        const payloadIn = node("textarea", "wide");
        payloadIn.rows = 4;
        payloadIn.dir = "ltr";
        payloadIn.spellcheck = false;
        payloadIn.placeholder = "vless://... or https://panel.example/sub/...";
        const pWrap = node("label", "entry", i18n.tr("Config or Subscription URL"));
        pWrap.append(payloadIn);
        body.append(pWrap);

        const userPass = field(body, "User password (optional — leave empty for 1-click)", "password");
        const creatorPass = field(body, "Creator password (optional — lets you inspect later)", "password");
        const out = node("textarea", "wide");
        out.rows = 3;
        out.dir = "ltr";
        out.readOnly = true;
        out.hidden = true;
        const copyOut = action("Copy kadooberry:// link", async () => {
          await navigator.clipboard.writeText(out.value);
          notice("Copied");
        }, "secondary");
        copyOut.hidden = true;

        const gen = action("Generate kadooberry:// link", async () => {
          $("sheet-error").textContent = "";
          gen.disabled = true;
          try {
            const link = await invoke("seal_create", {
              kind: kindSel.value,
              payload: payloadIn.value,
              name: nameIn.value,
              provider: providerIn.value,
              userPassword: userPass.value || null,
              creatorPassword: creatorPass.value || null,
            });
            out.value = link;
            out.hidden = false;
            copyOut.hidden = false;
            notice("Protected link created");
          } catch (e) {
            $("sheet-error").textContent = String(e);
          } finally {
            gen.disabled = false;
          }
        }, "primary");
        body.append(gen, out, copyOut);
      } else {
        const linkIn = node("textarea", "wide");
        linkIn.rows = 3;
        linkIn.dir = "ltr";
        linkIn.spellcheck = false;
        linkIn.placeholder = "kadooberry://v1/...";
        const lWrap = node("label", "entry", i18n.tr("Protected link"));
        lWrap.append(linkIn);
        body.append(lWrap);
        const passIn = field(body, "Creator password", "password");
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
