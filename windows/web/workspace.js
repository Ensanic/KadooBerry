"use strict";
(() => {
  const privacy=$("privacy");
  if(navigator.userAgent.includes("Macintosh")){
    $("udp-priority-row").hidden=$("udp-priority-note").hidden=true;
    document.querySelector('[data-mode="tun"]').hidden=true;
    $("modes").style.gridTemplateColumns="repeat(2,minmax(0,1fr))";
  }
  $("hotkey-row").hidden=$("hotkey-note").hidden=!navigator.userAgent.includes("Windows");
  const sideToggle=$("sidebar-toggle");
  function syncSidebar(){
    const collapsed=document.documentElement.classList.contains("sidebar-collapsed");
    const label=i18n.tr(collapsed?"Expand sidebar":"Collapse sidebar");
    sideToggle.setAttribute("aria-pressed",String(collapsed));
    sideToggle.setAttribute("aria-label",label);
    sideToggle.title=label;
  }
  if(localStorage.getItem("sidebarCollapsed")==="1"){
    document.documentElement.classList.add("sidebar-collapsed");
  }
  syncSidebar();
  sideToggle.onclick=()=>{
    const collapsed=document.documentElement.classList.toggle("sidebar-collapsed");
    localStorage.setItem("sidebarCollapsed",collapsed?"1":"0");
    syncSidebar();
    requestAnimationFrame(()=>{moveIndicator();syncThumbs();window.routeMap?.refresh();});
  };
  function privacyLabel(){
    invoke("tray_privacy",{hidden:privacyEnabled()}).catch(()=>{});
    const text=i18n.tr(privacyEnabled()?"Exit privacy mode":"Privacy mode");
    privacy.setAttribute("aria-pressed",String(privacyEnabled()));
    privacy.title=text;
    privacy.replaceChildren(icon(privacyEnabled()?"eye":"eyeOff"),node("span","",text));
  }
  privacyLabel();
  addEventListener("languagechanged",()=>{privacyLabel();syncSidebar();});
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
    if(time===planned("start")&&model.selected&&["Disconnected","Connection failed"].includes(model.status.phase))change("connect");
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
