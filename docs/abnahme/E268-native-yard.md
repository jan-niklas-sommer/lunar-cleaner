# E268 – Nativer Versorgungshof (Quellintegration, keine Abnahme)

Diese erste tatsächliche Waldplanet-Anbindung verwendet die bereits vorhandenen
originalen GLBs `models/supply/speicher.glb`, `solarzelle.glb`, `gasfeld.glb`,
`gasanschluss.glb`, `pipeline.glb`, `pipe.glb`, `coupling.glb`,
`pipe_support.glb`, die beiden Original-Roboter
`models/bots/kleiner_roboter.glb` und `grosser_roboter.glb`,
ihre Original-Trim-Maps und den vorhandenen `ExtendedSessionOwner`. Kein
zweites Wallet, kein zweiter Frost, keine neue Zeitquelle, keine Ersatzmodelle.

## Tatsächliche Bau- und Quelllogik

- Bewusst begrenzter erster Außen-Bauhof: 48 m vom echten reproduzierbaren
  Homebase-Siedlungsanker; der aktuelle lokale Beobachter braucht den tatsächlich
  bestätigten Decor-/Terrain-Nahbereich (40 m). Die realen Modellgrenzen und
  benannten `Ground`-Anker (transformiert, eindeutig, ≤1 mm vom Ursprung)
  werden aus geladenen Original-Meshes gewonnen, nicht aus Modellnamen.
- Bauziel ist der bestehende bestätigte Kamerastrahl, reale Mesh-Okklusion
  und erster kanonischer Boden-/Frostkontakt. Das Feldbuch zeigt erst das
  tatsächliche Angebot und benötigt danach dessen unverwechselbare ID und
  aktuelle Weltidentität. Kein automatischer Kauf beim Zielen oder Vorschau.
- Tatsächliche trockene stabile Erdoberfläche, keine Straßen-/Dorf- oder
  versteckten Gasvorkommen, volle echte Frostkachel-Freilegung, keine
  Überschneidung mit bereits bezahlten (auch noch unsichtbaren) Anlagen,
  aktuelle Mesh-Blocker. Stromroute aus den echten ursprünglichen
  Kabel-Eintrittskanten, beim Solar-Pedestal intern verborgen; außen fein
  gerundetes Rohr/Kabel mit echter Geländeform, nicht eine Kette von Klötzen.
- Strikte Capture-/Restore-Prüfung aller bezahlten Kandidaten anhand des
  tatsächlichen vorausgewerteten Frostzustands, deterministischen Layouts,
  unveränderlicher Original-Modellgrenzen, Paarabständen und Kabelpfaden.
  Speichern darf auch fern der Basis erfolgen, ohne die alte Szene zu
  fingieren. Der Live-Neukauf braucht dagegen den tatsächlichen geladenen
  Nahbereich und aktuelle sichtbare Blockergeometrie.
- Gas-Katalog aus dem bestehenden eingefrorenen Layout/Seed, stabilen
  Dorf-Knoten + festen Slots. Fehlende geeignete Stellen bleiben fehlend.
  Kein erzwungenes Feld, kein Entfernen erzeugter Bäume oder Gelände.
  Tatsächlicher Originalmodell-Fußabdruck und vollständige bestätigte
  Freilegung vor genau einer kanonischen Owner-Entdeckung. Keine ungeöffneten
  Modellwurzeln/Leuchten/Sounds. Bereits bestätigte Vorkommen erscheinen
  dann als echte GLB-Wurzeln, fernere bleiben reine Owner-Daten.
- Der echte Scanner (eingefrorene Basisreichweite × bestätigter Geologierang) liest nur aus demselben exakten eingefrorenen
  Katalog innerhalb seiner tatsächlichen Reichweite. Ein Signal ist kein
  Fund, keine Zahlung, keine Schmelzoperation. Capture/Restore mit bezahlter
  Geologie fordert den echten Katalognachweis.
- Pro tatsächlichem E249-Rahmen erfolgt der eine Industrie-Dispatch nach
  Fleet und vor dem bestehenden finalen Owner-Frame-Abschluss, echte
  Speicher-/Solarflüsse aus dem kanonisch eingefrorenen E126-Tageslichtpfad,
  nicht aus dem VisualRig/der Grafikeinstellung. Keine Umdeutung kWh → m².
- Erste tatsächliche Roboter-Bedienung (nur Solo): echtes lokales Preisangebot
  am bestätigten Boden, bezahlte `RobotId`, Original-GLB mit tatsächlichem
  `Ground`-/`Effect`-Anker; real anvisierter verschneiter Zielbereich als
  begrenzte serpentinartige Aufgabenroute aus kanonischen Frostzellen.
  Zuweisen, Pause/Fortsetzen und Beenden besitzen die vorhandene echte
  Automation. Aktuell nicht belegter Nahbereich oder besetzte Fahrzeugrolle
  setzt Arbeitsfreigabe aus, nicht den bezahlten Roboterzustand. Der echte
  Kontakt vom modellierten Effect-Anker, begrenzte kollisionsgeprüfte Bewegung
  und jeweils bestätigte Owner-Zeit erlauben nur die tatsächliche kanonische
  Quittung. Diese löst exakt einmal Schneedelta-Historie, Renderer-Dirty und
  nasse Schmelzstelle aus. Keine erfundene Hit-Fläche und keine Umrechnung von
  Strom/Gas in Arbeit; ursprüngliches Roboterprofil besitzt kein Verbrauchsmaß.
- Originale bezahlte Robotergrenzen blockieren auch noch unsichtbare
  importierende Modelle. Neue Anlagen werden nicht in diese Hülle gebaut;
  nach tatsächlichem Kauf pausiert die Roboterarbeit einen Rahmen, bis die
  neue bezahlte Hülle registriert ist. Gespeicherte belegte Positionen und
  Routen erhalten echte Kandidatenprüfungen, ohne einen blockierten Job
  stillschweigend zu löschen. Gast-Roboter bleiben bis echter Replikation aus.

## Tatsächlicher Gasanschluss und Rohrbau (Quellstand)

- Das Feldbuch bietet nur das echte, bestätigte `GasFieldId` an. Der
  Anschluss entsteht exakt am vom Owner freigelegten Körperanker, nicht
  am ungefähren Cursor. Angebot und Bestätigung prüfen denselben aktuellen
  Original-Fußabdruck, vollständige Frostfreilegung und echte Boden-/Mesh-
  Freigabe. Die Original-Gasformation wird nur nach bezahltem Anschluss
  dieses einen Vorkommens durch dessen originale Anschlussanlage ersetzt;
  der bestätigte Ressourcen-Datensatz bleibt unverändert erhalten.
- Anschluss und Pipeline-Endknoten verwenden jeweils `Ground`, die
  eindeutig geprüfte tatsächliche `Nozzle`-Geometrie und die darunter
  liegende originale radiale Anschlusskammer (`Lower rotary manifold` /
  `Rotary lower junction`). Die hohe Servicebuchse bleibt erhalten;
  Leitungen führen in die echte untere Kammer, nicht frei in die Luft.
- Ein ausgewählter bezahlter Gasanschluss beziehungsweise Pipeline-Knoten
  und ein tatsächlich anvisierter Bodenplatz bilden die Strecke. Der
  kanonische Owner behält reale Länge/Preis/Quell-ID/Bezahlung; das
  Quellmodell begrenzt die erste lokale Strecke auf 16 m und prüft
  Gelände, Straßen, Siedlungen, unveränderte Gasreservierungen, Frost,
  Pflanzen, vorhandene bezahlte Modelle und andere ganze Trassen.
- Die tatsächlich geladenen Originalrohre (Einheitslänge +Y), Muffen und
  V-Auflager werden entlang derselben Strecke platziert. Nur eine Muffe
  je Innenstoß; Rohrkappen enden innerhalb der echten Verbindungskammern,
  Auflager stehen an realen trockenen Geländepunkten. Keine überlagerten
  doppelt sichtbaren Endflächen und keine willkürliche Ersatzlinie.
  Alle zusammengehörenden GLB-Wurzeln bleiben bis zu vollständiger
  Instanzbereitschaft verborgen, ihre bezahlte Kollisionshülle existiert
  bereits. Capture/Restore prüft dieselben Modell- und Routenformen aus
  den tatsächlichen Kandidaten, nicht aus alten sichtbaren ECS-Daten.
- Aktuelle Bau-/Routenangebote berücksichtigen die echten 3D-Hüllen aller
  bereits bezahlten Roboter und des gewählten eigenen geparkten Fahrzeuges
  aus dem kanonischen Frostzustand. Beim Bestätigen eines Bauauftrags bleibt
  die Fleet-Resource vorhanden; nur tatsächliche Forschungsaktionen dürfen
  sie für einen autorisierten Engineering-Effekt mutierbar ausleihen.
- Neue physische Rohrtrassen blockieren den tatsächlichen Fuß-/Fahrzeug-
  Raum auch während eines Importvorgangs. Die Rotor-/Flughöhe bleibt Teil
  der tatsächlichen 3D-Kollisionsprüfung. Kein flächiger zusätzlicher
  Blocker für das ganze Feld; kleine Solarkabel bleiben begehbar.
- Bestehender Versorgungseigentümer besitzt das Gasnetz unverändert.
  **Noch kein Gasverbraucher angeschlossen**: keine simulierte Entnahme,
  kein frei erfundener Literverbrauch, keine zweite Wirtschaft und kein
  behauptetes fertiges Gasnetz.

## Tatsächlich gekoppelter Speicherverbraucher (neues explizites Profil)

- Ausschließlich der explizit ausgewählte neue Speicherstrom-Owner darf
  tatsächlich liefern: `FOREST_FIELDBOOK=1`, `FOREST_FIELDBOOK_EXTENDED=1`,
  `FOREST_FIELDBOOK_INDUSTRY=1`, `FOREST_FIELDBOOK_STORAGE_POWER=1`,
  eigener privater `FOREST_BOOK_STORAGE_SOLO_SLOT` für Schema 4. Standard
  bleibt STORAGE_POWER=0 mit unverändertem altem Schema-3-Profil und
  dessen eigenem Slot. Kein automatischer Wechsel aus einem vorhandenen
  Save. Host/Join bleiben bei Speicherstrom gesperrt; ohne echten aktuellen
  Solo-Fahrzeugkontext erzeugt der native Adapter keine Dienstanforderung.
- Im einen tatsächlichen bestätigten Industrie-Rahmen kann das bereits
  bezahlte, ausgewählte, wirklich geparkte Fahrzeug (nicht fahrend,
  schwebend, im Sitz/Garagenmodus oder außerhalb der bestätigten lokalen
  Szene) den echten kWh-Bedarf aus der eingefrorenen Fahrzeug-Ladeleistung,
  bestätigter Rahmenzeit und fehlenden effektiven Akkukapazität anfordern.
  Engineering-Effekt bleibt der vorhandene tatsächliche Fahrzeugwert.
- Der bestehende Versorgungs-Owner allein wählt den bezahlten Speicher
  innerhalb seiner echten Versorgungsreichweite und begrenzt die Menge
  anhand seines vorhandenen Stocks und tatsächlicher Ladeleistung. Keine
  willkürliche Batterieänderung, kein extra Wallet-Abzug und kein
  zweites Versorgungsmodell. Gas wird nicht in kWh umgedeutet.
- Genau eine konsumierte, nicht klonbare Quittung enthält tatsächliche
  Quell-ID, Verbraucher-ID, Werkzeiteinheit und kWh. Der native Adapter
  übergibt sie direkt an dasselbe echte Fahrzeug, dessen tatsächlich
  darstellbare Batterie-Zunahme als bestätigte Installationsquittung in
  derselben Besitzeroperation zurückkommt. Weder der alte untypisierte
  Dienstaufruf noch UI oder Vorschau dürfen den Akku verändern.
- Der native Industrie-Dispatch leiht die tatsächliche Fleet-Resource
  nur für den neuen gekoppelten Rahmen mutierbar aus. Davor wird ihr
  aktueller bezahlter mechanischer Körper unveränderlich ausgelesen;
  Roboterrouten prüfen ihn weiterhin, auch wenn Fleet vorübergehend
  ausgeliehen ist. Fehlender echter Körpernachweis sperrt Ladung und
  Roboterfreigabe, nicht den übrigen kanonischen Solar-/Speicherfluss.
- Die Feldbuch-/HUD-Ladeanzeige stammt ausschließlich aus der tatsächlich
  installierten positiven Quittung mit aktuellem Welt-, Source- und
  Rahmennachweis. Speicherbestand oder ein lediglich angeforderter
  Transfer sind kein Ladungsnachweis. Die gemeinsamen Quellstock- und
  Akku-/Save-Nachweise sind Teil des neuen profilstabilen Core-Codecs.

## Bewusst offen

- Kein behaupteter Lauf, Compilerfolg, native Grafik-/Ton-/CPU-/GPU-Beleg
  oder zweiter Rechner. Abnahmen werden separat vom Kernteam gebündelt.
- Speicherstrom-Bedienung, Stock-/Akkubilanz, echtes Save/Continue und
  physische Reichweite benötigen kombinierte native und Codec-Abnahme im
  explizit ausgewählten neuen Solo-Profil. Gasanschluss und Pipeline sind
  echte bezahlte Quelltopologie, aber ohne tatsächlichen Gasverbraucher.
  Roboter funktionieren
  als tatsächlich lokal autorisierte Solo-Helfer; echte Netzwerk-Replikation,
  gemeinsame Fahrzeugarbeit (aktuell Robotersperre im Sitz), feinere
  Kollisions-/Zufahrtspfade, hörbare und gut lesbare Heiz-VFX sowie kombinierte
  Spielabnahme bleiben offen. Keine vorgetäuschte Roboterstation.
- Werkstatt/Hangar- und Lager-/Robotik-Aufrüstung brauchen ihre tatsächlichen
  Originalstationen und verifizierte Betriebs-/Serviceverträge. Keine
  Vorwegnahme einer erfundenen physischen Forschungsstation. Die erste echte
  Forschungsauswahl wird aus dem Feldbuch bei bestätigt lokalem Basiszugang
  und tatsächlich installiertem Effekt geprüft.
- Native Auswahl, Platzierungsbedienung, tatsächlich erreichbare passende
  Plätze, Kollisionsgrenzen, Speicherfüllung/Tag-Nacht und Save/Rejoin sind
  in einer tatsächlichen Partie zu prüfen. Aus dem Quellstand folgt keine
  behauptete Anzahl erzeugter oder erreichbarer Gasvorkommen.
