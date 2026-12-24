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
// GitHub also allows HTML and tables in release notes. Both become plain Markdown here:
// a table row turns into a list item, which fits a narrow panel, and other tags are dropped.
// NotesHtml.kt does the same on Android, so keep the two in step.
const htmlTag=/<\/?(?:a|abbr|b|big|blockquote|br|caption|center|cite|code|col|colgroup|dd|del|details|div|dl|dt|em|figcaption|figure|font|g-emoji|h[1-6]|hr|i|img|ins|kbd|li|mark|ol|p|picture|pre|q|s|samp|section|small|source|span|strike|strong|sub|summary|sup|table|tbody|td|tfoot|th|thead|tr|tt|u|ul|var|video)(?=[\s\/>])[^<>]*>/gi;
const entityNames={amp:"&",lt:"<",gt:">",quot:'"',apos:"'",nbsp:" ",middot:"·",bull:"•",hellip:"…",ndash:"–",mdash:"—",copy:"©",reg:"®",trade:"™",rarr:"→",larr:"←",times:"×"};
function decodeEntities(text){
  return text.replace(/&(?:#(\d{1,7})|#[xX]([0-9a-fA-F]{1,6})|([a-z]{2,6}));/g,(whole,dec,hex,name)=>{
    if(name)return Object.hasOwn(entityNames,name)?entityNames[name]:whole;
    const code=dec?parseInt(dec,10):parseInt(hex,16);
    return code>0 && code<=0x10ffff && (code<0xd800 || code>0xdfff)?String.fromCodePoint(code):whole;
  });
}
function htmlAttribute(tag,name){
  const m=tag.match(new RegExp("\\s"+name+"\\s*=\\s*(?:\"([^\"]*)\"|'([^']*)'|([^\\s\"'>]+))","i"));
  return decodeEntities(m?.[1]??m?.[2]??m?.[3]??"").trim();
}
function tableItems(rows){
  const out=[];
  let span=0;
  for(const {cells,header,rowspan} of rows){
    const filled=cells.map(c=>c.trim()).filter(Boolean);
    if(!filled.length)continue;
    if(header){out.push("**"+filled.join(" · ").replace(/\*\*/g,"")+"**","");continue;}
    if(span>0 && out.length){span--;out[out.length-1]+=" · "+filled.join(" · ");continue;}
    span=rowspan-1;
    const [first,...rest]=filled;
    const label=/\*\*|\]\(/.test(first)?first:"**"+first+"**";
    out.push("- "+(rest.length?label+": "+rest.join(" · "):first));
  }
  return "\n\n"+out.join("\n")+"\n\n";
}
function pipeTables(text){
  const lines=text.split("\n"), out=[];
  const split=line=>line.trim().replace(/^\|/,"").replace(/(?<!\\)\|$/,"").split(/(?<!\\)\|/).map(c=>c.replace(/\\\|/g,"|"));
  for(let i=0;i<lines.length;i++){
    const rule=lines[i+1]?.trim()??"";
    if(!lines[i].includes("|") || !rule.includes("|") || !split(rule).every(c=>/^:?-+:?$/.test(c.trim()))){out.push(lines[i]);continue;}
    const rows=[{cells:split(lines[i]),header:true,rowspan:1}];
    for(i+=2;i<lines.length && lines[i].includes("|");i++)rows.push({cells:split(lines[i]),header:false,rowspan:1});
    i--;
    out.push(tableItems(rows));
  }
  return out.join("\n");
}
function plainMarkdown(source){
  const kept=[];
  const keep=text=>"\ue000"+(kept.push(text)-1)+"\ue001";
  const restore=text=>text.replace(/\ue000(\d+)\ue001/g,(_,i)=>restore(kept[i]??""));
  const literal=text=>decodeEntities(restore(text).replace(htmlTag,""));
  let text=source.replace(/\r\n?/g,"\n").replace(/[\ue000\ue001]/g,"").replace(/^[ \t]*(`{3,}|~{3,})[^\n]*\n[\s\S]*?(?:^[ \t]*\1[^\n]*$|(?![\s\S]))/gm,keep)
    .replace(/(?<!`)(`+)(?!`)[^\n]*?[^`\n]\1(?!`)/g,keep)
    .replace(/<!--[\s\S]*?(?:-->|$)/g,"")
    // The app shortens very long notes, which can cut a tag in half.
    .replace(/<\/?(?:[a-z][a-z0-9-]*(?:\s[^<>]*)?)?$/i,"")
    .replace(/<pre\b[^<>]*>([\s\S]*?)<\/pre>/gi,(_,code)=>"\n\n"+keep("```\n"+literal(code).replace(/^\n|\n$/g,"")+"\n```")+"\n\n")
    .replace(/<(code|kbd|samp|tt)\b[^<>]*>([\s\S]*?)<\/\1>/gi,(_,tag,code)=>{
      const inner=literal(code).trim();
      return !inner?"":inner.includes("`")?inner:keep("`"+inner+"`");
    })
    .replace(/\[!\[([^\]]*)\]\([^)]*\)\]\(([^)\s]+)[^)]*\)/g,"[$1]($2)")
    .replace(/<img\b[^<>]*>/gi,tag=>htmlAttribute(tag,"alt").replace(/\[/g,"(").replace(/\]/g,")").replace(/[\\*_~|]/g,"\\$&"))
    .replace(/(<a\s[^<>]*>)([\s\S]*?)<\/a>/gi,(_,tag,inner)=>{
      const url=htmlAttribute(tag,"href").replace(/\(/g,"%28").replace(/\)/g,"%29").replace(/\s/g,"%20");
      const label=inner.replace(htmlTag," ").replace(/\s+/g," ").trim();
      return !label?"":!url||/[\[\]]/.test(label)?label:"["+label+"]("+url+")";
    })
    .replace(/<(https?:\/\/[^\s<>]+)>/gi,"$1");
  for(const [tags,mark] of [["b|strong","**"],["i|em","*"],["s|del|strike","~~"]])
    text=text.replace(new RegExp("<("+tags+")(?=[\\s>])[^<>]*>([\\s\\S]*?)</\\1>","gi"),(_,tag,inner)=>
      inner.trim()?inner.match(/^\s*/)[0]+mark+inner.trim()+mark+inner.match(/\s*$/)[0]:inner);
  text=text.replace(/<table\b[^<>]*>([\s\S]*?)(?:<\/table>|$)/gi,(_,table)=>tableItems(table.split(/<tr\b[^<>]*>/i).slice(1).map((row,index)=>{
    const cells=[...row.matchAll(/<(t[dh])\b([^<>]*)>([\s\S]*?)(?=<t[dh]\b|<\/t[dhr]\b|$)/gi)];
    return {
      cells:cells.map(c=>c[3].replace(/\s+/g," ").replace(/<br\b[^<>]*>|<\/(?:p|li|div)>/gi,"\n").replace(htmlTag,"")
        .split("\n").map(part=>part.trim()).filter(Boolean).join(" · ")),
      header:index===0 && cells.every(c=>c[1].toLowerCase()==="th"),
      rowspan:Math.min(parseInt(htmlAttribute(cells[0]?.[2]??"","rowspan"),10)||1,1000)
    };
  })));
  text=text.replace(/<h([1-6])\b[^<>]*>([\s\S]*?)<\/h\1>/gi,(_,level,inner)=>"\n\n"+"#".repeat(level)+" "+inner.replace(htmlTag," ").replace(/\s+/g," ").trim()+"\n\n")
    .replace(/<summary\b[^<>]*>([\s\S]*?)<\/summary>/gi,(_,inner)=>"\n\n**"+inner.replace(htmlTag," ").replace(/\*\*/g,"").replace(/\s+/g," ").trim()+"**\n\n");
  const lists=[];
  text=text.replace(/<(\/?)(ul|ol|li|p|div|section|center|details|blockquote|figure|dl|dt|dd|br|hr)(?=[\s\/>])[^<>]*>\s*/gi,(_,close,name,at,all)=>{
    const tag=name.toLowerCase();
    if(tag==="ul"||tag==="ol"){
      if(!close)lists.push(tag==="ol"?1:0);
      else lists.pop();
      return lists.length?"":"\n\n";
    }
    if(tag==="li"){
      if(close)return "";
      const n=lists.length?lists[lists.length-1]:0;
      if(n)lists[lists.length-1]++;
      return "\n"+"   ".repeat(Math.max(lists.length-1,0))+(n?n+". ":"- ");
    }
    if(tag==="hr")return "\n\n---\n\n";
    const line=all.slice(all.lastIndexOf("\n",at-1)+1,at);
    return lists.length || (tag==="br" && /^\s*([-*+]|\d+[.)])\s/.test(line))?" ":"\n\n";
  });
  return restore(pipeTables(decodeEntities(text.replace(htmlTag,""))));
}
function renderMarkdown(source){
  const root=node("div","release-notes");
  const lines=plainMarkdown(source).split("\n");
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
