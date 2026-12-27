# E135 – Fahrzeugbergung im Eisplanet (isolierter Runtime-Vertrag)

## Tatsächlich vorhandene Modelle / ehrliche Abnahmegrenze

Die auf Main vorhandenen Produktiv-GLBs wurden lokal auf die echte glTF-JSON-Knotentabelle geprüft (nicht Bildname/Textur und keine generierten Modellannahmen): je LOD0/1/2 `models/e226/{gelaendewagen,buschflugzeug,unimog,hovercraft,raumschiff}_lodN.glb`, insgesamt 15/15 Dateien. Gelaendewagen je 19 Knoten, Buschflugzeug je 17, Unimog je 30, Hovercraft je 25, Raumschiff je 31. Vorhanden sind Ground/Seat_Driver/Seat_Helper, **kein** expliziter Tow-/Winch-/Hitch-/Hook-/Shackle-/Recovery-/Zugpunkt-Knoten in einer der 15 Dateien. `src/models/registry.rs::anchor` hat bislang ebenfalls keinen Tow-Vertrag. Deshalb ist die reale produktive Ankupplung absichtlich nicht aktiv. Kein dekorativer Ersatzpunkt, keine Anpassung von Claude-GLBs oder neue Artassets durch dieses Paket.

**Asset-Übergabe an Claude:** Für tatsächlich zugelassene Fahrzeugklassen explizite, mechanisch in die sichtbare tragende Karosserie integrierte benannte Knoten `Tow_Front` und/oder `Tow_Rear` erstellen, je kompatibler LOD0/1/2 identische eindeutige Ursprungspunkte relativ zum echten `Ground`. Knoten müssen an einem starren Modellteil liegen, nicht an animiertem Rad/Schwebeelement. Keine automatische Eignung von Flugfahrzeugen; Kompatibilität nur explizit in freigegebenem Modellmanifest. Für jede LOD reale Gestalt, Knoten/Transform, Ground-Referenz und Dateiidentität gegen tatsächliche GLB prüfen und in Register übergeben. Die Runtime überprüft vollständige bekannte LOD-Pfade, Grundreferenz und identische Ground-relative Koordinaten innerhalb 1 mm, sinnvolle Front-/Heckpositionen (Assetkonvention -Z vorn), Kompatibilitätsflags sowie doppelte Registrierungen. Der vertrauenswürdige Asset-Import muss die Authentizität der Content-ID/Node-Transformationen unabhängig tatsächlich prüfen; eine frei behauptete Metadata-Zeile ist keine Assetabnahme.

## Isolierte Runtime-Architektur (keine aktive Spielintegration)

`src/vehicles/recovery.rs` enthält `TowAnchorRegistry`, `AuthoredTowModel`/`AuthoredTowLod`, `RecoveryRules`, `RecoveryRig`, stabile `TowId{epoch,serial}`, `TowEndpoint{vehicle,point}`, `RecoveryAction::{Offer{source,target},Accept{offer},Release{line}}`, `RecoveryReceipt` und read-only `RopeView`. Alle Requests erhalten tatsächlichen authentifizierten `OrderId` und autoritativen Tick von der bestehenden Sitzung; Client kann keine Position, Kraft, Ankerkoordinate, Spieler-ID oder Geldwert vorgeben. Pro Paar/Spieler stabile Sequenz, Duplikat liefert Originalbeleg mit replayed, fremde/ältere ID wird abgewiesen. Nur real verbundener Fahrer des Zugfahrzeugs kann anfragen, belegtes Partnerfahrzeug verlangt ausdrücklich dessen echte Zustimmung. Leere Fahrzeuge benötigen keine fingierte Partnerbestätigung. Keine Kupplung an Helfer, fliegende/Flugmodusfahrzeuge, aktives Arbeitsgerät, zweites bereits gekoppeltes Fahrzeug, fehlende Modellanker oder unzulässige Entfernung. Partner-Fahrerwechsel, Bewegungseingriff, Work/Fly-Aktivierung, Überlast, unprüfbare/versperrte Seilroute und Disconnect brechen ab; Epoch-Wechsel und `forget_player` leeren zugehörige transienten Angebote/Leinen/Verbindungssequenzen. Kein Geld/Verbrauch/E97-Treffer-/Abtragsbeleg oder Save wird durch diese Runtime neu gebucht.

`RecoveryRules` ist eine explizit zu validierende, später eingefrorene typisierte Kampagnen-Einstellung. Keine versteckten Spielbalancing-Konstanten und kein stiller Standard für Seillänge, Durchhang, Freigabeweg, Pull-Geschwindigkeit, -Beschleunigung, Drehgeschwindigkeit oder Ablaufzeit. Die bestehende Oberflächen-Abtastung und begrenzte numerische Seitenprüfungen verhindern unbounded Query-Arbeit. `RecoveryRig::request` / `advance` akzeptieren nur gültigen Volumenmodus, echte `Fleet`/`Players`, `VolumeContact`, `HomeBase` und freigegebenes Register. Tatsächlicher Seilweg: fester kurzer radialer Körperlinienzug zwischen autoritativen Modellpunkten, Durchhang ausschließlich aus verbleibender fiktiver Spielseillänge, am realen Terrain begrenzt; alle endlichen Seilsegmente werden gegen die bestehende tatsächliche `DepthSurface` geprüft, nie durch eine unsichtbare Wand oder über nominell freigegebene Restlänge. Game-interne dimensionslose Spannungs-/Slackanzeige, **keine reale Zugkraftberechnung oder reale Maschinenauslegung**.

Die neutrale Zugkorrektur ist ausschließlich ein begrenzter Bewegungswunsch des fiktiven Fahrzeugs an `traverse_vehicle_ground` mit bestehender tatsächlicher Aufstands-/Steigungs-/Rauheits-/Wassergrenze, gleicher Step-Assist-Politik und radialsphärischem Weg. Gesamtbewegung ab echtem `last_pos` im selben Tick bleibt im vorgeschriebenen Tempo, Richtungsänderung begrenzt, Beschleunigung maximal gewählter Spiel-Balancewert; Zug folgt nur positiver Spannung, keine künstliche Schubkraft bei Slack. Existierende Fahrzeuge/Fußgänger dürfen nicht penetrativer überfahren werden; Recovery bewegt nichts in den reservierten Stationsgrundriss. Kein Teleport auf die Oberseite, kein Gratis-Antrieb/Fuel, kein Ersatz der eigentlichen Fahrphysik. Nicht zulässige Bewegung lässt Ziel unverändert, reales Seil kann bei weiterer Zugbewegung überlasten und lösen. Weitere produktive Hindernis-/Gebäudekontakte gehören vor Aktivierung zum vorhandenen zentralen Bewegungsadapter; keine neue globale Physik erstellt.

## Übergabe-Schnittstellen (Hauptagent)

1. `src/vehicles.rs`: `pub mod recovery;` (nur Modul für CPU-Tests; **kein** Plugin/Runtime-Start bis Asset-Gate). Nach freigegebenen echten Ankern und E113/E129-Kampagnenbalance einen getypten validierten RecoveryRules-Abschnitt und Registry-Initialisierung aus den geprüften tatsächlichen Modellen anbinden, keine anderen Modelle ersetzen.
2. Bestehende `ActionKind` am Ende mit einer typed `Recovery(RecoveryAction)`-Variante erweitern (alte Tags/Legacy-Bytes erhalten). Autoritativer Host verarbeitet im direkten `RecoveryRig::request` mit `action.order()` aus bereits authentisiertem Input und echter Host-Generation/Tick; Gäste reichen nur `RecoveryAction` weiter, niemals eigenen `OrderId` behaupten. Lokale UI/Teilnehmer erhalten exakte korrelierte `RecoveryReceipt`, wählt kompatible tatsächlich verfügbare Front-/Heckpunkte und sichtbares Consent-Angebot. Kein Client-Predictive-Kuppeln oder -Schieben.
3. Per `RoundSetup` `begin_epoch` mit tatsächlichem Host-Epoch aufrufen; auf `guest_left`/`guest_joined` explizit `forget_player`. Kein aktives Seil/Offer im Save. Bei Netzsnapshot nach Rejoin/Resync alte transiente Linien und ausstehende Requests verwerfen; separate versionierte, bounded `RopeView`-Replikation für autoritative Darstellung (kein Mutieren aus Gastdaten). `validate_view` prüft typisierte sichtbare Endpunkte, Segmentanzahl, reale neue Begrenzungen und gegen die **gleiche atomare** Fleet-/E97-Generation neu gebildete Seilkurve, nicht volatile neuere Posestream-Daten. Transportadapter vor Postcard-Dekodierung auf kleines Byte-/Vektorbudget beschränken.
4. Jede `advance` genau einmal pro autoritativem FixedUpdate **nach allen normalen Vehicle-Movern** (`begin_vehicle_tick` + Transport/Flame/Ship drive) und **vor** `fleet::seat_poses`, vor Tools. Beide vorhandenen Grundmover bleiben maßgeblich; zulässige Restbewegung pro Tick bereits aus `last_pos` begrenzt. Ein Hook in `SimSet::Systems` vor `seat_poses` und nach den vorhandenen Kauf-/Sitzwechseln ist passende zentrale Integrationsstelle. Diese tatsächliche Scheduling-/Seat-/Koop-Prüfung, Modelle und UI-Markierungen bleiben offen, kein produktiver Runtimecode außerhalb der isolierten Datei geändert.

## Reproduzierbare QA (zentral; explizite Fixtures)

`cargo test e135_ -- --nocapture`: fehlende Produktionsanker/default verweigern, LOD-Abweichung abweisen, ungültige Regeln und Gast-Mutation verweigern; **synthetische, nur für Test sichtbar deklarierte Anchor-Koordinaten** auf tatsächlicher E97-Welt und tatsächlichen G-Klasse-Fahrzeugen. Echte Seed42-Schmelze eines flachen, tatsächlich mit E101 bezahlten Starter-Grabens, reale E109-Stützpose beider Fahrzeuge, vorhandener swept contact für legitime Zugfahrzeugbewegung, bestätigter Partner, doppelte/fremde Zustimmung/alte Epoch ohne doppelte Kopplung, tatsächliche neutrale Zugkorrektur aus Graben auf höhere Stützfläche, pro Tick Weg-/Tempo-Obergrenze, unveränderte Energie und E97-Masse/Income, Bit-genau serialisierte RopeView + Prüfung verweigerter gefälschter Seilpunkt, reales Disconnect und stale Rejoin. Weitere Fixtures: auslaufendes Angebot ohne Abstimmung, tatsächlich leeres Fahrzeug ohne fingierte Zustimmung, idempotentes Lösen, Flug- und Überlast-Trennung ohne Zielbewegung. Diese CPU-Proben sind keine Abnahme realer authored Modellanker oder GPU-/echter physischer Zweitrechnerprüfung. Rustfmt/Diff lokal grün, keine eigene Cargo-/GPU-Welle; zentralen Testausgang vor Ticketabschluss verifizieren.

## Zweite Prüfung / Fail-closed-Live-Vertrag (6187aa18, Doti)

Die 15 unveränderten tatsächlichen fünf Fahrzeugfamilien, jeweils LOD0–2,
wurden erneut aus der binären originalen GLB-JSON-Knotentabelle gelesen.
G-Klasse 19/LOD, Buschflugzeug 17/LOD, Unimog 30/LOD, Hovercraft 25/LOD,
Raumschiff 31/LOD: **0 tatsächliche Tow/Winch/Hook/Hitch/Shackle/Recovery/
Zugpunkt-Knoten**. Keine Claude-Datei geändert. Ebenfalls keine typisierten
RecoveryRules im aktuellen eingefrorenen Kampagnenprofil und keine
entsprechende ActionKind-Route in Protokoll 7. Deshalb gibt es keine ehrliche
aktive Bergungsmöglichkeit, keine automatische Rettung und keinen neuen
Ersatz-Zugpunkt. Der bestehende Fixturentest ist keine Abnahme des Spielinhalts.

Neu ist der echte lokale LOD-Importvertrag `TowAnchorRegistry::verify_reviewed_lods`:
ausschließlich tatsächlicher AssetServer-Handle des exakt vorgesehenen GLB-
Scene(0), bekannte bytegenaue Dateilänge/Prüfsumme des zuvor nativ abgenommenen
Originals, tatsächlich geladene WorldAsset-Knotenhierarchie, eindeutiger
Ground-Knoten/kanonische Basis, starre Transformketten, Front/Rear-Position und
benannter gleicher LOD-Ankerpfad. Doppelte Knoten, bewegliche Verdachts-Pfade,
nicht starre Transformation, verwaiste Anker oder LOD-Abweichung verweigern;
alter Typ-Registry-Eintrag wird bei Fehlprüfung entfernt. Die explizite
APPROVED_TOW_CONTENT-Liste bleibt leer. Die alte strukturelle Registrierung
ist auf die private Implementierung begrenzt; ein UI-/Netz-DTO kann keine
Zugpunktberechtigung herstellen. Eine positive Originalmodell-Abnahme muss
Controller-/sichtbare Mechanik zuerst wirklich belegen. Die aktuelle
gewöhnliche Werkstatt-/Produktionsseite zeigt in Deutsch und Englisch nur
den gesperrten Recovery-Status (kein Button, kein Request). RecoveryRig und
AnchorRegistry sind lokale Ressourcen mit RoundSetup-/OnExit-/Epoch-
Bereinigung und derselben authentifizierten hostseitigen Join/Left-Freigabe
für den Gast. Kein Save-/Wire-/ActionKind-Format verändert.

Tatsächlich ausgeführt: Python-Leseaudit aller 15 originalen GLBs wie oben;
kleiner isolierter rustc-Test mit den bereits gepinnten Bevy-Bibliotheken,
echtem WorldAsset-Importbaum und exakt extrahiertem neuem Loader (nur
VehicleKind/Checksum structurally reproduced, kein tatsächliches
Spiel- oder Original-Asset-Import): `e135_imported_scene_tow_hierarchy_exact_and_never_approved_by_name`
1/1 grün. Valide verschachtelte Ground→Chassis→Tow-Koordinaten gemessen;
animierter, doppelter, skalierter und verwaister Anker abgelehnt. Neue zentrale
Tests `e135_actual_fifteen_shipped_lods_and_read_only_gate` sowie
`e135_actual_workshop_read_only_recovery_status_has_no_action` prüfen echte
eingelagerte Originalbytes, lokale Lifecycle-Grenzen, vorhandenen UI-Baum,
beide Sprachen und kein interaktives Bedienelement. Zentrale Cargo-Abnahme
noch durch Hauptagent; keine parallele GPU-/Cargo-Reihe.

**Verbleibender expliziter Anschluss, kein Feature-complete:** echte Original-
Zugpunkte mit sichtbarer Befestigung plus native E129-Abnahme, exakt typisierte
frozen RecoveryRules (kein fest verdrahteter spielbarer Ersatz), abgestimmte
Protokollmigration nach aktuellem Sandbox-Tag, authentifizierte konkrete
Offer/Accept/Release-Aktion mit tatsächlichem Host-Tick, gebundene read-only
RopeView-/Receipt-Übertragung ausschließlich im selben atomaren Fleet/E97-
Stand, echte UI-Auswahl/Fremdzustimmung und automatische Trennung.
Vor aktivem Ziehen muss die reale E205-Besetzung mit
PassengerSeats::recovery_voters berücksichtigt sein (zusätzliche besetzte
oder reservierte Sitze derzeit ablehnen, bis alle Zustimmungen möglich sind)
sowie die gemeinsame echte Gebäude-/Roboter-/Pipeline-Hüllenprüfung
(der jetzige isolierte E135-Sweep schützt Fleet/Spieler/Stationsreservierungen
und E109-Boden, nicht alle zusätzlichen vorhandenen Occupancy-Hüllen).
Der tatsächliche Test verlangt sichtbare reale mechanische Anker,
reale Schmelzgraben-Fahrt, partnerbestätigte Kopplung, keine unkontrollierte
Beschleunigung/Teleportation sowie Trennung/Rejoin. Bis dahin Ticket offen.
