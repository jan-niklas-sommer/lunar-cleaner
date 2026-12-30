(() => {
  "use strict";
  const $ = id => document.getElementById(id);
  const films = JSON.parse($("inventory").textContent);
  const video = $("film");
  const words = {
    brand:["Filmsichtung","Film review"],
    subtitle:["Interne Vorabexporte • Eisplanet ist Arbeitstitel","Internal previews • Eisplanet is a working title"],
    language:["English","Deutsch"], keys:["Tasten","Shortcuts"], close:["Schließen","Close"],
    library:["Filme","Films"], work:["Vorschaubild und Wiedergabe","Preview and playback"],
    other:["Interne Studien","Internal studies"], study:["Wohnraumstudie","Interior study"],
    separate:["Separater Innenraum. Keine reguläre Runde. Kein Store-Einsatz.","Separate interior. Outside a regular run. Keep out of stores."],
    studyWarn:["Interne Wohnraumstudie · --gesamtprobe · Keine bezahlte Runde. Für Store und Werbung gesperrt.",
               "Internal interior study · --gesamtprobe · Outside a paid run. Exclude from stores and ads."],
    otherWarn:["Separate interne Studie. Für Store und Werbung gesperrt.","Separate internal study. Exclude from stores and ads."],
    format:["Bildformat","Aspect ratio"], variant:["Schnitt ab Anfang","Cut from the start"], edition:["Fassung am selben Bild","Version at the same frame"],
    first:["Erstes Bild","First frame"], prev:["Ein Bild zurück","Previous frame"], next:["Ein Bild vor","Next frame"],
    last:["Letztes Bild","Last frame"], play:["Abspielen","Play"], pause:["Pause","Pause"],
    seek:["Bildposition","Frame position"], mute:["Stumm","Mute"], phone:["Telefon","Phone"], mask:["Maske","Mask"],
    safe:["Sichere Titelfläche","Title-safe area"], phoneSize:["Stumme Vorschau bis","Muted preview up to"],
    frame:["Bild","Frame"], fps:["B/s","fps"], notes:["Schnittbuch","Edit notes"],
    titles:["Titel","Titles"], scenes:["Schnitte","Cuts"], source:["Datei und SHA-256","File and SHA-256"],
    check:["Lokale Prüfung","Local check"], clean:["Ohne Titel","Clean"], noTitles:["Keine Textspur","No text track"],
    pending:["Kein Gleichlaufbericht","No alignment report"], invalid:["Prüfbericht nicht lesbar","Report unreadable"],
    mismatch:["Prüfbericht passt nicht zum Export","Report does not match export"],
    checked:["Gleichlauf ohne Befund","Alignment checked, no findings"],
    review:["Gleichlauf mit Prüfhinweis","Alignment checked, review notes"],
    flags:["Befunde im Prüfbericht","Findings in report"], still:["Ruhiges Bild prüfen","Check still frames"],
    soundOK:["Tonspuren bytegleich","Audio streams match byte for byte"],
    soundDiff:["Tonspuren weichen ab","Audio streams differ"],
    local:["MP4-Datei verifiziert","MP4 file verified"], captionOK:["SRT abgeglichen","SRT matched"],
    srt:["SRT fehlt. Titel aus Schnittliste.","SRT unavailable. Using the edit list."],
    captions:["SRT weicht ab. Titel aus Schnittliste.","SRT differs. Using the edit list."],
    missing:["MP4 fehlt","MP4 missing"], hash:["MP4-Prüfsumme weicht ab","MP4 checksum mismatch"],
    sped:["Zeitraffung in der Schnittliste","Time compression in the edit list"],
    offline:["Nur lokal · Keine Veröffentlichung","Local only · No publication"],
    hint:["A / B ab Anfang · 1 / 2 / 3 am selben Bild · ← / → Einzelbild","A / B from start · 1 / 2 / 3 at same frame · ← / → frame step"],
    helpNote:["Jeder Wechsel pausiert die Wiedergabe. Die Maske zeigt die interne Titelgrenze. Der Telefonmodus verkleinert die Ansicht und schaltet den Ton aus.",
              "Switching pauses playback. The mask shows the internal title boundaries. Phone mode reduces the preview and mutes audio."],
    choose:["Eine Studie in der separaten Liste auswählen.","Select a study from the separate list."],
    loadError:["Das Video lässt sich nicht laden. Den Medienordner und die MP4-Unterstützung prüfen.",
               "Could not load this video. Check the media folder and MP4 support."],
    playError:["Wiedergabe unterbrochen. Zum Fortsetzen erneut starten.","Playback interrupted. Press play again to resume."],
    timing:["Die Videolänge weicht von der Schnittliste ab.","Video duration differs from the edit list."],
    opening:["Einstieg","Opening"], cut:["Schnitt","Cut"],
    ab:["Zum Anfang von A oder B","Start of A or B"],
    editions:["Deutsch, Englisch, Clean am selben Bild","German, English, clean at the same frame"],
    step:["Ein Bild zurück oder vor","Step back or forward one frame"],
    edges:["Erstes oder letztes Bild","First or last frame"],
    toggle:["Abspielen oder pausieren","Play or pause"], keyboard:["Tastenhilfe","Show shortcuts"],
    flips:["Stumm, Telefon, Titelmaske","Mute, phone, title mask"],
    reference:["Aufnahmereferenz","Capture reference"], social:["Kurzfilm","Short film"],
    thaw:["Frühlingsanfang","First thaw"], progress:["Fortschritt","Progress"],
    duo:["Koop","Co-op"], auto:["Automation","Automation"], woods:["Waldplanet","Forest planet"],
    village:["Dorf","Village"], teaser:["Teaser","Reveal"], shortcut:["Kurztrailer","Cutdown"],
    promo:["Trailer","Trailers"], localFilm:["Film","Film"],
  };
  const names = {
    "atem":["Ein Atemzug","One breath"],
    "wohnstudie-ofen":["Ein Platz am Ofen","By the fire"],
    "zusammen":["Zwei Spuren. Eine Hütte.","Two paths. One cabin."],
    "tau":["Der erste Hauch Frühling","A hint of spring"],
    "spur":["Erst ein Atemzug. Dann ein Weg.","One breath. Then a path."],
    "helfer":["Du bist dran, kleiner Bot.","Your turn, little bot."],
    "heimlicht":["Bei uns brennt noch Licht.","We left a light on."],
    "gruss":["Für dich.","For you."],
    "auftakt":["Weck den Frühling.","Thaw a little world."],
    "spurwechsel":["Der erste grüne Weg","The first green path"],
    "welt":["Eine ganze kleine Welt","A whole little world"],
  };
  const labels = {"02":"reference","03":"thaw","04":"progress","05":"duo",
                  "06":"auto","07":"woods","08":"promo"};
  const groups = [...new Set(films.map(f => f.group))].map(group => films.filter(f => f.group === group));
  const state = {ui:0, movie:null, lang:"de", frame:0, ready:false, mute:true, phone:false,
                 mask:false, mode:"titles", problem:"", token:0, rows:[], active:-1};
  const t = key => (words[key] || [key,key])[state.ui];
  const text = (id, value) => { $(id).textContent = value; };
  const shown = (id, yes) => { $(id).hidden = !yes; };
  const pressed = (el, yes) => el.setAttribute("aria-pressed", String(!!yes));
  const title = f => names[f.stem]?.[state.ui] || f.card?.[state.ui] || f.stem.replace(/[-_]/g," ").replace(/^./u,x=>x.toLocaleUpperCase());
  const label = f => t(f.section !== "films" ? f.section : ({heimlicht:"village",gruss:"teaser",spurwechsel:"shortcut"}[f.stem] || labels[f.package.slice(0,2)] || "localFilm"));
  const formatTime = (n, fps = state.movie?.fps || 30) => {
    const pad = x => String(x).padStart(2,"0");
    return [Math.floor(n/(fps*60)), Math.floor(n/fps)%60, n%fps].map(pad).join(":");
  };
  const number = n => Number(n).toLocaleString(state.ui ? "en-US" : "de-DE",{maximumFractionDigits:2});
  const make = (tag, content) => {
    const node = document.createElement(tag);
    if (content !== undefined) node.textContent = content;
    return node;
  };
  const on = (id, handler) => $(id).addEventListener("click", handler);
  function labelButton(el, value) {
    el.title = value;
    el.setAttribute("aria-label", value);
  }
  function button(value, active, key, handler) {
    const b = make("button", value);
    b.type = "button";
    b.dataset.key = key;
    pressed(b,active);
    b.addEventListener("click",handler);
    return b;
  }
  function replace(id, nodes) {
    const parent = $(id);
    const key = parent.contains(document.activeElement) ? document.activeElement?.dataset.key : null;
    parent.replaceChildren(...nodes);
    if (key) nodes.find(n => n.dataset.key === key)?.focus({preventScroll:true});
  }
  function problem(key) {
    state.problem = key;
    text("problem",key ? t(key) : "");
    shown("problem", !!key);
  }
  function navigation() {
    for (const section of ["films","study","other"]) {
      const cards = groups.filter(g => g[0].section === section).map(g => {
        const first = g[0];
        const b = button("",state.movie?.group === first.group,first.group,() => select(g[0]));
        const shapes = [...new Set(g.map(v=>v.shape))].join(" / ");
        b.append(make("small",label(first) + " · " + shapes),make("strong",title(first)));
        return b;
      });
      replace(section,cards);
      if (section !== "films") shown(section+"Area",cards.length>0);
      else text("amount",cards.length);
    }
  }
  function switches() {
    const f = state.movie;
    const group = films.filter(m => m.group === f.group);
    const shapes = [...new Set(group.map(m=>m.shape))];
    replace("format",shapes.map(shape => {
      const target = group.find(m => m.shape === shape && m.letter === f.letter) || group.find(m=>m.shape===shape);
      const b = button(shape,f.shape===shape,"shape-"+shape,() => select(target));
      b.title = t("format") + " · " + shape;
      return b;
    }));
    shown("format",shapes.length>1);
    const candidates = group.filter(m=>m.shape===f.shape && m.letter);
    replace("variants",candidates.map(m => {
      const b = button(m.letter,m===f,"cut-"+m.letter,() => select(m));
      b.title = t("variant") + " · " + m.letter;
      b.setAttribute("aria-keyshortcuts",m.letter);
      return b;
    }));
    shown("variants",candidates.length>0);
    const keys = ["de","en","clean"];
    replace("editions",keys.filter(k=>f.versions[k]).map(k => {
      const b = button(k==="clean" ? "Clean" : k.toUpperCase(),k===state.lang,"lang-"+k,() => edition(k));
      b.title = t("edition") + " · " + (k === "clean" ? t("clean") : k.toUpperCase());
      b.setAttribute("aria-keyshortcuts",String(keys.indexOf(k)+1));
      return b;
    }));
    text("current",title(f));
    text("groupName",label(f) + (f.letter ? "  /  " + t("opening") + " " + f.letter : ""));
    shown("alert",f.section !== "films");
    text("alert",t(f.section==="study" ? "studyWarn" : "otherWarn"));
    text("rate", f.fps + " " + t("fps"));
    text("formatInfo",f.width + " × " + f.height + " · " + f.shape + " · " + number(f.frames/f.fps) + " s");
  }
  function quality() {
    const f = state.movie, qa = f.qa, file = f.versions[state.lang];
    text("state",t(qa.state==="missing" ? "pending" : qa.state));
    $("state").classList.toggle("good",qa.state==="checked");
    $("state").classList.toggle("fail",["flags","mismatch","invalid"].includes(qa.state));
    const details = [t("local") + (file.srt ? " · " + t("captionOK") : "")];
    if (qa.audio !== undefined && qa.state !== "mismatch")
      details.push(t(qa.audio ? "soundOK" : "soundDiff"));
    const levels = qa.rates?.[state.lang];
    if (levels && levels.every(Number.isFinite) && qa.state !== "mismatch")
      details.push(number(levels[0]) + " LUFS · " + number(levels[1]) + " dBTP");
    if (f.compressed) details.push(t("sped"));
    text("technical",details.join("\n"));
    const flags = f.warnings.map(x=>x[1].toUpperCase() + " · " + t(x[0]));
    for (const note of qa.notes || []) flags.push(t(note));
    if (qa.count) flags.push(t("flags") + " · " + qa.count);
    text("warning",flags.join("\n"));
    shown("warning",flags.length);
    text("name",decodeURIComponent(file.path) + " · " + number(file.bytes / 1000000) + " MB");
    text("digest",file.sha);
    text("proof",qa.path || "");
    shown("proof",!!qa.path);
  }
  function markers() {
    const f = state.movie, file=f.versions[state.lang];
    const nodes=[];
    for (const [at] of f.cuts.slice(1)) {
      const mark=make("i");
      mark.style.left=(100*at/f.frames)+"%";
      nodes.push(mark);
    }
    for (const [start,end] of file.cues || []) {
      const mark=make("i");
      mark.className="title";
      mark.style.left=(100*start/f.frames)+"%";
      mark.style.width=(100*(end-start)/f.frames)+"%";
      nodes.push(mark);
    }
    $("markers").replaceChildren(...nodes);
  }
  function notes() {
    const f=state.movie, cues=f.versions[state.lang].cues || [];
    const useTitles = cues.length && state.mode==="titles";
    $("titles").disabled=!cues.length;
    pressed($("titles"),useTitles);
    pressed($("scenes"),!useTitles);
    state.rows = useTitles ? cues : f.cuts.map(([a,b,take,other])=>[a,b,take+(other ? "\n+ "+other : "")]);
    state.active=-1;
    const nodes = state.rows.map(([from,to,caption])=>{
      const li=make("li");
      const b=make("button");
      b.type="button";
      b.append(make("time",formatTime(from)),make("span",caption));
      b.title = formatTime(from)+" – "+formatTime(to-1);
      b.addEventListener("click",()=>jump(from));
      li.append(b);
      return li;
    });
    $("items").replaceChildren(...nodes);
    position(state.frame);
  }
  function checks() {
    const f=state.movie;
    video.muted=state.phone || state.mute;
    $("mute").disabled=state.phone;
    pressed($("mute"),video.muted);
    pressed($("phone"),state.phone);
    pressed($("mask"),state.mask);
    $("desk").classList.toggle("phone",state.phone);
    shown("zone",state.mask);
    if (!f) return;
    const [x,y,r,b]=f.safe;
    const area=$("zone").style;
    area.left=100*x/f.width+"%"; area.right=100*(f.width-r)/f.width+"%";
    area.top=100*y/f.height+"%"; area.bottom=100*(f.height-b)/f.height+"%";
    const lines=[];
    if (state.phone) lines.push(t("phoneSize")+" "+(f.height>f.width ? "180 × 320":"320 × 180")+" px");
    if (state.mask) lines.push(t("safe")+" · "+x+","+y+" – "+r+","+b+" px");
    text("measure",lines.join(" · "));
    shown("measure",lines.length>0);
  }
  function transport() {
    const play = !video.paused && !video.ended;
    $("play").classList.toggle("playing",play);
    labelButton($("play"),t(play?"pause":"play"));
  }
  function render() {
    document.documentElement.lang = state.ui ? "en" : "de";
    document.title="Eisplanet · "+t("brand");
    for (const el of document.querySelectorAll("[data-i]")) el.textContent=t(el.dataset.i);
    for (const el of document.querySelectorAll("[data-label]")) labelButton(el,t(el.dataset.label));
    const shortcuts = [["A / B","ab"],["1 / 2 / 3","editions"],["← / →","step"],["Home / End","edges"],
                       ["Space","toggle"],["M / P / S","flips"],["?","keyboard"]];
    $("shortcuts").replaceChildren(...shortcuts.flatMap(([k,v])=>[make("dt",k),make("dd",t(v))]));
    navigation();
    if (!state.movie) {
      text("current",t("choose"));
      return;
    }
    switches(); quality(); markers(); notes(); checks(); transport(); problem(state.problem);
  }
  function position(n) {
    const f=state.movie;
    if (!f) return;
    state.frame=Math.max(0,Math.min(f.frames-1,Math.trunc(n)));
    $("seek").value=String(state.frame);
    $("seek").style.setProperty("--progress",100*state.frame/Math.max(1,f.frames-1)+"%");
    text("clock",formatTime(state.frame));
    text("count",t("frame")+" "+(state.frame+1)+" / "+f.frames);
    $("seek").setAttribute("aria-valuetext",$("count").textContent);
    const idx=state.rows.findIndex(([a,b])=>state.frame>=a && state.frame<b);
    if (idx!==state.active) {
      const row=$("items").children;
      if (state.active>=0) row[state.active]?.firstElementChild?.removeAttribute("aria-current");
      state.active=idx;
      if (idx>=0 && row[idx]) {
        row[idx].firstElementChild.setAttribute("aria-current","true");
        const box=$("items"), list=box.getBoundingClientRect(), selected=row[idx].getBoundingClientRect();
        if (selected.bottom>list.bottom || selected.top<list.top)
          box.scrollTop+=selected.top-list.top-12;
      }
    }
  }
  function timeFor(n) {
    return n===0 ? 0 : (n+.2)/state.movie.fps;
  }
  function jump(n) {
    if (!state.movie) return;
    video.pause();
    position(n);
    if (state.ready) video.currentTime=timeFor(state.frame);
  }
  function update() {
    if (!state.movie || !state.ready || video.seeking || video.paused) return;
    position(Math.floor(video.currentTime*state.movie.fps+.0001));
  }
  function ticking(token) {
    if (video.paused || token!==state.token || !state.movie) return;
    update();
    requestAnimationFrame(()=>ticking(token));
  }
  function play() {
    if (!state.movie || !state.ready) return;
    if (!video.paused) {
      update();
      video.pause();
      return;
    }
    if (video.ended || state.frame>=state.movie.frames-1) jump(0);
    if (state.problem==="playError") problem("");
    const token=state.token;
    video.play().catch(e=>{
      if (token===state.token && e.name!=="AbortError") problem("playError");
    });
  }
  function select(f, language, frame=0) {
    if (!f) return;
    const lang=language || state.lang;
    const edition=f.versions[lang] ? lang : Object.keys(f.versions)[0];
    video.pause();
    state.token++;
    state.movie=f;
    state.lang=edition;
    state.ready=false;
    state.frame=Math.min(frame,f.frames-1);
    state.problem="";
    $("seek").max=String(f.frames-1);
    $("desk").classList.toggle("landscape",f.width>f.height);
    $("screen").classList.toggle("wide",f.width>f.height);
    $("play").disabled=true;
    video.src=f.versions[edition].path;
    video.load();
    render();
  }
  function edition(lang) {
    if (!state.movie?.versions[lang] || state.lang===lang) return;
    update();
    select(state.movie,lang,state.frame);
  }
  function alternate(letter) {
    const f=state.movie;
    if (!f) return;
    const target=films.find(m=>m.group===f.group && m.shape===f.shape && m.letter===letter);
    if (target) select(target);
  }
  function changePhone() {
    state.phone=!state.phone;
    if (state.phone) state.mute=true;
    checks();
  }
  function mute() {
    if (!state.phone) state.mute=!state.mute;
    checks();
  }
  function mask() {
    state.mask=!state.mask;
    checks();
  }
  function language() {
    state.ui=1-state.ui;
    render();
  }
  function help() {
    video.pause();
    if (!$("dialog").open) $("dialog").showModal();
  }
  video.addEventListener("loadedmetadata",()=>{
    if (!state.movie) return;
    const f=state.movie;
    if (video.currentSrc && video.currentSrc!==video.src) return;
    state.ready=true;
    $("play").disabled=false;
    if (Number.isFinite(video.duration) && Math.abs(video.duration-f.frames/f.fps)>.045)
      problem("timing");
    video.currentTime=timeFor(state.frame);
  });
  video.addEventListener("error",()=>{
    state.ready=false;
    $("play").disabled=true;
    if (state.movie) problem("loadError");
  });
  video.addEventListener("play",()=>{transport();ticking(state.token);});
  video.addEventListener("pause",transport);
  video.addEventListener("timeupdate",update);
  video.addEventListener("ended",()=>{
    if (state.movie && state.ready) position(state.movie.frames-1);
    transport();
  });
  on("film",play);
  on("play",play);
  on("first",()=>jump(0));
  on("prev",()=>jump(state.frame-1));
  on("next",()=>jump(state.frame+1));
  on("last",()=>jump((state.movie?.frames || 1)-1));
  on("mute",mute);
  on("phone",changePhone);
  on("mask",mask);
  on("language",language);
  on("titles",()=>{if (state.movie) {state.mode="titles";notes();}});
  on("scenes",()=>{if (state.movie) {state.mode="scenes";notes();}});
  on("help",help);
  on("close",()=>$("dialog").close());
  $("seek").addEventListener("input",()=>jump(Number($("seek").value)));
  document.addEventListener("keydown",event=>{
    if (event.altKey || event.ctrlKey || event.metaKey || $("dialog").open) return;
    const key=event.key.toLowerCase(), tag=event.target?.tagName;
    if (key===" " && ["BUTTON","SUMMARY"].includes(tag)) return;
    if (tag==="INPUT" && ["home","end","arrowright","arrowleft"].includes(key)) return;
    if (event.repeat && !["arrowright","arrowleft"].includes(key)) return;
    if (!state.movie && key!=="?") return;
    const commands={
      " ":play, arrowleft:()=>jump(state.frame-1), arrowright:()=>jump(state.frame+1),
      home:()=>jump(0), end:()=>jump(state.movie.frames-1), a:()=>alternate("A"),
      b:()=>alternate("B"), "1":()=>edition("de"), "2":()=>edition("en"), "3":()=>edition("clean"),
      m:mute, p:changePhone, s:mask, "?":help,
    };
    if (Object.hasOwn(commands,key)) {
      event.preventDefault();
      commands[key]();
    }
  });
  const first=films.find(f=>f.section==="films");
  if (first) select(first);
  else render();
})();
