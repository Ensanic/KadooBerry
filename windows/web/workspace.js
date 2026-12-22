"use strict";
(() => {
  const privacy=$("privacy");
  if(navigator.userAgent.includes("Macintosh")){
    document.querySelector('[data-mode="tun"]').hidden=true;
    $("modes").style.gridTemplateColumns="1fr";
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
    maskIp();
    document.documentElement.classList.toggle("private",enabled);
    localStorage.setItem("privacy",enabled?"1":"0");
    privacyLabel();
    $("notice").hidden=true;
    render();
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
        matchesText([s.name,s.group,s.protocol,s.notes].join(" "),input.value)).slice(0,12)){
        option(list,server.name,server.protocol,async()=>{
          $("sheet").close();$("server-search").value=server.name;
          for(const key of ["country-filter","protocol-filter","group-filter"])$(key).value="";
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
