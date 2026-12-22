"use strict";

// Unit-sphere coordinates are computed only when the local atlas loads.
function createGlobe(canvas, atlas) {
  const rad=Math.PI/180;
  function unit([lon,lat]) {
    const r=Math.cos(lat*rad);
    return [r*Math.sin(lon*rad),Math.sin(lat*rad),r*Math.cos(lon*rad)];
  }
  const dots=atlas.dots.map(unit);
  const borders=Object.values(atlas.borders).flat().map(ring=>ring.map(unit));
  let yaw=15, tilt=24, drag, poseKey, redraw;
  canvas.addEventListener("pointerdown",e=>{
    if(!canvas.classList.contains("globe"))return;
    canvas.setPointerCapture(e.pointerId);
    drag=[e.clientX,e.clientY,yaw,tilt];
  });
  canvas.addEventListener("lostpointercapture",()=>drag=null);
  canvas.addEventListener("pointermove",e=>{
    if(!drag || !redraw)return;
    yaw=drag[2]-(e.clientX-drag[0])*90/canvas.clientHeight;
    tilt=Math.max(-89,Math.min(89,drag[3]+(e.clientY-drag[1])*90/canvas.clientHeight));
    redraw();
  });
  canvas.addEventListener("keydown",e=>{
    if(!canvas.classList.contains("globe") || !e.key.startsWith("Arrow"))return;
    e.preventDefault();
    yaw+=e.key==="ArrowLeft"?-12:e.key==="ArrowRight"?12:0;
    tilt=Math.max(-89,Math.min(89,tilt+(e.key==="ArrowUp"?10:e.key==="ArrowDown"?-10:0)));
    redraw?.();
  });
  return (ctx,w,h,a,b,ink,source,edge,active,refresh)=>{
    redraw=refresh;
    const key=JSON.stringify([a,b]);
    if(key!==poseKey){
      poseKey=key;
      const first=a||b||[15,24],second=b||first;
      yaw=first[0]+((second[0]-first[0]+540)%360-180)/2;
      tilt=(first[1]+second[1])/2;
    }
    const c=Math.cos(yaw*rad),s=Math.sin(yaw*rad),ct=Math.cos(tilt*rad),st=Math.sin(tilt*rad);
    const radius=Math.min(w,h)*.465;
    function project([x,y,z]) {
      const front=x*s+z*c;
      return [w/2+radius*(x*c-z*s),h/2-radius*(y*ct-front*st),front*ct+y*st];
    }
    const gradient=ctx.createRadialGradient(w/2-radius*.34,h/2-radius*.42,0,w/2,h/2,radius);
    gradient.addColorStop(0,ink+"44");gradient.addColorStop(1,ink+"0c");
    ctx.fillStyle=gradient;ctx.strokeStyle=ink+"80";ctx.lineWidth=1;
    ctx.beginPath();ctx.arc(w/2,h/2,radius,0,Math.PI*2);ctx.fill();ctx.stroke();
    ctx.save();ctx.clip();
    ctx.beginPath();
    for(const ring of borders){
      let pen=false;
      for(const v of ring){
        const [x,y,z]=project(v);
        if(z>0){if(pen)ctx.lineTo(x,y);else ctx.moveTo(x,y);}
        pen=z>0;
      }
    }
    ctx.strokeStyle=ink+"99";ctx.lineWidth=.7;ctx.stroke();
    ctx.fillStyle=ink+"b8";
    for(const dot of dots){
      const [x,y,z]=project(dot);
      if(z>0)ctx.fillRect(x-.75,y-.75,1.5,1.5);
    }
    ctx.restore();
    const start=a&&project(unit(a)),end=b&&project(unit(b));
    function pin(point,color){
      if(!point || point[2]<0)return;
      for(const [r,fill] of [[5,edge],[3.4,color]]){
        ctx.fillStyle=fill;ctx.beginPath();ctx.arc(point[0],point[1],r,0,Math.PI*2);ctx.fill();
      }
    }
    if(active && start?.[2]>=0 && end?.[2]>=0){
      ctx.strokeStyle=ink;ctx.lineWidth=2;ctx.beginPath();ctx.moveTo(start[0],start[1]);
      ctx.quadraticCurveTo((start[0]+end[0])/2,(start[1]+end[1])/2-radius*.42,end[0],end[1]);
      ctx.stroke();
    }
    pin(start,source);pin(end,ink);
  };
}
