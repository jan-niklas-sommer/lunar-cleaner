function sortRows(){
 const mode=$("sort").value,cmp=(a,b)=>a.id.localeCompare(b.id);
 return [...selection].sort((a,b)=>mode==="slow"?((b.first_paid_s??Infinity)-(a.first_paid_s??Infinity)||cmp(a,b)):mode==="low"?a.direct_m2-b.direct_m2||cmp(a,b):mode==="gap"?(b.end_gap??-1)-(a.end_gap??-1)||cmp(a,b):cmp(a,b));
}
function drawRuns(){
 const rs=sortRows(),maxPage=Math.max(0,Math.ceil(rs.length/pageSize)-1);page=Math.min(page,maxPage);
 const visible=rs.slice(page*pageSize,page*pageSize+pageSize);
 $("runTable").innerHTML=rs.length?table(["Lauf-ID","Profil","Gruppe","Erster Kauf","Kaufzeit","Direkt m²","Hexe","Ende"],visible.map(r=>tr(['<button class="run-id" data-id="'+esc(r.id)+'">'+esc(r.id)+'</button>',pd(r.profile),esc(cohortLabel(r.cohort)),esc(name(r.first_key)),sec(r.first_paid_s),fmt(r.direct_m2),fmt(r.completed_hexes),reason(r)]))):empty();
 $("pageCount").textContent=rs.length?fmt(page*pageSize+1)+"–"+fmt(Math.min(rs.length,(page+1)*pageSize))+" von "+fmt(rs.length):"0 Läufe";
 $("prev").disabled=page===0;$("next").disabled=page>=maxPage;
 $("runTable").querySelectorAll("[data-id]").forEach(b=>b.onclick=()=>openRun(rs.find(r=>r.id===b.dataset.id)));
}
function config(r){
 const overrides=Object.fromEntries(Object.entries(S.cohorts[r.cohort]).filter(([k])=>k!=="label"&&k!=="stress"));
 return {...S.base_assumptions,...overrides,players:r.players,strategy:r.strategy,seed:r.seed};
}
function replay(r){
 const cfg=config(r),path=S.profiles[r.profile].file,quote=s=>"'"+s.replaceAll("'","''")+"'";
 return ["python","-B","tools/simulation/progression.py","--profile",quote(path),...Object.entries(cfg).filter(([,v])=>v!=null).flatMap(([k,v])=>["--"+k.replaceAll("_","-"),String(v)]),"--sample-times",S.sample_times.join(","),"--format","json","--summary-only"].join(" ");
}
function openRun(r){
 if(!r)return;chosen=r;const meta=S.profiles[r.profile],cfg=config(r),timeline=r.purchases;
 $("detailBody").innerHTML='<h3 class="mono">'+esc(r.id)+'</h3><div class="detail-meta">'+[
 mini("Ende",esc(name(r.end_reason)),sec(r.elapsed_s)),mini("Erster Kauf",sec(r.first_paid_s),name(r.first_key)),mini("Endkonto",fmt(r.cash),fmt(r.spent)+" ausgegeben"),mini("Direktfläche",fmt(r.direct_m2)+" m²",fmt(r.robot_m2)+" m² durch Roboter"),mini("Einnahmen",fmt(r.income_total),fmt(r.income_bonus)+" Hexbonus"),mini("Nächstes Ziel",esc(name(r.end_goal)),r.end_gap!=null?fmt(r.end_gap,2)+" fehlt":"kein geplantes Ziel")].join("")+'</div>'+
 '<p><strong>Profil:</strong> '+esc(meta.file)+'<br><code>SHA-256 '+esc(meta.sha256)+'</code></p><div class="inline-tools"><strong>Replay aus Repo-Stamm</strong><button id="copyReplay">Befehl markieren / kopieren</button></div><pre id="replayText" tabindex="0">'+esc(replay(r))+'</pre>'+
 '<p>Effektive Teamrate × '+fmt(r.effective_human,3)+' · Roboterrate × '+fmt(r.effective_robot,3)+' · Start '+sec(r.time_start_s)+' · Weg '+sec(r.time_travel_s)+' · Zuweisung '+sec(r.time_assignment_s)+' · Kauf '+sec(r.time_shopping_s)+' · Arbeit '+sec(r.time_work_s)+'</p>'+
 '<h3>Einnahmen, Ausgaben und Teamkonto im Verlauf</h3>'+runMoneyPlot(r,meta)+'<h3>Gebuchte Anschaffungen</h3>'+(timeline.length?'<div class="table-wrap">'+table(["Artikel","Zeit","Bezahlbar ab","Preis","Konto danach","Marginale m²/s","Amort. Arbeit"],timeline.map(p=>tr([esc(name(p[0])),sec(p[1]),sec(p[2]),fmt(p[3],2),fmt(p[4],2),fmt(p[5],3),sec(p[6])])))+'</div>':'<p class="notice">Kein Kauf nach der einmaligen Atemfreischaltung.</p>')+
 '<h3 style="margin-top:18px">Nicht erworbene Artikel / Zielwartezeit</h3><div class="table-wrap">'+table(["Artikel","Status","Arbeit mit diesem Kaufziel"],items.map((k,i)=>({k,i})).filter(({i})=>r.status[i]!=="purchased").map(({k,i})=>tr([esc(name(k)),esc(statuses[r.status[i]]),sec(r.wait_s[i])])))+'</div><details style="margin-top:18px"><summary>Alle Eingangsannahmen (JSON)</summary><pre>'+esc(JSON.stringify(cfg,null,2))+'</pre></details>';
 $("copyReplay").onclick=()=>{const rng=document.createRange();rng.selectNodeContents($("replayText"));const sel=window.getSelection();sel.removeAllRanges();sel.addRange(rng);if(navigator.clipboard)navigator.clipboard.writeText(replay(r)).catch(()=>{});};
 $("detail").scrollIntoView({block:"start"});$("replayText").focus({preventScroll:true});
}
function cell(v){let s=v==null?"":typeof v==="object"?JSON.stringify(v):String(v);if(typeof v==="string"&&/^[=+@\-]/.test(s))s="'"+s;return '"'+s.replaceAll('"','""')+'"'}
function exportSelection(){
 const scalar=keys.slice(0,-5),h=[...scalar,"profile_file","profile_sha256","stress_case","assumptions","replay_command",...items.map(k=>"time_"+k+"_s"),...items.map(k=>"status_"+k),...items.map(k=>"work_towards_"+k+"_s"),"purchase_ledger_json","sampled_ledger_json"];
 const data=[h,...selection.map(r=>[...scalar.map(k=>r[k]),S.profiles[r.profile].file,S.profiles[r.profile].sha256,S.cohorts[r.cohort].stress,config(r),replay(r),...r.buy_times,...r.status,...r.wait_s,r.purchases,r.timeline])].map(a=>a.map(cell).join(",")).join("\n");
 const url=URL.createObjectURL(new Blob(["\ufeff",data,"\n"],{type:"text/csv;charset=utf-8"}));const a=document.createElement("a");a.href=url;a.download="E193-Auswahl.csv";a.click();setTimeout(()=>URL.revokeObjectURL(url),2000);
}
function renderStatic(){
 const a=S.profiles.A,b=S.profiles.B,changes=items.filter(k=>JSON.stringify(a.products[k])!==JSON.stringify(b.products[k]));
 $("profileDiff").innerHTML=changes.length?'<p class="notice"><strong>Unterschiede im modellierten Katalog:</strong> '+changes.map(k=>esc(name(k))+": "+fmt(a.products[k]?.price,2)+" → "+fmt(b.products[k]?.price,2)+" · "+fmt(a.products[k]?.nominal_m2_s,2)+" → "+fmt(b.products[k]?.nominal_m2_s,2)+" m²/s").join("; ")+'</p>':'<p class="notice">Keine Preis-/Ratenänderung im modellierten Katalog; andere Eingangsgrößen im Profil prüfen.</p>';
 $("profiles").innerHTML=["A","B"].map(p=>{const m=S.profiles[p];return '<div class="profile-card">'+pd(p)+'<p>'+esc(m.file)+'</p><code>'+esc(m.sha256)+'</code><p>Start '+fmt(m.start_budget,2)+' · Flächenlohn '+fmt(m.money_per_m2,2)+' · '+fmt(m.field_count)+' Felder · Grundbonus '+fmt(m.base_bonus,2)+' · Anstieg '+fmt(m.bonus_step,2)+' · Restlohn '+(m.pay_rest?"ja":"nein")+'</p><p class="small">Nicht ausgewertete Profilabschnitte: '+esc(m.ignored_sections.join(", "))+'.</p></div>'}).join("");
 const unsupported=new Map();["A","B"].forEach(p=>Object.entries(S.profiles[p].not_modelled).forEach(([k,v])=>{if(!unsupported.has(k))unsupported.set(k,[]);unsupported.get(k).push(p+": "+v)}));
 $("notModelled").innerHTML='<p>'+fmt(unsupported.size)+' separate Artikel-/Ausbau-IDs aus beiden Profilen. Sie werden nicht in die Unbezahlbar- oder Übersprungen-Statistik eingerechnet.</p><ul class="all-not">'+[...unsupported.entries()].map(([k,v])=>'<li><strong>'+esc(k)+'</strong> · '+esc(v.join(" / "))+'</li>').join("")+'</ul>';
 $("method").innerHTML='<p><strong>Aufbau:</strong> '+fmt(S.seeds)+' gepaarte Seeds je Normalgruppe, '+fmt(S.stress_seeds)+' je Stressgruppe. '+sec(S.duration_s)+' maximal. 2 Profile × 2 Teamgrößen × 3 Kaufregeln. Quantile linear zwischen sortierten Rängen. Median der Paardifferenzen statt Differenz unpaariger Mediane.</p><details><summary>Modellannahmen und Grenzen vollständig lesen</summary><ul>'+S.limits.map(l=>'<li>'+esc(l)+'</li>').join("")+'</ul></details><details><summary>Quelldateien und Generator-Fingerprints</summary><pre>'+esc(JSON.stringify({...S.source_hashes,...S.calculator_formula_hashes},null,2))+'</pre></details>';
 $("footer").textContent=S.schema+" · Standalone · "+fmt(rows.length)+" gespeicherte Läufe · keine Verbindungen zu externen Diensten";
}
fields.forEach(k=>$(k).addEventListener("input",update));$("sort").onchange=()=>{page=0;drawRuns()};$("prev").onclick=()=>{page--;drawRuns()};$("next").onclick=()=>{page++;drawRuns()};
$("reset").onclick=()=>{fields.forEach(k=>$(k).value=k==="cohort"?"normal":k==="minActivity"?"0":k==="maxActivity"?"100":"");$("sort").value="slow";chosen=null;$("detailBody").innerHTML="<p>Oben einen Lauf wählen.</p>";update()};
$("export").onclick=exportSelection;
renderStatic();update();