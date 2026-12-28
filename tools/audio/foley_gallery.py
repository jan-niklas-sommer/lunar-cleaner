"""Build the Round 4 lossless offline comparison (NumPy and soundfile).

    python -B tools/audio/foley_gallery.py --standalone C:/.../Klangvergleich.html

The repository edition loads adjacent local JS banks. The portable copy
inlines the identical FLAC data. Historical 01–47 IDs are never reassigned.
"""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tarfile

import numpy as np
import soundfile as sf

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
OUT = ROOT / "docs/audio/foley4"
BASE = "7adb44e1e2e809152946d168f9ea8fa1c706a646"
VEHICLES = {
    "g_klasse": ("G-Klasse", "road", (750,1200,1900,2800,4100,5800)),
    "unimog": ("Unimog", "road", (650,900,1250,1700,2200,2600)),
    "cessna": ("Cessna", "air", ()),
    "hovercraft": ("Hovercraft", "air", ()),
    "raumschiff": ("Raumschiff", "plasma", ()),
}
STATES = {
    "start":"Anlassen", "idle":"Leerlauf", "load":"Unter Last", "coast":"Schubbetrieb",
    "stop":"Abstellen", "shift":"Gangwechsel", "hover":"Schweben", "flight":"Flug",
    "lift":"Luftkissen aufbauen",
}
MATERIALS = {
    "schnee":"Schnee", "eis":"Eis", "blaueis":"Blaueis", "gletschereis":"Gletschereis",
    "schwarzeis":"Schwarzeis", "uralt_eis":"Uraltes Eis", "kristalleis":"Kristalleis",
    "alien_eis":"Alien-Eis",
}
CONTACTS = {"schnee":"snow", "gletschereis":"glacier", "kristalleis":"crystal"}
CAPTIONS = {
    "01":"Ein kurzer warmer Atemstoß auf die Eisfläche.",
    "02":"Stein und Stahl streifen sich. Auf den Schlag folgen kleine Funken.",
    "03":"Beim Zünden läuft die leise Flamme schon mit. Die Zündung allein findest du unter 48.",
    "04":"Der schmale Gasstrahl eines Sturmfeuerzeugs.",
    "05":"Ein stehender Flammenkegel mit hörbarer Gaszufuhr.",
    "06":"Eine offene Brennerdüse unter Druck.",
    "07":"Zwei voneinander unabhängige Gasstrahlen.",
    "08":"Ein breiter Flammenstrahl mit vereinzeltem Knistern.",
    "09":"Eine große Flammenfront mit tieferem Druckgeräusch.",
    "10":"Gasblasen steigen im zähen Lavastrom auf.",
    "11":"Das Ventil öffnet sich und stößt einen Lavaklumpen aus.",
    "12":"Die glühende Masse trifft auf Eis und verdampft Wasser.",
    "13":"Ein kurzer elektrischer Impuls aus der Pistole.",
    "14":"Hoher Entladungsimpuls mit schnellem Frequenzabfall.",
    "15":"Plasma trifft auf eine spröde Oberfläche und sprüht Funken.",
    "16":"Eine Ladung baut sich auf und verlässt den Plasmawerfer.",
    "17":"Ein schwerer Plasmaball schlägt mit einer Druckwelle ein.",
    "18":"Gedämpftes Zischen am Kontaktpunkt mit heißem Wasser.",
    "23":"Eine kurze Druckwelle zündet den Schub.",
    "25":"Die Schubflamme erlischt in 175 Millisekunden.",
    "37":"Tank oder Energiespeicher ist leer.",
    "44":"Windprobe am Lautstärkeregler.",
}
SYMBOLS = {
    "18":"drop", "19":"snow", "20":"foot", "21":"up", "22":"down", "36":"reserve",
    "37":"empty", "38":"focus", "39":"check", "40":"back", "41":"cross", "42":"bag",
    "43":"link", "44":"wind", "45":"hex", "46":"fields", "47":"star"
}


def catalog():
    rows = []

    def add(key, title, caption, image, category, bank, scene="", mic="", tag=""):
        ident = f"{len(rows)+1:02d}"
        rows.append(dict(id=ident, key=key, title=title, caption=caption,
                         image=image, category=category, bank=bank,
                         scene=scene, mic=mic, tag=tag))

    for line in (HERE/"gallery.txt").read_text(encoding="utf-8").splitlines():
        if line.startswith("#"):
            category=line[1:]
        elif line:
            ident, key, title, caption, image=line.split("|")
            if image=="=":
                image=key.split("/")[-1]
            elif image.startswith("@"):
                image="@"+SYMBOLS[ident]
            scene=""
            if key.startswith("tools/") and ident!="18":
                scene="tool-"+image
            if ident in ("23","24","25"):
                scene="jetpack-partner"
            if ident in ("41","42"):
                scene="machines-network"
            add("audio/"+key,title,CAPTIONS.get(ident,caption),image,category,"effekte",scene)
            assert rows[-1]["id"]==ident
    add("audio/tools/feuerzeug_ignite","Feuerzeug · Zündung",
        "Reibrad und Gas entzünden sich einmalig. Unter 03 hörst du die Flamme dazu.",
        "feuerzeug","Werkzeuge","effekte","tool-feuerzeug")
    for key,title,caption,icon in [
        ("ice_wind","Eiswind","Schwache Windböen über einer offenen Eisfläche.","wind"),
        ("hangar_air","Hangar","Luftstrom und Lüfter im geschlossenen Raum.","hangar"),
        ("released_forest","Aufgetauter Wald","Wind bewegt Äste und Blätter zwischen den Bäumen.","tree"),
        ("ice_storm","Eissturm","Böen und feine Eiskörner in einer offenen Landschaft.","storm"),
    ]:
        add("studio/ambience/"+key,title,caption,"@"+icon,"Umgebungen","ambiente")
    for mat,name in MATERIALS.items():
        events = [("step_"+mat,"Schritt","Ein Stiefel setzt auf."),
                  ("contact_"+mat,"Auftauen","Anhaltender Wärmekontakt mit der Oberfläche.")]
        events += [(f"break_{mat}_{i}",f"Bruch {i+1}","Eine von drei Bruchvarianten für dieses Material.")
                   for i in range(3)]
        for key,label,description in events:
            scene="ice-"+CONTACTS[mat] if mat in CONTACTS and label=="Auftauen" else ""
            add("audio/ice_layers/"+key, name+" · "+label, description, "@"+mat, "Eis & Wald",
                "material", scene, tag=name)
    add("audio/ice_layers/forest_wind","Waldwind","Wind und Laub in Baumhöhe.",
        "@tree","Eis & Wald","material",tag="Wald")
    for i in range(3):
        add(f"audio/ice_layers/forest_call_{i}",f"Vogelruf {i+1}",
            "Einzelner Ruf im aufgetauten Wald.","@bird","Eis & Wald","material",tag="Wald")

    for key,(title,family,rpms) in VEHICLES.items():
        layers=["start","idle","load","coast","stop"]
        if rpms:
            layers+=["shift"]
        if key=="hovercraft":
            layers+=["lift"]
        if key=="raumschiff":
            layers+=["hover","flight"]
        variants=[(layer,0) for layer in layers]
        variants += [(layer,rpm) for rpm in rpms for layer in ("load","coast")]
        for state,rpm in variants:
            for mic,location in [("outside","Außen"),("cabin","Kabine")]:
                src=f"{key}_{'rpm'+str(rpm)+'_' if rpm else ''}{state}_{mic}"
                name=(f"{rpm:,}".replace(",",".")+" U/min · " if rpm else title+" · ")+STATES[state]
                if rpm:
                    detail=("Motor zieht unter Last." if state=="load" else "Gas weg, der Antrieb dreht weiter.")
                    detail+=" Hörbar im Übergang zum nächsten Drehzahlband."
                elif (rpms and state in ("idle","coast","load")) or (key=="raumschiff" and state in ("idle","load","coast")):
                    detail="Referenzklang für die Fahrprobe. Im Spiel werden mehrere Motoranteile gemischt."
                else:
                    detail={
                        "start": {"g_klasse":"Der Anlasser greift und der V8 springt an.",
                            "unimog":"Der Anlasser dreht den schweren Sechszylinder durch.",
                            "cessna":"Die ersten Blattpassagen gehen in den Lauf des Boxermotors über.",
                            "hovercraft":"Der Lüfter läuft an und baut Druck unter der Schürze auf.",
                            "raumschiff":"Ein Relais gibt den Antrieb frei. Der Schub baut sich auf."}[key],
                        "stop":"Der Antrieb geht aus. Bewegliche Teile laufen nach.",
                        "shift":"Die Schaltmechanik rastet unter einem kurzen Lastwechsel ein.",
                        "idle":"Der Motor läuft mit geringem Schub.",
                        "load":"Der Antrieb beschleunigt das Fahrzeug unter Last.",
                        "coast":"Der Schub geht zurück, der Antrieb läuft nach.",
                        "lift":"Der erhöhte Luftstrom hebt die Schürze an.",
                        "flight":"Der Schwebeschub geht in den Reiseflug über.",
                        "hover":"Der Antrieb hält das Raumschiff in der Schwebe."
                    }[state]
                scene="vehicle-"+key
                add(f"audio/engines/{family}/{src}",name,detail,key,title,key,scene,
                    location,"Drehzahl" if rpm else "Motor")
    for key in (*VEHICLES,"volle_szene"):
        label=VEHICLES[key][0] if key in VEHICLES else "Alle Fahrzeuge"
        add("audio/engines/probes/"+key,label+" · Fahrprobe",
            "Sieben Sekunden simulierte Fahrt mit wechselnder Last und Perspektive.",
            key if key in VEHICLES else "@fleet","Fahrproben","proben", tag="Simulation")
    assert len(rows)==len({r["key"] for r in rows})==210
    return rows


def encode(data):
    return base64.b64encode(data).decode("ascii")


def archive(ref):
    data = subprocess.check_output(
        ["git","archive",ref,"--","assets/audio","assets/studio/ambience"],cwd=ROOT)
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        return {p.name[7:-4]: tar.extractfile(p).read() for p in tar if p.name.endswith(".wav")}


def read(raw):
    x, rate = sf.read(io.BytesIO(raw),dtype="int16",always_2d=True)
    if rate != 48000 or x.shape[1] not in (1,2):
        raise ValueError(f"{rate} Hz, {x.shape[1]} channels")
    return x


def clip(x, rate):
    """Round-trip every single PCM sample through the lossless transport."""
    buf = io.BytesIO()
    sf.write(buf,x,rate,format="FLAC",subtype="PCM_16",compression_level=.82)
    blob = buf.getvalue()
    restored,sr=sf.read(io.BytesIO(blob),dtype="int16",always_2d=True)
    if sr!=rate or not np.array_equal(restored,x):
        raise ValueError("Lossy round trip")
    level=x.astype(np.float64)/32768.
    mag=np.max(abs(level),axis=1)
    bars=np.maximum.reduceat(mag, np.arange(144)*len(mag)//144)
    info=dict(duration=round(len(x)/rate,5),rate=rate,channels=x.shape[1],
              frames=len(x),peak=round(float(mag.max()),6),
              rms=round(float(np.sqrt(np.mean(level**2))),7),
              bars=np.rint(bars*4095).astype(int).tolist())
    return info,encode(blob)


def make_pair(a,b,rate=48000):
    if a.shape!=b.shape or np.array_equal(a,b):
        raise ValueError(f"A/B pair invalid: {a.shape}, {b.shape}")
    info, blobs=zip(*(clip(x,rate) for x in (a,b)))
    return list(info), list(blobs)


def compact(data):
    return json.dumps(data,ensure_ascii=False,separators=(",",":")).replace("</","<\\/")


def line(key, blobs):
    return "bank["+compact(key)+"]="+compact(blobs)+";\n"


def make_banks(rows, old, new, media):
    if set(old)!=set(new) or set(old)!={r["key"] for r in rows}:
        raise ValueError("Catalog mismatch: "+repr(set(old)^{r['key'] for r in rows}))
    banks={}
    for row in rows:
        number,key = row["id"],row["key"]
        raw=(old[key],new[key])
        row["digests"]=[hashlib.sha256(b).hexdigest() for b in raw]
        a,b = map(read,raw)
        row["audio"], clips=make_pair(a,b)
        data = banks.setdefault(row["bank"],[])
        data.append(line(number,clips))
        if number=="03":
            combined=[]
            for x,source in zip((a,b),(old,new)):
                flame=x.astype(np.int32)
                ignition=read(source["audio/tools/feuerzeug_ignite"])
                flame[:len(ignition)]+=ignition
                assert np.max(abs(flame))<32767
                combined.append(flame.astype(np.int16))
            row["joined"], clips=make_pair(*combined)
            data.append(line("lighter",clips))
    media.mkdir(parents=True,exist_ok=True)
    for bank,lines in banks.items():
        (media/(bank+".js")).write_text("".join(lines),encoding="ascii",newline="\n")
    return list(banks)


def page(out,rows,banks,proof,portable):
    images={}
    for r in rows:
        icon=r["image"]
        if not icon.startswith("@") and icon not in images:
            images[icon]="data:image/png;base64,"+encode((ROOT/"assets/ui/catalog"/(icon+".png")).read_bytes())
        if r["scene"] not in proof:
            r["scene"]=""
    scripts=[]
    for name in banks:
        if portable:
            bank=(OUT/"media"/(name+".js")).read_text(encoding="ascii")
            scripts.append("<script>"+bank+"</script>")
        else:
            scripts.append(f'<script src="media/{name}.js"></script>')
    html=(HERE/"foley_gallery.html").read_text(encoding="utf-8")
    html=html.replace("__DATA__",compact(dict(rows=rows,images=images,base=BASE,scenes=proof)))
    html=html.replace("__BANKS__","\n".join(scripts))
    out.parent.mkdir(parents=True,exist_ok=True)
    out.write_text(html,encoding="utf-8",newline="\n")
    print(f"{out}: {len(rows)} pairs, {len(proof)} game scenes, {out.stat().st_size/2**20:.1f} MiB")


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--standalone",type=Path)
    parser.add_argument("--after",help="Git ref instead of the current checkout")
    args=parser.parse_args()
    rows=catalog()
    old=archive(BASE)
    if args.after:
        ref=subprocess.check_output(["git","rev-parse","--verify","--end-of-options",args.after+"^{commit}"],
                                    cwd=ROOT,text=True).strip()
        new=archive(ref)
    else:
        new={p.relative_to(ROOT/"assets").with_suffix("").as_posix():p.read_bytes()
             for p in (ROOT/"assets").rglob("*.wav")}
    banks=make_banks(rows,old,new,OUT/"media")
    doc=OUT/"spiel.json"
    proof={}
    if doc.exists():
        record=json.loads(doc.read_text(encoding="utf-8"))
        proof=record["scenes"]
        if record["audio_sha256"]!=hashlib.sha256("".join(r["digests"][1] for r in rows if "/probes/" not in r["key"]).encode()).hexdigest():
            raise ValueError("Game captures from a different sound bank")
        if record["bank_sha256"]!=hashlib.sha256((OUT/"media/spiel.js").read_bytes()).hexdigest():
            raise ValueError("Game captures differ from record")
        banks.append("spiel")
    page(OUT/"index.html",rows,banks,proof,False)
    if args.standalone:
        page(args.standalone,rows,banks,proof,True)


if __name__=="__main__":
    main()
