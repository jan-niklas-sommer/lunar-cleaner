/* Offline-Bedientest mit einem kleinen DOM-Ersatz. Kein Browser und kein Decoder. */
"use strict";
const vm = require("node:vm");
const check = require("node:assert/strict");
const input = JSON.parse(require("node:fs").readFileSync(0,"utf8"));

class Element {
  constructor(tag, attrs={}) {
    this.tagName = tag.toUpperCase();
    this.attrs = attrs;
    this.id = attrs.id;
    this.dataset = {};
    for (const [k,v] of Object.entries(attrs)) if (k.startsWith("data-")) this.dataset[k.slice(5)]=v;
    this.listeners = {};
    this.style = {setProperty(k,v){this[k]=v;}};
    this.classes = new Set((attrs.class||"").split(" "));
    this.classList = {toggle:(k,on)=>on ? this.classes.add(k) : this.classes.delete(k)};
    this.children = [];
    this.hidden = Object.hasOwn(attrs,"hidden");
    this.paused = true;
    this.open = false;
    this.scrollTop = 0;
    this.currentTime = 0;
    this.duration = NaN;
    this.autoplay = false;
    this.played = 0;
    this.textContent = "";
  }
  get firstElementChild(){return this.children[0];}
  setAttribute(k,v){this.attrs[k]=v;}
  removeAttribute(k){delete this.attrs[k];}
  append(...items){this.children.push(...items);}
  replaceChildren(...items){this.children=items;}
  addEventListener(k,f){(this.listeners[k]??=[]).push(f);}
  emit(k,event={}){for (const f of this.listeners[k]||[]) f(event);}
  click(){if(!this.disabled)this.emit("click");}
  showModal(){this.open=true;}
  close(){this.open=false;}
  focus(){this.focused=true;}
  contains(el){return this.children.includes(el);}
  getBoundingClientRect(){return {top:0,bottom:0};}
  load(){this.currentTime=0;this.currentSrc=this.src;this.ended=false;}
  play(){this.paused=false;this.played++;this.emit("play");return Promise.resolve();}
  pause(){this.paused=true;this.emit("pause");}
}

function setup(films) {
  const elements=input.elements.map(([tag,attr])=>new Element(tag,attr));
  const document=new Element("document");
  document.documentElement=elements[0];
  const $=id=>elements.find(n=>n.id===id);
  document.getElementById=$;
  document.createElement=tag=>new Element(tag);
  document.querySelectorAll=sel=>elements.filter(n=>Object.hasOwn(n.attrs,sel.slice(1,-1)));
  $("inventory").textContent=JSON.stringify(films);
  vm.runInNewContext(input.js,{document,requestAnimationFrame:()=>0},{timeout:2000});
  const v=$("film");
  const key=k=>document.emit("keydown",{key:k,target:document,preventDefault(){}});
  function ready() {
    const f=films.find(f=>Object.values(f.versions).some(m=>m.path===v.src));
    check.ok(f, "Lokale Videoquelle");
    v.duration=f.frames/f.fps;
    v.emit("loadedmetadata");
    check.equal(v.paused,true);
    return f;
  }
  return {$,v,key,ready};
}

const films=input.films;
const {$,v,key,ready}=setup(films);
const normal=films.filter(f=>f.section==="films");
const study=films.filter(f=>f.section==="study");
if (normal.length) {
  const first=ready();
  check.equal(first.section,"films");
  check.equal(v.paused,true);
  check.equal(v.played,0);
  check.equal(v.muted,true);
  check.ok($("alert").hidden);
  $("play").click();
  check.equal(v.paused,false);
  v.currentTime=1.09;
  v.emit("timeupdate");
  $("play").click();
  check.equal(v.paused,true);
  check.equal(Number($("seek").value),Math.min(first.frames-1,32));
  key("Home");
  check.equal(v.currentTime,0);
  key("ArrowLeft");
  check.equal(v.currentTime,0);
  key("ArrowRight");
  check.equal(Math.floor(v.currentTime*first.fps),Math.min(1,first.frames-1));
  key("End");
  check.equal(Math.floor(v.currentTime*first.fps),first.frames-1);
  key("ArrowRight");
  check.equal(Math.floor(v.currentTime*first.fps),first.frames-1);
  const mark=Math.min(first.frames-1,12);
  $("seek").value=String(mark);
  $("seek").emit("input");
  for (const [n,edition] of [["2","en"],["3","clean"],["1","de"]]) {
    if (!first.versions[edition]) continue;
    key(n);ready();
    check.equal(v.src, first.versions[edition].path);
    check.equal(Math.floor(v.currentTime*first.fps),mark);
    if (edition==="clean") {
      check.equal($("titles").disabled,true);
      check.equal($("items").children.length,first.cuts.length);
      check.equal($("markers").children.length,first.cuts.length-1);
    }
  }
  const pos=v.currentTime;
  $("language").click();
  check.equal(v.currentTime,pos);
  check.equal($("language").textContent,"Deutsch");
  $("language").click();
  key("m");
  check.equal(v.muted,false);
  key("p");
  check.equal(v.muted,true);
  check.ok($("desk").classes.has("phone"));
  key("m");
  check.equal(v.muted,true);
  key("s");
  check.equal($("zone").hidden,false);
  check.equal($("zone").style.left,(100*first.safe[0]/first.width)+"%");
  key("p");key("s");
  check.equal(v.muted,true);
  check.equal($("zone").hidden,true);
  key("?");
  check.equal($("dialog").open,true);
  $("close").click();
  check.equal($("dialog").open,false);
  const options=$("format").children;
  if(options.length>1){
    const target=options[1];
    target.click();
    const f=ready();
    check.notEqual(first.shape,f.shape);
    check.equal(v.currentTime,0);
    check.equal($("zone").style.left,100*f.safe[0]/f.width+"%");
  }
}
let count=0, pairs=0;
const visited = new Set();
for (const section of ["films","other","study"]) {
  const side=$(section);
  check.equal(side.children.length,new Set(films.filter(f=>f.section===section).map(f=>f.group)).size);
  for (let i=0;i<side.children.length;i++) {
    side.children[i].click();
    let f=ready();
    check.equal(f.section,section);
    check.equal($("alert").hidden,section==="films");
    if (section==="study") check.match($("alert").textContent,/--gesamtprobe/);
    const variants=films.filter(x=>x.group===f.group && x.shape===f.shape);
    if (variants.some(x=>x.letter==="A") && variants.some(x=>x.letter==="B")) {
      for (const k of ["b","a"]) {
        key("End");key(k);
        f=ready();
        check.equal(v.currentTime,0);
        check.equal(f.letter,k.toUpperCase());
      }
      pairs++;
    }
    $("scenes").click();
    check.equal($("items").children.length,f.cuts.length);
    const at=f.cuts.at(-1)[0];
    $("items").children.at(-1).firstElementChild.click();
    check.equal(Math.floor(v.currentTime*f.fps),at);
    for(const edition of Object.keys(f.versions)) {
      const b=$("editions").children.find(x=>x.dataset.key==="lang-"+edition);
      check.ok(b);
      b.click();
      ready();
      check.equal(v.src,f.versions[edition].path);
      check.equal(Math.floor(v.currentTime*f.fps),at);
      if(f.versions[edition].cues?.length) {
        $("titles").click();
        check.equal($("items").children.length,f.versions[edition].cues.length);
      }
    }
    const family=films.filter(m=>m.group===f.group);
    for(const entry of family) {
      const shape=$("format").children.find(b=>b.dataset.key==="shape-"+entry.shape);
      if(shape){shape.click();ready();}
      if(entry.letter) {key(entry.letter.toLowerCase());ready();}
      for(const [code,edition] of Object.entries(entry.versions)) {
        const mark=Math.min(19,entry.frames-1);
        $("seek").value=String(mark);
        $("seek").emit("input");
        const pick=$("editions").children.find(b=>b.dataset.key==="lang-"+code);
        pick.click();
        ready();
        check.equal(v.src,edition.path);
        check.equal(Math.floor(v.currentTime*entry.fps),mark);
        check.equal($("digest").textContent,edition.sha);
        check.equal($("alert").hidden,entry.section==="films");
        visited.add(edition.path);
      }
    }
    count++;
  }
}
if(study.length) {
  const lonely=setup(study);
  check.equal(lonely.v.src,undefined);
  check.equal(lonely.v.played,0);
  lonely.$("study").children[0].click();
  check.equal(lonely.ready().section,"study");
}
if(normal.length) {
  const entry=structuredClone(normal[0]);
  entry.qa={state:"missing"};
  const pending=setup([entry]);
  check.ok(!pending.$("state").classes.has("good"));
  check.match(pending.$("state").textContent,/Kein Gleichlaufbericht/);
  pending.v.emit("error");
  check.equal(pending.$("problem").hidden,false);
}
check.equal(visited.size,films.reduce((n,f)=>n+Object.keys(f.versions).length,0));
console.log("DOM-Ersatz geprüft.",count,"Motive,",pairs,"A/B-Paare,",visited.size,"Medienpfade.");
