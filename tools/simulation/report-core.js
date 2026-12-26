"use strict";
const D=JSON.parse(document.getElementById("data").textContent),S=D.spec,keys=S.metrics,items=S.products;
const rows=D.rows.map(r=>Object.fromEntries(keys.map((k,i)=>[k,r[i]]))),$=id=>document.getElementById(id);
const esc=x=>String(x??"").replaceAll("&","&amp;").replaceAll("<","&lt;").replaceAll(">","&gt;").replaceAll('"',"&quot;").replaceAll("'","&#39;");
const names={instant:"Sofortkauf",save:"Sparen",automation:"Automation",horizon:"Zeithorizont",stalled_no_productive_rate:"Keine wirksame Rate",stalled_precision:"Zahlengrenze",target_reached:"Ziel erreicht",planet_completed:"Planet fertig",atem:"Atem",feuerstock:"Feuerstein & Stahl",grosser_roboter:"Großer Roboter",kleiner_roboter:"Kleiner Roboter",feuerzeug:"Feuerzeug",sturmfeuerzeug:"Sturmfeuerzeug",bunsenbrenner:"Bunsenbrenner",unkrautbrenner:"Unkrautbrenner",doppel_unkrautbrenner:"Doppelter Unkrautbrenner",flammenwerfer:"Flammenwerfer",grosser_flammenwerfer:"Großer Flammenwerfer",lava_gun:"Lava-Gun",lavawerfer:"Lavawerfer",plasmapistole:"Plasmapistole",plasmagewehr:"Plasmagewehr",plasmawerfer:"Plasmawerfer"};
const name=x=>names[x]||String(x??"—").replaceAll("_"," ");
const fmt=(x,d=0)=>x==null?"—":Number(x).toLocaleString("de-DE",{minimumFractionDigits:d,maximumFractionDigits:d});
const sec=x=>x==null?"—":fmt(x,1)+" s",pct=(x,y)=>y?fmt(100*x/y,1)+" %":"—";
const delta=(x,d=1,unit="")=>x==null?"—":(x>0?"+":"")+fmt(x,d)+unit;
const stat=(xs,q=.5)=>{const a=xs.filter(x=>x!=null&&Number.isFinite(x)).sort((a,b)=>a-b);if(!a.length)return null;let j=(a.length-1)*q,i=Math.floor(j);return a[i]+(a[Math.ceil(j)]-a[i])*(j-i)};
const sum=xs=>xs.reduce((a,b)=>a+b,0),isStall=r=>r.end_reason.startsWith("stalled");
const empty=()=>'<p class="empty">Keine Läufe in dieser Auswahl.</p>',cohortLabel=k=>S.cohorts[k]?.label||k;
const statuses={purchased:"Gekauft",not_affordable:"Nie bezahlbar",skipped_or_dominated:"Übersprungen / verdrängt",affordable_never_selected:"Bezahlbar, nicht gewählt",disabled_by_assumption:"Durch Annahme deaktiviert",not_modelled:"Nicht modelliert"};
const pd=d=>'<span class="pill '+(d==="A"?"a":"b")+'">Profil '+d+'</span>';
const reason=r=>'<span class="pill '+(isStall(r)?"blocked":r.end_reason==="planet_completed"?"end":"")+'">'+esc(name(r.end_reason))+'</span>';
function table(headers,body){return '<table><thead><tr>'+headers.map((h,i)=>'<th scope="col"'+(i>0?' class="num"':'')+'>'+h+'</th>').join("")+'</tr></thead><tbody>'+body.join("")+'</tbody></table>'}
function tr(c){return '<tr>'+c.map((v,i)=>'<td'+(i>0?' class="num"':'')+'>'+v+'</td>').join("")+'</tr>'}
function mini(label,value,sub=""){return '<div class="mini"><small>'+esc(label)+'</small><div class="metric">'+value+'</div><small>'+esc(sub)+'</small></div>'}
function kpi(label,value,sub,cls=""){return '<div class="kpi '+cls+'"><div class="label">'+esc(label)+'</div><div class="value">'+value+'</div><div class="sub">'+esc(sub)+'</div></div>'}
Object.entries(S.cohorts).forEach(([k,v])=>{const o=document.createElement("option");o.value=k;o.textContent=v.label;$("cohort").append(o)});
const fields=["profile","players","strategy","cohort","seed","outcome","minActivity","maxActivity"];
let selection=[],page=0,pageSize=20,chosen=null;
function currentRows(){
 const f=Object.fromEntries(fields.map(k=>[k,$(k).value]));
 const amin=Math.min(100,Math.max(0,+f.minActivity||0))/100,amax=f.maxActivity===""?1:Math.min(100,Math.max(0,+f.maxActivity))/100;
 return rows.filter(r=>(!f.profile||r.profile===f.profile)&&(!f.players||r.players===+f.players)&&(!f.strategy||r.strategy===f.strategy)&&
 (f.cohort==="all"||f.cohort==="normal"&&!S.cohorts[r.cohort].stress||f.cohort==="stress"&&S.cohorts[r.cohort].stress||f.cohort===r.cohort)&&
 (f.seed===""||r.seed===+f.seed)&&(!f.outcome||f.outcome==="stalled"&&isStall(r)||r.end_reason===f.outcome)&&r.activity>=amin&&r.activity<=amax);
}
function update(){
 selection=currentRows();page=0;
 const n=selection.length,normal=selection.filter(r=>!S.cohorts[r.cohort].stress).length,stress=n-normal;
 $("filterCount").textContent=fmt(n)+" von "+fmt(rows.length)+" Läufen · "+fmt(normal)+" normal · "+fmt(stress)+" Stress";
 $("export").disabled=!n;
 const times=selection.map(r=>r.first_paid_s),absent=times.filter(x=>x==null).length,stalls=selection.filter(isStall).length,horizons=selection.filter(r=>r.end_reason==="horizon").length,other=n-stalls-horizons;
 $("kpis").innerHTML=[
 kpi("Erster Kauf · Median",sec(stat(times)),fmt(n-absent)+"/"+fmt(n)+" gekauft · P90 "+sec(stat(times,.9))+" · P95 "+sec(stat(times,.95)),"ice"),
 kpi("Direktfläche · Median",stat(selection.map(r=>r.direct_m2))==null?"—":fmt(stat(selection.map(r=>r.direct_m2)))+" m²","Abgeschlossene Hexe · Median "+fmt(stat(selection.map(r=>r.completed_hexes)),1)),
 kpi("Teamkonto · Median",fmt(stat(selection.map(r=>r.cash))),"Einnahmen · Median "+fmt(stat(selection.map(r=>r.income_total)))),
 kpi("Festgefahren",fmt(stalls),pct(stalls,n)+" · Horizont "+fmt(horizons)+" · sonstige "+fmt(other),"warm")].join("");
 drawHist();drawPairs();drawStrategy();drawIncomeTimeline();drawUpgrades();drawRuns();
 if(chosen&&!selection.some(r=>r.id===chosen.id)){chosen=null;$("detailBody").innerHTML='<p>Der zuvor geöffnete Lauf gehört nicht mehr zur Auswahl.</p>'}
}
function drawHist(){
 const edges=[15,30,45,60,90,120,180,300,600,Infinity],labels=["0–15","15–30","30–45","45–60","60–90","90–120","120–180","180–300","300–600","600+"];
 const bins=edges.map(()=>[0,0]);let no=[0,0];
 selection.forEach(r=>{let p=r.profile==="A"?0:1;if(r.first_paid_s==null)no[p]++;else bins[edges.findIndex(e=>r.first_paid_s<e)][p]++});
 const max=Math.max(1,...bins.flat());
 $("histogram").innerHTML=!selection.length?empty():'<div class="hist" role="img" aria-label="Histogramm erstes bezahltes Upgrade: '+esc(labels.map((label,i)=>label+" Sekunden: A "+bins[i][0]+", B "+bins[i][1]).join("; "))+'">'+bins.map((v,i)=>'<div class="col" title="'+esc(labels[i]+" s: A "+v[0]+" / B "+v[1])+'"><div class="n">'+fmt(v[0]+v[1])+'</div><div class="column"><b style="height:'+(v[0]/max*100)+'%"></b><b style="height:'+(v[1]/max*100)+'%"></b></div><div class="bucket">'+labels[i]+'</div></div>').join("")+'</div>';
 $("noBuy").textContent="Kein erster Kauf: A "+fmt(no[0])+" · B "+fmt(no[1])+" (nicht als 0 Sekunden gezählt).";
}
function drawPairs(){
 const by=new Map();for(const r of selection){if(!by.has(r.pair))by.set(r.pair,{});by.get(r.pair)[r.profile]=r}
 const pairs=[...by.values()].filter(p=>p.A&&p.B),both=pairs.filter(p=>p.A.first_paid_s!=null&&p.B.first_paid_s!=null);
 $("pairs").innerHTML=[mini("Vollständige Paare",fmt(pairs.length),fmt(both.length)+" mit beidseitigem Kauf"),
 mini("Δ erster Kauf",delta(stat(both.map(p=>p.B.first_paid_s-p.A.first_paid_s)),1," s"),"Median · nur beidseitig gekauft"),
 mini("Δ direkte Fläche",delta(stat(pairs.map(p=>p.B.direct_m2-p.A.direct_m2)),0," m²"),"Median · identische Annahmen")].join("");
}
function group(p,s){return selection.filter(r=>r.profile===p&&r.strategy===s)}
function drawStrategy(){
 const combos=["A","B"].flatMap(p=>["instant","save","automation"].map(s=>({p,s,rs:group(p,s)}))).filter(g=>g.rs.length);
 const amounts=combos.map(g=>stat(g.rs.map(r=>r.direct_m2))),max=Math.max(1,...amounts);
 $("areaChart").innerHTML=combos.length?combos.map((g,i)=>'<div class="barrow"><span>'+g.p+' · '+esc(name(g.s))+'</span><div class="track" role="img" aria-label="'+fmt(amounts[i])+' Quadratmeter"><div class="bar '+(g.p==="B"?"b":"")+'" style="width:'+(amounts[i]/max*100)+'%"></div></div><span class="right">'+fmt(amounts[i])+' m²</span></div>').join(""):empty();
 const income=["instant","save","automation"].map(s=>({s,rs:selection.filter(r=>r.strategy===s)})).filter(g=>g.rs.length);
 $("incomeChart").innerHTML=income.length?income.map(g=>{const amounts=["income_direct","income_rest","income_bonus"].map(k=>sum(g.rs.map(r=>r[k]))),all=sum(amounts);
 return '<div class="barrow"><span>'+esc(name(g.s))+'</span><div class="track" role="img" aria-label="'+amounts.map((a,i)=>["Direktfläche","Restfläche","Bonus"][i]+" "+pct(a,all)).join(", ")+'">'+amounts.map((a,i)=>'<div title="'+["Direkt","Rest","Bonus"][i]+': '+pct(a,all)+'" class="bar '+["","b","c"][i]+'" style="width:'+(all?a/all*100:0)+'%"></div>').join("")+'</div><span class="right">'+fmt(stat(g.rs.map(r=>r.income_total)))+'</span></div>'}).join("")+'<p class="small">Rechts: Median der Gesamteinnahmen je Lauf.</p>':empty();
 $("compareTable").innerHTML=combos.length?table(["Profil · Regel","N","Erster Kauf P50","P90 / P95","Kein Kauf","Hexe P50","Einnahmen P50","Ausgaben P50","Amortisation P50*","Festgefahren"],combos.map(g=>{const rs=g.rs,t=rs.map(r=>r.first_paid_s),roi=rs.flatMap(r=>r.purchases.map(p=>p[6]));
 return tr([pd(g.p)+" "+esc(name(g.s)),fmt(rs.length),sec(stat(t)),sec(stat(t,.9))+" / "+sec(stat(t,.95)),fmt(t.filter(x=>x==null).length),fmt(stat(rs.map(r=>r.completed_hexes)),1),fmt(stat(rs.map(r=>r.income_total))),fmt(stat(rs.map(r=>r.spent))),sec(stat(roi)),fmt(rs.filter(isStall).length)])})):empty();
}
function drawUpgrades(){
 const n=selection.length;
 $("upgradeTable").innerHTML=n?table(["Artikel","Erworben","P50","P90","P95","Unbezahlbar","Übersprungen","Deaktiviert","Nicht modelliert","Arbeit bis Ziel Ø"],items.map((k,i)=>{
 const ts=selection.map(r=>r.buy_times[i]),status=selection.map(r=>r.status[i]),b=ts.filter(x=>x!=null).length,s=status.filter(x=>x==="skipped_or_dominated"||x==="affordable_never_selected").length;
 return tr([esc(name(k)),fmt(b)+"/"+fmt(n)+" · "+pct(b,n),sec(stat(ts)),sec(stat(ts,.9)),sec(stat(ts,.95)),fmt(status.filter(x=>x==="not_affordable").length),fmt(s),fmt(status.filter(x=>x==="disabled_by_assumption").length),fmt(status.filter(x=>x==="not_modelled").length),sec(sum(selection.map(r=>r.wait_s[i]))/n)]);
 })):empty();
}
