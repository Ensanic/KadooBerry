"use strict";
const flagPattern=/[\u{1F1E6}-\u{1F1FF}]{2}/u;
function flagImage(code){
  const img=document.createElement("img");
  img.className="flag";
  img.alt=code;
  img.src="flags/"+code+(code==="IR"?".svg":".png");
  img.loading="lazy";
  return img;
}
function serverCountry(name){
  const emoji=name.match(flagPattern)?.[0];
  const code=emoji?Array.from(emoji,c=>String.fromCharCode(c.codePointAt(0)-0x1f1e6+65)).join(""):
    name.match(/^(?:\[([A-Z]{2})\]|([A-Z]{2})(?=\s*[-|·]))/)?.slice(1).find(Boolean);
  const c=catalog.find(c=>code?c.code===code:name===c.name||name.startsWith(c.name+" "));
  return c?.code;
}
function serverFlag(name){
  const code=serverCountry(name);
  return code?flagImage(code):null;
}
function cleanLabel(name){return serverCountry(name)?name.replace(flagPattern,"").trim()||name:name;}
