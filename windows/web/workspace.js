"use strict";
(() => {
  const privacy=$("privacy");
  if(navigator.userAgent.includes("Macintosh")){
    $("udp-priority-row").hidden=$("udp-priority-note").hidden=true;
    document.querySelector('[data-mode="tun"]').hidden=true;
    $("modes").style.gridTemplateColumns="repeat(3,minmax(0,1fr))";
  }
  $("hotkey-row").hidden=!navigator.userAgent.includes("Windows");
  function privacyLabel(){
    invoke("tray_privacy",{hidden:privacyEnabled()}).catch(()=>{});
    privacy.setAttribute("aria-pressed",String(privacyEnabled()));
    privacy.replaceChildren(icon(privacyEnabled()?"eye":"eyeOff"),
      i18n.tr(privacyEnabled()?"Exit privacy mode":"Privacy mode"));
  }
  privacyLabel();
  addEventListener("languagechanged",privacyLabel);
  privacy.onclick=async()=>{
    if(!model || locked)return;
    if(page!=="home")await go("home");
    if(page!=="home")return;
    const enabled=!privacyEnabled();
    resetRoute();
    maskIp();
    document.documentElement.classList.toggle("private",enabled);
    localStorage.setItem("privacy",enabled?"1":"0");
    privacyLabel();
    $("notice").hidden=true;
    render();
  };
  let sync=null;
  function setSync(next,status){
    sync=next;
    $("stop-sync").hidden=!next;
    $("sync-state").textContent=status?i18n.tr(status):"";
  }
  $("stop-sync").onclick=()=>setSync(null,"");
  const strongTag=tag=>typeof tag==="string" && /^"[\x21\x23-\x7e\x80-\xff]*"$/.test(tag);
  setInterval(async()=>{
    const current=sync;
    if(!current||current.busy||locked||!model||document.hidden||privacyEnabled()||
       model.preferences.ultraLowUsage||model.status.blocked||model.status.phase!=="Disconnected")return;
    current.busy=true;
    const upload=model.revision!==current.revision;
    try{
      const response=await invoke("webdav_backup",{...current.account,upload,inspect:!upload,expected:current.tag});
      if(current!==sync)return;
      if(!strongTag(response.etag)||(!upload&&response.etag!==current.tag)){
        setSync(null,"Remote backup changed. Sync stopped.");
        notice("Remote backup changed. Review via Encrypted cloud backup.");
        return;
      }
      current.tag=response.etag;
      if(upload)current.revision=response.revision;
      setSync(current,"Session sync enabled");
    }catch(e){
      if(current!==sync)return;
      if(String(e).includes("Remote backup changed"))setSync(null,"Remote backup changed. Sync stopped.");
      else setSync(current,"Sync paused");
    }finally{current.busy=false;}
  },300000);
  $("webdav").onclick=()=>{
    if(sync){notice("Stop sync before another transfer.");return;}
    const area=panel("Encrypted cloud backup","Use a trusted HTTPS WebDAV file URL. The account and backup passwords are separate and are not saved.");
    const endpoint=field(area,"WebDAV file URL","","url");
    const username=field(area,"Username"),secret=field(area,"App password","","password");
    const key=field(area,"Backup password","","password");
    const confirm=field(area,"Confirm password","","password");
    const label=node("label","tools switch"),auto=node("input");
    auto.type="checkbox";label.append(auto,node("span","","Sync changes this session"));area.append(label,
      node("p","note","After transfer, keep passwords in memory. Every five minutes while open and disconnected, upload changes or stop if the remote file changed. Requires WebDAV with strong ETags."));
    $("sheet").addEventListener("close",()=>{key.value=confirm.value=secret.value=username.value=endpoint.value="";},{once:true});
    let busy=false;
    const transfer=async upload=>{
      if(busy)return;
      if(upload && [...key.value].length<12)throw Error(i18n.tr("Use at least 12 characters."));
      if(upload && key.value!==confirm.value)throw Error(i18n.tr("Passwords don’t match."));
      if(!upload && (model.status.blocked || !["Disconnected","Connection failed"].includes(model.status.phase)))throw Error(i18n.tr("Disconnect before restoring."));
      const warning=upload?"Replace the encrypted file on this server?":"Replace current data with this backup?";
      if(!await ask(warning,"Replace") || !area.isConnected)return;
      busy=true;
      try{
        const account={endpoint:endpoint.value.trim(),username:username.value,secret:secret.value,password:upload?key.value:""};
        const watch=auto.checked;
        const {data,etag,revision}=await invoke("webdav_backup",{...account,upload});
        if(!area.isConnected||!$("sheet").open)return;
        if(upload){
          if(watch&&strongTag(etag))setSync({account,tag:etag,revision},"Session sync enabled");
          $("sheet").close();
          notice(watch&&!strongTag(etag)?"Backup uploaded. Sync needs a strong ETag.":"Backup uploaded");
        }
        else {
          if(model.status.blocked || !["Disconnected","Connection failed"].includes(model.status.phase))throw Error("Disconnect before restoring.");
          const password=key.value;
          if(await submit("importBackup",{data,password},"Backup restored") && watch){
            if(strongTag(etag)&&[...password].length>=12)setSync({account:{...account,password},tag:etag,revision:model.revision},"Session sync enabled");
            else setSync(null,"Sync needs a strong ETag and a 12-character password.");
          }
        }
      }finally{busy=false;}
    };
    area.append(action("Upload backup",()=>transfer(true),"primary"),action("Restore and replace",()=>transfer(false)));
  };
  $("local-control").onclick=async()=>{
    const area=panel("Browser & local control","Allows connection controls on this computer for up to eight hours. Privacy mode pauses access. Keep the pairing code private.");
    const load=async(actionName)=>{
      const result=await invoke("local_control",{action:actionName});
      if(!area.isConnected)return;
      area.querySelectorAll("button,label,.endpoint").forEach(n=>n.remove());
      if(result.port){
        area.append(node("code","endpoint","127.0.0.1:"+result.port));
        if(result.pair){
          const box=field(area,"Pairing code",result.pair,"password");
          box.readOnly=true;
          area.append(action("Copy pairing code",async()=>{await navigator.clipboard.writeText(result.pair);notice("Copied");}));
        }
        area.append(action("Replace pairing code",()=>load("start")),action("Stop",()=>load("stop")));
      }else area.append(action("Start local control",()=>load("start"),"primary"));
    };
    try{await load("status");}catch(e){message(e);}
  };
  for(const name of ["hourly-clear","dns-warning"]){
    const box=$(name);
    box.checked=localStorage.getItem(name)==="1";
    box.onchange=()=>localStorage.setItem(name,box.checked?"1":"0");
  }
  setInterval(async()=>{
    if(!model || !$("hourly-clear").checked)return;
    try{
      await call("log",{clear:true});
      await invoke("clear_timeline");
      logEntries=[];$("lines").replaceChildren();
    }catch{notice("Could not clear activity");}
  },3600000);
  const originCheck=$("origin-check");
  originCheck.checked=localStorage.getItem("originCheck")!=="off";
  originCheck.onchange=()=>{
    localStorage.setItem("originCheck",originCheck.checked?"on":"off");
    resetRoute();
  };
  const groups = [...document.querySelectorAll("#settings details")];
  const filter = $("find-settings");
  const matchesText = (text,term) => text.toLowerCase().includes(term.trim().toLowerCase());
  function search() {
    for(const group of groups){
      group.hidden=!matchesText(group.textContent,filter.value);
      if(group.hidden)group.open=false;
    }
  }
  filter.oninput=search;
  for(const group of groups)group.addEventListener("toggle",()=>{
    if(group.open){
      for(const other of groups)if(other!==group)other.open=false;
      group.scrollIntoView({block:"nearest"});
      syncThumbs();
    }
  });

  function commands(){
    if(privacyEnabled() || !model || locked || document.querySelector("dialog[open]"))return;
    const area=panel("Quick search");
    const input=field(area,"Search pages and settings","","search");
    const list=node("div","stack");
    area.append(list);
    function results(){
      list.replaceChildren();
      for(const [key,title] of Object.entries(titles)){
        if(!matchesText(title+" "+i18n.tr(title),input.value))continue;
        option(list,title,"",()=>{ $("sheet").close();go(key); });
      }
      for(const group of groups){
        if(!matchesText(group.textContent,input.value))continue;
        const name=group.querySelector("summary strong").textContent;
        option(list,name,i18n.tr("Settings"),async()=>{
          $("sheet").close();
          await go("settings");
          if(page!=="settings")return;
          filter.value="";search();
          group.open=true;
          group.querySelector("summary").focus();
        });
      }
      if(input.value.trim())for(const server of model.servers.filter(s=>
        matchesText([s.name,s.group,s.protocol,s.notes,s.tags].join(" "),input.value)).slice(0,12)){
        option(list,server.name,server.protocol,async()=>{
          $("sheet").close();$("server-search").value=server.name;
          for(const key of ["country-filter","protocol-filter","group-filter","tag-filter"])$(key).value="";
          favorites=false;await go("servers");
        });
      }
      if(!list.childElementCount)list.append(node("p","","No results"));
    }
    input.oninput=results;
    input.onkeydown=e=>{
      if(e.key==="Enter"){e.preventDefault();list.querySelector("button")?.click();}
      if(e.key==="ArrowDown")list.querySelector("button")?.focus();
    };
    results();input.focus();
  }
  $("commands").onclick=commands;
  addEventListener("keydown",e=>{
    if((e.ctrlKey||e.metaKey) && e.code==="KeyK"){e.preventDefault();commands();}
  });

  let tokens;
  const root=document.documentElement;
  function applyStyle(){
    const dark=root.dataset.theme==="dark", key=localStorage.getItem("accent")||"Berry";
    const hue=Math.min(359,Math.max(0,Number(localStorage.getItem("hue"))||0));
    const accent=key==="Custom"?"hsl("+hue+" 65% "+(dark?78:30)+"%)":tokens?.accents[key]?.[dark?1:0];
    if(accent)root.style.setProperty("--primary",accent);
    root.style.setProperty("--tonal","color-mix(in srgb,var(--primary) "+(dark?"18":"11")+"%,var(--surface))");
    const zoom=Number(localStorage.getItem("scale"));
    document.body.style.zoom=tokens?.textScale.includes(zoom)?String(zoom/100):"1";
    root.dataset.logo=localStorage.getItem("logo")||"auto";
    root.classList.toggle("simple",localStorage.getItem("simple")==="1");
  }
  window.applyStyle=applyStyle;
  fetch("i18n/tokens.json").then(r=>r.json()).then(data=>{tokens=data;applyStyle();}).catch(()=>{});
  $("style-options").onclick=()=>{
    if(!tokens)return;
    const area=panel("Color & text size"),accents=node("div","tools"),sizes=node("div","tools");
    const set=(k,v)=>{localStorage.setItem(k,v);applyStyle();};
    const hue=node("input","wide");hue.type="range";hue.min=0;hue.max=359;hue.value=localStorage.getItem("hue")||260;
    hue.setAttribute("aria-label",i18n.tr("Custom"));
    hue.oninput=()=>set("hue",hue.value);
    function update(){
      for(const b of accents.children)b.setAttribute("aria-pressed",String(b.dataset.key===(localStorage.getItem("accent")||"Berry")));
      for(const b of sizes.children)b.setAttribute("aria-pressed",String(b.dataset.key===(localStorage.getItem("scale")||"100")));
      hue.hidden=localStorage.getItem("accent")!=="Custom";
    }
    for(const key of [...Object.keys(tokens.accents),"Custom"]){
      const b=action(key,()=>{set("hue",hue.value);set("accent",key);update();});b.dataset.key=key;
      if(key!=="Custom")b.style.borderInlineStart="7px solid "+tokens.accents[key][root.dataset.theme==="dark"?1:0];
      accents.append(b);
    }
    for(const n of tokens.textScale){
      const b=action(n+"%",()=>{set("scale",n);update();});b.dataset.key=n;sizes.append(b);
    }
    function toggle(label,key){
      const row=node("label","tools switch"),check=node("input");check.type="checkbox";
      check.checked=localStorage.getItem(key)==="1";
      check.onchange=()=>set(key,check.checked?"1":"0");
      row.append(check,node("span","",label));return row;
    }
    const logos=node("div","tools");
    for(const [value,label] of [["auto","Automatic"],["en","K"],["fa","ک"]]){
      const button=action(label,()=>{
        set("logo",value);showLanguage();
        for(const item of logos.children)item.setAttribute("aria-pressed",String(item===button));
      });
      button.setAttribute("aria-pressed",String(value===root.dataset.logo));
      logos.append(button);
    }
    area.append(accents,hue,node("strong","","Text size"),sizes,node("strong","","App and tray icon"),logos,toggle("Simple mode","simple"),
      node("strong","","Floating dashboard"),toggle("Show traffic first","trafficFirst"),toggle("Hide route map","hideMiniMap"),
      toggle("Hide server name","hideMiniName"),action("Reset to default",()=>{
        for(const key of ["accent","scale","hue","logo","simple","trafficFirst","hideMiniMap","hideMiniName"])localStorage.removeItem(key);
        applyStyle();showLanguage();$("sheet").close();
      }));
    update();
  };
  const planned=key=>localStorage.getItem("daily-"+key);
  $("schedule").onclick=()=>{
    const area=panel("Connection schedule","Uses local time. Traffic may go directly after disconnecting.");
    const row=node("label","tools switch"),check=node("input");
    check.type="checkbox";check.checked=planned("enabled")==="1";
    row.append(check,node("span","","Daily schedule"));area.append(row);
    const health=node("label","tools switch"),probe=node("input");
    probe.type="checkbox";probe.checked=planned("probe")==="1";
    health.append(probe,node("span","","Check favorite servers"));
    area.append(health,node("p","note","Test one favorite every 15 minutes while disconnected. Paused in Ultra Low Usage."));
    const start=field(area,"Connect at",planned("start")||"08:00","time");
    const end=field(area,"Disconnect at",planned("end")||"22:00","time");
    area.append(node("p","note","Keep KadooBerry running. Sleeping devices can miss scheduled changes."),
      action("Save",()=>{
        if(check.checked && (!start.value || !end.value || start.value===end.value))throw Error(i18n.tr("Use two different times in 24-hour format."));
        localStorage.setItem("daily-probe",probe.checked?"1":"0");
        localStorage.setItem("daily-start",start.value);localStorage.setItem("daily-end",end.value);
        localStorage.setItem("daily-enabled",check.checked?"1":"0");$("sheet").close();
      },"primary"));
  };
  let nextFavorite=0;
  setInterval(()=>{
    if(!model || planned("probe")!=="1" || locked || batch || pending.size ||
      privacyEnabled() || model.preferences.ultraLowUsage || model.status.phase!=="Disconnected")return;
    const favorites=model.servers.filter(server=>server.favorite);
    if(!favorites.length)return;
    ping(favorites[nextFavorite%favorites.length].id);
    nextFavorite=(nextFavorite+1)%favorites.length;
  },15*60000);
  let performed="";
  setInterval(()=>{
    if(!model || locked || planned("enabled")!=="1")return;
    const now=new Date(),time=now.toTimeString().slice(0,5),key=now.toDateString()+time;
    if(performed===key)return;
    performed=key;
    if(time===planned("start")&&model.selected&&["Disconnected","Failed"].includes(model.status.phase))change("connect");
    if(time===planned("end")&&(isLive()||["Paused","Reconnecting","Blocked"].includes(model.status.phase)))change("disconnect");
  },15000);
  const guideSteps=[
    ["home","Use + to import a server link or a subscription. You can do this later."],
    ["servers","Test your servers here. Find fastest selects the quickest reply."],
    ["split","Choose which apps and destinations use the tunnel. Leave the defaults to start."],
    ["home","Tap Connect when ready. Use Customize home to move or hide cards."]
  ];
  async function guide(step){
    const bar=$("guide");
    if(step<0||step===guideSteps.length){
      bar.hidden=true;
      localStorage.setItem("guideSeen","1");return;
    }
    const [target,text]=guideSteps[step];
    if(page!==target)await go(target);
    if(page!==target)return;
    bar.hidden=false;
    bar.replaceChildren(node("span","note",(step+1)+" / 4"),node("span","grow",text),
      action("Skip",()=>guide(-1),"plain"));
    if(step)bar.append(action("Back",()=>guide(step-1)));
    bar.append(action(step===3?"Done":"Next",()=>guide(step+1),"primary"));
  }
  window.startGuide=()=>{
    if(!privacyEnabled()&&!model.servers.length&&!localStorage.getItem("guideSeen"))guide(0);
  };
  $("replay-guide").onclick=()=>guide(0);
  $("home-tools").append(action("Servers",()=>go("servers")),action("Profiles",()=>$("profiles").click()),
    action("Import",openImport),action("Activity",()=>go("log")));
  const labels={readings:"Duration & latency","home-address":"IP address",meter:"Traffic history",
    "home-budget":"Data budget","connection-card":"Server","mode-card":"Connection mode","home-tools":"Quick actions"};
  const ids=Object.keys(labels);
  function preset(name){
    const order=name==="Focus"?["connection-card","readings","home-tools"]:
      name==="Monitor"?["meter","readings","home-budget","home-address","connection-card","mode-card","home-tools"]:
      ids.filter(id=>id!=="home-tools");
    return {map:!name,cards:[...new Set([...order,...ids])].map(id=>({id,visible:order.includes(id)}))};
  }
  function restore(){
    const defaults=preset();
    try {
      const saved=JSON.parse(localStorage.getItem("homeLayout"));
      if(!Array.isArray(saved))return defaults;
      const cards=[];
      function add(id,visible){
        if(ids.includes(id)&&!cards.some(x=>x.id===id))cards.push({id,visible:!!visible});
      }
      for(const {id,visible} of saved){
        add(id,visible);
        if(id==="readings"&&!saved.some(x=>x.id==="home-address"))add("home-address",visible);
        if(id==="connection-card"&&!saved.some(x=>x.id==="mode-card"))add("mode-card",visible);
      }
      for(const c of defaults.cards)add(c.id,c.visible);
      return {cards,map:localStorage.getItem("showRouteMap")!=="0"};
    }catch{return defaults;}
  }
  let layout=restore();
  function apply(value,save=false){
    $("route-map").classList.toggle("hidden-card",!value.map);
    $("home").classList.toggle("without-map",!value.map);
    for(const {id,visible} of value.cards){
      $(id).classList.toggle("hidden-card",!visible);
      $("home").append($(id));
    }
    if(save){
      layout=value;
      localStorage.setItem("homeLayout",JSON.stringify(value.cards));
      localStorage.setItem("showRouteMap",value.map?"1":"0");
    }
    if(model){refreshMeter();window.routeMap?.refresh();}
  }
  apply(layout);
  function customize(value){
    const area=panel("Customize home","Drag to reorder or use the arrows. Connection controls stay on top.");
    const rows=node("div","stack"), choices=node("div","tools");
    rows.id="custom-rows";
    const draft=value.cards.map(item=>({...item}));
    const map=node("input");map.type="checkbox";map.checked=value.map;
    const toggle=node("label","tools");toggle.append(map,node("span","","Route map"));
    for(const name of ["Focus","Monitor","Reset to default"]){
      choices.append(action(name,()=>customize(preset(name==="Reset to default"?"":name))));
    }
    area.append(choices,toggle);
    const changes=()=>({cards:draft,map:map.checked});
    function commit(){
      const before=layout;
      apply(changes(),true);
      $("layout-preview").hidden=true;
      $("sheet").close();notice("Home updated",()=>apply(before,true));
    }
    function preview(){
      const bar=$("layout-preview");
      const end=()=>{bar.hidden=true;apply(layout);};
      bar.replaceChildren(action("Back to editor",()=>{end();customize(changes());}),
        action("Cancel",end),action("Save",commit,"primary"));
      bar.hidden=false;
      $("sheet").close();
      apply(changes());
      document.querySelector("main").scrollTop=0;
    }
    function move(index,to){
      if(to===index || to<0 || to>=draft.length)return;
      draft.splice(to,0,draft.splice(index,1)[0]);renderRows();
    }
    function renderRows(){
      rows.replaceChildren();
      draft.forEach((item,i)=>{
        const row=node("div","row");
        const check=node("input");
        check.type="checkbox";check.checked=item.visible;
        check.setAttribute("aria-label",i18n.tr(labels[item.id]));
        check.onchange=()=>item.visible=check.checked;
        const up=action("↑",()=>move(i,i-1),"bare"),down=action("↓",()=>move(i,i+1),"bare");
        up.setAttribute("aria-label",i18n.tr("Move up")+" · "+i18n.tr(labels[item.id]));
        down.setAttribute("aria-label",i18n.tr("Move down")+" · "+i18n.tr(labels[item.id]));
        up.disabled=i===0;down.disabled=i===draft.length-1;
        row.append(check,node("span","grow",labels[item.id]),up,down);
        row.onpointerdown=e=>{
          if(e.button || e.target.closest("button,input"))return;
          row.setPointerCapture(e.pointerId);
          row.onpointermove=ev=>row.style.transform="translateY("+(ev.clientY-e.clientY)+"px)";
          row.onlostpointercapture=ev=>{
            row.onpointermove=null;row.style.transform="";
            if(Math.abs(ev.clientY-e.clientY)<6)return;
            const to=[...rows.children].findIndex(r=>ev.clientY<r.getBoundingClientRect().bottom);
            move(i,to<0?draft.length-1:to);
          };
        };
        rows.append(row);
      });
    }
    renderRows();
    const footer=node("div","tools");
    footer.append(action("Preview",preview),action("Save",commit,"primary"));
    area.append(rows,footer);
  }
  $("customize").onclick=()=>customize(layout);
  for(const b of document.querySelectorAll("[data-theme-choice]")){
    const choose=b.onclick;
    b.onclick=async e=>{
      if(!document.startViewTransition || model.preferences.ultraLowUsage || matchMedia("(prefers-reduced-motion: reduce)").matches)return choose();
      const transition=document.startViewTransition(()=>choose());
      await transition.ready;
      document.documentElement.animate({clipPath:["circle(0 at "+e.clientX+"px "+e.clientY+"px)","circle(150vmax at "+e.clientX+"px "+e.clientY+"px)"]},
        {duration:380,easing:"ease-out",pseudoElement:"::view-transition-new(root)"});
    };
  }
})();

function copiedCheck(id) {
  const target=$(id).querySelector("i");
  if(!target)return;
  const check=icon("check");target.replaceWith(check);
  setTimeout(()=>check.replaceWith(target),1300);
}
