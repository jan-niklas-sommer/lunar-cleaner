/* Real ledger samples from the event engine; no end-value extrapolation. */
function linePlot(lines,title){
 if(!lines.length)return empty();
 const W=820,H=300,L=78,R=22,T=18,B=45;
 const maxX=Math.max(1,S.duration_s);
 const vals=lines.flatMap(l=>l.points.map(p=>p[1])),lo=Math.min(0,...vals),hi=Math.max(1,...vals);
 const scale=Math.pow(10,Math.floor(Math.log10(Math.max(hi,-lo))));
 const maxY=Math.ceil(hi/scale)*scale,minY=Math.floor(lo/scale)*scale;
 const x=t=>L+(W-L-R)*t/maxX,y=v=>H-B-(H-B-T)*(v-minY)/(maxY-minY);
 const label=v=>Math.abs(v)>=1e6?fmt(v/1e6,1)+" Mio.":Math.abs(v)>=1000?fmt(v/1000,1)+" Tsd.":fmt(v,0);
 let svg='<svg class="line-plot" viewBox="0 0 '+W+' '+H+'" role="img" aria-label="'+esc(title)+'"><title>'+esc(title)+'</title>';
 for(let i=0;i<=4;i++){const value=minY+(maxY-minY)*i/4,yy=y(value);svg+='<path d="M'+L+' '+yy+'H'+(W-R)+'" stroke="#315364" stroke-width="1"/><text x="'+(L-8)+'" y="'+(yy+4)+'" text-anchor="end">'+label(value)+'</text>';}
 for(let i=0;i<=4;i++){const value=maxX*i/4,xx=x(value);svg+='<path d="M'+xx+' '+T+'V'+(H-B)+'" stroke="#244553" stroke-width="1"/><text x="'+xx+'" y="'+(H-B+22)+'" text-anchor="middle">'+fmt(value/60,value%60?1:0)+'</text>';}
 svg+='<text x="'+(W-R)+'" y="'+(H-4)+'" text-anchor="end">Minuten</text>';
 for(const l of lines){
  svg+='<polyline fill="none" stroke="'+l.color+'" stroke-width="'+(l.width||2.8)+'" stroke-dasharray="'+(l.dash||"")+'" points="'+l.points.map(p=>x(p[0])+','+y(p[1])).join(" ")+'" stroke-linecap="round" stroke-linejoin="round"><title>'+esc(l.label)+'</title></polyline>';
  for(const p of l.points)svg+='<circle cx="'+x(p[0])+'" cy="'+y(p[1])+'" r="2.5" fill="'+l.color+'"><title>'+esc(l.label+" · "+fmt(p[0]/60,1)+" min · "+fmt(p[1],2))+'</title></circle>';
 }
 svg+='</svg><div class="legend">'+lines.map(l=>'<span><svg width="26" height="10" aria-hidden="true"><line x1="0" x2="26" y1="5" y2="5" stroke="'+l.color+'" stroke-width="3" stroke-dasharray="'+(l.dash||"")+'"/></svg> '+esc(l.label)+'</span>').join("")+'</div>';
 return svg;
}
function drawIncomeTimeline(){
 const groups=["A","B"].flatMap(p=>["instant","save","automation"].map(s=>({p,s,rs:group(p,s)}))).filter(g=>g.rs.length);
 const lines=groups.map(g=>({label:g.p+" · "+name(g.s), color:g.p==="A"?"#76d8eb":"#ffb45f",width:g.p==="A"?4.5:2.2,dash:({instant:"",save:"10 5",automation:"2 5"})[g.s],
 points:S.sample_times.map((t,i)=>[t,stat(g.rs.map(r=>r.timeline[i][1]))])}));
 const by=new Map();for(const r of selection){if(!by.has(r.pair))by.set(r.pair,{});by.get(r.pair)[r.profile]=r}
 const pairs=[...by.values()].filter(p=>p.A&&p.B);
 const deltaLines=["instant","save","automation"].map((s,i)=>({s,ps:pairs.filter(p=>p.A.strategy===s),color:["#76d8eb","#ffb45f","#9fdfb9"][i]})).filter(g=>g.ps.length).map(g=>({label:name(g.s),color:g.color,points:S.sample_times.map((t,i)=>[t,stat(g.ps.map(p=>p.B.timeline[i][1]-p.A.timeline[i][1]))])}));
 $("incomeDeltaTimeline").innerHTML=deltaLines.length?linePlot(deltaLines,"Median der paarweisen Einkommensdifferenz B minus A")+'<p class="small">'+fmt(pairs.length)+' vergleichbare Paare. Positive Werte begünstigen B, negative A; getrennte Skala, damit kleine Unterschiede sichtbar bleiben.</p>':empty();
 const totals=selection.length,carried=selection.filter(r=>r.timeline.at(-1)[6]).length;
 $("incomeTimeline").innerHTML=groups.length?linePlot(lines,"Kumulierte Einnahmen im Szenariomedian nach Profil und Strategie"):'<p class="empty">Keine Läufe in dieser Auswahl.</p>';
 $("timelineNote").textContent=fmt(S.sample_times.length)+" echte Kontostands-Proben pro Lauf. "+fmt(carried)+" von "+fmt(totals)+" vor dem Horizont beendet; danach bleibt ihr letzter Kontostand unverändert. Zwischen den Proben sind die Linien nur grafisch verbunden, keine simulierten Zwischenmessungen.";
 // Small accessible numerical table in addition to the chart.
 $("incomeTimelineTable").innerHTML=groups.length?table(["Profil · Regel",...S.sample_times.filter(t=>t===0||t===S.duration_s||t%(30*60)===0).map(t=>fmt(t/60,0)+" min")],groups.map((g,i)=>tr([esc(lines[i].label),...lines[i].points.filter(p=>p[0]===0||p[0]===S.duration_s||p[0]%(30*60)===0).map(p=>fmt(p[1]))]))):empty();
}
function runMoneyPlot(r,meta){
 // Preserve jump before/after each exact purchased event. Samples are from the
 // ledger itself, not reconstructed from final state. In between, the line
 // is only visual interpolation. Hex bonus event times require full replay.
 const all=r.timeline.map((q,i)=>({t:q[0],income:q[1],spent:q[2],cash:q[3],order:2+i*.00001}));
 let spent=meta.products.atem.price;
 for(const p of r.purchases){
  const before=spent;spent+=p[3];const income=p[4]+spent-meta.start_budget;
  all.push({t:p[1],income,spent:before,cash:p[4]+p[3],order:0},{t:p[1],income,spent,cash:p[4],order:1});
 }
 all.sort((a,b)=>a.t-b.t||a.order-b.order);
 const lines=[["income","Einnahmen","#76d8eb"],["spent","Ausgaben","#ff917b"],["cash","Teamkonto","#9fdfb9"]].map(([key,label,color])=>({label,color,points:all.map(p=>[p.t,p[key]])}));
 return linePlot(lines,"Einzellauf: kumulierte Einnahmen, Ausgaben und Teamkonto")+'<p class="small">Kontostands-Proben aus der Ereignisrechnung, ergänzt um exakte Kaufsprünge. Bonuszeitpunkte zwischen Proben im vollständigen Replay (ohne --summary-only); Linien sind dort grafische Verbindung, keine erfundenen Messwerte.</p>';
}
