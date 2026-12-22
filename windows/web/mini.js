"use strict";
const $=id=>document.getElementById(id);
const invoke=window.__TAURI__.core.invoke;
let busy=false, catalog=[], lastName;
const speed=n=>n>=1048576?(n/1048576).toFixed(1)+" MB/s":Math.round(n/1024)+" KB/s";
async function run(kind){
  if(busy||document.hidden)return;
  busy=true;
  try {
    if(kind)await invoke("dispatch",{request:{kind,minutes:15}});
    const s=await invoke("widget_state");
    const live=s.phase==="Connected",paused=s.phase==="Paused",waiting=s.phase==="Reconnecting";
    document.body.dataset.live=live;
    $("state").textContent=s.phase;
    const t=paused?s.pauseRemainingSec:s.elapsed;
    $("clock").textContent=paused&&!s.resumeAtMs?"":[Math.floor(t/3600),Math.floor(t/60)%60,t%60].map(n=>String(n).padStart(2,"0")).join(":");
    if(lastName!==s.serverName){
      lastName=s.serverName;
      $("name").textContent=lastName?cleanLabel(lastName):i18n.tr("Choose a server in KadooBerry");
      const flag=serverFlag(lastName||"");
      if(flag)$("name").prepend(flag,"\u2002");
    }
    $("traffic").textContent=!live?(paused?"Traffic can go directly":s.blocked?"Kill Switch is holding traffic back":waiting?"Trying to bring the connection back":"No active session"):s.ultraLowUsage?"Ultra Low Usage":
      "↓ "+speed(s.downBps)+"    ↑ "+speed(s.upBps)+(s.budgetPercent==null?"":" · "+Math.floor(s.budgetPercent)+"% used");
    $("toggle").disabled=!s.serverId;
    $("toggle").textContent=live||waiting?"Disconnect":paused?"Resume":"Connect";
    $("toggle").onclick=()=>run(live||waiting?"disconnect":paused?"resume":"connect");
    $("pause").hidden=!live&&!paused;
    $("pause").textContent=paused?"Disconnect":"Pause 15 min";
    $("pause").onclick=()=>run(paused?"disconnect":"pauseFor");
  }catch(e){$("traffic").textContent=String(e);}
  finally{busy=false;}
}
$("hide").onclick=()=>invoke("toggle_mini_window",{show:false});
document.onvisibilitychange=()=>run();
invoke("countries").then(items=>{catalog=items;lastName=undefined;}).catch(()=>{}).finally(()=>run());
addEventListener("languagechanged",()=>{lastName=undefined;run();});
setInterval(()=>run(),1000);
