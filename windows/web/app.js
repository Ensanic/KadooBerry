"use strict";

const $ = id => document.getElementById(id);
const invoke = window.__TAURI__.core.invoke;
const call = (kind, data = {}) => invoke("dispatch", {request: {kind, ...data}});
const paths = {
  home: "M3 10 12 3 21 10V21H15V14H9V21H3Z",
  servers: "M3 4H21V10H3ZM3 14H21V20H3ZM6 7H7M6 17H7",
  route: "M6 18V11Q6 8 9 8H18M14 4 18 8 14 12M6 12Q6 17 10 17H20M17 14 20 17 17 20M8 20A2 2 0 1 1 4 20A2 2 0 1 1 8 20",
  settings: "M3 7H7M13 7H21M3 17H12M18 17H21M13 7A3 3 0 1 1 7 7A3 3 0 1 1 13 7M18 17A3 3 0 1 1 12 17A3 3 0 1 1 18 17",
  apps: "M4 4H10V10H4ZM14 4H20V10H14ZM4 14H10V20H4ZM14 14H20V20H14Z",
  log: "M2 4H22V20H2ZM6 9 9 12 6 15M12 15H17",
  star: "M12 2 15 9 22 9 16.5 14 18 21 12 17 6 21 7.5 14 2 9 9 9Z",
  plus: "M12 4V20M4 12H20", close: "M6 6 18 18M6 18 18 6",
  shield: "M12 2 21 6V12C21 18 12 22 12 22S3 18 3 12V6Z",
  router: "M2 14H22V21H2ZM6 17.5H7M10 17.5H11M17 14V9M13 7Q17 3 21 7M10 4Q17 -2 23 4",
  power: "M12 2V12M6 5A9 9 0 1 0 18 5",
  pause: "M8 5V19M16 5V19", play:"M6 4 19 12 6 20Z",
  clock: "M22 12A10 10 0 1 1 2 12A10 10 0 1 1 22 12ZM12 6V12L16 14",
  signal: "M4 20V17M9 20V13M14 20V9M19 20V4",
  refresh: "M20 10A8.3 8.3 0 0 0 5 7L3 10M3 4V10H9M4 14A8.3 8.3 0 0 0 19 17L21 14M21 20V14H15",
  globe: "M22 12A10 10 0 1 1 2 12A10 10 0 1 1 22 12ZM2 12H22M12 2C6 6 6 18 12 22C18 18 18 6 12 2Z",
  arrow: "M9 6 15 12 9 18", check: "M4 12 10 18 20 6",
  trash: "M3 6H21M9 6V3H15V6M5 6 6 21H18L19 6M10 10V17M14 10V17"
};

function node(tag, cls, text) {
  const el = document.createElement(tag);
  if (cls) el.className = cls;
  if (text !== undefined) el.textContent = text;
  return el;
}
function icon(name) {
  const wrapper = node("i");
  wrapper.setAttribute("aria-hidden", "true");
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  for (const [k,v] of Object.entries({viewBox:"0 0 24 24", fill:"none", stroke:"currentColor",
      "stroke-width":"1.9","stroke-linecap":"round","stroke-linejoin":"round"})) svg.setAttribute(k,v);
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", paths[name]);
  svg.append(path);
  wrapper.append(svg);
  return wrapper;
}
document.querySelectorAll("[data-icon]").forEach(el => el.replaceWith(icon(el.dataset.icon)));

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
let model, draft, catalog = [], page = "home", locked = false, toastTimer;
const delays = new Map(), pending = new Set();
const titles = {home:"Home",servers:"Servers",split:"Split tunneling",settings:"Settings",log:"Activity log"};
const osDark = matchMedia("(prefers-color-scheme: dark)");
const isLive = () => model.status.phase === "Connected";
const current = () => model.servers.find(s => s.id === model.selected);
const detail = server => server.protocol.toUpperCase()+" · "+server.host+":"+server.port;
const dirty = () => JSON.stringify(draft) !== JSON.stringify(model.preferences.rules);

function notice(text) {
  $("notice").textContent = text;
  $("notice").hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(()=> { $("notice").hidden=true; },4500);
}

async function change(kind, args = {}) {
  if (locked) return false;
  locked = true;
  const phase = {select:"Switching server", connect:"Connecting",resume:"Connecting",
    disconnect:"Disconnecting",pause:"Pausing",configure:"Applying changes"};
  if (phase[kind] && (kind!=="select" || isLive())) {
    $("side-status").textContent = phase[kind]+"…";
    $("phase").textContent = phase[kind]+"…";
  }
  $("power").disabled = $("alternate").disabled = true;
  $("save-rules").disabled = true;
  try {
    model = await call(kind, args);
    if (kind === "import") notice(model.added ? "Imported "+model.added+" server(s)" : "Already imported");
    return true;
  } catch (e) {
    if ($("import-dialog").open) $("import-error").textContent = String(e);
    else notice(String(e));
    model = await call("load");
    return false;
  } finally {
    locked = false;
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
  document.body.dataset.phase = phase;
  $("side-status").textContent = $("phase").textContent = phase;
  $("subtitle").textContent = paused ? "Traffic can now go directly." :
    phase === "Connection failed" ? "Open the activity log for details." :
    live ? server?.name : server ? "Ready to connect" : "Add your first server to get started.";
  $("elapsed").textContent = clockText(elapsed);
  $("latency").textContent = delays.get(model.selected) || "— ms";
  $("test-one").disabled = !server || pending.has(model.selected);
  $("alternate").hidden = !paused && !live;
  if (live) {
    label($("power"),"power","Disconnect",()=>change("disconnect"));
    label($("alternate"),"pause","Pause",()=>change("pause"));
  } else if (paused) {
    label($("power"),"play","Resume",()=>change("resume"));
    label($("alternate"),"power","Disconnect",()=>change("disconnect"));
  } else if (server) label($("power"),"power","Connect",()=>change("connect"));
  else label($("power"),"plus","Import server",openImport);
  document.querySelectorAll("[data-mode]").forEach(b=>b.disabled=locked||live||paused);
}

function theme() {
  const t = model?.preferences.theme || "system";
  document.documentElement.dataset.theme = t === "system" ? (osDark.matches?"dark":"light") : t;
}
osDark.onchange = theme;
function pressed(selector,key,value) {
  document.querySelectorAll(selector).forEach(b=>b.setAttribute("aria-pressed",String(b.dataset[key] === value)));
}
function render() {
  theme();
  renderStatus();
  const server = current(), prefs = model.preferences;
  $("server-name").textContent = server?.name || "No server selected";
  $("server-info").textContent = server ? detail(server) : "Choose a configuration";
  $("current").onclick = server ? ()=>go("servers") : openImport;
  pressed("[data-mode]","mode",prefs.tun?"tun":"proxy");
  pressed("[data-theme-choice]","themeChoice",prefs.theme);
  $("mode-help").textContent = prefs.tun ?
    "TUN routes device traffic and requires administrator access." :
    "Local proxy only. SOCKS5 on 127.0.0.1:"+prefs.port+" and HTTP on port "+(prefs.port+1)+".";
  $("port").value = prefs.port;
  $("dns").value = prefs.dns;
  $("method").value=prefs.urlTest?"url":"tcp";
  $("latency-label").textContent=prefs.urlTest?"URL latency":"TCP latency";
  $("url").value=prefs.pingUrl;
  for(const key of ["ipv6","blockQuic","verbose","autoConnect","login","tray"]) $(key).checked=prefs[key];
  $("timer").value=prefs.timer;
  $("accent").value=prefs.accent;
  document.documentElement.dataset.accent=prefs.accent;
  $("save-port").textContent = isLive() ? "Save and reconnect" : "Save";
  if (page === "servers") listServers();
  if (page === "log") readLog(false);
  if (page === "split") renderSplit();
}

function go(next) {
  if (!model || locked) return;
  if (page === "split" && next !== page && dirty() && !confirm("Discard unsaved routing changes?")) return;
  if (next === "split" && page !== next) draft = structuredClone(model.preferences.rules);
  page = next;
  $("page-title").textContent = titles[page];
  document.querySelectorAll("[data-go]").forEach(b=>{
    if (b.dataset.go === page) b.setAttribute("aria-current","page");
    else b.removeAttribute("aria-current");
  });
  for (const key of Object.keys(titles)) $(key).hidden = page!==key;
  document.querySelector("main").scrollTop = 0;
  render();
}
document.querySelectorAll("[data-go]").forEach(b=>b.onclick=()=>go(b.dataset.go));

function openImport() {
  $("import-error").textContent = "";
  $("import-dialog").showModal();
  $("source").focus();
}
document.querySelectorAll("[data-import]").forEach(b=>b.onclick=openImport);
$("open-file").onclick = ()=>$("file").click();
$("file").onchange = async e=>{
  const file = e.target.files[0];
  if (!file) return;
  try {
    if (file.size>4000000) throw Error("File must be smaller than 4 MB.");
    $("source").value = await file.text();
  } catch(e) { $("import-error").textContent=String(e); }
};
$("cancel-import").onclick=()=>$("import-dialog").close();
$("import-dialog").onclose=()=>{ $("source").value=""; $("file").value=""; $("group").value=""; };
$("import-form").onsubmit=async e=>{
  e.preventDefault();
  if (await change("import",{text:$("source").value,group:$("group").value})) $("import-dialog").close();
};

let favorites=false, batch=false;
function matches() {
  const q = $("server-search").value.toLowerCase().trim();
  const group=$("group-filter").value;
  return model.servers.filter(s=>(!group||group===s.group)&&(!favorites||s.favorite)&&(s.name+" "+detail(s)).toLowerCase().includes(q));
}
function listServers() {
  const filter=$("group-filter"), prior=filter.value;
  const groups=new Set([...model.subscriptions,...model.servers.map(s=>s.group).filter(Boolean)]);
  filter.replaceChildren(new Option("All groups",""),...Array.from(groups,name=>new Option(name,name)));
  if(groups.has(prior)) filter.value=prior;
  $("refresh-feed").hidden=$("remove-feed").hidden=!model.subscriptions.includes(filter.value);
  $("favorites").setAttribute("aria-pressed",String(favorites));
  const visible = matches();
  $("server-count").textContent = visible.length+" server"+(visible.length===1?"":"s");
  const fragment = document.createDocumentFragment();
  if (!visible.length) {
    const empty = node("div","empty",model.servers.length ? "No matching servers" : "No servers yet");
    if (!model.servers.length) {
      const add = button("primary","plus","Import servers",openImport);
      add.append("Import servers");
      empty.append(node("br"),add);
    }
    fragment.append(empty);
  }
  for (const server of visible) {
    const {id,name} = server, active = id===model.selected;
    const row = node("div","row"+(active?" selected":""));
    const select = button("select-server",null,"Select "+name,()=>change("select",{id}));
    select.setAttribute("aria-pressed",String(active));
    const badge = node("span","badge");
    badge.append(icon(active?"check":"servers"));
    select.append(badge,info(name,detail(server)));
    const ms = node("span","note",pending.has(id)?"Testing…":delays.get(id)||"");
    ms.id = "ping-"+id;
    const star=button("bare"+(server.favorite?" starred":""),"star",
      (server.favorite?"Unfavorite ":"Favorite ")+name,()=>change("favorite",{id}));
    star.setAttribute("aria-pressed",String(Boolean(server.favorite)));
    row.append(select,ms,star,button("bare","signal","Test "+name,()=>ping(id)),
      button("bare remove","trash","Delete "+name,()=>{
        if (confirm("Remove "+name+"?")) change("remove",{id});
      }));
    fragment.append(row);
  }
  $("server-list").replaceChildren(fragment);
  $("fastest").disabled=$("test-all").disabled=batch||!visible.length;
}
$("server-search").oninput=listServers;
$("group-filter").onchange=listServers;
$("favorites").onclick=()=>{ favorites=!favorites;listServers(); };
$("refresh-feed").onclick=async()=>{
  if(await change("refresh",{group:$("group-filter").value}))notice("Subscription updated");
};
$("remove-feed").onclick=()=>{
  const group=$("group-filter").value;
  if(confirm("Delete "+group+" and all its servers?"))change("unsubscribe",{group});
};
async function ping(id) {
  if (!id || pending.has(id)) return;
  pending.add(id);
  const update = text=>{
    const cell = $("ping-"+id);
    if(cell) cell.textContent=text;
    if(id===model.selected) $("latency").textContent=text;
  };
  update("Testing…");
  try { const ms=await invoke("ping",{id}); delays.set(id,ms+" ms"); return ms; }
  catch { delays.set(id,"Timeout"); }
  finally { pending.delete(id); update(delays.get(id)); }
}
$("test-one").onclick=()=>ping(model.selected);
async function testVisible(pick) {
  if(batch) return;
  batch=true;
  const queue=matches().values();
  $("fastest").disabled=$("test-all").disabled=true;
  let best;
  try {
    await Promise.all(Array.from({length:model.preferences.urlTest?3:6},async()=>{
      for(const s of queue) {
        const ms=await ping(s.id);
        if(Number.isFinite(ms)&&(!best||ms<best.ms)) best={...s,ms};
      }
    }));
    if(pick){
      if(!best) notice("None of these servers responded");
      else if(await change("select",{id:best.id})) notice("Fastest • "+best.name+" • "+best.ms+" ms");
    }
  } finally { batch=false;listServers(); }
}
$("test-all").onclick=()=>testVisible(false);
$("fastest").onclick=()=>testVisible(true);

function configure(changes) {
  return change("configure",{preferences:{...model.preferences,...changes}});
}
document.querySelectorAll("[data-mode]").forEach(b=>b.onclick=()=>configure({tun:b.dataset.mode==="tun"}));
document.querySelectorAll("[data-theme-choice]").forEach(b=>b.onclick=()=>configure({theme:b.dataset.themeChoice}));
$("port-form").onsubmit=async e=>{
  e.preventDefault();
  if(await configure({port:Number($("port").value),dns:$("dns").value.trim(),
    urlTest:$("method").value==="url",pingUrl:$("url").value.trim(),
    ipv6:$("ipv6").checked,verbose:$("verbose").checked,blockQuic:$("blockQuic").checked})) {
    delays.clear();notice("Network settings saved");
  }
};
for (const key of ["autoConnect","login","tray"]) $(key).onchange=()=>configure({[key]:$(key).checked});
$("timer").onchange=()=>configure({timer:Number($("timer").value)});
$("accent").onchange=()=>configure({accent:$("accent").value});

function showTab(next) {
  pressed("[data-tab]","tab",next);
  $("destinations").hidden=next!=="destinations";
  $("apps").hidden=next!=="apps";
  $("domains").hidden=next!=="domains";
}
showTab("destinations");
document.querySelectorAll("[data-tab]").forEach(b=>b.onclick=()=>showTab(b.dataset.tab));
document.querySelectorAll("[data-apps]").forEach(b=>b.onclick=()=>{draft.onlyListed=b.dataset.apps==="only";renderSplit();});

function renderCountries() {
  const query = $("country-search").value.toLowerCase().trim();
  const fragment = document.createDocumentFragment();
  for (const c of catalog) {
    if (!c.name.toLowerCase().includes(query) && c.code.toLowerCase()!==query) continue;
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
    row.append(node("span","badge",c.code),info(c.name,c.prefixes.toLocaleString()+" ranges"),box);
    fragment.append(row);
  }
  if (!fragment.childNodes.length) fragment.append(node("p","note","No countries found"));
  $("country-list").replaceChildren(fragment);
}
$("country-search").oninput=renderCountries;
function renderHint() {
  $("country-count").textContent=draft.countries.length+" selected";
  $("save-rules").disabled=locked||!dirty();
  $("save-rules").textContent=isLive()?"Save and reconnect":"Save rules";
  $("save-hint").textContent=dirty()?"Unsaved changes":"Saved on this device";
}
function renderSplit() {
  pressed("[data-apps]","apps",draft.onlyListed?"only":"skip");
  for(const [key,target] of [["networks","networks"],["apps","app-names"],["direct","direct"],["blocked","blocked"]]) {
    $(target).replaceChildren(...draft[key].map(item=>{
      const tag=button("secondary","close","Remove "+item,()=>{
        draft[key]=draft[key].filter(x=>x!==item);
        renderSplit();
      });
      tag.append(item);
      return tag;
    }));
  }
  renderCountries();
  renderHint();
}
for(const [id,key] of [["network","networks"],["app","apps"]]) {
  $(id+"-form").onsubmit=e=>{
    e.preventDefault();
    const item=$(id).value.trim();
    if(item && !draft[key].includes(item)) draft[key].push(item);
    $(id).value="";
    renderSplit();
  };
}
$("domain-form").onsubmit=e=>{
  e.preventDefault();
  const key=$("domain-action").value, other=key==="direct"?"blocked":"direct";
  const name=$("domain").value.trim().toLowerCase().replace(/\.$/,"");
  if(!name.includes(".")||name.length>253||!/[a-z]/.test(name.split(".").at(-1))||
     name.split(".").some(l=>!/^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(l)))return notice("Enter a domain such as example.com");
  draft[other]=draft[other].filter(x=>x!==name);
  if(!draft[key].includes(name))draft[key].push(name);
  $("domain").value="";renderSplit();
};
$("copy-rules").onclick=async()=>{
  const {countries,networks,direct,blocked}=draft;
  try {
    await navigator.clipboard.writeText(JSON.stringify({version:1,countries,networks,direct,blocked}));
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
    if(confirm("Replace destinations with "+checked.countries.length+" countries, "+checked.networks.length+" ranges, "+checked.direct.length+" direct and "+checked.blocked.length+" blocked domains? Direct traffic can reveal your IP.")){
      draft=checked;renderSplit();notice("Review and save the new rules");
    }
  } catch { notice("Could not read a valid routing preset"); }
};
$("save-rules").onclick=async()=>{
  if(await configure({rules:draft})) {
    draft=structuredClone(model.preferences.rules);
    renderSplit();
    notice("Routing rules saved");
  }
};

async function readLog(clear) {
  try { $("lines").textContent=(await call("log",{clear})).join("\n")||"No log entries yet."; }
  catch(e) { notice(String(e)); }
}
$("refresh-log").onclick=()=>readLog(false);
$("clear-log").onclick=()=>readLog(true);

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
        const changed=status.phase!==model.status.phase;
        model.status=status;
        if(changed) render();
        else $("elapsed").textContent=clockText(status.elapsed);
      }
    } catch(e) {notice(String(e));}
  }
  setTimeout(watch,1000);
}
Promise.all([call("load"),invoke("countries")]).then(([initial,countries])=>{
  model=initial;catalog=countries;go("home");watch();
}).catch(e=>{ $("phase").textContent="Startup failed"; $("subtitle").textContent=String(e); });
