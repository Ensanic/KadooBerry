"use strict";
// Coordinates and coastlines are packaged alongside the UI. Keep endpoint state in memory.
window.routeMap = (() => {
  const canvas = document.getElementById("world");
  const base = document.createElement("canvas");
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  let atlas, home, exit, phase, frame, previous, moving = false, detail=false;
  const countries=new Map();
  let globe, spherical=localStorage.getItem("projection")==="3d";
  const toggle=document.getElementById("projection");
  function projection(){
    toggle.setAttribute("aria-pressed",String(spherical));
    toggle.textContent=spherical?"2D":"3D";
    toggle.title=i18n.tr(spherical?"Switch to flat map":"Switch to globe");
    canvas.classList.toggle("globe",spherical);
    canvas.removeAttribute("title");
    detail=false;
  }
  projection();
  toggle.onclick=()=>{
    spherical=!spherical;
    localStorage.setItem("projection",spherical?"3d":"2d");
    projection();refresh();
  };
  canvas.onclick=()=>{ if(!spherical && canvas.tabIndex===0){detail=!detail;refresh();} };
  const hit=document.createElement("canvas").getContext("2d");
  canvas.onpointermove=e=>{
    if(spherical)return;
    const scale=Math.min(canvas.clientWidth/366,canvas.clientHeight/150)*view[2];
    const x=(e.offsetX-canvas.clientWidth/2)/scale+view[0];
    const y=view[1]-(e.offsetY-canvas.clientHeight/2)/scale;
    for(const [code,path] of countries){
      if(hit.isPointInPath(path,x,y,"evenodd") && code.length===2){
        canvas.title=countryName(code);
        return;
      }
    }
    canvas.removeAttribute("title");
  };
  canvas.onkeydown=e=>{
    if(e.key==="Enter" || e.key===" "){e.preventDefault();canvas.click();}
  };
  let view = [0,14,1], target = view, origin = view, since = 0;

  function asPlace(found) {
    return found?.country ? {
      code:found.country, ...(found.place?.code===found.country ? found.place : {})
    } : null;
  }
  function setOrigin(found) {
    home=asPlace(found);
    refresh();
  }
  function record(found) {
    const place = asPlace(found);
    if(isLive()) exit = place;
    else if(!model.status.blocked && model.status.phase!=="Reconnecting") {
      home = place;
      if(model.status.phase==="Disconnected") exit = null;
    }
    refresh();
  }

  let focused = document.hasFocus();
  let lastPaint = 0, baseKey = "";
  const ctx = canvas.getContext("2d"), land = base.getContext("2d");

  function refresh() {
    cancelAnimationFrame(frame);
    if(document.getElementById("route-map")?.classList.contains("hidden-card") || document.documentElement.classList.contains("private") || !atlas || typeof model==="undefined" || !model || page!=="home" || document.hidden) return;
    phase = document.body.dataset.transition || model.status.phase;
    const live = phase==="Connected", paused = phase==="Paused";
    const waiting = ["Connecting","Switching server","Reconnecting"].includes(phase);
    const active = live || paused || waiting;
    const known = live || paused || phase==="Reconnecting" ? exit : null;
    const server = serverCountry(current()?.name || "");
    const to = known || (server && {code:server});
    const reveal = addressVisible && !waiting;
    const locate = p => p && ((reveal && p.coords) || atlas.markers[p.code]);
    const a = locate(home), b = locate(to);
    canvas.nextElementSibling.hidden=!home && !to;
    for(const [id,p] of [["from",home],["to",to]]) {
      const el = $(id);
      el.removeAttribute("title");
      el.replaceChildren();
      if(!p){el.textContent="—";continue;}
      const name = countryName(p.code);
      const label = reveal && p.city ? "≈ "+p.city+" · "+name :
        id==="to" && !known ? name+" · "+i18n.tr("Server") : name;
      el.append(flagImage(p.code),verbatim(node("bdi","",label)));
      el.title=label;
    }
    const animate = !model.preferences.ultraLowUsage && !reduced.matches;
    const zoom = detail && a && b ? Math.min(3.6,260/Math.max(1,Math.abs(a[0]-b[0])),85/Math.max(1,Math.abs(a[1]-b[1]))) : 1;
    const next = zoom>1 ? [(a[0]+b[0])/2,(a[1]+b[1])/2,zoom] : [0,14,active?1:.96];
    canvas.setAttribute("aria-pressed",String(zoom>1));
    canvas.tabIndex=spherical || (a && b) ? 0 : -1;
    canvas.setAttribute("aria-label",i18n.tr(spherical?"Rotate globe":"Zoom route"));
    if(next.some((n,i)=>n!==target[i])){
      origin=view; target=next; since=performance.now();
    }
    const css = getComputedStyle(canvas);
    const ink = css.getPropertyValue(paused?"--warn":model.status.blocked || phase==="Connection failed"?"--danger":"--primary").trim();
    const w=canvas.clientWidth, h=canvas.clientHeight, ratio=Math.min(devicePixelRatio||1,1.5);
    if(!w || !h) return;
    const pw=Math.round(w*ratio), ph=Math.round(h*ratio);
    if(canvas.width!==pw || canvas.height!==ph){
      canvas.width=base.width=pw;
      canvas.height=base.height=ph;
      baseKey="";
    }
    const edge=css.getPropertyValue("--surface");
    const source=css.getPropertyValue("--good");
    const textInk=css.getPropertyValue("--text");
    if(spherical){
      globe??=createGlobe(canvas,atlas);
      function paint(){
        ctx.setTransform(ratio,0,0,ratio,0,0);
        ctx.clearRect(0,0,w,h);
        globe(ctx,w,h,a,b,ink,source,edge,active,()=>{
          cancelAnimationFrame(frame);
          frame=requestAnimationFrame(paint);
        });
      }
      paint();
      return;
    }
    moving=animate && focused && active && !paused && a && b;
    lastPaint=0;
    function draw(now) {
      const f=animate?1-Math.pow(1-Math.min(1,Math.max(0,now-since)/650),3):1;
      if(f>=1 && lastPaint && now-lastPaint<40){
        if(moving)frame=requestAnimationFrame(draw);
        return;
      }
      lastPaint=now;
      view=target.map((n,i)=>origin[i]+(n-origin[i])*f);
      const scale=Math.min(w/366,h/150)*view[2];
      const project=([x,y])=>[w/2+(x-view[0])*scale,h/2+(view[1]-y)*scale];
      const nextBaseKey=[pw,ph,view[0].toFixed(2),view[1].toFixed(2),view[2].toFixed(3),home?.code||"",to?.code||"",live?1:0,ink,edge,source].join("|");
      if(nextBaseKey!==baseKey){
        land.setTransform(ratio,0,0,ratio,0,0);
        land.clearRect(0,0,w,h);
        land.save();
        land.translate(w/2-view[0]*scale,h/2+view[1]*scale);
        land.scale(scale,-scale);
        land.lineWidth=.85/scale;
        land.lineJoin="round";
        let i=0;
        for(const [code,path] of countries){
          const start=code===home?.code, end=code===to?.code;
          land.globalAlpha=(start || end) ? .86 : .19+(i++%4)*.07;
          land.fillStyle=start?source:ink;
          land.fill(path,"evenodd");
        }
        land.restore();
        land.fillStyle=ink;
        land.globalAlpha=live ? .45 : .31;
        land.beginPath();
        const r=Math.max(.7,Math.min(1.65,scale*.53));
        for(const point of atlas.dots){
          const [x,y]=project(point);
          if(x<0||x>w||y<0||y>h)continue;
          land.moveTo(x+r,y);land.arc(x,y,r,0,Math.PI*2);
        }
        land.fill();
        land.save();
        land.translate(w/2-view[0]*scale,h/2+view[1]*scale);
        land.scale(scale,-scale);
        land.globalAlpha=.95;
        land.strokeStyle=edge;
        land.lineWidth=.8/scale;
        land.lineJoin="round";
        for(const path of countries.values()) land.stroke(path);
        land.restore();
        baseKey=nextBaseKey;
      }
      ctx.setTransform(ratio,0,0,ratio,0,0);
      ctx.clearRect(0,0,w,h);
      ctx.drawImage(base,0,0,w,h);
      function dot(x,y,r,color){
        ctx.fillStyle=color;
        ctx.beginPath();ctx.arc(x,y,r,0,Math.PI*2);ctx.fill();
      }
      const t=moving?(now/(waiting?1350:3000))%1:1;
      if(a && b && active){
        const [x,y]=project(a),[u,v]=project(b);
        const lift=Math.min(h*.37,Math.max(17,Math.hypot(u-x,v-y)*.52));
        const point=k=>[x+(u-x)*k,y+(v-y)*k-2*k*(1-k)*lift];
        const k=waiting && phase!=="Reconnecting"?t:1;
        ctx.save();
        ctx.strokeStyle=ink;ctx.lineWidth=2;
        if(phase==="Reconnecting"){ctx.setLineDash([6,5]);ctx.lineDashOffset=-t*33;}
        ctx.beginPath();ctx.moveTo(x,y);
        ctx.quadraticCurveTo(x+(u-x)*k/2,y+((v-y)/2-lift)*k,...point(k));
        ctx.stroke();ctx.restore();
        if(moving)dot(...point(t),3,textInk);
      }
      if(a){dot(...project(a),4,source);dot(...project(a),2.4,"white");}
      if(b){
        if(moving){ctx.globalAlpha=.45*(1-t);dot(...project(b),6+15*t,ink);ctx.globalAlpha=1;}
        dot(...project(b),4.5,edge);dot(...project(b),3,ink);
      }
      if(moving || f<1)frame=requestAnimationFrame(draw);
    }
    draw(performance.now());
  }
  fetch("atlas.json").then(r=>r.json()).then(data=>{
    atlas=data;
    for(const [code,rings] of Object.entries(data.borders)){
      const path=new Path2D();
      for(const ring of rings){
        path.moveTo(...ring[0]);
        for(const point of ring.slice(1))path.lineTo(...point);
        path.closePath();
      }
      countries.set(code,path);
    }
    refresh();
  });
  new ResizeObserver(refresh).observe(canvas);
  reduced.addEventListener("change",refresh);
  document.addEventListener("visibilitychange",refresh);
  addEventListener("focus",()=>{focused=true;refresh();});
  addEventListener("blur",()=>{focused=false;cancelAnimationFrame(frame);});
  addEventListener("languagechanged",refresh);
  return {record,refresh,setOrigin};
})();
