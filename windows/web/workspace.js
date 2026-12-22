"use strict";
(() => {
  const privacy=$("privacy");
  function privacyLabel(){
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

  const labels={readings:"Session & IP",meter:"Traffic history","home-budget":"Data budget","connection-card":"Server & mode"};
  const ids=Object.keys(labels);
  let layout=ids.map(id=>({id,visible:true}));
  try{
    const saved=JSON.parse(localStorage.getItem("homeLayout"));
    if(Array.isArray(saved) && saved.length===ids.length && ids.every(id=>saved.some(item=>item.id===id))){
      layout=saved;
    }
  }catch{}
  function apply(cards){
    layout=cards;
    for(const {id,visible} of cards){
      $(id).classList.toggle("hidden-card",!visible);
      $("home").append($(id));
    }
    try{localStorage.setItem("homeLayout",JSON.stringify(cards));}catch{}
    if(model)refreshMeter();
  }
  apply(layout);
  $("customize").onclick=()=>{
    const area=panel("Customize home");
    const rows=node("div","stack");
    rows.id="custom-rows";
    const before=layout, draft=layout.map(item=>({...item}));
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
        up.disabled=i===0;down.disabled=i===draft.length-1;
        row.append(check,node("span","grow",labels[item.id]),up,down);
        row.onpointerdown=e=>{
          if(e.button || e.target.closest("button,input"))return;
          row.setPointerCapture(e.pointerId);
          row.onpointermove=ev=>row.style.transform="translateY("+(ev.clientY-e.clientY)+"px)";
          row.onlostpointercapture=ev=>{
            row.onpointermove=null;row.style.transform="";
            const to=[...rows.children].findIndex(r=>ev.clientY<r.getBoundingClientRect().bottom);
            move(i,to<0?draft.length-1:to);
          };
        };
        rows.append(row);
      });
    }
    renderRows();
    area.append(rows,action("Save",()=>{
      apply(draft);$("sheet").close();notice("Home updated",()=>apply(before));
    },"primary"));
  };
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
