"use strict";
// English text is the translation key. Code keeps writing plain English, and this file
// swaps it on screen, so a new feature only needs its line in i18n/fa.json.
// Placeholders: {n} {m} {k} {j} numbers, {x} {y} text left as it is, {t} text that is translated too.
// Mark names that come from the user with translate="no".
const i18n = (() => {
  const root = document.documentElement;
  const attrs = ["placeholder","title","aria-label","alt"];
  const texts = new WeakMap(), values = new WeakMap(), seen = new Map();
  const squash = s => s.replace(/\s+/g," ").trim();
  let exact = null, patterns = [], choice = "system", observer;
  try { choice = localStorage.getItem("language") || "system"; } catch {}

  const wanted = () => choice === "system" ? (/^fa\b/i.test(navigator.language) ? "fa" : "en") : choice;
  const digits = s => String(s).replace(/[0-9]/g, d => "۰۱۲۳۴۵۶۷۸۹"[d]);

  function compile(book) {
    exact = new Map();
    patterns = [];
    for (const [key, value] of Object.entries(book)) {
      if (!/\{\w\}/.test(key)) { exact.set(squash(key), value); continue; }
      const names = [];
      const source = squash(key).split(/(\{\w\})/).map(part => {
        if (!/^\{\w\}$/.test(part)) return part.replace(/[.*+?^${}()|[\]\\]/g,"\\$&");
        names.push(part[1]);
        return "nmkj".includes(part[1]) ? "([\\d.,]+)" : "(.+?)";
      }).join("");
      patterns.push({regex:new RegExp("^"+source+"$"), names, value});
    }
    // The most specific wording wins over a general one such as "{x} of {y}".
    const fixed = p => p.regex.source.replace(/\(\.\+\?\)/g,"").length;
    patterns.sort((a,b) => fixed(b)-fixed(a));
    seen.clear();
  }
  // "3.6 MB/s" and "48 ms" read left to right, also in the middle of a Persian line.
  const isolate = s => /[\u0600-\u06ff]/.test(s) ?
    s.replace(/(?:[↓↑] ?)?[\d.,]+ (?:ms|[KMGT]?B(?:\/s)?)(?![A-Za-z])/g, "\u2066$&\u2069") : s;
  function lookup(text) {
    if (!/[A-Za-z]/.test(text)) return text;
    const direct = exact.get(text);
    if (direct !== undefined) return direct;
    if (text.includes(" · ")) return text.split(" · ").map(lookup).join(" · ");
    for (const {regex,names,value} of patterns) {
      const found = regex.exec(text);
      if (!found) continue;
      const filled = Object.fromEntries(names.map((name,i) => [name,
        "nmkj".includes(name) ? digits(found[i+1]) : name === "t" ? lookup(found[i+1]) : found[i+1]]));
      return value.replace(/\{(\w)\}/g, (all,name) => filled[name] ?? all);
    }
    return text;
  }
  function tr(text) {
    if (!exact) return text;
    const raw = String(text), key = squash(raw);
    if (!key) return raw;
    let out = seen.get(key);
    if (out === undefined) {
      out = isolate(lookup(key));
      if (seen.size > 3000) seen.clear();
      seen.set(key, out);
    }
    return out === key ? raw : (/^\s/.test(raw) ? " " : "")+out+(/\s$/.test(raw) ? " " : "");
  }

  const skipped = el => !el || el.closest("[translate=no],script,style,textarea,pre");
  function text(node) {
    const known = texts.get(node);
    if (known && known.out === node.data) {
      if (known.book === exact) return;
    }
    const source = known && known.out === node.data ? known.source : node.data;
    if (skipped(node.parentElement)) return;
    const out = tr(source);
    texts.set(node, {source, out, book:exact});
    if (out !== node.data) node.data = out;
  }
  function attribute(el, name) {
    const now = el.getAttribute(name);
    if (now === null || el.closest("[translate=no]")) return;
    let own = values.get(el);
    if (!own) values.set(el, own = {});
    const known = own[name], source = known && known.out === now ? known.source : now;
    const out = tr(source);
    own[name] = {source, out};
    if (out !== now) el.setAttribute(name, out);
  }
  function walk(node) {
    if (node.nodeType === 3) return text(node);
    if (node.nodeType !== 1) return;
    for (const name of attrs) if (node.hasAttribute(name)) attribute(node, name);
    for (const child of node.childNodes) walk(child);
  }
  function watch() {
    observer ??= new MutationObserver(changes => {
      for (const change of changes) {
        if (change.type === "characterData") text(change.target);
        else if (change.type === "attributes") attribute(change.target, change.attributeName);
        else change.addedNodes.forEach(walk);
      }
    });
    observer.observe(document.body, {subtree:true, childList:true, characterData:true,
      attributes:true, attributeFilter:attrs});
  }
  async function apply() {
    const lang = wanted();
    root.lang = lang;
    root.dir = lang === "fa" ? "rtl" : "ltr";
    observer?.disconnect();
    try {
      if (lang === "fa") compile(await (await fetch("i18n/fa.json")).json());
      else { exact = null; patterns = []; seen.clear(); }
    } catch {
      exact = null;
      root.lang = "en"; root.dir = "ltr";
    }
    walk(document.body);
    if (exact) watch();
    root.classList.remove("loading");
    dispatchEvent(new Event("languagechanged"));
  }
  function choose(next) {
    choice = next;
    try { localStorage.setItem("language", next); } catch {}
    return apply();
  }
  // The floating dashboard follows a change made in the main window.
  addEventListener("storage", e => {
    if (e.key === "language") { choice = e.newValue || "system"; apply(); }
  });

  let regions;
  return {
    tr, digits, choose, ready:apply(),
    get choice() { return choice; },
    get lang() { return root.lang; },
    /** The English source of a text node, whatever language is on screen. */
    source: node => { const known = texts.get(node); return squash(known && known.out === node.data ? known.source : node.data); },
    country(code, name) {
      if (root.lang !== "fa") return name;
      try { return (regions ??= new Intl.DisplayNames(["fa"],{type:"region"})).of(code) || name; }
      catch { return name; }
    },
  };
})();
