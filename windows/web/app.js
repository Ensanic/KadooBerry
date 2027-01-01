"use strict";

const privacyEnabled=()=>document.documentElement.classList.contains("private");
document.documentElement.classList.toggle("private",localStorage.getItem("privacy")==="1");
const $ = id => document.getElementById(id);
const invoke = window.__TAURI__.core.invoke;
const call = (kind, data = {}) => invoke("dispatch", {request: {kind, ...data}});
// Each icon is a list of strokes; "cls@d" tags a stroke so CSS can animate that part on hover.
const paths = {
  eye:["M2 12s3.6-6 10-6 10 6 10 6-3.6 6-10 6-10-6-10-6Z","M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z"],
  eyeOff:["M3 3l18 18","M10.5 6.12C11 6.04 11.5 6 12 6c6.4 0 10 6 10 6a16 16 0 0 1-3.37 3.71M6.35 7.89A16 16 0 0 0 2 12s3.6 6 10 6c1.39 0 2.65-.29 3.77-.74"],
  more:["M5 12h.01M12 12h.01M19 12h.01"],
  tune:["M4 7h9M17 7h3M4 17h3M11 17h9","M15 9a2 2 0 1 0 0-4 2 2 0 0 0 0 4Z","M9 19a2 2 0 1 0 0-4 2 2 0 0 0 0 4Z"],
  profiles:["M3 7l9-4 9 4-9 4Z","M3 12l9 4 9-4M3 17l9 4 9-4"],
  mini:["M3 4h18v16H3z","M11 11h7v6h-7z"],
  home: ["M3.5 10.8 12 3.8l8.5 7", "M5.5 9.2V19a1 1 0 0 0 1 1h11a1 1 0 0 0 1-1V9.2", "door@M10 20v-5a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v5"],
  servers: ["M5 3.8h14a2 2 0 0 1 2 2v2.4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5.8a2 2 0 0 1 2-2Z",
    "M5 13.8h14a2 2 0 0 1 2 2v2.4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-2.4a2 2 0 0 1 2-2Z",
    "led@M7 7h.01", "led@M7 17h.01", "M11 7h6", "M11 17h6"],
  route: ["M5 21a2 2 0 1 0 0-4 2 2 0 0 0 0 4Z", "M5 17V9.5A4.5 4.5 0 0 1 9.5 5H19", "a1@M16 2l3 3-3 3",
    "M5 12.5A4.5 4.5 0 0 0 9.5 17H19", "a2@M16 14l3 3-3 3"],
  settings: ["M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z",
    "M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1Z"],
  apps: ["M5.5 4h3A1.5 1.5 0 0 1 10 5.5v3A1.5 1.5 0 0 1 8.5 10h-3A1.5 1.5 0 0 1 4 8.5v-3A1.5 1.5 0 0 1 5.5 4Z",
    "t2@M15.5 4h3A1.5 1.5 0 0 1 20 5.5v3a1.5 1.5 0 0 1-1.5 1.5h-3A1.5 1.5 0 0 1 14 8.5v-3A1.5 1.5 0 0 1 15.5 4Z",
    "M5.5 14h3a1.5 1.5 0 0 1 1.5 1.5v3A1.5 1.5 0 0 1 8.5 20h-3A1.5 1.5 0 0 1 4 18.5v-3A1.5 1.5 0 0 1 5.5 14Z",
    "M15.5 14h3a1.5 1.5 0 0 1 1.5 1.5v3a1.5 1.5 0 0 1-1.5 1.5h-3a1.5 1.5 0 0 1-1.5-1.5v-3a1.5 1.5 0 0 1 1.5-1.5Z"],
  log: ["M4.5 4h15A2.5 2.5 0 0 1 22 6.5v11a2.5 2.5 0 0 1-2.5 2.5h-15A2.5 2.5 0 0 1 2 17.5v-11A2.5 2.5 0 0 1 4.5 4Z",
    "M6.5 9.5 9.5 12l-3 2.5", "cursor@M12.5 15h5"],
  star: ["M12 3.2l2.6 5.4 5.9.8-4.3 4.1 1 5.9L12 16.6l-5.2 2.8 1-5.9-4.3-4.1 5.9-.8Z"],
  plus: ["M12 5v14", "M5 12h14"], close: ["M6.5 6.5l11 11", "M17.5 6.5l-11 11"],
  shield: ["M12 3 19.5 6v5.6c0 4.5-3.2 8.1-7.5 9.4-4.3-1.3-7.5-4.9-7.5-9.4V6Z", "tick@M8.8 12.2l2.2 2.2 4.4-4.6"],
  router: ["M9 7.5V3", "M15 7.5V3", "M6 7.5h12v3.5a6 6 0 0 1-12 0Z", "M12 17v4"],
  power: ["bar@M12 3v8", "M7.1 6.3a8 8 0 1 0 9.8 0"],
  pause: ["M9 5.5v13", "M15 5.5v13"], play: ["M7.5 5.2v13.6a1 1 0 0 0 1.53.85l10.6-6.8a1 1 0 0 0 0-1.7L9.03 4.35A1 1 0 0 0 7.5 5.2Z"],
  clock: ["M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z", "hand@M12 7v5l3.2 2"],
  signal: ["M5 19v-2", "M10 19v-5", "M15 19v-8", "M20 19V5"],
  refresh: ["M20 11a8 8 0 0 0-14.7-4.2", "M4.5 3v4h4", "M4 13a8 8 0 0 0 14.7 4.2", "M19.5 21v-4h-4"],
  globe: ["M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z", "M3 12h18", "meridian@M12 3c-2.5 2.6-3.8 5.6-3.8 9s1.3 6.4 3.8 9c2.5-2.6 3.8-5.6 3.8-9S14.5 5.6 12 3Z"],
  arrow: ["M9 6l6 6-6 6"], check: ["M5 12.5l4.5 4.5L19 7.5"],
  trash: ["lid@M4 6.5h16", "lid@M9.5 6.5V4.5a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1v2", "M6 6.5l.9 12.6a1.5 1.5 0 0 0 1.5 1.4h7.2a1.5 1.5 0 0 0 1.5-1.4L18 6.5", "M10 10.5v6", "M14 10.5v6"],
  bolt: ["M13 2.5 4.5 13.5H11l-1 8 8.5-11H12Z"],
  search: ["M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14Z", "M20 20l-4-4"],
  copy: ["front@M10 9h9a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1Z", "M5.5 15H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h9a1 1 0 0 1 1 1v.5"],
  paste: ["M15.5 5H17a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h1.5", "clip@M9.5 3h5a1 1 0 0 1 1 1v1.5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Z"],
  file: ["M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8Z", "fold@M14 3v5h5"],
  import: ["arrow@M12 3.5v11", "arrow@M7.5 10l4.5 4.5 4.5-4.5", "M4 17v1.5A2.5 2.5 0 0 0 6.5 21h11a2.5 2.5 0 0 0 2.5-2.5V17"],
  sun: ["M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8Z", "M12 2.5v2", "M12 19.5v2", "M4.9 4.9l1.4 1.4", "M17.7 17.7l1.4 1.4", "M2.5 12h2", "M19.5 12h2", "M4.9 19.1l1.4-1.4", "M17.7 6.3l1.4-1.4"],
  moon: ["M20 14.5A8 8 0 0 1 9.5 4 8 8 0 1 0 20 14.5Z"],
  monitor: ["M5 4h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Z", "M8.5 20h7", "M12 16v4"],
  language: ["M4 5.5h9", "M8.5 3.5v2", "M11 5.5c-.8 3.6-3.2 6.4-6.5 8", "M6 9c1.2 2 3 3.6 5 4.5", "M12.5 20.5l4-9.5 4 9.5", "M13.9 17.3h5.2"],
  palette: ["M12 21a9 9 0 1 1 9-9c0 2.5-2 3.5-4 3.5h-1.8a1.7 1.7 0 0 0-1.2 2.9c.6.6.4 2.6-2 2.6Z", "M7.5 11.5h.01", "M10 7.5h.01", "M14.5 7.5h.01"]
};

function node(tag, cls, text) {
  const el = document.createElement(tag);
  if (cls) el.className = cls;
  if (text !== undefined) el.textContent = text;
  return el;
}
function icon(name) {
  const wrapper = node("i", "ic ic-"+name);
  wrapper.setAttribute("aria-hidden", "true");
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  for (const [k,v] of Object.entries({viewBox:"0 0 24 24", fill:"none", stroke:"currentColor",
      "stroke-width":"1.85","stroke-linecap":"round","stroke-linejoin":"round"})) svg.setAttribute(k,v);
  for (const stroke of paths[name]) {
    const [cls, d] = stroke.includes("@") ? stroke.split("@") : ["", stroke];
    const path = document.createElementNS(ns, "path");
    path.setAttribute("d", d);
    path.setAttribute("pathLength", "1");
    if (cls) path.setAttribute("class", cls);
    svg.append(path);
  }
  wrapper.append(svg);
  return wrapper;
}
document.querySelectorAll("[data-icon]").forEach(el => el.replaceWith(icon(el.dataset.icon)));
document.querySelectorAll("form,input,textarea").forEach(el => {
  el.setAttribute("autocomplete", "off");
  el.setAttribute("autocorrect", "off");
  el.setAttribute("autocapitalize", "off");
  if (el.tagName !== "FORM") el.spellcheck = false;
});

/** Mark text that comes from the user, so it is never translated. */
function verbatim(el) { el.setAttribute("translate","no"); return el; }
/** Asks before a step. Resolves to true only when the user picks the named action. */
function ask(text, yes = "Continue") {
  const box = $("ask"), danger = /^(Delete|Clear|Discard)/.test(yes);
  $("ask-text").textContent = text;
  $("ask-yes").textContent = yes;
  $("ask-yes").className = danger ? "primary danger" : "primary";
  return new Promise(resolve => {
    let agreed = false;
    $("ask-yes").onclick = () => { agreed = true; box.close(); };
    $("ask-no").onclick = () => box.close();
    box.onclose = () => resolve(agreed);
    box.showModal();
    $(danger ? "ask-no" : "ask-yes").focus();
  });
}

function button(cls, name, label, action) {
  const btn = node("button", cls);
  btn.type = "button";
  btn.title = label;
  btn.setAttribute("aria-label", label);
  if (name) btn.append(icon(name));
  btn.onclick = action;
  return btn;
}
function info(name, detail) {
  const col = node("span", "grow");
  col.append(node("b","",name),node("small","",detail));
  return col;
}
let model, draft, catalog = [], runningApps = [], page = "home", locked = false, toastTimer;
const delays = new Map(), pending = new Set();
const titles = {home:"Home",servers:"Servers",split:"Split tunneling",resolver:"DNS",tests:"Tests",settings:"Settings",log:"Activity"};
const osDark = matchMedia("(prefers-color-scheme: dark)");
const isLive = () => model.status.phase === "Connected";
const current = () => model.servers.find(s => s.id === model.selected);
const detail = server => server.locked
  ? server.protocol.toUpperCase()+" · 🔒 "+(server.provider||"Protected")
  : server.protocol.toUpperCase()+" · "+server.host+":"+server.port;
function normalizeRules(rules) {
  const r = structuredClone(rules);
  if (r.ipEnabled === undefined) r.ipEnabled = true;
  if (r.domainsEnabled === undefined) r.domainsEnabled = true;
  if (r.appsEnabled === undefined) r.appsEnabled = true;
  if (!Array.isArray(r.bypassApps)) r.bypassApps = !r.onlyListed && Array.isArray(r.apps) ? [...r.apps] : [];
  if (!Array.isArray(r.onlyApps)) r.onlyApps = r.onlyListed && Array.isArray(r.apps) ? [...r.apps] : [];
  delete r.apps;
  return r;
}
const dirty = () => JSON.stringify(draft) !== JSON.stringify(normalizeRules(model.preferences.rules));

function notice(text, undo) {
  $("notice").textContent = text;
  $("notice").hidden = false;
  if(typeof undo==="function") $("notice").append(action("Undo",()=>{ $("notice").hidden=true; undo(); },"plain"));
  replay($("notice"), "show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(()=> { $("notice").hidden=true; },4500);
}

async function change(kind, args = {}) {
  if (locked) return false;
  locked = true;
  const phase = {select:"Switching server", connect:"Connecting",resume:"Connecting",
    disconnect:"Disconnecting",pause:"Pausing",configure:"Applying changes",connectDns:"Checking DNS"};
  if (phase[kind] && (kind!=="select" || isLive())) {
    $("side-status").textContent = phase[kind]+"…";
    setPhase(phase[kind]+"…");
    document.body.dataset.transition=phase[kind];
    window.routeMap?.refresh();
    document.body.dataset.busy = "";
  }
  $("power").disabled = $("alternate").disabled = true;
  $("save-rules").disabled = true;
  try {
    model = await call(kind, args);
    if (kind === "import") notice(model.added ? "Imported "+model.added+" server(s)" : "Already imported");
    return true;
  } catch (e) {
    if ($("import-dialog").open) $("import-error").textContent = String(e);
    else if ($("sheet").open) $("sheet-error").textContent=String(e);
    else notice(String(e));
    model = await call("load");
    return false;
  } finally {
    locked = false;
    delete document.body.dataset.busy;
    delete document.body.dataset.transition;
    render();
  }
}

function label(el,name,text,action) {
  el.replaceChildren(icon(name),document.createTextNode(text));
  el.disabled = locked;
  el.onclick = action;
}
function renderStatus() {
  const {phase,elapsed} = model.status;
  const live = isLive(), paused = phase === "Paused", server = current();
  const {blocked} = model.status, reconnecting = phase === "Reconnecting";
  document.body.dataset.phase = phase;
  $("side-status").textContent = phase;
  setPhase(phase);
  $("subtitle").textContent = paused ? "Traffic can now go directly." :
    reconnecting ? (blocked ? "Kill Switch is holding traffic back." : "Trying to restore the VPN.") :
    blocked ? "Kill Switch is blocking the internet." :
    phase === "Connection failed" ? "Open the activity log for details." :
    live ? cleanLabel(server?.name||"") : server ? "Ready to connect" : "Add your first server to get started.";
  $("subtitle").setAttribute("translate", live ? "no" : "yes");
  if(live && server){
    const flag=serverFlag(server.name);
    if(flag)$("subtitle").prepend(flag);
  }
  $("elapsed").textContent = clockText(elapsed);
  showLatency($("latency"), delays.get(model.selected) || "— ms");
  $("test-one").disabled = !server || model.preferences.ultraLowUsage || pending.has(model.selected);
  $("alternate").hidden = !paused && !live && !(blocked && !reconnecting);
  if (live) {
    label($("power"),"power","Disconnect",()=>change("disconnect"));
    label($("alternate"),"pause","Pause",pauseOptions);
  } else if (paused) {
    label($("power"),"play","Resume",()=>change("resume"));
    label($("alternate"),"power","Disconnect",()=>change("disconnect"));
  } else if (reconnecting) {
    label($("power"),"power","Disconnect",()=>change("disconnect"));
  } else if (server) {
    label($("power"),"power","Connect",()=>change("connect"));
    if (blocked) label($("alternate"),"close","Disconnect",()=>change("disconnect"));
  } else label($("power"),"plus","Import server",openImport);
  document.querySelectorAll("[data-mode]").forEach(b=>b.disabled=locked||live||paused||reconnecting||blocked);
}

function theme() {
  const t = model?.preferences.theme || "system";
  document.documentElement.dataset.theme = t === "system" ? (osDark.matches?"dark":"light") : t;
  window.applyStyle?.();
}
osDark.onchange = theme;
function pressed(selector,key,value) {
  document.querySelectorAll(selector).forEach(b=>b.setAttribute("aria-pressed",String(b.dataset[key] === value)));
  syncThumbs();
}
function render() {
  theme();
  $("chain-status").hidden=!model.chain?.length || privacyEnabled();
  if(model.chain?.length)$("chain-status").textContent=i18n.tr("Chain Tunnel")+" · "+model.chain.length;
  if(isLive()&&!$("guide").hidden){
    $("guide").hidden=true;
    localStorage.setItem("guideSeen","1");
  }
  renderStatus();
  const server = current(), prefs = model.preferences;
  document.body.classList.toggle("quiet",prefs.ultraLowUsage);
  $("customize").hidden=page!=="home";
  const proxyOn=!prefs.tun || prefs.tunProxy;
  const lan=proxyOn && (prefs.tun ? prefs.tunLan : prefs.localLan);
  const proxySummary=proxyOn ? (lan ? "LAN sharing on" : "This device only")+" · SOCKS5 "+prefs.port+" · HTTP "+(prefs.port+1) : "TUN · Proxy off";
  if (page === "home") {
    $("power").hidden=privacyEnabled() && !server && !isLive();
    $("server-name").textContent = server?.name || "No server selected";
    $("server-name").setAttribute("translate", server ? "no" : "yes");
    $("server-info").textContent = server ? detail(server) : "Choose a configuration";
    $("current").onclick = server ? ()=>go("servers") : openImport;
    pressed("[data-mode]","mode",prefs.tun?"tun":prefs.systemProxy?"system":"proxy");
    $("mode-help").textContent=prefs.tun ? "Device traffic via TUN · Administrator access required"+(proxyOn ? " · "+proxySummary : "") : proxySummary;
    $("lan").hidden=!lan;
    $("firewall-warning").hidden=model.status.rulesPresent!==false;
    $("latency-label").textContent=prefs.urlTest?"URL latency":"TCP latency";
    renderDashboard();
    if(!privacyEnabled())renderAddress();
    window.routeMap?.refresh();
  } else {
    renderDashboard();
  }
  if (page === "settings") {
    $("localLan").disabled=false;
    $("systemProxy").disabled=!!prefs.tun;
    pressed("[data-theme-choice]","themeChoice",prefs.theme);
    $("proxy-summary").textContent=proxySummary;
    $("session-summary").textContent=(prefs.autoConnect?"Connect on launch":"Manual start")+" · "+(prefs.timer?"Stop after "+prefs.timer+" min":"No timer");
    $("protection-summary").textContent="Kill Switch "+(prefs.killSwitch?"on":"off")+" · Auto Reconnect "+(prefs.autoReconnect?"on":"off")+(model.status.rulesPresent===true?" · "+i18n.tr("Firewall rules verified"):"");
    $("data-summary").textContent=prefs.ultraLowUsage ? "Ultra Low Usage · Tracking paused" :
      (prefs.autoFailover?"Failover on":"Failover off")+" · "+(prefs.subAutoRefreshHours?"Refresh every "+prefs.subAutoRefreshHours+" h":"Manual refresh");
    $("dns-summary").textContent="DNS "+(prefs.vpnDoq?"AdGuard · DoQ":prefs.vpnDoh?prefs.dns+" · DoH":prefs.dns)+" · "+(prefs.urlTest?"HTTPS through the server":"TCP handshake");
    $("tun-lan-row").hidden=!prefs.tunProxy;
    for(const id of ["tunProxy","tunLan","localLan"]) $(id).checked=!!prefs[id];
    $("save-proxy-port").textContent=isLive() && proxyOn ? "Save port and reconnect" : "Save port";
    renderPresence();
    $("port").value = prefs.port;
    updateHttpPort();
    $("dns").value = prefs.dns;
    $("method").value=prefs.urlTest?"url":"tcp";
    $("url").value=prefs.pingUrl;
    for(const key of ["ipv6","vpnDoh","vpnDoq","blockQuic","udpPriority","autoConnect","login","tray","trayServers","hotkeys","killSwitch","autoReconnect"]) $(key).checked=prefs[key];
    $("timer").value=prefs.timer;
    $("logLevel").value=prefs.logLevel;
    $("save-port").textContent = isLive() ? "Save and reconnect" : "Save";
  }
  if (page === "servers") listServers();
  if (page === "servers" && $("free") && !$("free").hidden && window.renderFreePage) window.renderFreePage();
  if (page === "log") activityView();
  if (page === "split") renderSplit();
  if (page === "resolver") renderDns();
}

async function go(next) {
  if (!model || locked || (privacyEnabled() && next!=="home")) return;
  if (page === "split" && next !== page && dirty() && !await ask("Discard unsaved routing changes?","Discard")) return;
  if (next==="settings" && page!==next && localStorage.getItem("settings-pin")) {
    if (!await unlockPreferences() || locked || privacyEnabled() || document.hidden) return;
  }
  if (next === "split" && page !== next) draft = normalizeRules(model.preferences.rules);
  page = next;
  $("page-title").textContent = titles[page];
  document.querySelectorAll("[data-go]").forEach(b=>{
    if (b.dataset.go === page) b.setAttribute("aria-current","page");
    else b.removeAttribute("aria-current");
  });
  for (const key of Object.keys(titles)) $(key).hidden = page!==key;
  document.querySelector("main").scrollTop = 0;
  render();
  const entered = $(page);
  entered.classList.remove("enter");
  requestAnimationFrame(()=>{
    entered.classList.add("enter");
    clearTimeout(entered.leave);
    entered.leave = setTimeout(()=>entered.classList.remove("enter"), 260);
    moveIndicator();
    syncThumbs();
  });
}
document.querySelectorAll("[data-go]").forEach(b=>b.onclick=()=>go(b.dataset.go));

function importMode(mode) {
  const manual = mode === "proxy";
  for (const [id, on] of [["import-text",!manual],["import-proxy",manual]]) {
    $(id).hidden = $(id).disabled = !on;
  }
  $("open-file").hidden = manual;
  $("import-error").textContent = "";
  pressed("[data-import-mode]","importMode",mode);
  $(manual ? "proxy-host" : "source").focus();
}
document.querySelectorAll("[data-import-mode]").forEach(b=>b.onclick=()=>importMode(b.dataset.importMode));
function proxyHint() {
  const type = $("proxy-type").value;
  $("proxy-port").placeholder = {socks5:"1080",http:"8080",https:"443"}[type];
  $("proxy-hint").textContent = type === "socks5" ?
    "SOCKS5 does not encrypt traffic to the proxy. Games and calls need a proxy that supports UDP." :
    (type === "http" ? "HTTP does not encrypt traffic to the proxy. " : "")+"HTTP proxies carry TCP only, so games and calls that need UDP will not work.";
}
$("proxy-type").onchange = proxyHint;
proxyHint();
function proxyLink() {
  const enc = encodeURIComponent, value = id=>$(id).value;
  const host = value("proxy-host").trim().replace(/^\[|\]$/g,"");
  const auth = value("proxy-user") || value("proxy-pass") ? enc(value("proxy-user"))+":"+enc(value("proxy-pass"))+"@" : "";
  return value("proxy-type")+"://"+auth+(host.includes(":")?"["+host+"]":host)+":"+Number(value("proxy-port"))+"#"+enc(value("proxy-name").trim());
}

function openImport() {
  $("seal-pass").hidden = true;
  $("seal-pass").value = "";
  if (!$("import-dialog").open) $("import-dialog").showModal();
  importMode("text");
}
// A kadooberry://add?url=... link opens this dialog with the link ready;
// importing still waits for the user to confirm.
async function openPendingImport() {
  const text = await invoke("take_pending_import").catch(() => null);
  if (!text) return;
  openImport();
  $("source").value = text;
  $("source").dispatchEvent(new Event("input"));
  $("group").focus();
}
window.__TAURI__.event?.listen("deep-link-import", openPendingImport).catch(()=>{});
document.querySelectorAll("[data-import]").forEach(b=>b.onclick=openImport);
$("open-file").onclick = ()=>$("file").click();
$("file").onchange = async e=>{
  const file = e.target.files[0];
  if (!file) return;
  try {
    if (file.size>4000000) throw Error("File must be smaller than 4 MB.");
    $("source").value = await file.text();
    $("source").dispatchEvent(new Event("input"));
  } catch(e) { $("import-error").textContent=String(e); }
};
$("cancel-import").onclick=()=>$("import-dialog").close();
$("import-dialog").onclose=()=>{ $("import-form").reset(); $("seal-pass").hidden=true; proxyHint(); };
$("source").oninput=async()=>{
  const v=$("source").value.trim();
  if(v.startsWith("kadooberry://v1/")){
    try{
      const prev=await invoke("seal_peek",{link:v});
      $("seal-pass").hidden=prev.mode!=="pass";
      if(prev.provider && !$("group").value) $("group").placeholder=prev.provider;
    }catch{}
  }else{
    $("seal-pass").hidden=true;
  }
};
$("import-form").onsubmit=async e=>{
  e.preventDefault();
  const text=$("import-proxy").disabled ? $("source").value : proxyLink();
  const password=$("seal-pass").hidden ? null : ($("seal-pass").value || null);
  if (await change("import",{text,group:$("group").value,password})) $("import-dialog").close();
};

let favorites=false, batch=false, sortByPing=false;
try { sortByPing=localStorage.getItem("sortByPing")==="1"; } catch {}
// Kept fixed while a batch test runs, so rows do not jump under the pointer.
let pingRank=new Map();
function rankByPing() {
  if (batch) return;
  // Measured servers first, then untested ones, then those that did not answer.
  const cost=s=>{
    const text=delays.get(s.id);
    return text==="Timeout"?Infinity:Number.isFinite(parseInt(text,10))?parseInt(text,10):Number.MAX_SAFE_INTEGER;
  };
  pingRank=new Map(model.servers.map(s=>[s.id,cost(s)]));
}
function byPing(a,b) {
  const x=pingRank.get(a.id)??Number.MAX_SAFE_INTEGER, y=pingRank.get(b.id)??Number.MAX_SAFE_INTEGER;
  return x===y?0:x<y?-1:1;
}
function serverTags(s){
  const legacy=Array.from(String(s.notes||"").matchAll(/(?:^|\s)#([\p{L}\p{N}_\u200c-]{1,32})(?=\s|$)/gu),m=>m[1].toLowerCase());
  return [...new Set([...legacy,...(s.tags||"").split(" ").filter(Boolean)])];
}
function matches() {
  const q = $("server-search").value.toLowerCase().trim();
  const group=$("group-filter").value;
  const country=$("country-filter").value, protocol=$("protocol-filter").value;
  const words=q.split(/\s+/).filter(Boolean);
  const found=model.servers.filter(s=>{
    if((group && group!==s.group)||(favorites && !s.favorite)||(protocol && s.protocol!==protocol))return false;
    if($("tag-filter").value&&!serverTags(s).includes($("tag-filter").value))return false;
    const code=serverCountry(s.name);
    if(country && code!==country)return false;
    if(!words.length)return true;
    const tagText=(s.tags||"").split(" ").filter(Boolean).map(t=>"#"+t).join(" ");
    const text=[s.name,detail(s),s.group,s.notes,s.tags,tagText,code,catalog.find(c=>c.code===code)?.name].join(" ").toLowerCase();
    return words.every(word=>text.includes(word));
  });
  return sortByPing?found.sort(byPing):found;
}
function updateFilter(id,values,title,label){
  const field=$(id), prior=field.value;
  const keys=[...new Set(values.filter(Boolean))].sort((a,b)=>label(a).localeCompare(label(b)));
  field.replaceChildren(new Option(i18n.tr(title),""),...keys.map(k=>new Option(label(k),k)));
  if(keys.includes(prior))field.value=prior;
  // A single choice filters nothing.
  field.hidden=keys.length<2 && !field.value;
}
function listServers() {
  updateFilter("tag-filter",model.servers.flatMap(serverTags),"All tags",tag=>"#"+tag);
  updateFilter("country-filter",model.servers.map(s=>serverCountry(s.name)),"All countries",c=>catalog.find(item=>item.code===c)?.name||c);
  updateFilter("protocol-filter",model.servers.map(s=>s.protocol),"All protocols",p=>p);
  const filter=$("group-filter"), prior=filter.value;
  const groups=new Set([...model.subscriptions,...model.servers.map(s=>s.group).filter(Boolean)]);
  filter.replaceChildren(new Option("All groups",""),...Array.from(groups,name=>new Option(name,name)));
  if(groups.has(prior)) filter.value=prior;
  filter.hidden=!groups.size;
  $("feed-history").hidden=$("refresh-feed").hidden=$("remove-feed").hidden=!model.subscriptions.includes(filter.value);
  $("favorites").setAttribute("aria-pressed",String(favorites));
  $("sort-ping").setAttribute("aria-pressed",String(sortByPing));
  renderFeeds(filter.value);
  rankByPing();
  const visible = matches();
  $("server-count").textContent = visible.length+" server"+(visible.length===1?"":"s");
  const fragment = document.createDocumentFragment();
  if (!visible.length) {
    const empty = node("div","empty");
    const medal = node("span","medal");
    medal.append(icon(model.servers.length ? "search" : "servers"));
    empty.append(medal, node("span","",model.servers.length ? "No matching servers" : "No servers yet"));
    if (!model.servers.length) {
      const add = button("primary","plus","Import servers",openImport);
      add.append("Import servers");
      empty.append(add);
    }
    fragment.append(empty);
  }
  for (const server of visible) {
    const {id,name} = server, active = id===model.selected;
    const row = node("div","row"+(active?" selected":""));
    const select = button("select-server",null,"Select "+name,()=>change("select",{id}));
    select.setAttribute("aria-pressed",String(active));
    const badge = node("span","badge");
    const flag=serverFlag(name);
    if(flag) badge.append(flag);
    else if (active) badge.append(icon("check"));
    else badge.textContent = protocolMark(server.protocol);
    select.append(badge,verbatim(info(cleanLabel(name),detail(server)+(server.tags?" · "+server.tags.split(" ").filter(Boolean).map(t=>"#"+t).join(" "):"")+(server.notes?" · "+server.notes:""))));
    const ms = node("span","pill");
    ms.id = "ping-"+id;
    showLatency(ms, pending.has(id)?"Testing…":delays.get(id)||"");
    const star=button("bare"+(server.favorite?" starred":""),"star",
      (server.favorite?"Unfavorite ":"Favorite ")+name,()=>change("favorite",{id}));
    star.setAttribute("aria-pressed",String(Boolean(server.favorite)));
    row.append(select,ms,star);
    row.oncontextmenu=e=>{ e.preventDefault();serverActions(server); };
    if (!model.preferences.ultraLowUsage) row.append(button("bare","signal","Test "+name,async()=>{
      await ping(id);
      if(sortByPing && !batch && page==="servers") listServers();
    }));
    row.append(button("bare","more","Manage "+name,()=>serverActions(server)));
    fragment.append(row);
  }
  $("server-list").replaceChildren(fragment);
  $("first-reply").hidden=!visible.length||model.preferences.ultraLowUsage||!["Disconnected","Connection failed"].includes(model.status.phase);
  $("stream-country").hidden=!$("country-filter").value||model.preferences.ultraLowUsage||!["Disconnected","Connection failed"].includes(model.status.phase);
  $("stream-country").disabled=batch||!visible.length;
  $("first-reply").disabled=$("fastest").disabled=$("test-all").disabled=batch||!visible.length||model.preferences.ultraLowUsage;
}
$("server-search").oninput=listServers;
$("tag-filter").onchange=$("country-filter").onchange=$("protocol-filter").onchange=$("group-filter").onchange=listServers;
$("favorites").onclick=()=>{ favorites=!favorites;listServers(); };
$("sort-ping").onclick=()=>{
  sortByPing=!sortByPing;
  try { localStorage.setItem("sortByPing",sortByPing?"1":"0"); } catch {}
  listServers();
};
$("refresh-feed").onclick=async()=>{
  if(await change("refresh",{group:$("group-filter").value}))notice("Subscription updated");
};
$("feed-history").onclick=()=>showFeedHistory($("group-filter").value);
function showFeedHistory(group){
  const area=panel("Subscription history","The last five changes are saved on this device.");
  const entries=model.subscriptionHistory?.[group]||[];
  if(!entries.length) area.append(node("p","note","No subscription changes recorded yet."));
  for(const entry of entries){
    const card=node("div","feed-revision");
    const kind=entry.restored?"Restored":"Refreshed";
    const date=new Intl.DateTimeFormat(i18n.lang,{dateStyle:"medium",timeStyle:"short"}).format(entry.at);
    const badges=node("div","tools");
    for(const [text,count,style] of [["Added",entry.added,"direct"],["Removed",entry.removed,"block"],["Changed",entry.changed,"vpn"]]){
      const chip=node("span","pill "+style,text+" "+count);
      badges.append(chip);
    }
    const restore=action("Restore previous servers",async()=>{
      if(!await ask("Replace this subscription with the servers it had before this change?","Restore"))return;
      if(await change("restoreSubscription",{group,id:entry.id})){
        notice("Subscription restored");
        showFeedHistory(group);
      }
    });
    card.append(info(kind,date),badges,restore);
    area.append(card);
  }
}
$("remove-feed").onclick=async()=>{
  const group=$("group-filter").value;
  if(await ask("Delete "+group+" and all its servers?","Delete"))change("unsubscribe",{group});
};
const failures=new Map();
const cleanup=$("cleanup");
cleanup.setAttribute("aria-pressed",String(localStorage.getItem("autoClean")==="1"));
cleanup.onclick=async()=>{
  const enable=localStorage.getItem("autoClean")!=="1";
  if(enable&&!await ask("Permanently remove manual servers after three failed batches in this session. Each batch needs a successful reply. Favorites, grouped and selected servers are kept.","Enable cleanup"))return;
  failures.clear();
  cleanup.setAttribute("aria-pressed",String(enable));
  localStorage.setItem("autoClean",enable?"1":"0");
};
async function ping(id) {
  if (!id || pending.has(id)) return;
  pending.add(id);
  const update = text=>{
    const cell = $("ping-"+id);
    if(cell) showLatency(cell,text);
    if(id===model.selected) showLatency($("latency"),text);
  };
  update("Testing…");
  try { const ms=await invoke("ping",{id}); delays.set(id,ms+" ms"); failures.delete(id); return ms; }
  catch { delays.set(id,"Timeout"); }
  finally { pending.delete(id); update(delays.get(id)); }
}
$("test-one").onclick=()=>ping(model.selected);
let testRun=0;
$("cancel-batch").onclick=()=>{
  testRun++;batch=false;$("batch-progress").hidden=true;listServers();
};
async function testVisible(pick,quick=false,stream=false) {
  if(batch || locked || model.preferences.ultraLowUsage)return;
  const targets=matches().filter(s=>!pending.has(s.id));
  if(!targets.length)return;
  const country=$("country-filter").value;
  const run=++testRun, queue=targets.values();
  batch=true;
  $("first-reply").disabled=$("fastest").disabled=$("test-all").disabled=true;
  $("batch-progress").hidden=false;
  $("batch-bar").max=targets.length;
  let best,done=0;
  function report(){
    $("batch-bar").value=done;
    $("batch-count").textContent=done+" / "+targets.length;
  }
  report();
  try {
    await Promise.all(Array.from({length:model.preferences.urlTest?3:6},async()=>{
      for(const s of queue) {
        if(run!==testRun || model.preferences.ultraLowUsage || (quick&&best))break;
        const ms=await ping(s.id);
        if(run!==testRun||model.preferences.ultraLowUsage)return;
        done++;report();
        if(!Number.isFinite(ms)||!model.servers.some(x=>x.id===s.id))continue;
        if(quick){
          if(best||locked||page!=="servers"||privacyEnabled()||!["Disconnected","Connection failed"].includes(model.status.phase))return;
          best=s;$("batch-progress").hidden=true;
          if(await change("select",{id:s.id}) && run===testRun && model.selected===s.id && !isLive())await change("connect");
          return;
        }
        if(!best||ms<best.ms)best={...s,ms};
      }
    }));
    if(run!==testRun || model.preferences.ultraLowUsage || page!=="servers" || privacyEnabled())return;
    if(best&&!pick&&!quick&&done===targets.length&&localStorage.getItem("autoClean")==="1"){
      const ids=[];
      for(const s of targets){
        if(!model.servers.includes(s)||s.group||s.favorite||model.selected===s.id||delays.get(s.id)!=="Timeout"){
          failures.delete(s.id);continue;
        }
        const count=(failures.get(s.id)||0)+1;
        failures.set(s.id,count);
        if(count>=3)ids.push(s.id);
      }
      if(ids.length&&await change("cleanFailed",{ids})){
        ids.forEach(id=>failures.delete(id));
        notice("Removed "+ids.length+" failed servers");
      }
    }
    if((pick||quick)&&!best)notice("None of these servers responded");
    else if(stream){
      if(!country||country!==$("country-filter").value||locked||!["Disconnected","Connection failed"].includes(model.status.phase))return;
      if(matches().some(s=>s.id===best.id)&&await change("select",{id:best.id})&&run===testRun&&model.selected===best.id&&!isLive())await change("connect");
    }
    else if(pick && await change("select",{id:best.id}))notice("Fastest • "+best.name+" • "+best.ms+" ms");
  } finally {
    if(run===testRun){batch=false;$("batch-progress").hidden=true;listServers();}
  }
}
$("stream-country").onclick=()=>testVisible(true,false,true);
$("first-reply").onclick=()=>testVisible(false,true);
const serverMenu=$("server-menu");
document.addEventListener("click",e=>{
  if(serverMenu.open && (!serverMenu.contains(e.target) || e.target.closest("#server-menu button")))serverMenu.open=false;
});
serverMenu.onkeydown=e=>{
  if(e.key!=="Escape" || !serverMenu.open)return;
  serverMenu.open=false;serverMenu.querySelector("summary").focus();
};
$("test-all").onclick=()=>testVisible(false);
$("fastest").onclick=()=>testVisible(true);

const rpcInputs=Array.from(document.querySelectorAll("[data-rpc]"));
let previewSerial=0;
function renderPresence(){
  if(!model.discord)return;
  for(const field of rpcInputs) field.checked=model.discord[field.dataset.rpc];
  $("rpc-status").textContent=model.discord.enabled?"Enabled":"Off";
  if(page==="settings") refreshPresence();
}
async function refreshPresence(){
  if(!model.discord || document.hidden || page!=="settings")return;
  if(!$("presence").open && !model.discord.enabled)return;
  const serial=++previewSerial;
  try{
    const {status,activity,example}=await call("discordPreview");
    if(serial!==previewSerial || locked)return;
    $("rpc-status").textContent=status;
    $("rpc-label").textContent=example?"Example while connected":"Preview";
    $("rpc-details").textContent=activity.details;
    $("rpc-state").textContent=activity.state;
    $("rpc-time").textContent=activity.start?clockText(Math.max(0,Math.floor(Date.now()/1000)-activity.start))+" elapsed":"";
    $("rpc-get").hidden=!activity.button;
    const src="discord/"+activity.key+".png";
    if($("rpc-icon").getAttribute("src")!==src)$("rpc-icon").src=src;
  }catch{ $("rpc-status").textContent="Preview unavailable"; }
}
$("presence").ontoggle=refreshPresence;
for(const field of rpcInputs)field.onchange=async()=>{
  if(locked || !model.discord){renderPresence();return;}
  const settings={...model.discord,[field.dataset.rpc]:field.checked};
  rpcInputs.forEach(el=>el.disabled=true);
  try {await change("discord",{settings});}
  finally {rpcInputs.forEach(el=>el.disabled=false);renderPresence();}
};

function configure(changes) {
  return change("configure",{preferences:{...model.preferences,...changes}});
}
document.querySelectorAll("[data-mode]").forEach(b=>b.onclick=()=>{
  const mode=b.dataset.mode;
  return configure({tun:mode==="tun",vpnBridge:false,systemProxy:mode==="system",
    localLan:mode==="proxy"||mode==="tun"?model.preferences.localLan:false});
});
document.querySelectorAll("[data-theme-choice]").forEach(b=>b.onclick=()=>configure({theme:b.dataset.themeChoice}));
$("vpnDoq").onchange=()=>{if($("vpnDoq").checked)$("vpnDoh").checked=false;};
$("vpnDoh").onchange=()=>{if($("vpnDoh").checked)$("vpnDoq").checked=false;};
function updateHttpPort() {
  $("http-port").textContent=$("port").validity.valid
    ? "HTTP uses port "+(Number($("port").value)+1)+". Both modes use the same pair of ports."
    : "Choose a SOCKS5 port from 1024 to 65534.";
}
$("port").oninput=updateHttpPort;
$("proxy-port-form").onsubmit=async e=>{
  e.preventDefault();
  if(await configure({port:Number($("port").value)})) notice("Proxy port saved");
};
for(const id of ["tunProxy","tunLan","localLan"]) $(id).onchange=async()=>{
  const changes={[id]:$(id).checked};
  if(id==="tunProxy") changes.tunLan=false;
  const toggles=["tunProxy","tunLan","localLan"].map(key=>$(key));
  toggles.forEach(button=>button.disabled=true);
  try { if(!await configure(changes)) render(); }
  finally { toggles.forEach(button=>button.disabled=false); }
};
$("port-form").onsubmit=async e=>{
  e.preventDefault();
  if(await configure({dns:$("dns").value.trim(),
    urlTest:$("method").value==="url",pingUrl:$("url").value.trim(),
    ipv6:$("ipv6").checked,udpPriority:$("udpPriority").checked,vpnDoh:$("vpnDoh").checked,vpnDoq:$("vpnDoq").checked,blockQuic:$("blockQuic").checked})) {
    delays.clear();notice("Network settings saved");
  }
};
$("logLevel").onchange=()=>configure({logLevel:$("logLevel").value});
$("dns-add").onclick=()=>dnsEditor();
$("dns-stop").onclick=()=>change("disconnectDns");
for (const key of ["autoConnect","login","tray","trayServers","hotkeys","killSwitch","autoReconnect"]) $(key).onchange=()=>configure({[key]:$(key).checked});
$("timer").onchange=()=>configure({timer:Number($("timer").value)});

function showTab(next) {
  pressed("[data-tab]","tab",next);
  $("destinations").hidden=next!=="destinations";
  $("apps").hidden=next!=="apps";
  $("domains").hidden=next!=="domains";
  if (next === "apps" && !runningApps.length) loadRunningApps(false);
  syncThumbs();
}
showTab("destinations");
document.querySelectorAll("[data-tab]").forEach(b=>b.onclick=()=>showTab(b.dataset.tab));
document.querySelectorAll("[data-apps]").forEach(b=>b.onclick=()=>{draft.onlyListed=b.dataset.apps==="only";renderSplit();});

function renderCountries() {
  const query = $("country-search").value.toLowerCase().trim();
  const fragment = document.createDocumentFragment();
  for (const c of catalog) {
    const shown = i18n.country(c.code, c.name);
    if (!c.name.toLowerCase().includes(query) && !shown.includes(query) && c.code.toLowerCase()!==query) continue;
    const row = node("label","row");
    const box = node("input");
    box.type="checkbox";
    box.checked=draft.countries.includes(c.code);
    row.classList.toggle("selected",box.checked);
    box.onchange=()=>{
      if(box.checked) draft.countries.push(c.code);
      else draft.countries=draft.countries.filter(x=>x!==c.code);
      row.classList.toggle("selected",box.checked);
      renderHint();
    };
    row.append(flagImage(c.code),info(shown,c.code+" · "+c.prefixes.toLocaleString("en-US")+" ranges"),box);
    fragment.append(row);
  }
  if (!fragment.childNodes.length) fragment.append(node("p","note","No countries found"));
  $("country-list").replaceChildren(fragment);
}
$("country-search").oninput=renderCountries;
const appKey = () => draft.onlyListed ? "onlyApps" : "bypassApps";
function hasApp(exe) {
  const lower = exe.toLowerCase();
  return draft[appKey()].some(a => a.toLowerCase() === lower);
}
function toggleApp(exe, add) {
  const key = appKey(), lower = exe.toLowerCase();
  if (add) {
    if (!hasApp(exe)) { draft[key].push(exe); freshTag = exe; }
  } else {
    draft[key] = draft[key].filter(a => a.toLowerCase() !== lower);
  }
  renderSplit();
}
async function loadRunningApps(announce) {
  try {
    const list = await invoke("running_apps");
    if (Array.isArray(list)) runningApps = list;
    renderRunningApps();
    if (announce) notice("Apps refreshed");
  } catch (e) {
    if (announce) notice(String(e));
  }
}
function renderRunningApps() {
  const host = $("running-apps-list");
  if (!host || !draft) return;
  const query = $("app-search").value.toLowerCase().trim();
  const fragment = document.createDocumentFragment();
  for (const app of runningApps) {
    if (query && !app.title.toLowerCase().includes(query) && !app.exe.toLowerCase().includes(query)) continue;
    const row = node("label","row");
    const box = node("input");
    box.type = "checkbox";
    box.checked = hasApp(app.exe);
    row.classList.toggle("selected", box.checked);
    box.onchange = () => toggleApp(app.exe, box.checked);
    const badge = node("span","badge");
    badge.append(icon(app.windowed ? "monitor" : "apps"));
    const names = info(app.title, app.running ? app.exe+" · Running" : app.exe);
    verbatim(names.firstChild);
    row.append(badge, names, box);
    fragment.append(row);
  }
  if (!fragment.childNodes.length) {
    fragment.append(node("p","note", runningApps.length ? "No matching apps" : "No apps found. Use Browse app to choose an executable."));
  }
  host.replaceChildren(fragment);
}
$("app-search").oninput = renderRunningApps;
$("apps-tun").onclick = async () => {
  if (await configure({tun:true})) notice("TUN mode is on for your next connection");
};
$("refresh-apps").onclick = () => loadRunningApps(true);
$("browse-app").onclick = async () => {
  try {
    const picked = await invoke("browse_app");
    if (!picked) return;
    if (hasApp(picked)) return notice(picked+" is already listed");
    toggleApp(picked, true);
    notice("Added "+picked);
  } catch (e) { notice(String(e)); }
};

function renderHint() {
  renderSummary();
  $("country-count").textContent=draft.countries.length+" selected";
  $("app-count").textContent=draft[appKey()].length+" selected";
  $("save-rules").disabled=locked||!dirty();
  $("save-rules").textContent=isLive()?"Save and reconnect":"Save rules";
  $("save-hint").textContent=dirty()?"Unsaved changes":"Saved on this device";
}
function renderSplit() {
  $("block-ads").checked=!!draft.blockAds;
  $("block-ads").disabled=!draft.domainsEnabled;
  $("ip-enabled").checked=draft.ipEnabled;
  $("domains-enabled").checked=draft.domainsEnabled;
  $("apps-enabled").checked=draft.appsEnabled;
  $("destinations-body").classList.toggle("section-off",!draft.ipEnabled);
  $("domains-body").classList.toggle("section-off",!draft.domainsEnabled);
  $("apps-body").classList.toggle("section-off",!draft.appsEnabled);
  $("apps-mode").hidden=model.preferences.tun;
  $("apps-tun").disabled=locked||isLive()||model.status.phase==="Paused"||model.status.phase==="Reconnecting";
  pressed("[data-apps]","apps",draft.onlyListed?"only":"skip");
  const currentAppKey = appKey();
  for(const [key,target] of [["networks","networks"],[currentAppKey,"app-names"],["direct","direct"],["blocked","blocked"]]) {
    $(target).replaceChildren(...draft[key].map(item=>{
      const tag=button("secondary","close","Remove "+item,()=>{
        draft[key]=draft[key].filter(x=>x!==item);
        renderSplit();
      });
      tag.append(item);
      if (item === freshTag) tag.classList.add("fresh");
      return tag;
    }));
  }
  freshTag = null;
  renderCountries();
  renderRunningApps();
  renderHint();
}
for (const [id, key] of [["ip-enabled","ipEnabled"],["domains-enabled","domainsEnabled"],["apps-enabled","appsEnabled"]]) {
  $(id).onchange=()=>{ draft[key]=$(id).checked; renderSplit(); };
}
let freshTag = null;
$("network-form").onsubmit=e=>{
  e.preventDefault();
  const item=$("network").value.trim();
  if(item && !draft.networks.includes(item)) { draft.networks.push(item); freshTag = item; }
  $("network").value="";
  renderSplit();
};
$("app-form").onsubmit=e=>{
  e.preventDefault();
  const item=$("app").value.trim();
  if(item) toggleApp(item, true);
  $("app").value="";
};
$("services").onclick=async()=>{
  const area=panel("Service rules","Direct traffic exposes your regular IP. Reconnect to apply.");
  const groups=await fetch("i18n/services.json").then(r=>r.json());
  const service=node("select"), domains=node("p","note");
  for(const key of Object.keys(groups))service.append(new Option(i18n.tr(key),key));
  service.onchange=()=>domains.textContent=groups[service.value].join(" · ");
  service.onchange();
  area.append(service,domains);
  for(const [key,title] of [["direct","Direct"],["blocked","Block"],["remove","Remove rules"]]){
    area.append(action(title,()=>{
      const group=groups[service.value];
      for(const target of ["direct","blocked"]){
        draft[target]=draft[target].filter(x=>!group.includes(x));
        if(key===target)draft[target].push(...group);
      }
      $("sheet").close();renderSplit();
    }));
  }
};
$("domain-form").onsubmit=e=>{
  e.preventDefault();
  const key=$("domain-action").value, other=key==="direct"?"blocked":"direct";
  const name=$("domain").value.trim().toLowerCase().replace(/\.$/,"");
  if(!name.includes(".")||name.length>253||!/[a-z]/.test(name.split(".").at(-1))||
     name.split(".").some(l=>!/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(l)))return notice("Enter a domain such as example.com");
  draft[other]=draft[other].filter(x=>x!==name);
  if(!draft[key].includes(name)){ draft[key].push(name); freshTag = name; }
  $("domain").value="";renderSplit();
};
$("copy-rules").onclick=async()=>{
  const {countries,networks,direct,blocked}=draft;
  try {
    await navigator.clipboard.writeText(JSON.stringify({version:1,countries,networks,direct,blocked}));
    copiedCheck("copy-rules");
    notice("Preset copied");
  } catch {notice("Clipboard unavailable");}
};
$("paste-rules").onclick=async()=>{
  try {
    const text=await navigator.clipboard.readText();
    if(text.length>256000)throw Error();
    const data=JSON.parse(text);
    const entries=["countries","networks","direct","blocked"];
    if(data.version!==1||!entries.every(k=>Array.isArray(data[k])&&data[k].length<=4096&&data[k].every(x=>typeof x==="string")))throw Error();
    const checked=await invoke("validate_routes",{rules:{...draft,...Object.fromEntries(entries.map(k=>[k,data[k]]))}});
    if(await ask("Replace destinations with "+checked.countries.length+" countries, "+checked.networks.length+" ranges, "+checked.direct.length+" direct and "+checked.blocked.length+" blocked domains? Direct traffic can reveal your IP.","Replace")){
      draft=checked;renderSplit();notice("Review and save the new rules");
    }
  } catch { notice("Could not read a valid routing preset"); }
};
$("save-rules").onclick=async()=>{
  if(await configure({rules:draft})) {
    draft=normalizeRules(model.preferences.rules);
    renderSplit();
    notice("Routing rules saved");
  }
};

const levels=["error","warning","info","debug"];
let logEntries=[];
async function readLog(clear) {
  try { logEntries=await call("log",{clear}); showLog(); }
  catch(e) { notice(String(e)); }
}
function filteredLog() {
  const least=levels.indexOf($("log-filter").value), source=$("log-source").value;
  const query=$("log-search").value.toLowerCase().trim();
  return logEntries.filter(e=>levels.indexOf(e.level)<=least && (!source||e.source===source) &&
    e.text.toLowerCase().includes(query));
}
const logTime=entry=>new Date(entry.tsMs).toLocaleTimeString("en-GB");
function showLog() {
  const visible=filteredLog(), box=$("lines");
  const follow=box.scrollTop+box.clientHeight>=box.scrollHeight-20;
  box.replaceChildren(...visible.map(entry=>{
    const row=verbatim(node("div","line level-"+entry.level));
    row.append(node("time","",logTime(entry)),node("b","",entry.level),node("span","",entry.text));
    return row;
  }));
  if(!visible.length) box.append(node("p","note",logEntries.length?"No entries match these filters":"No log entries yet"));
  if(follow) box.scrollTop=box.scrollHeight;
  $("log-count").textContent=visible.length+" of "+logEntries.length+" entries";
  $("copy-log").disabled=!visible.length;
}
for(const id of ["log-filter","log-source"]) $(id).onchange=showLog;
$("log-search").oninput=showLog;
$("copy-log").onclick=async()=>{
  try {
    await navigator.clipboard.writeText(filteredLog().map(e=>logTime(e)+" ["+e.level+"] "+e.text).join("\n"));
    copiedCheck("copy-log");
    notice("Log copied");
  } catch {notice("Clipboard unavailable");}
};
$("refresh-log").onclick=()=>activityView();
$("clear-log").onclick=()=>activityView(true);

function clockText(seconds) {
  return [Math.floor(seconds/3600), Math.floor(seconds/60)%60, seconds%60]
    .map(n=>String(n).padStart(2,"0")).join(":");
}

async function watch() {
  if(!locked && !document.hidden && model) {
    const prior=model;
    try {
      const status=await call("status");
      if(prior===model && !locked) {
        const changed=status.rulesPresent!==model.status.rulesPresent || status.connectionId!==model.status.connectionId || status.phase!==model.status.phase || status.blocked!==model.status.blocked || JSON.stringify(status.dns)!==JSON.stringify(model.dns);
        model.dns=status.dns;
        model.status=status;
        model.budget=status.budget;
        if(status.revision!==model.revision || status.selected!==model.selected){
          const updated=await call("load");
          if(prior===model&&!locked){model=updated;render();}
        } else if(changed) render();
        else {
          if(page==="home"){$("elapsed").textContent=clockText(status.elapsed);refreshMeter();}
          if(page==="settings") refreshPresence();
        }
      }
    } catch(e) {notice(String(e));}
  }
  setTimeout(watch,document.hasFocus()?1000:2500);
}
// Presentation helpers: these only animate, they never change state.
function replay(el, cls) {
  el.classList.remove(cls);
  void el.offsetWidth;
  el.classList.add(cls);
}
function setPhase(text) {
  if ($("phase").dataset.text === text) return;
  $("phase").dataset.text = $("phase").textContent = text;
  replay($("phase"), "phase-swap");
}
function showLatency(el, text) {
  el.textContent = text;
  const ms = parseInt(text, 10);
  el.classList.toggle("testing", text === "Testing…");
  if(el.id.startsWith("ping-") && Number.isFinite(ms)) {
    const bars=node("span","signal-bars");
    bars.setAttribute("aria-hidden","true");
    for(const threshold of [Infinity,500,200,100])bars.append(node("i",ms<threshold?"lit":""));
    el.append(bars);
  }
  el.classList.toggle("lat-good", ms < 200);
  el.classList.toggle("lat-ok", ms >= 200 && ms < 500);
  el.classList.toggle("lat-bad", ms >= 500 || text === "Timeout");
}
function protocolMark(protocol = "") {
  const marks = {vless:"VL",vmess:"VM",trojan:"TR",shadowsocks:"SS",ss:"SS",socks:"S5",hysteria2:"HY",hysteria:"HY",wireguard:"WG",http:"HT"};
  return marks[protocol.toLowerCase()] || protocol.slice(0,2).toUpperCase() || "··";
}
function moveIndicator() {
  const target = document.querySelector("aside [aria-current=page]"), bar = document.querySelector(".indicator");
  if (!target || !bar) return;
  const top = target.offsetTop, height = target.offsetHeight;
  bar.style.transform = "translateY("+top+"px)";
  bar.style.height = height+"px";
  if (!bar.classList.contains("ready")) requestAnimationFrame(()=>bar.classList.add("ready"));
}
function syncThumbs() {
  if (syncThumbs.frame) return;
  syncThumbs.frame = requestAnimationFrame(()=>{
    syncThumbs.frame = 0;
    const jobs = [];
    document.querySelectorAll(".segments").forEach(group=>{
      let thumb = group.querySelector(":scope > .thumb");
      if (!thumb) {
        thumb = node("span","thumb");
        thumb.setAttribute("aria-hidden","true");
        group.prepend(thumb);
        group.classList.add("has-thumb");
      }
      const active = group.querySelector(":scope > [aria-pressed=true]");
      if (!active || !active.offsetWidth) return;
      jobs.push([thumb, active.offsetWidth, active.offsetHeight, active.offsetLeft, active.offsetTop]);
    });
    for (const [thumb, w, h, x, y] of jobs) {
      thumb.hidden = false;
      thumb.style.width = w+"px";
      thumb.style.height = h+"px";
      thumb.style.transform = "translate("+x+"px,"+y+"px)";
      if (!thumb.classList.contains("ready")) requestAnimationFrame(()=>thumb.classList.add("ready"));
    }
  });
}
addEventListener("resize", ()=>{ moveIndicator(); syncThumbs(); });
document.fonts?.addEventListener("loadingdone", ()=>{ moveIndicator(); syncThumbs(); });
function showLanguage() {
  invoke("set_language",{persian:i18n.lang === "fa",logo:localStorage.getItem("logo")||"auto"}).catch(()=>{});
  if (!model) return;
  pressed("[data-language]","language",i18n.choice);
  if (page === "split") renderSplit();
  moveIndicator();
}
addEventListener("languagechanged", showLanguage);
document.querySelectorAll("[data-language]").forEach(b=>b.onclick=()=>i18n.choose(b.dataset.language));
document.addEventListener("pointerdown", e=>{
  const btn = e.target.closest("button");
  if (!btn || btn.disabled || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const box = btn.getBoundingClientRect(), size = Math.hypot(box.width, box.height)*2;
  const wave = node("span","ripple");
  wave.style.width = wave.style.height = size+"px";
  wave.style.left = (e.clientX-box.left-size/2)+"px";
  wave.style.top = (e.clientY-box.top-size/2)+"px";
  btn.append(wave);
  wave.addEventListener("animationend", ()=>wave.remove());
});
setupDashboard();
Promise.all([call("load"),invoke("countries"),i18n.ready]).then(([initial,countries])=>{
  model=initial;catalog=countries;
  if(!initial.preferences.ultraLowUsage){
    const brand=document.querySelector(".brand");
    brand.classList.add("launch");
    setTimeout(()=>brand.classList.remove("launch"),410);
  }
  go("home");showLanguage();watch();checkClipboard();autoCheck();window.startGuide?.();openPendingImport();
}).catch(e=>{ $("phase").textContent="Startup failed"; $("subtitle").textContent=String(e); });
