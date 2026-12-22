"use strict";
// Adds an (i) button next to every setting that has an entry in i18n/help.json.
// A setting is found by its English label, so new settings only need an entry there.
const settingHelp = (() => {
  const entries = new Map();
  const spots = ".switch, .tools > label, .entry, h3, summary strong, #sheet-title";
  let tip, owner, serial = 0;

  function show(btn) {
    const entry = entries.get(btn.dataset.help);
    if (!entry) return;
    owner = btn;
    tip.textContent = entry[i18n.lang] || entry.en;
    // A modal dialog hides everything outside it, so the tip joins the top layer.
    if (tip.showPopover) { if (!tip.matches(":popover-open")) tip.showPopover(); }
    else { (btn.closest("dialog") || document.body).append(tip); tip.hidden = false; }
    const at = btn.getBoundingClientRect(), box = tip.getBoundingClientRect();
    const left = Math.min(Math.max(12, at.left+at.width/2-box.width/2), innerWidth-box.width-12);
    const below = at.bottom+8+box.height < innerHeight-8;
    tip.style.left = left+"px";
    tip.style.top = (below ? at.bottom+8 : Math.max(8, at.top-box.height-8))+"px";
    btn.setAttribute("aria-describedby", "tip");
  }
  function hide() {
    if (!owner) return;
    owner.removeAttribute("aria-describedby");
    owner = null;
    if (tip.hidePopover) { if (tip.matches(":popover-open")) tip.hidePopover(); }
    else tip.hidden = true;
  }
  function helpButton(key) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "help";
    btn.dataset.help = key;
    btn.textContent = "i";
    btn.setAttribute("translate", "no");
    btn.setAttribute("aria-label", i18n.tr("Help: "+key));
    let pinned = false;
    btn.onpointerenter = e => { if (e.pointerType === "mouse") show(btn); };
    btn.onpointerleave = () => { if (!pinned) hide(); };
    btn.onfocus = () => { if (btn.matches(":focus-visible")) show(btn); };
    btn.onblur = () => { pinned = false; hide(); };
    btn.onclick = e => {
      // The button can sit inside a label or a summary. Reading help must not toggle those.
      e.preventDefault(); e.stopPropagation();
      pinned = !(pinned && owner === btn);
      if (pinned) show(btn); else hide();
    };
    return btn;
  }
  function dress(el) {
    if ("helped" in el.dataset) return;
    const node = [...el.childNodes].find(n => n.nodeType === 3 && n.data.trim()) ||
      el.querySelector(":scope > strong")?.firstChild;
    if (!node) return;
    const key = i18n.source(node), control = el.matches(".switch") && el.querySelector("input");
    if (control || entries.has(key)) el.dataset.helped = "";
    if (control) {
      // Name the switch by its text alone, without the help button beside it.
      const name = document.createElement("span");
      name.id = "setting-"+(++serial);
      node.before(name);
      name.append(node);
      if (!control.hasAttribute("aria-label")) control.setAttribute("aria-labelledby", name.id);
      if (entries.has(key)) name.after(helpButton(key));
    } else if (entries.has(key)) {
      if (el.matches("label:not(.entry)")) el.after(helpButton(key));
      else node.after(helpButton(key));
    }
  }
  function scan(root) {
    if (root.nodeType !== 1) return;
    if (root.matches(spots)) dress(root);
    root.querySelectorAll(spots).forEach(dress);
  }
  async function start() {
    tip = document.createElement("div");
    tip.id = "tip";
    tip.setAttribute("role", "tooltip");
    tip.setAttribute("translate", "no");
    if (tip.showPopover) tip.setAttribute("popover", "manual"); else tip.hidden = true;
    document.body.append(tip);
    const [list] = await Promise.all([fetch("i18n/help.json").then(r => r.json()), i18n.ready]);
    for (const entry of list) for (const label of entry.for) entries.set(label, entry);
    scan(document.body);
    new MutationObserver(changes => changes.forEach(c => c.addedNodes.forEach(scan)))
      .observe(document.body, {subtree:true, childList:true});
    addEventListener("languagechanged", () => {
      hide();
      document.querySelectorAll(".help").forEach(b => b.setAttribute("aria-label", i18n.tr("Help: "+b.dataset.help)));
    });
    document.querySelector("main").addEventListener("scroll", hide, {passive:true});
    addEventListener("resize", hide);
    addEventListener("keydown", e => {
      if (e.key === "Escape" && owner) { e.preventDefault(); e.stopPropagation(); hide(); }
    }, true);
  }
  start().catch(() => {});
  return {hide};
})();
