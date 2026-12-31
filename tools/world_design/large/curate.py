#!/usr/bin/env python3
"""Bind editorial names and waypoints to actual Large ForestLayout probe rows.
No alternate terrain/road/settlement generation. Fail closed on incomplete input.
"""
from __future__ import annotations

import argparse
import collections
import heapq
import json
import math
from pathlib import Path

REGIONS = {
    "+X": ("Morgenkamm", "warme Holztöne und kleine Wegplätze"),
    "-X": ("Abendhain", "dunkleres Holz, Moos und gedämpfte Lichtinseln"),
    "+Y": ("Frostkrone", "helle Flechten, offene Himmel und Windschutz"),
    "-Y": ("Sternensaum", "silbrige Bodendecker, geschützte kleine Rastplätze"),
    "+Z": ("Lichtungsgürtel", "weiche Wiesenränder und freundliche Dorfplätze"),
    "-Z": ("Wipfelbogen", "waldige Wegränder und einzelne Steinmarken"),
}
# Individual place names stay tied to the six real coordinate regions.
MARK_NAMES = {
    "+X": {"Seerand-Wegmarke":"Morgensteg", "Eiswasser":"Sonnenbecken", "Moorstille":"Taugrund", "Wanderast":"Fichtenpfad", "Weggabel-Rast":"Harzgabel", "Himmelsfenster":"Morgenfenster", "Waldatem":"Kronenbank", "Fernlicht":"Erstes Fernlicht"},
    "-X": {"Seerand-Wegmarke":"Abendsteg", "Eiswasser":"Abendspiegel", "Moorstille":"Nebelanger", "Wanderast":"Wurzelpfad", "Weggabel-Rast":"Rindenkreuz", "Himmelsfenster":"Abendkamm", "Waldatem":"Moosbank", "Fernlicht":"Letzte Laterne"},
    "+Y": {"Seerand-Wegmarke":"Eiswegmarke", "Eiswasser":"Silberbecken", "Moorstille":"Frostmoor", "Wanderast":"Windpfad", "Weggabel-Rast":"Flechtenkreuz", "Himmelsfenster":"Heller Kamm", "Waldatem":"Kiefernruhe", "Fernlicht":"Frostkrone-Fernmarke"},
    "-Y": {"Seerand-Wegmarke":"Sternensteg", "Eiswasser":"Sternenspiegel", "Moorstille":"Sternenmoor", "Wanderast":"Steinpfad", "Weggabel-Rast":"Schneegabel", "Himmelsfenster":"Sternenkamm", "Waldatem":"Farnbank", "Fernlicht":"Silberne Fernmarke"},
    "+Z": {"Seerand-Wegmarke":"Wiesensteg", "Eiswasser":"Lichtungsbecken", "Moorstille":"Seggengrund", "Wanderast":"Blütenpfad", "Weggabel-Rast":"Kleegabel", "Himmelsfenster":"Wiesenkamm", "Waldatem":"Grüne Rast", "Fernlicht":"Wiesen-Fernmarke"},
    "-Z": {"Seerand-Wegmarke":"Wipfelsteg", "Eiswasser":"Wipfelspiegel", "Moorstille":"Erlenmoor", "Wanderast":"Birkenpfad", "Weggabel-Rast":"Laubkreuz", "Himmelsfenster":"Wipfelfenster", "Waldatem":"Hainbank", "Fernlicht":"Waldrand-Fernmarke"},
}
# Names are selected from the actual dominant habitat, not from ID hashes.
NAMES = {
    "Conifer": "Fichtenruh Kiefernwinkel Harzbrunn Zapfenhain Tannenkron Waldsaat Nadelsteg Zirbenrast Mooskamm Tannenbogen Kienhof Fichtensprung Waldstille Harznest Kieferngang Schattenforst Grünwipfel Tannengrund Wurzelruh Nadellicht Fichtensteg Kiefernlicht Harzanger Tannenast Zapfenruh Kienwacht Nadelheim Fichtennest Mooshain Tannenfriede Kienwinkel Waldglanz Fichtenhof Tannenstille Zapfenanger Kiefernrast Fichtenbogen Nadelruh Harzpfad Waldwipfel".split(),
    "MixedWood": "Birkenwinkel Blatthof Buchenrast Erlenhain Blattgold Rindenruh Hainfurt Lichtgehölz Buchennest Waldwinkel Haselsteg Eichenruhe Laubpfad Astgasse Blätterdach Birkenau Eichelruh Haselanger Buchengang Laubwind Hainblick Zweiglicht Laubgarten Birkenstille Eichenhain Blattsaum Erlenlicht Buchenbogen Hainwacht Rindenhof Laubanger Haselnest Baumlicht Birkenrast Auenhain Rindengasse Blütenhain Birkenhof Laublicht Buchenwinkel".split(),
    "Meadow": "Wiesenstern Kleegarten Blumenrast Grashof Sonnenwies Goldweide Wiesengrund Kräutersaum Blütenwinkel Sommerhalde Glockenwiese Kleeanger Wiesenlicht Margeritenhof Himmelswiese Sonnenanger Graswinkel Wiesenruhe Blütenrast Kleebogen Grünwies Blumenanger Honiglicht Wiesenbogen Saumhof Kräuterhain Wiesenkranz Himmelsgarten Grashain Wildblütenrast Sonnenwacht Wiesenhof Kleeheim Blumenstille Graslicht Wiesensaum Blütengrund Wiesenwinkel Kräuterrast Sommerweide".split(),
    "Wetland": "Schilfruh Moorsteg Nebelwiese Seggenhain Wasserwacht Erlengrund Ufersaum Weidenpfad Quellmoor Sumpflicht Torfanger Rietwacht Moorrast Nebelsteg Weidenruh Schilfanger Seggenstille Wasserwinkel Rietsaum Nebelhain Uferlicht Weidenbogen Moorwinkel Schilflicht Torflicht Erlensaum Rietruh Seggenrast Wasserstille Moorhain Schilfgrund Nebelanger Moorsaum Weidenlicht Uferwacht Seggengrund Rietgarten Torfruh Nebelruh Weidenanger".split(),
    "Highland": "Steinrücken Bergfenster Felsrast Kammwacht Höhenlicht Kieshang Himmelssteg Steinanger Gratwacht Felsbogen Hanglicht Steinstille Gipfelblick Felswinkel Wolkenrast Höhensaum Steingarten Kammruh Bergstille Felsenruh Steinlicht Bergnest Steinhof Himmelskamm Felsanger Höhenrast Kieselwacht Steinkron Berganger Gratlicht Steinbogen Berglicht Felswacht Höhenweg Wolkenhof Steinsaum Bergwinkel Himmelsruh Wolkenkamm Felsengarten".split(),
    "Tundra": "Windkamm Frostsaum Nordlichtwacht Schneefarn Silberheide Steinheide Flechtenruh Windeck Polarruhe Morgenfrost Grauheide Schneekron Frostlicht Silberrast Flechtenwacht Windruh Eisheide Schneestille Silberanger Polarlicht Windsaum Flechtenhain Frostwacht Silberkamm Schneebogen Heidewinkel Kaltlicht Silberwinkel Frostheide Windscherbe Heiderast Polarwacht Schneewacht Flechtengrund Frostanger Windlicht Silberhof Heidewacht Froststille Eislicht".split(),
    "Desert": "Sonnensteppe Sandhain Trockenwacht Bernsteinpfad Staubwinkel Rotstein Sandlicht Sonnensaum Kieselruh Ockerhain Dünenrast Sonnenruh Steppenwinkel Ockerlicht Trockenhain Sandbogen Sonnenstein Kieselanger Bernsteinrast Rotlicht Dämmersteppe Sandrast Steppenlicht Ockerwacht Sonnennest Staubhain Kieselsaum Sandanger Trockenruh Ockerwinkel Bernsteinwacht Rotsteinruh Steppenbogen Sonnenhang Ockerpfad Staubruh Sandwinkel Bernsteinlicht Sonnentraum Dünenlicht".split(),
}
# Visual intentions never imply the objects are already spawned, and only use
# existing approved families or present runtime systems (not new custom GLBs).
PURPOSE = {
    "Conifer": ["eine ruhige Holzbank-Rast mit Kiefern und Moospolstern", "Schutz durch hohe Kiefern am Weg, eine kleine offene Sitznische", "ein vom Wald eingehegter Blockhausplatz, mit Totholz am äußeren Saum", "ein heller Dorfplatz zwischen Kiefern, als Rast für lange Fahrten", "eine gemütliche Waldkante mit Farn und Beerenbüschen", "ein schmaler Wipfelrahmen mit freier Sicht auf den Dorfmittelpunkt"],
    "MixedWood": ["ein Birkenrahmen und niedriger Farn an den Häusern", "ein ruhiger Laubwaldplatz mit Wurzelstümpfen am Rand", "eine lichte Häusergruppe zwischen Birken und breiten Kronen", "ein Sitzplatz am Waldrand, durch Baumkronen gefasst", "ein von Blütensträuchern und Farn eingerahmter Dorfplatz", "eine helle Holzfassade vor Blattwerk, freie Wegachse"],
    "Meadow": ["eine kleine Lichtung mit niedrigen Gräsern und Blumeninseln", "ein offener Dorfplatz für warme Abendmomente", "ein niedriger blühender Wegsaum, freier Blick auf die Häuser", "eine ruhige Rastgruppe zwischen offenen Grasflächen", "ein weiter, sonniger Straßenrand und niedriges Grün", "eine einfache Wiesenstube mit klarer Zufahrt"],
    "Wetland": ["eine trockene Häuserinsel mit Schilf nur dort, wo Wasserproben passen", "einen moosigen Ruheplatz am trockenen Wegrand", "eine schlichte Häusergruppe vor feuchtem Bodensaum, ohne Sumpfzufahrt", "einen trockenen Rastpunkt mit niedrigen feuchten Pflanzen am Rand", "eine ruhige trockene Lichtung, feuchte Vegetation ausschließlich außerhalb der Zufahrt", "eine graugrüne Mooskulisse mit offenem Dorfzugang"],
    "Highland": ["eine Stein- und Holzhäusergruppe, kleine Bergblumen am Rand", "ein offener steingesäumter Ruheplatz", "eine durch Findlinge gerahmte Zufahrt, freie Silhouette", "eine ruhige Höhenrast mit niedrigen Polstern", "eine durch Felsformen betonte Häusergruppe bei freier Zufahrt", "ein klarer Dorfplatz mit Steinmarken statt hoher Vegetation"],
    "Tundra": ["eine helle geschützte Häusergruppe mit Flechtenpolstern", "einen ruhigen, niedrig bewachsenen Rastplatz im weiten Himmel", "eine kleine warme Insel aus Holz und niedrigen Bodendeckern", "eine sparsame Steinmarke am Dorfsaum mit offener Fernsicht", "eine ruhige Windschutzkulisse und wenig hohes Grün", "ein warmes Holzmotiv zwischen Flechten und Moosflächen"],
    "Desert": ["eine trockene, helle Häusergruppe mit vorhandenen trockenen Gras- und Steinformen", "einen Ocker-Kontrast aus niedrigen Trockenpflanzen und warmem Holz", "eine offene trockene Wegnische mit vereinzelten Steinen", "einen kleinen Rastplatz mit saisonal schützendem Holz und niedrigem Grün", "eine luftige trockene Kulisse mit vorhandenen Wüstenfamilien nur nach Habitatregel", "einen warmen, steinigen Wegrand ohne künstliche Wasserfläche"],
}


def region(q):
    axis = max(range(3), key=lambda i: abs(q[i]))
    return ("+" if q[axis] >= 0 else "-") + "XYZ"[axis]


def angle(a, b):
    return math.acos(max(-1., min(1., sum(x*y for x,y in zip(a,b)))))


def dist(a,b,radius):
    return radius*angle(a,b)


def parse(path):
    profile=None; villages=[]; roads=[]; waters=[]; habitats={}; surfaces={}
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        c=line.split("\t"); k=c.pop(0)
        if k=="P":
            profile=dict(seed=int(c[0]),radius=float(c[1]),res=int(c[2]),side=int(c[3]),villages=int(c[4]),roads=int(c[5]),cells=int(c[6]),area=float(c[7]))
        elif k=="V":
            villages.append(dict(id=int(c[0]),home=bool(int(c[1])),q=tuple(map(float,c[2:5])),elevation=float(c[5]),moisture=float(c[6]),water=c[7],biome=c[8],slope=float(c[9]),relief=float(c[10]),degree=int(c[11])))
        elif k=="R":
            roads.append(dict(id=int(c[0]),a=int(c[1]),b=int(c[2]),kind=c[3],length=float(c[4]),q=tuple(map(float,c[5:8])),elevation=float(c[8]),moisture=float(c[9]),water=c[10],biome=c[11],village=int(c[12]),direct=float(c[13]),grade=float(c[14]),slope=float(c[15])))
        elif k=="W":
            waters.append(dict(road=int(c[0]),offset=float(c[1]),q=tuple(map(float,c[2:5])),kind=c[5],elevation=float(c[6]),moisture=float(c[7])))
        elif k=="H": habitats[c[0]]=int(c[1])
        elif k=="S": surfaces[c[0]]=int(c[1])
        else: raise ValueError(f"unknown probe row {k}")
    assert profile and profile["radius"]==6250 and profile["res"]==1048576 and profile["side"]==128
    assert len(villages)==profile["villages"]==120 and sum(v["home"] for v in villages)==1
    assert len({v["id"] for v in villages})==120 and len(roads)==profile["roads"] and roads
    assert all(v["water"]=="Dry" and v["biome"] in NAMES and v["degree"]>0 for v in villages)
    assert sum(habitats.values())==sum(surfaces.values())==4096
    roadids={r["id"] for r in roads}; assert len(roadids)==len(roads)
    assert all(w["road"] in roadids and w["kind"] in ("Lake","Wetland") for w in waters)
    for row in villages+roads+waters: assert abs(sum(x*x for x in row["q"])-1)<1e-12
    return profile,villages,roads,waters,habitats,surfaces


def multi_source(villages,roads):
    adjacency=collections.defaultdict(list)
    for r in roads:
        adjacency[r["a"]].append((r["b"],r["length"]))
        adjacency[r["b"]].append((r["a"],r["length"]))
    # Full reachability on the actual existing road graph (no extra roads).
    visited={villages[0]["id"]}; queue=[villages[0]["id"]]
    for u in queue:
        for v,_ in adjacency[u]:
            if v not in visited: visited.add(v); queue.append(v)
    assert all(v["id"] in visited for v in villages) and len(visited)==len(adjacency)
    nearest={v["id"]:(0.,v["id"]) for v in villages}
    heap=[(0.,v["id"],v["id"]) for v in villages];heapq.heapify(heap)
    while heap:
        d,home,u=heapq.heappop(heap)
        if nearest[u]!=(d,home):continue
        for v,len_m in adjacency[u]:
            candidate=(d+len_m,home)
            if candidate<nearest.get(v,(math.inf,2**32)):
                nearest[v]=candidate;heapq.heappush(heap,(*candidate,v))
    for road in roads:
        base,home=min(nearest[road["a"]],nearest[road["b"]]);road["route"]=base+road["length"]*.5;road["near"]=home
    return len(visited)


def qtext(q): return "["+", ".join(f"{x:.17f}" for x in q)+"]"
def string(s): return json.dumps(s,ensure_ascii=False)

def curate(path):
    p, villages, roads, waters, habitats, surfaces = parse(path);radius=p["radius"]
    connected=multi_source(villages,roads)
    byroad=collections.defaultdict(list)
    for w in waters:byroad[w["road"]].append(w)
    # Real sampled water near each actual village; no invented water source.
    regions=collections.Counter(); roles=collections.Counter(); nameset=set(); biome_counter=collections.Counter()
    name_by_id={}; waternear={};
    named=[]
    for v in villages:
        b=v["biome"]; r=region(v["q"]); region_name=REGIONS[r][0];regions[r]+=1
        i=biome_counter[b];biome_counter[b]+=1
        name="Heimlicht" if v["home"] else NAMES[b][i % len(NAMES[b])]
        if name in nameset: name=f"{name} am {region_name}"
        if name in nameset: name=f"{region_name} – {name}"
        assert name not in nameset;nameset.add(name);name_by_id[v["id"]]=name
        close=None
        if waters:
            w=min(waters,key=lambda w:angle(v["q"],w["q"]))
            distance=dist(v["q"],w["q"],radius)
            if distance<=250.:close=(w["kind"],distance)
        waternear[v["id"]]=close
        role=("homebase" if v["home"] else "lakeside" if close and close[0]=="Lake" and close[1]<=120. else "wetland" if close and close[0]=="Wetland" and close[1]<=90. else "junction" if v["degree"]>=3 else "forest" if b in ("Conifer","MixedWood") else "meadow" if b=="Meadow" else "highland" if b=="Highland" else "wild")
        roles[role]+=1
        if v["home"]:
            desc=f"Heimatbasis im {region_name}: vorhandenes Haupthaus und Katze als gefühlter warmer Ausgangspunkt. Freie Zufahrt, wiedererkennbare Silhouette; tatsächlicher Bauplatz und Kollisionen nativ prüfen."
        else:
            purpose=PURPOSE[b][i%len(PURPOSE[b])]
            access="Wegknoten mit mehreren Anschlüssen" if v["degree"]>=3 else "ruhiger Wegrand" if v["degree"]==2 else "stiller letzter Wegabschnitt"
            desc=f"{region_name}, {access}: Gestaltungsidee: {purpose}. Tatsächliche trockene Lage {v['elevation']:.1f} m über Referenzkugel."
            if close: desc+=f" Geprüfte {'See' if close[0]=='Lake' else 'Feuchtgebiet'}-Probe in {close[1]:.0f} m Luftlinie, kein behaupteter Uferpfad."
        named.append({**v,"region":r,"name":name,"role":role,"description":desc})
    # Per macroregion choose intermediate destinations along real connected
    # road segments. Separation avoids a marker wall; no fabricated footpaths.
    rnodes=collections.Counter(x for r in roads for x in (r["a"],r["b"]))
    landmarks=[]; kinds=collections.Counter(); selected=[]
    used_water=[]
    def add(road,label,kind,desc):
        key=region(road["q"]);name=f"{REGIONS[key][0]} – {MARK_NAMES[key][label]}"
        assert name not in nameset;nameset.add(name)
        landmarks.append(dict(name=name,kind=kind,description=desc,q=road["q"],village_id=road["near"],road_id=road["id"],route_m=road["route"]))
        kinds[kind]+=1;selected.append(road["q"])
    def available(r,near_min=280.,gap=650.):
        return r["water"]=="Dry" and r["route"]>=near_min and all(dist(r["q"],q,radius)>=gap for q in selected)
    for key,(title,_) in REGIONS.items():
        rs=[x for x in roads if region(x["q"])==key]
        def pick(eligible,score,near_min=280.,gap=650.):
            candidates=[r for r in rs if eligible(r) and available(r,near_min,gap)]
            return max(candidates,key=lambda r:(score(r),-r["id"]),default=None)
        def route_text(r):return f"Tatsächlicher {'Landweg' if r['kind']=='CountryLane' else 'Fußpfad'} {r['id']}, entlang bestehender Wege rund {r['route']:.0f} m bis {name_by_id[r['near']]}."
        # Prioritize actual nearby lake, otherwise wetland; separate measured
        # dry roadside waypoint and true water point; no visibility/access fiction.
        rr=pick(lambda r: any(w["kind"]=="Lake" for w in byroad[r["id"]]),lambda r:2000-abs(r["route"]-1000)-min(abs(w["offset"]) for w in byroad[r["id"]] if w["kind"]=="Lake"))
        if rr:
            w=min((w for w in byroad[rr["id"]] if w["kind"]=="Lake"),key=lambda w:abs(w["offset"]))
            add(rr,"Seerand-Wegmarke","lake_waypoint",route_text(rr)+f" Seeprobe {abs(w['offset']):.0f} m seitlich. Heller Wegmarker, keine neue Brücke; Uferzugang und Sichtlinie separat abnehmen.")
            if all(dist(w["q"],q,radius)>500 for q in used_water):
                n=f"{title} – {MARK_NAMES[key]['Eiswasser']}";assert n not in nameset;nameset.add(n)
                landmarks.append(dict(name=n,kind="lake",description=f"Echte Wasserprobe (Lake), {abs(w['offset']):.0f} m von der Wegmarke. Auftauen, mögliche Angelstimmung und Uferpflanzen nach tatsächlichem Ufer; keine neue Straße behauptet.",q=w["q"],village_id=rr["near"],road_id=rr["id"],route_m=rr["route"]))
                kinds["lake"]+=1;used_water.append(w["q"])
        if not rr:
            rr=pick(lambda r: any(w["kind"]=="Wetland" for w in byroad[r["id"]]),lambda r:2000-abs(r["route"]-900))
            if rr:
                w=min((w for w in byroad[rr["id"]] if w["kind"]=="Wetland"), key=lambda w:abs(w["offset"]))
                add(rr,"Moorstille","wetland_waypoint",route_text(rr)+f" Feuchtgebietsprobe {abs(w['offset']):.0f} m seitlich. Trockene Wegmarke mit Moos, kein Uferpfad behauptet.")
        rr=pick(lambda r:r["kind"]=="Footpath",lambda r:r["route"])
        if rr:add(rr,"Wanderast","trail_rest",route_text(rr)+" Kleine stille Rast mit vorhandener Bank nur neben dem Pfad; niedrige Vegetation, freie Achse. Keine zweite Straße.")
        rr=pick(lambda r:r["kind"]=="CountryLane" and (rnodes[r["a"]]>=3 or rnodes[r["b"]]>=3),lambda r:2000-abs(r["route"]-850))
        if rr:add(rr,"Weggabel-Rast","road_junction",route_text(rr)+" Rast in der Nähe eines echten Graph-Knotens; vorhandener Wegweiser am sicheren Rand, Position nativ ermitteln.")
        rr=pick(lambda r:r["biome"] in ("Highland","Tundra"),lambda r:r["elevation"]+r["route"]*.002)
        if rr:add(rr,"Himmelsfenster","highland_rest",route_text(rr)+f" Tatsächliche Höhe {rr['elevation']:.1f} m. Niedrige Vegetation, Steinrahmen, möglicher Blickpunkt erst nach Sichtprüfung.")
        rr=pick(lambda r:r["biome"] in ("Conifer","MixedWood","Meadow"),lambda r:r["route"]+r["moisture"]*100)
        if rr:add(rr,"Waldatem","forest_rest",route_text(rr)+" Stiller Zwischenhalt im vorhandenen Wald-/Wiesenhabitat: vorhandene Bank und gegebenenfalls Vogelhaus am Waldrand, kein zusätzliches Dorf oder Gebäude.")
        rr=pick(lambda r:True,lambda r:r["route"],near_min=450.)
        if rr:add(rr,"Fernlicht","wild_route",route_text(rr)+" Einsamer Zwischenhalt mit einem einzigen Merkzeichen; der lange unbebaute Abschnitt bleibt bewusst erhalten.")
    assert len(nameset)==len(named)+len(landmarks)
    return p,named,roads,landmarks,regions,roles,kinds,connected,habitats,surfaces


def render(p, villages, marks):
    lines=["# Editorial Large world, bound to the exact selected seed/profile probe.","# Existing IDs and directions come from the production ForestLayout/Terrain; no extra layout generator.","version = 1", 'size = "large"', f"seed = {int(p['seed'])}", "radius_m = 6250.0", "village_count = 120", 'title = "Die Weite der sechs Haine"', 'theme = "Wilde Cozy-Welt: sechs Landschaftsräume, lange Waldfahrten, kleine Lichtinseln, eisige Seen und gemächliche Heimkehr"',""]
    for key,(region_name,_) in REGIONS.items():
        lines.append(f"# {region_name} ({key}, redaktioneller Kartenraum; keine neue Weltgrenze)")
        for v in (x for x in villages if x["region"]==key):
            lines.extend(["[[villages]]", f"id = {v['id']}", f"name = {string(v['name'])}",f"role = {string(v['role'])}",f"description = {string(v['description'])}",f"direction = {qtext(v['q'])}",""])
    for m in marks:
        lines.extend(["[[landmarks]]",f"name = {string(m['name'])}",f"kind = {string(m['kind'])}",f"description = {string(m['description'])}",f"direction = {qtext(m['q'])}",f"village_id = {m['village_id']}",""])
    return "\n".join(lines)


def main():
    parser=argparse.ArgumentParser();parser.add_argument("probe",type=Path);parser.add_argument("--out",type=Path,required=True);args=parser.parse_args()
    p,vs,rs,ms,regions,roles,kinds,connected,habs,surf=curate(args.probe)
    args.out.parent.mkdir(parents=True,exist_ok=True);args.out.write_text(render(p,vs,ms),encoding="utf-8")
    print(json.dumps({"profile":p,"named_villages":len(vs),"regions":regions,"roles":roles,"landmarks":kinds,"connected_road_nodes":connected,"road_count_by_kind":collections.Counter(r["kind"] for r in rs),"road_km_by_kind":{k:round(sum(r["length"] for r in rs if r["kind"]==k)/1000,3) for k in {r["kind"] for r in rs}},"habitats_sparse":habs,"water_sparse":surf,"homebase":next(v for v in vs if v["home"]),"landmarks_data":ms},ensure_ascii=False,indent=2))

if __name__=="__main__":main()
