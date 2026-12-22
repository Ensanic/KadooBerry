"use strict";
// Renders the Markdown used in GitHub release notes. It builds DOM nodes and never
// parses HTML, so a release body cannot inject markup into the app.
const inlineMark=/\\([\\`*_{}\[\]()#+.!~>|-])|(`+)([\s\S]*?[^`])\2(?!`)|!?\[([^\]]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)|\*\*(?=\S)([\s\S]*?\S)\*\*|(?<!\w)__(?=\S)([\s\S]*?\S)__(?!\w)|~~(?=\S)([\s\S]*?\S)~~|\*(?=[^\s*])([\s\S]*?[^\s*])\*(?!\*)|(?<!\w)_(?=[^\s_])([\s\S]*?[^\s_])_(?!\w)/;
function inlineMarkdown(parent,text){
  let m;
  while((m=inlineMark.exec(text))){
    parent.append(text.slice(0,m.index));
    const [whole,escaped,,code,label,url,bold,bold2,strike,italic,italic2]=m;
    if(escaped)parent.append(escaped);
    else if(code!==undefined)parent.append(node("code","",code.trim()));
    else if(label!==undefined){
      const link=node("span");
      link.title=url;
      inlineMarkdown(link,label);
      parent.append(link);
    } else {
      const el=node(bold||bold2?"strong":strike?"s":"em");
      inlineMarkdown(el,bold||bold2||strike||italic||italic2);
      parent.append(el);
    }
    text=text.slice(m.index+whole.length);
  }
  parent.append(text);
}
function renderMarkdown(source){
  const root=node("div","release-notes");
  const lines=source.replace(/\r\n?/g,"\n").replace(/<!--[\s\S]*?-->/g,"").split("\n");
  // Open lists, outermost first: {indent, list, item}.
  let lists=[], text=null;
  const flush=()=>{
    if(text)inlineMarkdown(text.el,text.lines.join(" "));
    text=null;
  };
  const block=(tag,content)=>{
    flush();lists=[];
    const el=node(tag);
    root.append(el);
    if(content!==undefined)inlineMarkdown(el,content);
    return el;
  };
  for(let i=0;i<lines.length;i++){
    const line=lines[i].replace(/\t/g,"    "), body=line.trim();
    let m;
    if(!body){flush();continue;}
    if((m=body.match(/^(`{3,}|~{3,})/))){
      const code=[];
      while(++i<lines.length && !lines[i].trim().startsWith(m[1]))code.push(lines[i]);
      block("pre").append(node("code","",code.join("\n")));
    } else if((m=body.match(/^(#{1,6})\s+(.*?)\s*#*$/)))block(m[1].length<3?"h3":"h4",m[2]);
    else if(/^([-*_])(\s*\1){2,}$/.test(body))block("hr");
    else if((m=line.match(/^(\s*)([-*+]|\d+[.)])\s+(.*)$/))){
      flush();
      const indent=m[1].length, tag=/\d/.test(m[2])?"ol":"ul";
      while(lists.length && lists.at(-1).indent>indent)lists.pop();
      let level=lists.at(-1);
      if(!level || indent>=level.indent+2 || level.list.localName!==tag){
        if(level && indent<level.indent+2)lists.pop();
        const list=node(tag);
        if(tag==="ol")list.start=parseInt(m[2],10);
        (lists.at(-1)?.item||root).append(list);
        level={indent,list};
        lists.push(level);
      }
      level.item=node("li");
      level.list.append(level.item);
      const el=node("span");
      level.item.append(el);
      text={el,lines:[m[3].replace(/^\[([ xX])\]\s+/,(_,x)=>x===" "?"☐ ":"☑ ")]};
    } else if((m=body.match(/^>\s?(.*)$/))){
      if(text?.el.localName==="blockquote")text.lines.push(m[1]);
      else text={el:block("blockquote"),lines:[m[1]]};
    } else if(text)text.lines.push(body);
    else if(lists.length && /^\s/.test(line)){
      const el=node("div");
      lists.at(-1).item.append(el);
      text={el,lines:[body]};
    } else text={el:block("p"),lines:[body]};
  }
  flush();
  return root;
}
