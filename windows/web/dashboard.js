"use strict";

let period="1m", activity="timeline", chartRequest=0, activityRequest=0;
const bytes=n=>{
  const i=Math.min(4,Math.floor(Math.log(Math.max(n||0,1))/Math.log(1024)));
  return (n/1024**i).toFixed(i?1:0)+" "+["B","KB","MB","GB","TB"][i];
};
const speed=n=>bytes(n||0)+"/s";
function message(err){
  if($("sheet").open)$("sheet-error").textContent=String(err);
  else notice(String(err));
}
function action(text,fn,cls="secondary"){
  const b=node("button",cls,text);
  b.type="button";
  b.onclick=async()=>{
    b.disabled=true;
    try{await fn();}catch(e){message(e);}finally{b.disabled=false;}
  };
  return b;
}
function panel(title,description){
  $("sheet-title").textContent=title;
  $("sheet-title").removeAttribute("translate");
  $("sheet-error").textContent="";
  const area=node("div","stack");
  if(description)area.append(node("p","",description));
  $("sheet-body").replaceChildren(area);
  if(!$("sheet").open)$("sheet").showModal();
  $("sheet").scrollTop=0;
  return area;
}
function field(area,title,value="",type="text"){
  const label=node("label","entry",title), input=node("input");
  input.type=type;
  input.autocomplete=type==="password"?"new-password":"off";
  input.spellcheck=false;input.value=value??"";
  label.append(input);area.append(label);
  return input;
}
function option(area,title,detail,fn,symbol="arrow"){
  const b=action("",fn,"choice");
  b.append(info(title,detail),icon(symbol));area.append(b);
}
async function submit(kind,data,success){
  if(await change(kind,data)){
    $("sheet").close();
    if(success)notice(success);
    return true;
  }
  return false;
}
function pauseOptions(){
  const area=panel("Pause connection","Traffic can go directly while paused. Choose when to resume.");
  for(const minutes of [5,15,30]) area.append(action(minutes+" minutes",()=>submit("pauseFor",{minutes})));
  area.append(action("Until I resume",()=>submit("pause",{}),"plain"));
}
async function profiles(){
  const area=panel("Connection profiles","Applying a profile replaces your current network and routing settings.");
  const name=field(area,"Save current setup as");
  name.maxLength=64;
  area.append(action("Save profile",async()=>{
    if(!name.value.trim())throw Error("Name your profile first.");
    if(await change("saveProfile",{name:name.value,profileKind:"custom"}))await profiles();
  },"primary"));
  const list=await invoke("list_profiles");
  for(const p of [...list.custom,...list.presets]){
    const row=node("div","between");
    const server=model.servers.find(s=>s.id===p.serverId);
    const summary=[server?.name,p.tun?"TUN":"Local proxy",p.ultraLowUsage?"Low usage":null,p.blockAds?"Ad blocking":null,p.dns].filter(Boolean).join(" · ");
    option(row,p.name,summary,async()=>{
      if(await ask("Apply "+p.name+" and replace the current routing rules?"+(isLive()?" This reconnects the session.":""),"Apply profile"))
        await submit("applyProfile",{id:p.id},"Applied "+p.name);
    });
    if(list.custom.includes(p))row.append(button("bare remove","trash","Delete "+p.name,async()=>{
      if(await ask("Delete "+p.name+"?","Delete")&&await change("deleteProfile",{id:p.id}))profiles().catch(message);
    }));
    area.append(row);
  }
}
function serverActions(s){
  const area=panel(s.name,detail(s));
  verbatim($("sheet-title"));
  if(s.notes)area.append(verbatim(node("p","memo",s.notes)));
  if(s.locked){
    area.append(node("p","note","Protected configuration — credentials and address are locked and cannot be edited or shared."));
  }else{
    option(area,"Edit server","Address, TLS settings and notes",()=>editor(s));
    option(area,"Xray outbound","JSON",async()=>{
      const data=await invoke("export_server",{id:s.id});
      const original=JSON.stringify(data.outbound,null,2);
      const el=panel("Xray outbound","Contains credentials. Edit only a trusted server. Disconnect it before saving.");
      const code=node("textarea","wide");code.rows=12;code.dir="ltr";code.spellcheck=false;
      code.maxLength=131072;code.value=original;
      const forbidden=["outbounds","inbounds","routing","api","dns","policy","stats"];
      const validate=()=>{
        let valid=false;
        try {
          const x=JSON.parse(code.value);
          valid=!!x&&typeof x==="object"&&!Array.isArray(x)&&!!x.protocol&&!!x.settings&&!forbidden.some(k=>k in x);
        }catch{}
        $("sheet-error").textContent=valid?"":"Invalid outbound";
        save.disabled=!valid;
        return valid;
      };
      const save=action("Save changes",async()=>{
        if(!validate())return;
        if(await submit("editOutbound",{id:s.id,data:code.value},"Changes saved"))delays.delete(s.id);
      },"primary");
      const tools=node("div","tools");
      tools.append(
        action("Format JSON",()=>{
          try{code.value=JSON.stringify(JSON.parse(code.value),null,2);validate();}
          catch{$("sheet-error").textContent=i18n.tr("Invalid outbound");}
        },"plain"),
        action("Reset",()=>{code.value=original;validate();},"plain"),
        action("Copy JSON",async()=>{
          try{await navigator.clipboard.writeText(code.value);notice("Copied");}
          catch{notice("Copy failed");}
        },"plain")
      );
      code.oninput=validate;
      el.append(code,tools,save);
    });
  }
  option(area,"Data budget","Set a limit or reset usage",()=>budgetDialog(s));
  option(area,"Server health","Latency, jitter and reliability",async()=>{
    const el=panel(s.name,"Server health");
    const summaryBox=node("div","stack");
    summaryBox.append(healthRow(await invoke("server_health",{id:s.id})));
    const probeOut=node("p","note","");
    const note=node("p","note","Application probe loss (not ICMP). Avoids background polling.");
    const probeBtn=action("Run 5 probes",async()=>{
      if(model.preferences.ultraLowUsage||privacyEnabled()){
        probeOut.textContent=i18n.tr("Test unavailable");return;
      }
      probeBtn.disabled=true;
      const samples=[];let missed=0;
      try{
        for(let i=0;i<5;i++){
          if(!el.isConnected||!$("sheet").open||privacyEnabled())return;
          probeOut.textContent=(i+1)+"/5…";
          const ms=await invoke("ping",{id:s.id});
          if(typeof ms==="number"&&ms>=0)samples.push(ms);
          else missed++;
          if(i<4)await new Promise(r=>setTimeout(r,200));
        }
        const loss=Math.round((missed/5)*100);
        if(samples.length){
          const avg=Math.round(samples.reduce((a,b)=>a+b,0)/samples.length);
          let jitter=0;
          if(samples.length>1){
            let sum=0;for(let i=1;i<samples.length;i++)sum+=Math.abs(samples[i]-samples[i-1]);
            jitter=Math.round(sum/(samples.length-1));
          }
          probeOut.textContent=avg+" ms · Jitter "+jitter+" ms · Loss "+loss+"%";
        }else probeOut.textContent="Loss 100% · No reply";
        summaryBox.replaceChildren(healthRow(await invoke("server_health",{id:s.id})));
      }catch{if(el.isConnected)probeOut.textContent=i18n.tr("Test unavailable");}
      finally{probeBtn.disabled=false;}
    },"primary");
    probeBtn.disabled=!!model.preferences.ultraLowUsage||privacyEnabled();
    el.append(summaryBox,probeOut,note,probeBtn);
    el.append(action("Clear history",async()=>{
      if(await ask("Clear this server’s measurements?","Clear")){
        await invoke("clear_server_health",{id:s.id});$("sheet").close();
      }
    }));
  });
  if(!s.locked){
    option(area,"Share","QR code or link",async()=>{
      const el=panel("Share server","Anyone with the code or link can use this configuration.");
      const data=await invoke("export_server",{id:s.id});
      if(data.qr){const img=node("img","qr");img.src=data.qr;img.alt="Configuration for "+s.name;el.append(img);}
      else el.append(node("p","","This configuration is too long for a QR code."));
      el.append(action("Copy link",async()=>{await navigator.clipboard.writeText(data.shareLink);$("sheet").close();notice("Configuration copied");},"primary"));
    });
    option(area,"Duplicate","Create an independent copy",()=>submit("duplicateServer",{id:s.id},"Server duplicated"));
  }
  area.append(action("Delete server",async()=>{
    if(await ask("Delete "+s.name+"?","Delete"))await submit("remove",{id:s.id});
  },"plain remove"));
}
function editor(s){
  const area=panel("Edit server",isLive()&&model.selected===s.id?"Saving reconnects this server.":"");
  const fields={};
  const proxy=s.protocol==="http"||s.protocol==="socks";
  const account=proxy?{username:"Username",password:"Password"}:{};
  for(const [key,title] of Object.entries({name:"Name",host:"Host",port:"Port",...account,sni:"Server name (SNI)",fingerprint:"TLS fingerprint",notes:"Notes",tags:"Tags"}))
    fields[key]=field(area,title,s[key],{port:"number",password:"password"}[key]||"text");
  area.append(node("p","note","Separate tags with spaces"));
  const validate=()=>{
    const ok=!!fields.name.value.trim()&&!!fields.host.value.trim()&&!/\s/.test(fields.host.value.trim())&&
      Number.isInteger(fields.port.valueAsNumber)&&fields.port.valueAsNumber>=1&&fields.port.valueAsNumber<=65535;
    $("sheet-error").textContent=ok?"":"Enter a name, host and port between 1 and 65535.";
    area.querySelector(".primary").disabled=!ok;
  };
  for(const field of Object.values(fields))field.oninput=validate;
  area.append(action("Save changes",async()=>{
    const edit={id:s.id};
    for(const [key,el] of Object.entries(fields))edit[key]=key in account?el.value:el.value.trim();
    edit.port=Number(edit.port);
    if(!edit.name||!edit.host||!Number.isInteger(edit.port)||edit.port<1||edit.port>65535)
      throw Error("Enter a name, host and port between 1 and 65535.");
    if(await submit("editServer",{edit},"Changes saved"))delays.delete(s.id);
  },"primary"));
}
function budgetLine(b){
  const fill=Math.min(100,Math.floor(b.usedBytes*100/Math.max(1,b.limitBytes)));
  const line=node("div","budget"+(fill>=80?" warning":""));
  const bar=node("progress");bar.max=100;bar.value=fill;
  bar.setAttribute("aria-label","Budget used");
  line.append(node("b","",bytes(b.usedBytes)+" of "+bytes(b.limitBytes)+" · "+fill+"%"),bar);
  return line;
}
async function budgetDialog(s){
  const area=panel("Data budget",s.name+" · Warn at 80% and disconnect at 100%. Usage accumulates until reset.");
  const b=(await invoke("list_budgets"))[s.id];
  if(b)area.append(budgetLine(b));
  if(model.preferences.ultraLowUsage)area.append(node("p","warning","Tracking and enforcement are paused in Ultra Low Usage."));
  const mb=field(area,"Limit in MB",b?b.limitBytes/1048576:100,"number");
  const toggle=node("label","tools switch"), check=node("input");
  check.type="checkbox"; check.checked=b?.enabled??true;toggle.append(check,"Enforce budget");area.append(toggle);
  area.append(action("Save budget",async()=>{
    const limitMb=Number(mb.value);
    if(!Number.isSafeInteger(limitMb)||limitMb<=0||limitMb>1000000000)throw Error("Use a positive whole number of MB up to 1 billion.");
    await submit("setDataBudget",{serverId:s.id,limitMb,enabled:check.checked},"Budget saved");
  },"primary"));
  if(b)area.append(action("Reset usage",async()=>{
    if(await ask("Reset usage for "+s.name+"?","Reset usage"))await submit("resetDataBudget",{serverId:s.id});
  },"plain"));
}
function dnsEditor(dns){
  const area=panel(dns?"Edit DNS":"Add DNS","Enter IPv4 or IPv6 addresses. The secondary server is optional.");
  const name=field(area,"Name",dns?.name), address=field(area,"Primary server",dns?.address);
  const secondary=field(area,"Secondary server",dns?.secondary);
  name.maxLength=64;
  address.placeholder="1.1.1.1";
  secondary.placeholder="1.0.0.1";
  area.append(action("Save DNS",()=>submit("saveDns",{dns:{id:dns?.id??"",name:name.value,
    address:address.value,secondary:secondary.value}},"DNS saved"),"primary"));
  name.focus();
}
async function connectDns(dns,leaveVpn=false){
  if(!await change("connectDns",{id:dns.id,leaveVpn}))return;
  const conflict=model.dnsConflict;
  if(conflict){
    if(await ask(dns.name+" can’t run together with the VPN. "+conflict.reason+
      "\n\nDisconnect the VPN and use this DNS on its own?","Disconnect VPN and use DNS"))await connectDns(dns,true);
  }else if(model.dns.vpn)notice(dns.name+" now works inside the VPN");
  else if(model.dns.active===dns.id)notice(dns.name+" is on, without the VPN");
}
function renderDns(){
  const {active,vpn,blocked}=model.dns, prefs=model.preferences;
  const alone=prefs.dnsServers.find(d=>d.id===active);
  const shared=vpn?prefs.dnsServers.find(d=>d.address===prefs.dns):null;
  $("dns-title").textContent=active?(alone?.name||"DNS")+" is on":vpn?(shared?.name||prefs.dns)+" inside the VPN":"DNS is off";
  $("dns-detail").textContent=active?"Works on its own"+(isLive()?", next to the local proxy.":", without the VPN."):
    vpn?"Your VPN is on. A DNS you choose is tested through your VPN server first.":
    "The VPN is off, so a DNS you connect works on its own.";
  $("dns-stop").hidden=!active;
  $("dns-stop").disabled=locked;
  const rows=prefs.dnsServers.map(dns=>{
    const on=dns===alone||dns===shared, reason=blocked[dns.id];
    const row=node("div","row"+(on?" selected":""));
    const badge=node("span","badge");
    badge.append(icon(on?"check":"globe"));
    const pill=node("span","pill",reason?"Without VPN only":"VPN or on its own");
    if(reason)pill.title=reason;
    const connect=action(dns===alone?"Disconnect":dns===shared?"In use":"Connect",
      ()=>dns===alone?change("disconnectDns"):connectDns(dns),on?"secondary":"primary");
    connect.disabled=locked||dns===shared;
    connect.setAttribute("aria-label",connect.textContent+" "+dns.name);
    row.append(badge,verbatim(info(dns.name,[dns.address,dns.secondary].filter(Boolean).join(" · "))),pill,connect);
    const edit=button("bare","more","Edit "+dns.name,()=>dnsEditor(dns));
    const remove=button("bare remove","trash","Delete "+dns.name,async()=>{
      if(await ask("Delete "+dns.name+"?","Delete"))change("deleteDns",{id:dns.id});
    });
    edit.disabled=remove.disabled=locked||on;
    row.append(edit,remove);
    return row;
  });
  $("dns-list").replaceChildren(...(rows.length?rows:[node("div","empty","No saved DNS servers yet")]));
}
function renderSummary(){
  const ip=draft.ipEnabled?draft.networks.length+draft.countries.length:0;
  const direct=draft.domainsEnabled?draft.direct.length:0;
  const blocked=draft.domainsEnabled?draft.blocked.length+Number(!!draft.blockAds):0;
  const apps=draft.appsEnabled&&model.preferences.tun?draft[appKey()].length:0;
  const counts={destinations:ip,domains:blocked+direct,apps};
  for(const tab of document.querySelectorAll("[data-tab]")){
    let badge=tab.querySelector("small");
    if(!badge){badge=node("small");tab.append(badge);}
    badge.textContent=counts[tab.dataset.tab];
  }
  $("active-rules").replaceChildren(node("span","result direct","Direct "+(ip+direct+(draft.onlyListed?0:apps))),
    node("span","result proxy","VPN "+(draft.onlyListed?apps:0)),node("span","result block","Blocked "+blocked));
  $("simulate").disabled=dirty();
  $("simulate").title=dirty()?"Save your edits first":"Test saved rules";
}
function simulator(){
  const area=panel("Test a route","Preview saved IP and domain rules offline. App rules, DNS lookups and country matches are excluded.");
  const target=field(area,"Domain or IP address"),output=node("div","stack");
  target.placeholder="example.org";
  const run=action("Test route",async()=>{
    output.replaceChildren();$("sheet-error").textContent="";
    const r=await invoke("simulate_route",{target:target.value.trim()});
    const label={block:"Blocked",direct:"Direct",proxy:"VPN"}[r.action];
    output.append(node("b","result "+r.action,label+" · "+r.matchedRule),node("p","",r.reason));
  },"primary");
  target.onkeydown=e=>{if(e.key==="Enter")run.click();};
  area.append(run,output);target.focus();
}
function backupDialog(restore){
  const area=panel(restore?"Restore backup":"Save encrypted backup",restore?
    "Restoring replaces servers, subscriptions, profiles, budgets and network settings.":"Keep the password safe. You’ll need it to open the file on either device.");
  const file=restore?field(area,"Backup file","","file"):null;
  if(file)file.accept=".json,application/json";
  const password=field(area,"Password","","password");
  const repeat=restore?null:field(area,"Confirm password","","password");
  area.append(action(restore?"Restore and replace":"Choose save location",async()=>{
    if(password.value.length<4)throw Error("Enter at least 4 characters.");
    if(restore){
      const f=file.files[0];
      if(!f)throw Error("Select an encrypted backup.");
      if(model.status.blocked||isLive()||["Paused","Reconnecting"].includes(model.status.phase))throw Error("Disconnect before restoring.");
      if(await ask("Replace current data with this backup?","Replace"))await submit("importBackup",{data:await f.text(),password:password.value},"Backup restored");
    }else{
      if(password.value!==repeat.value)throw Error("Passwords don’t match.");
      if(await invoke("save_backup",{password:password.value})){$("sheet").close();notice("Encrypted backup saved");}
    }
  },"primary"));
}
async function lanPanel(){
  const area=panel("LAN proxy",isLive()?"Use these endpoints on your local network.":"Connect first to use these endpoints.");
  const lan=await invoke("lan_info");
  for(const [kind,url] of [["SOCKS5",lan.socksUrl],["HTTP",lan.httpUrl]]){
    const row=node("div","between");
    row.append(info(kind,url),action("Copy",async()=>{await navigator.clipboard.writeText(url);$("sheet").close();notice("Address copied");}));
    area.append(row);
  }
}
const DAY=86400000;
/** What to show for a subscription: remaining traffic, expiry, and how urgent it is. */
function remainingTime(ms) {
  const minutes=Math.floor(ms/60000);
  if(ms>=DAY)return Math.floor(ms/DAY)+"d "+Math.floor(minutes/60)%24+"h left";
  if(minutes>=60)return Math.floor(minutes/60)+"h "+minutes%60+"m left";
  if(minutes>0)return minutes+"m left";
  return "Less than a minute left";
}
function feedDate(ms) {
  return new Date(ms).toLocaleString(i18n.lang==="fa"?"fa-IR-u-ca-persian":undefined,
    {year:"numeric",month:"short",day:"numeric",hour:"2-digit",minute:"2-digit"});
}
function feedState(name){
  const usage=model.usage?.[name];
  if(!usage)return null;
  const {usedBytes,totalBytes,expiresAtMs}=usage, left=Math.max(0,totalBytes-usedBytes);
  const until=expiresAtMs-Date.now(), synced=model.subscriptionFetchedAt?.[name];
  const spent=totalBytes>0&&!left, expired=expiresAtMs>0&&until<=0;
  const low=totalBytes>0&&usedBytes>=totalBytes*.9, soon=expiresAtMs>0&&until<=3*DAY;
  const date=expiresAtMs?new Date(expiresAtMs).toLocaleDateString(i18n.lang==="fa"?"fa-IR-u-ca-persian":undefined,{year:"numeric",month:"short",day:"numeric"}):"";
  return {
    name, urgent:spent||expired, warn:low||soon,
    percent:totalBytes?Math.min(100,Math.floor(usedBytes*100/totalBytes)):null,
    traffic:!totalBytes?bytes(usedBytes)+" used · No traffic limit":spent?"No traffic left":bytes(left)+" left of "+bytes(totalBytes),
    expiry:!expiresAtMs?"No expiry date":expired?"Expired on "+date:remainingTime(until),
    expiresAtMs, synced,
    alerts:[expired||soon?"expiry":"",spent||low?"traffic":""].filter(Boolean)
  };
}
function feedCard(state){
  const card=button("feed"+(state.urgent?" urgent":state.warn?" warn":""),null,"Show servers from "+state.name,()=>{
    $("group-filter").value=state.name;listServers();
  });
  card.removeAttribute("aria-label");
  const head=node("span","between");
  head.append(verbatim(node("b","",state.name)),node("span","feed-expiry",state.expiry));
  card.append(head);
  if(state.percent!==null){
    const bar=node("progress");bar.max=100;bar.value=state.percent;
    bar.setAttribute("aria-label","Traffic used");
    card.append(bar);
  }
  card.append(node("small","",state.traffic));
  const details=node("small","feed-times");
  if(state.expiresAtMs)details.append(node("span","","Expiry · "+feedDate(state.expiresAtMs)));
  details.append(node("span","",state.synced?"Last sync · "+feedDate(state.synced):"Last sync unknown"));
  card.append(details);
  return card;
}
function renderFeeds(filter){
  const cards=model.subscriptions.filter(name=>!filter||name===filter).map(feedState).filter(Boolean).map(feedCard);
  $("feeds").hidden=!cards.length;
  $("feeds").replaceChildren(...cards);
}
function renderFeedWarning(){
  const states=model.subscriptions.map(feedState).filter(s=>s?.warn||s?.urgent)
    .sort((a,b)=>Number(b.urgent)-Number(a.urgent));
  const banner=$("feed-warning"), worst=states[0];
  banner.hidden=!worst;
  if(!worst)return;
  banner.classList.toggle("urgent",worst.urgent);
  const text=worst.alerts.map(key=>worst[key]).join(" · ");
  const label=info(worst.name,states.length>1?text+" · "+(states.length-1)+" more":text);
  verbatim(label.firstChild);
  banner.replaceChildren(icon("clock"),label,icon("arrow"));
  banner.onclick=()=>{ go("servers");$("group-filter").value=states.length>1?"":worst.name;listServers(); };
}

// Only update visible clocks. Keep the keyboard focus and scroll position of the server list.
function refreshFeedClock(){
  if(!model || document.hidden || !model.subscriptions.length)return;
  if(page==="servers"){
    for(const card of $("feeds").children){
      const state=feedState(card.querySelector("b").textContent);
      if(!state)continue;
      const label=card.querySelector(".feed-expiry");
      if(label.textContent!==i18n.tr(state.expiry))label.textContent=state.expiry;
      card.classList.toggle("urgent",state.urgent);
      card.classList.toggle("warn",state.warn&&!state.urgent);
    }
  }
  if(page==="home")renderFeedWarning();
}
setInterval(refreshFeedClock,15000);
document.addEventListener("visibilitychange",refreshFeedClock);
addEventListener("focus",refreshFeedClock);

// Dates follow the calendar of the language.
addEventListener("languagechanged",()=>{ if(typeof model!=="undefined"&&model){renderFeeds($("group-filter").value);renderFeedWarning();} });

let copied=null, offered="", checkingClipboard=false;
function showCopied(text){
  copied=text;
  $("copied-notice").hidden=!text;
  if(!text)return;
  const lines=text.split(/\r?\n/).filter(line=>line.trim()).length;
  $("copied-label").textContent=/^\s*https?:/i.test(text)&&!text.includes("@")?"Subscription link copied":
    lines>1?"Server links copied":"Server link copied";
}
/** Offers a copied configuration once. Everything else on the clipboard stays in the native process. */
async function checkClipboard(){
  if(!model || document.hidden || checkingClipboard || locked || $("import-dialog").open)return;
  checkingClipboard=true;
  try{
    const text=await invoke("copied_config");
    if(!text)showCopied(null);
    else if(text!==offered){offered=text;showCopied(text);}
  }catch{ showCopied(null); }
  finally{checkingClipboard=false;}
}
async function importCopied(){
  if(!copied)return;
  $("import-copied").disabled=true;
  $("import-copied").textContent="Importing…";
  try{ if(await change("import",{text:copied,group:""}))showCopied(null); }
  finally{
    $("import-copied").disabled=false;
    $("import-copied").textContent="Import";
  }
}

let stagedVersion="",attemptedStage="";
const quietSetup=document.getElementById("quiet-setup");
document.getElementById("quiet-setup-row").hidden=!navigator.userAgent.includes("Windows");
quietSetup.checked=localStorage.getItem("quietSetup")==="1";
quietSetup.onchange=()=>localStorage.setItem("quietSetup",quietSetup.checked?"1":"0");
const backgroundDownload=document.getElementById("background-download");
backgroundDownload.checked=localStorage.getItem("autoStage")==="1";
backgroundDownload.onchange=()=>{
  localStorage.setItem("autoStage",backgroundDownload.checked?"1":"0");
  if(backgroundDownload.checked){attemptedStage="";stageIfNeeded();}
};
function stageIfNeeded(){
  if(!backgroundDownload.checked || !model || model.preferences.ultraLowUsage || installing ||
     !newRelease?.updateAvailable || !newRelease.canInstall || newRelease.latestVersion.includes("-") ||
     [attemptedStage,dismissedVersion,stagedVersion].includes(newRelease.latestVersion))return;
  attemptedStage=newRelease.latestVersion;
  installUpdate(newRelease,true);
}
let newRelease, installing=false, nextUpdateCheck=0, lastUpdateAttempt=0, checkingUpdates=false;
const dailyUpdateInterval=24*60*60000;
let dismissedVersion, lastLowUsageCheck=0;
try {
  dismissedVersion=localStorage.getItem("dismissedUpdate");
  lastLowUsageCheck=Number(localStorage.getItem("lastLowUsageUpdateCheck"))||0;
} catch {}

function updateProgress(p){
  if(!installing)return;
  const bar=$("update-bar"), stats=$("update-stats");
  const known=Number.isFinite(p.length)&&p.length>0;
  $("update-label").textContent=p.verifying?"Verifying update…":p.delta?"Downloading patch…":"Downloading update…";
  bar.hidden=stats.hidden=false;
  if(!known || p.verifying)bar.removeAttribute("value");
  else {bar.max=p.length;bar.value=p.received;}
  stats.textContent=(known?Math.min(100,Math.floor(p.received*100/p.length))+"%  ·  ":"")+
    bytes(p.received)+(known?" / "+bytes(p.length):"")+(p.rate?"  ·  "+speed(p.rate):"");
}
function showUpdateNotice(){
  if(!installing)$("update-bar").hidden=$("update-stats").hidden=true;
  const banner=$("update-notice");
  banner.hidden=!installing && (!newRelease?.updateAvailable || !newRelease.canInstall ||
    dismissedVersion===newRelease.latestVersion);
  if(banner.hidden)return;
  banner.toggleAttribute("data-busy",installing);
  $("update-label").textContent=installing?"Downloading update…":
    stagedVersion===newRelease.latestVersion ? i18n.tr("Ready to install")+" · "+stagedVersion :
    "KadooBerry "+newRelease.latestVersion+" is available";
  $("install-update").disabled=installing;
  $("dismiss-update").hidden=installing;
}

async function autoCheck(onReturn=false){
  if(!model || document.hidden || checkingUpdates || installing)return;
  const now=Date.now(), low=model.preferences.ultraLowUsage;
  if(low){
    if(lastLowUsageCheck>0 && now>=lastLowUsageCheck && now-lastLowUsageCheck<dailyUpdateInterval)return;
    lastLowUsageCheck=now;
    try {localStorage.setItem("lastLowUsageUpdateCheck",String(now));} catch {}
  }else if(now<(onReturn===true ? lastUpdateAttempt+60000 : nextUpdateCheck))return;
  checkingUpdates=true;
  lastUpdateAttempt=now;
  try {
    newRelease=await invoke("check_update");
    nextUpdateCheck=Date.now()+5*60000;
    showUpdateNotice();
    stageIfNeeded();
  } catch {
    nextUpdateCheck=Date.now()+60000;
  } finally {checkingUpdates=false;}
}

async function installUpdate(release,stageOnly=false){
  if(installing || !release?.canInstall)return;
  installing=true;
  if(!stageOnly && $("sheet").open)$("sheet").close();
  showUpdateNotice();
  if(!stageOnly)document.querySelector("main").scrollTop=0;
  let off;
  try {
    off=await window.__TAURI__.event?.listen("update-progress",e=>updateProgress(e.payload)).catch(()=>null);
    const result=await invoke("install_update",{version:release.latestVersion,stageOnly,quiet:quietSetup.checked&&!stageOnly});
    if(stageOnly)stagedVersion=release.latestVersion;
    else {dismissedVersion=release.latestVersion;notice(result);}
  } catch(e){if(!stageOnly)notice(String(e));}
  finally {off?.();installing=false;showUpdateNotice();}
}

async function checkUpdates(beta=false){
  const area=panel(beta?"Check beta separately":"Check for updates","Checking GitHub Releases…");
  try{
    const r=await invoke("check_update",{beta});
    area.replaceChildren(node("b","",r.updateAvailable?"Version "+r.latestVersion+" is available":"Up to date · "+r.currentVersion));
    if(beta)area.append(node("p","note","Test release. Back up before installing. Automatic checks stay on stable."));
    if(r.updateAvailable && r.canInstall) {
      area.append(action("Update",()=>installUpdate(r),"primary"));
    }
    if(r.notes){const notes=verbatim(renderMarkdown(r.notes));notes.dir="auto";area.append(notes);};
    if(r.releaseUrl)area.append(action("Copy release URL",async()=>{await navigator.clipboard.writeText(r.releaseUrl);$("sheet").close();notice("Release URL copied");}));
  }catch{area.replaceChildren(node("p","",beta?"No verified beta found. Check your connection and try again.":"Couldn’t read GitHub Releases. Check your connection and repository access."));}
}

// Network changes are detected locally. The independent origin lookup can
// complete even if the exit answers first, but never across a session change.
let routeEpoch, lastAddressCheck=0, originChecked=0, routeTimer, checkingRoute=false;
function addressSession(){
  const s=model.status;
  return [s.phase,s.connectionId??s.startedAt,model.selected,!!s.blocked,!!model.preferences.ultraLowUsage,
    !!model.preferences.killSwitch].join("|");
}
function resetRoute(clearOrigin=false){
  ++addressRequest;
  addressKey=null; originChecked=0;
  if(clearOrigin)window.routeMap?.setOrigin(null);
  maskIp();
  clearTimeout(routeTimer);
  routeTimer=setTimeout(()=>{if(model&&!locked&&!privacyEnabled()&&!document.hidden)renderAddress();},650);
}
async function checkRoute(force=false){
  if(!model || locked || privacyEnabled() || document.hidden || page!=="home" ||
    model.preferences.ultraLowUsage || checkingRoute)return;
  checkingRoute=true;
  try {
    const epoch=await invoke("network_epoch");
    const changed=routeEpoch!==undefined && epoch!==routeEpoch;
    routeEpoch=epoch;
    if(locked || privacyEnabled() || document.hidden)return;
    const age=Date.now()-lastAddressCheck;
    if(changed||force)resetRoute(false);
    else if(!addressKey || age>300000 || (addressStatus==="Unavailable" && age>45000)) {
      addressKey=null;renderAddress();
    }
  } catch {} finally {checkingRoute=false;}
}
setInterval(()=>checkRoute(),5000);
window.addEventListener("online",()=>checkRoute(true));
window.addEventListener("offline",()=>resetRoute(true));
window.addEventListener("focus",()=>checkRoute());
document.addEventListener("visibilitychange",()=>checkRoute());
navigator.connection?.addEventListener?.("change",()=>checkRoute());
let addressKey, addressRequest=0, addressValue, addressStatus="—", addressVisible=false;
function drawIp(){
  const button=$("ip-visibility"), label=addressVisible?"Hide IP address":"Show IP address";
  button.disabled=!addressValue;
  button.setAttribute("aria-pressed",String(addressVisible));
  button.setAttribute("aria-label",i18n.tr(label));
  button.title=i18n.tr(label);
  button.replaceChildren(icon(addressVisible?"eyeOff":"eye"));
  const text=addressValue ? (addressVisible ? addressValue : "••••••••") : addressStatus;
  $("ip").removeAttribute("title");
  $("ip").textContent=text;
  $("ip").classList.toggle("checking",addressStatus==="Checking…" && !addressValue);
  window.routeMap?.refresh();
  $("ip").classList.toggle("long",text.length>20);
}
function maskIp(){
  if(addressVisible){addressVisible=false;drawIp();}
  document.dispatchEvent(new Event("mask-ips"));
}
window.addEventListener("blur",maskIp);
document.addEventListener("visibilitychange",()=>{if(document.hidden)maskIp();});
document.addEventListener("click",event=>{
  if(event.target.closest("[data-go]"))maskIp();
});
addEventListener("languagechanged",()=>{if(typeof model!=="undefined"&&model)drawIp();});
const countryName=code=>i18n.country(code,catalog.find(c=>c.code===code)?.name||code);
function renderAddress(){
  const live=isLive(), down=!live&&(model.status.blocked||model.status.phase==="Reconnecting");
  const key=addressSession();
  $("leak-test").disabled=!live||locked;
  $("leak-test").title=live?"":"Connect to a server first";
  if(locked||key===addressKey)return;
  addressRequest++;
  maskIp();
  addressKey=key;
  $("ip-refresh").disabled=down;
  if(!live)originChecked=0;
  if(down){addressRequest++;showAddress("Not connected");}
  else if(model.preferences.ultraLowUsage){window.routeMap?.setOrigin(null);showAddress("Not checked");}
  else lookUpAddress(false);
}
function showAddressCountry(){
  const code=$("ip-country").dataset.code;
  $("ip-country").textContent=code?countryName(code):"";
}
addEventListener("languagechanged",()=>{if(typeof $==="function")showAddressCountry();});
function showAddress(text,found){
  $("ip-label").textContent=isLive()?"VPN IP address":"Your IP address";
  addressValue=found?.ip;
  addressStatus=found ? "—" : text;
  addressVisible=false;
  window.routeMap?.record(found);
  drawIp();
  $("ip-country").dataset.code=found?.country||"";
  showAddressCountry();
  $("ip-flag").replaceChildren(found?.country&&catalog.some(c=>c.code===found.country)?flagImage(found.country):icon("globe"));
}
async function lookUpAddress(manual=true){
  if(!model || locked || privacyEnabled() || model.status.blocked || model.status.phase==="Reconnecting")return;
  const request=++addressRequest, session=addressSession();
  const valid=()=>request===addressRequest && session===addressSession() && !privacyEnabled();
  lastAddressCheck=Date.now();
  if(isLive() && !model.preferences.ultraLowUsage &&
      !$("route-map").classList.contains("hidden-card") && localStorage.getItem("originCheck")!=="off" &&
      (manual || !originChecked || Date.now()-originChecked>=300000)){
    const origin=async retry=>{
      if(!valid() || !isLive() || document.hidden)return;
      try{
        const result=await invoke("map_origin");
        if(valid() && result?.country){
          originChecked=Date.now();
          window.routeMap?.setOrigin(result);
        }
      }catch{if(!retry && valid())setTimeout(()=>origin(true),2200);}
    };
    origin(false);
  }
  showAddress("Checking…");
  $("ip-refresh").disabled=true;
  try{
    const found=await invoke("public_ip");
    if(!valid())return;
    // The session changed on the way: this answer is about the other connection.
    if(found.vpn!==isLive()){addressKey=null;showAddress("—");}
    else showAddress(found.ip,found);
  }catch{if(valid())showAddress("Unavailable");}
  finally{if(request===addressRequest)$("ip-refresh").disabled=false;}
}

const verdicts={
  safe:["No leak found","direct"],check:["Worth a look","warn"],leak:["Leak found","block"],unknown:["No answer","warn"]
};
const leakAdvice={
  dns:{
    safe:"Your browser uses the same DNS servers as the VPN.",
    check:"Your browser uses DNS servers that the VPN does not. A secure DNS setting in the browser can cause this.",
    leak:"DNS servers in your own country handle your browser’s lookups, so they can see which sites you open.",
    unknown:"The test service saw no lookups from your browser."
  },
  webrtc:{
    safe:"Sites cannot get your real address through WebRTC.",
    check:"WebRTC shows an address that is neither the VPN’s nor one known to be yours.",
    leak:"Sites can see your real address through WebRTC. Use TUN mode, or turn WebRTC off in the browser.",
    unknown:"WebRTC is off or blocked in this browser, so it cannot reveal your address."
  }
};
function leakResult(title,kind,verdict,seen){
  const card=node("div","health"), head=node("div","between");
  if(!verdicts[verdict]||verdict==="unknown"){
    card.append(node("b","",title),node("p","note","Test unavailable"));return card;
  }
  const [label,tone]=verdicts[verdict];
  head.append(node("b","",title),node("span","result "+tone,label));
  card.append(head,node("p","note",leakAdvice[kind][verdict]));
  const addresses=node("div","stack");
  addresses.hidden=true;
  if(seen.length){
    const toggle=action("Show IP address",()=>{
      addresses.hidden=!addresses.hidden;
      toggle.textContent=i18n.tr(addresses.hidden?"Show IP address":"Hide IP address");
    },"plain");
    const hide=()=>{
      if(!card.isConnected){document.removeEventListener("mask-ips",hide);return;}
      if(!addresses.hidden){addresses.hidden=true;toggle.textContent=i18n.tr("Show IP address");}
    };
    document.addEventListener("mask-ips",hide);
    card.append(toggle,addresses);
  }
  for(const item of seen){
    const row=node("div","seen "+item.verdict);
    row.append(node("bdi","",item.ip),verbatim(node("small","",[item.country&&countryName(item.country),item.network].filter(Boolean).join(" · "))));
    addresses.append(row);
  }
  return card;
}
function leakTest(){
  const area=panel("Leak test","Checks whether your default browser reveals your real address or DNS servers while the VPN is on. A test page opens in the browser for about ten seconds.");
  const note=node("p","note","The test contacts bash.ws, Cloudflare and Google. It works best without other VPN or proxy extensions.");
  const start=action("Start test",async()=>{
    $("sheet-error").textContent="";
    const session=addressSession();
    area.querySelectorAll(".health").forEach(el=>el.remove());
    const progress=node("p","result proxy","Preparing the test…");
    progress.setAttribute("role","status");
    start.hidden=true;area.append(progress);
    let copy;
    try{
      const url=await invoke("start_leak_test");
      if(!area.isConnected||!$("sheet").open)return;
      progress.textContent="Testing in your browser…";
      copy=action("Copy test link",async()=>{await navigator.clipboard.writeText(url);notice("Link copied. Open it in your browser.");},"plain");
      area.append(copy);
      const report=await invoke("finish_leak_test");
      if(!area.isConnected||!$("sheet").open)return;
      if(session!==addressSession() || (report.dns==="unknown"&&report.webrtc==="unknown"))throw Error();
      area.querySelectorAll(".health").forEach(el=>el.remove());
      note.before(leakResult("DNS","dns",report.dns,report.dnsServers),leakResult("WebRTC","webrtc",report.webrtc,report.webrtcAddresses));
      start.textContent="Test again";
    }catch{if(area.isConnected&&$("sheet").open)$("sheet-error").textContent=i18n.tr("Test unavailable");}
    finally{progress.remove();copy?.remove();start.hidden=false;}
  },"primary");
  area.append(note,start);
}

function drawChart(data){
  const chart=$("chart"), scale=Math.min(devicePixelRatio||1,1.5), w=chart.clientWidth, h=chart.clientHeight;
  if(!w)return;
  const pw=Math.round(w*scale), ph=Math.round(h*scale);
  if(chart.width!==pw || chart.height!==ph){chart.width=pw;chart.height=ph;}
  const c=chart.getContext("2d");c.setTransform(scale,0,0,scale,0,0);c.clearRect(0,0,w,h);
  const color=key=>getComputedStyle(chart).getPropertyValue("--"+key).trim();
  c.strokeStyle=color("line");
  for(let n=0;n<4;n++){const y=4+n*(h-8)/3;c.beginPath();c.moveTo(0,y);c.lineTo(w,y);c.stroke();}
  const points=data.points;
  chart.title="";chart.onpointermove=null;
  if(!points.length)return;
  const end=points.at(-1).tsMs, span=period==="1m"?60000:period==="5m"?300000:Math.max(end-points[0].tsMs,2000);
  const max=Math.max(1,data.peakUpBps,data.peakDownBps);
  for(const [key,tone] of [["downBps","good"],["upBps","primary"]]){
    const path=new Path2D();
    let x=0,first=0,prevX=0,prevY=0;
    points.forEach((v,i)=>{
      x=w-(end-v.tsMs)*w/span;
      const y=h-4-v[key]/max*(h-10);
      if(!i){path.moveTo(x,y);first=x;}else {
        const mid=(prevX+x)/2;
        path.bezierCurveTo(mid,prevY,mid,y,x,y);
      }
      prevX=x;prevY=y;
    });
    c.strokeStyle=color(tone);c.lineWidth=2;c.lineJoin="round";c.stroke(path);
    path.lineTo(x,h);path.lineTo(first,h);path.closePath();
    const fill=c.createLinearGradient(0,0,0,h);
    fill.addColorStop(0,color(tone)+"35");fill.addColorStop(1,color(tone)+"04");
    c.fillStyle=fill;c.fill(path);
  }
  chart.onpointermove=e=>{
    const f=(e.clientX-chart.getBoundingClientRect().left)/w;
    const time=end-(1-f)*span;
    const point=points.reduce((p,v)=>Math.abs(v.tsMs-time)<Math.abs(p.tsMs-time)?v:p);
    chart.title=new Date(point.tsMs).toLocaleTimeString()+" · ↓ "+speed(point.downBps)+" · ↑ "+speed(point.upBps);
  };
}
function updateRate(el, value){
  const before=el.dataset.rate;
  el.dataset.rate=value??"";
  el.textContent=value==null?"—":speed(value);
  if(before && before!==el.dataset.rate && !model.preferences.ultraLowUsage && !matchMedia("(prefers-reduced-motion: reduce)").matches){
    el.animate([{opacity:.55,transform:"translateY(2px)"},{opacity:1,transform:"none"}],{duration:220});
  }
}
async function refreshMeter(){
  const req=++chartRequest;
  const paused=model.status.phase==="Paused"&&model.status.resumeAtMs;
  const low=model.preferences.ultraLowUsage;
  $("timed-pause").hidden=!paused&&!low;
  $("timed-pause").textContent=paused?"Resuming in "+clockText(model.status.pauseRemainingSec||0):"Ultra Low Usage · Tests and data budgets are paused";
  const b=model.budget;
  $("home-budget").hidden=!b?.enabled||low;
  if(b?.enabled&&!low){
    $("home-budget").replaceChildren(budgetLine(b),icon("arrow"));
    $("home-budget").onclick=()=>budgetDialog(current()).catch(message);
  }
  $("meter").hidden=!isLive()||low;
  if($("meter").hidden)return;
  try{
    const data=await invoke("traffic_history",{range:period});
    if(req!==chartRequest||page!=="home")return;
    const last=data.points.at(-1);
    updateRate($("rx"),last?.downBps);
    updateRate($("tx"),last?.upBps);
    $("totals").textContent="Session · ↓ "+bytes(data.totalDownBytes)+"  ↑ "+bytes(data.totalUpBytes);
    $("peaks").textContent=last?"Peak · ↓ "+speed(data.peakDownBps)+"  ↑ "+speed(data.peakUpBps):"Waiting for traffic";
    drawChart(data);
  }catch(e){$("peaks").textContent="Traffic unavailable";}
}
function healthRow(h){
  const row=node("div","health");
  const measured=h.attempts>0||h.samples.length>0;
  const ms=v=>v==null?"—":v+" ms";
  const head=node("div","between");
  head.append(verbatim(node("b","",h.serverName)),node("span","result proxy",measured?h.reliabilityScore+"/100":"No data"));
  row.append(head);
  if(!measured){row.append(node("p","note","Connect or run a latency test to start."));return row;}
  const trace=node("div","trace");
  for(const sample of h.samples){
    const bar=node("progress",sample.ok?"":"miss");
    bar.max=Math.max(h.maxMs||1,1);bar.value=sample.ok?Math.max(sample.ms,1):bar.max;
    bar.title=(sample.ok?ms(sample.ms):"Timeout")+" · "+new Date(sample.tsMs).toLocaleTimeString();
    trace.append(bar);
  }
  if(h.samples.length)row.append(trace,node("small","","Missed probes · "+Math.floor(100*h.samples.filter(s=>!s.ok).length/h.samples.length)+"%"));
  row.append(node("p","note","Average "+ms(h.avgMs)+" · Jitter "+ms(h.jitterMs)+" · Min "+ms(h.minMs)+" · Max "+ms(h.maxMs)),
    node("small","",h.attempts?h.successes+" of "+h.attempts+" connections succeeded · "+h.successRate+"%":"No connection attempts"));
  return row;
}
async function activityView(clear=false){
  const id=++activityRequest, raw=activity==="raw", health=activity==="health";
  pressed("[data-activity]","activity",activity);
  $("events").hidden=raw;$("raw").hidden=!raw;
  syncThumbs();
  if(clear&&!await ask("Clear "+(raw?"log entries":health?"all health measurements":"the timeline")+"?","Clear"))return;
  if(raw)return readLog(clear);
  try{
    if(clear)await invoke(health?"clear_server_health":"clear_timeline");
    const rows=health?await invoke("server_health"):await invoke("timeline",{limit:200});
    if(id!==activityRequest)return;
    const out=document.createDocumentFragment();
    if(!rows.length)out.append(node("p","empty",health?"Add a server to measure its health.":"Connection events will appear here."));
    for(const entry of rows){
      if(health){out.append(healthRow(entry));continue;}
      const row=node("div","event "+entry.kind);
      const time=new Date(entry.tsMs);
      row.append(node("time","",time.toLocaleTimeString()),info(entry.kind.replaceAll("_"," ")+" · "+entry.serverName,entry.detail));
      row.title=time.toLocaleString();out.append(row);
    }
    $("events").replaceChildren(out);
  }catch(e){notice(String(e));}
}
let qualitySession="",qualityBusy=false;
function renderTests(){
  const live=isLive(), low=model.preferences.ultraLowUsage;
  const session=addressSession();
  if(session!==qualitySession||page!=="tests")$("quality-result").replaceChildren();
  qualitySession=session;
  $("test-access").textContent=!live?"Connect to a server first.":low?"Disabled while saving data":"";
  $("tests-leak").disabled=!live;
  $("speed-test").disabled=$("path-test").disabled=!live||low;
  for(const b of document.querySelectorAll("[data-check]"))b.disabled=!live||low||qualityBusy;
}
function setupTests(){
$("tests-leak").onclick=()=>leakTest();
for(const b of document.querySelectorAll("[data-check]"))b.onclick=async()=>{
  if(qualityBusy||!isLive()||privacyEnabled())return;
  const session=addressSession(),service=b.dataset.check,box=$("quality-result");
  const valid=()=>page==="tests"&&session===addressSession()&&!privacyEnabled();
  qualityBusy=true;renderTests();box.replaceChildren(node("span","note","Testing…"));
  try{
    const result=await invoke("quality_check",{service});
    if(!valid())return;
    box.replaceChildren();
    const row=(label,value)=>{
      const line=node("div","between");
      line.append(node("span","",label),node("strong","",value));box.append(line);
    };
    if(service!=="quality")row(service,"Reachable");
    else{
      if(result.country)row("Exit country",countryName(result.country));
      const expected=serverCountry(current()?.name||"");
      if(expected&&result.country&&expected!==result.country)box.append(node("p","note","Exit country differs from the server label."));
      box.append(node("p","note",result.stable?"Same IP across three checks":"IP changed during the test"));
      row("Median response",result.median+" ms");
      row("Variation",result.variation+" ms");
    }
  }catch{if(valid())box.replaceChildren(node("p","note","Test unavailable"));}
  finally{qualityBusy=false;renderTests();}
};
}
let lastConfiguredDns;
function renderDashboard(){
  const resolver=[model.preferences.dns,!!model.preferences.vpnDoq,!!model.preferences.vpnDoh].join("/");
  if(lastConfiguredDns!==undefined && lastConfiguredDns!==resolver &&
     localStorage.getItem("dns-warning")==="1"&&!privacyEnabled())
    notice("Tunnel DNS changed. Review DNS settings.");
  lastConfiguredDns=resolver;
  const prefs=model.preferences;
  showUpdateNotice();
  $("network-probe").hidden=!navigator.userAgent.includes("Windows") || isLive() || model.status.blocked || prefs.ultraLowUsage;
  renderTests();
  $("noHistory").checked=!!prefs.noHistory;
  if(prefs.noHistory){logEntries=[];$("lines").replaceChildren();}
  for(const key of ["ultraLowUsage","autoFailover","systemProxy"])$(key).checked=!!prefs[key];
  $("subAutoRefreshHours").value=prefs.subAutoRefreshHours||0;
  $("autoFailover").disabled=$("subAutoRefreshHours").disabled=prefs.ultraLowUsage;
  $("systemProxy").disabled=!!prefs.tun;
  $("mini").hidden=$("profiles").hidden=page!=="home";
  if(page==="home"){
    const server=current();
    $("current").querySelector(".badge").replaceChildren(serverFlag(server?.name||"")||icon("globe"));
    if(server)$("server-name").textContent=cleanLabel(server.name);
    renderFeedWarning();
    refreshMeter();
  }
}
function setupDashboard(){
  setupTests();
  $("path-test").onclick=()=>{
    const area=panel("Connection test","Measures tunnel setup, certificate verification and the first HTTP response from Cloudflare.");
    const results=node("div","stack");
    const start=action("Start test",async()=>{
      const session=addressSession();
      start.disabled=true;results.replaceChildren(node("p","note","Testing…"));
      try{
        const values=await invoke("path_test");
        results.replaceChildren();
        if(session!==addressSession()){results.append(node("p","note","The connection changed. Try again."));return;}
        const stages=["TCP + CONNECT","TLS","HTTP"];
        for(let i=0;i<3;i++){
          const row=node("div","between");
          row.append(node("span","",stages[i]),node("strong","",values[i]===null?"Failed":values[i]+" ms"));
          results.append(row);
          if(values[i]===null)break;
        }
      }catch{results.replaceChildren(node("p","note","Connection test failed"));}
      finally{start.disabled=false;}
    },"primary");
    area.append(results,start);
  };
  $("network-probe").onclick=()=>{
    const area=panel("Network path","Uses system ICMP to Cloudflare (1.1.1.1) outside KadooBerry. Routers may ignore probes. Results stay here.");
    const result=verbatim(node("pre","",""));
    let stopped=false;
    $("sheet").addEventListener("close",()=>{stopped=true;},{once:true});
    const buttons=["ICMP packet loss","Trace route","Check MTU"].map((label,mode)=>action(label,async()=>{
      buttons.forEach(b=>b.disabled=true);
      const sizes=mode===2?[1280,1360,1400,1420,1450,1492,1500]:Array(mode===1?16:5).fill(0);
      let received=0,max=0;
      result.textContent="";
      try{
        for(let i=0;i<sizes.length;i++){
          if(stopped||!area.isConnected||!$("sheet").open||document.hidden||privacyEnabled())return;
          const [reply,hop]=await invoke("network_echo",{ttl:mode===1?i+1:64,size:sizes[i]});
          if(reply){received++;max=sizes[i];}
          if(mode===1){
            result.textContent+=(i+1)+"   "+(hop||"*")+"\n";
            if(reply)break;
          }else result.textContent=(i+1)+"/"+sizes.length;
          if(i+1<sizes.length)await new Promise(r=>setTimeout(r,250));
        }
        if(mode===0)result.textContent=i18n.tr(label)+" · "+(100-received*20)+"%";
        if(mode===2)result.textContent=i18n.tr("Largest acknowledged IPv4 packet")+" · "+(max||"—");
      }catch{result.textContent=i18n.tr("Test unavailable");}
      finally{buttons.forEach(b=>b.disabled=false);}
    }));
    area.append(...buttons,result);
  };
  $("speed-test").onclick=()=>{
    const area=panel("Speed test","Uses about 5 MB through the current tunnel. Measures a 4 MB download and a 1 MB upload to Cloudflare, including connection time.");
    const result=node("strong");
    area.append(result,action("Start test",async()=>{
      const session=addressSession();
      const valid=()=>Boolean($("sheet").open&&area.isConnected&&session===addressSession()&&isLive());
      result.textContent="Testing…";
      try{
        const down=await invoke("speed_sample",{upload:false});
        if(!valid())return;
        result.textContent="↓ "+down.toFixed(1)+" Mbps";
        const up=await invoke("speed_sample",{upload:true});
        if(!valid())return;
        result.textContent+="    ↑ "+up.toFixed(1)+" Mbps";
      }catch{if(valid())result.textContent="Speed test failed";}
    },"primary"));
  };
  $("noHistory").onchange=()=>configure({noHistory:$("noHistory").checked});
  $("report").onclick=()=>{
    const area=panel("Data & diagnostics","Server settings and activity stay on this device. Updates contact GitHub. Public IP checks use Cloudflare or Amazon. Subscriptions and tests contact their configured endpoints.");
    const p=model.preferences;
    const text=["KadooBerry "+$("app-version").textContent+" / Desktop",
      "Mode = "+(p.tun?"TUN":"Proxy"),"Phase = "+model.status.phase,
      "Servers = "+model.servers.length,"Subscriptions = "+model.subscriptions.length,
      "Kill switch = "+!!p.killSwitch,"Low usage = "+!!p.ultraLowUsage,"History paused = "+!!p.noHistory].join("\n");
    area.append(node("p","note","This report excludes addresses, server names, credentials and logs. It is copied locally."),
      verbatim(node("pre","",text)),action("Copy diagnostics",async()=>{
        await navigator.clipboard.writeText(text);$("sheet").close();notice("Copied");
      },"primary"));
  };
  $("ip-visibility").onclick=()=>{
    if(addressValue){addressVisible=!addressVisible;drawIp();}
  };
  $("import-copied").onclick=importCopied;
  $("dismiss-copied").onclick=()=>showCopied(null);
  window.addEventListener("focus",checkClipboard);
  $("install-update").onclick=()=>installUpdate(newRelease);
  $("dismiss-update").onclick=()=>{
    dismissedVersion=newRelease.latestVersion;
    try { localStorage.setItem("dismissedUpdate",dismissedVersion); } catch {}
    showUpdateNotice();
  };
  document.addEventListener("visibilitychange",()=>autoCheck(true));
  window.addEventListener("focus",()=>autoCheck(true));
  window.addEventListener("online",()=>autoCheck(true));
  setInterval(autoCheck, 60000);
  invoke("core_version").then(v=>{$("core-version").textContent="Xray-core "+v;$("core-version").hidden=false;}).catch(()=>{});
  $("sheet").onclose=()=>{if(!$("sheet").open)$("sheet-body").replaceChildren();};
  $("close-sheet").onclick=()=>$("sheet").close();
  window.__TAURI__.app.getVersion().then(v=>{$("app-version").textContent=v;}).catch(()=>{});
  const mini=async()=>{
    $("mini").disabled=true;
    try{await invoke("toggle_mini_window");}finally{$("mini").disabled=false;}
  };
  for(const [id,fn] of Object.entries({profiles,mini,"ip-refresh":lookUpAddress,"leak-test":leakTest,lan:lanPanel,
    simulate:simulator,updates:()=>checkUpdates(false),"beta-updates":()=>checkUpdates(true),backup:()=>backupDialog(false),restore:()=>backupDialog(true)}))
    $(id).onclick=()=>Promise.resolve().then(fn).catch(message);
  for(const key of ["ultraLowUsage","autoFailover","systemProxy"])$(key).onchange=()=>configure({[key]:$(key).checked});
  $("subAutoRefreshHours").onchange=()=>configure({subAutoRefreshHours:Number($("subAutoRefreshHours").value)});
  $("block-ads").onchange=()=>{draft.blockAds=$("block-ads").checked;renderHint();};
  document.querySelectorAll("[data-activity]").forEach(b=>b.onclick=()=>{activity=b.dataset.activity;activityView();});
  document.querySelectorAll("[data-range]").forEach(b=>b.onclick=()=>{
    period=b.dataset.range;pressed("[data-range]","range",period);refreshMeter();
  });
  document.querySelectorAll("[data-tab]").forEach(tab=>tab.append(node("small")));
}
