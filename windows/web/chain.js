"use strict";
(()=>{
  function openChain(){
    if(!model || locked || privacyEnabled())return;
    const active=!["Disconnected","Connection failed","Failed"].includes(model.status.phase)||model.status.blocked;
    const area=panel("Chain Tunnel",active?"Disconnect before editing the chain.":"Add servers in order. The last one is your exit. Automatic failover pauses while chaining.");
    const pool=new Map(model.servers.filter(s=>s.chainCompatible).map(s=>[s.id,s]));
    let ids=[...(model.chain||[])],dragged=null,limit=16;
    const route=node("div","chain-route"),controls=node("div","tools"),choices=node("div","chain-choices");
    area.append(route,controls);
    const search=field(area,"Search servers","","search");
    search.parentElement.hidden=active;
    area.append(choices);
    function move(from,to){
      if(active||from<0||to<0||to>=ids.length)return;
      ids.splice(to,0,ids.splice(from,1)[0]);draw();
    }
    function available(){
      choices.replaceChildren();
      if(active)return;
      const used=new Set(ids),q=search.value.toLowerCase().trim();
      const matches=Array.from(pool.values()).filter(s=>!used.has(s.id)&&[s.name,s.protocol,s.group].join(" ").toLowerCase().includes(q));
      for(const s of matches.slice(0,limit)){
        const b=action("",()=>{ids.push(s.id);search.value="";draw();},"chain-option");
        b.append(icon("plus"),verbatim(node("span","",s.name)),node("small","",s.protocol));
        choices.append(b);
      }
      if(matches.length>limit)choices.append(action("Show more",()=>{limit+=16;available();},"plain"));
      if(!matches.length)choices.append(node("p","note","No more compatible servers."));
    }
    function draw(){
      route.replaceChildren();controls.replaceChildren();
      if(!ids.length)route.append(node("p","chain-empty","Choose at least two compatible servers."));
      ids.forEach((id,i)=>{
        const s=pool.get(id),last=i===ids.length-1;
        const card=node("div","chain-hop"),info=node("div","grow");
        const label=i===0?"Entry":last?"Exit":"Relay";
        info.append(node("small","",i18n.tr(label)+" · "+(s?.protocol||"—")),verbatim(node("strong","",s?.name||i18n.tr("Missing chain server."))));
        card.append(node("b","chain-number",String(i+1)),info);
        if(!active){
          card.draggable=true;
          card.ondragstart=e=>{dragged=id;e.dataTransfer.setData("text/plain",String(i+1));};
          card.ondragend=()=>{dragged=null;};
          card.ondragover=e=>{if(dragged!==null)e.preventDefault();};
          card.ondrop=e=>{e.preventDefault();move(ids.indexOf(dragged),i);dragged=null;};
          for(const [glyph,title,fn] of [["↑","Move up",()=>move(i,i-1)],["↓","Move down",()=>move(i,i+1)],["×","Remove",()=>{ids.splice(i,1);draw();}]]){
            const b=action(glyph,fn,"bare");b.title=i18n.tr(title);b.setAttribute("aria-label",b.title);
            b.disabled=(glyph==="↑"&&!i)||(glyph==="↓"&&last);card.append(b);
          }
        }
        route.append(card);
      });
      if(!active){
        const start=action("Connect chain",async()=>{
          if(!await change("setChain",{ids}))return;
          $("sheet").close();await go("home");if(page==="home")await change("connect");
        },"primary");
        start.disabled=ids.length<2||ids.some(id=>!pool.has(id));
        const rev=action("Reverse",()=>{ids.reverse();draw();});
        rev.disabled=ids.length<2;
        controls.append(start,rev,action("Clear",()=>{ids=[];draw();},"plain"));
        if(model.chain?.length)controls.append(action("Turn off Chain Tunnel",async()=>{
          if(await change("setChain",{ids:[]}))$("sheet").close();
        },"plain"));
      }
      available();
    }
    search.oninput=()=>{limit=16;available();};
    draw();
  }
  $("chain-open").onclick=$("chain-status").onclick=openChain;
})();
