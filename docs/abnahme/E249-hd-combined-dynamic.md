# E249 – dynamischer Begleitkanal für das ausgewählte V17-HD-Netzprofil

Isolierter V18-Quellvertrag, **nicht ausgeführt/nicht registriert**. V17s
bisheriger stationärer Lease und seine V15/V16/V17-Bytes bleiben unverändert.
Dieser Kanal verleiht weder einen Grant noch Kollisions-, Bewegungs-, Kauf-,
Arbeits-, Wallet- oder Save-Autorität. Eine aktive Host-/Guest-Role ist noch
nicht durch diesen Codec nachgewiesen.

Ein gebundener Host-Frame enthält den exakten authentifizierten
`SessionBinding`, aktuellen V17-`HdCombinedTopologyChallenge`, aktuelle
Frost-Sequenz und den bestehenden bestätigten V5-WorldTime-Stand (Frame,
Phase, Fraction). Maximal 64 sortierte eindeutige bezahlte Robot-ID/Kind-Zeilen:
kanonische tatsächliche Bodenkoordinate und tatsächlich gemessene tangentiale
Ausrichtung, Aktivität, aktuelles natives Bewegungsmerkmal und ausschließlich
die tatsächlich bestätigte Schmelzfläche des Owner-Frames. Keine abgeleitete
Arbeit anhand von Aktivität, Routen, Geschwindigkeitsextrapolation,
Arbeits-/Kaufbefehle oder fremde Autorität.
Optional nur der tatsächlich bezahlte Host-Jetpack-Reserve-/Schub-/Zündstand;
fehlend ist kein Besitz und kein erfundener voller Akku. Native tatsächliche
Pack-Entitlement-/Kapazitätsprüfung sowie Bindung an gültige aktuelle Host-
Körperpose und Nicht-Sitz-Zustand bleiben beim ausgewählten Owner/Presenter.

Feste äußere Rollen und Tags, 117 Byte ACK/Revoke, höchstens 4269 Byte Host
mit 64 dynamischen Robotern und Pack (kein unbeschränkter Vec-Decoder).
Feste Zeilenlängen, Zähler, reserved bytes, finite body/heading/pack-Werte,
exakte statische Challenge/aktueller Frontier und Inhaltsstamp werden vor
Ausgabe geprüft. Stamp ist reine Vergleichshilfe, keine Authentifizierung.
Guest-Ack/Revoke sind ausschließlich aktuelle Frontier-Nachrichten; ein ACK
belegt weder native Sichtbarkeit noch ein echtes Hindernis. Identische
Doppel-Frames geben keine neue Präsentationsfreigabe. Geänderte Doppel-Frames,
Rücksprünge in Welt/Frost/Uhr/Jetpack-Zündung und Wechsel bezahlter IDs/Typen
innerhalb einer Lease werden abgelehnt. Neue Lease/Rejoin erlaubt nur den
nachweisbar späteren gleichen Weltstand ohne Verlust alter bezahlter IDs.

## Noch zwingend zu integrieren

1. `transport.rs` registriert neues Modul/Version und feste Nachrichtengrenzen
   (`parse_header` plus generische alte Decoder müssen V18 vor Postcard
   verweigern). Bestehende Bindungs-/Rollen-/Scope-Prüfung in `preview_coop.rs`,
   actual `global_coop_adapter.rs` und `global_session_bridge.rs` wählen V18
   ausschließlich mit echter V17-Identität. Bounded latest-only Host-Read,
   keine eigene Uhr, kein ungebundener Broadcast; altes V15/16 unverändert.
2. Tatsächlicher `global_extended_owner.rs` bindet das bezahlte Inventar an
   dieselben V17-Zeilen und den aktuellen Original-Host-Frame. ACK/Revoke,
   Disconnect, Recover, Lease- und native Sichtverlust schließen die aktuelle
   Beobachtung. Die alten Nonzero-Robot-Guards dürfen erst fallen, wenn das
   echte native dynamische Read und die geprüfte Kollisions-/Pose-Freigabe
   in beide Richtungen tatsächlich angeschlossen sind.
3. Die eine vorhandene `RobotPresentation` hat einen gemeinsamen unveränderlichen
   View-Input für lokale tatsächliche Owner-Zeilen und den expliziten, typisiert
   authentifizierten Guest-Read. `combined_host_dynamic_rows` liest erst nach
   exakter Original-Quell-/Track-/Pose-/Sichtbarkeitsprüfung die tatsächliche
   bezahlte kanonische Robot-Position, native Heading/Bewegung und bestätigte
   Owner-Schmelzfläche. `sync_combined_guest` und `combined_guest_rows_current`
   verlangen die tatsächliche aktuelle dynamische Kandidaten-Lease des Core,
   gleiche V17-Roster-IDs/Typen, exakte V5-/Frost-Frontier, dasselbe ausgewählte
   Track-Profil und neu geprüfte lokale/propagierte Original-Root-/Support-
   Pose. Keine mutable Guest-Robot-Kopie, kein zweiter Renderer. Auf Verlust
   werden sichtbare/pending Zeilen und alte Effekte geschlossen; erst realer
   neuer Frame kann positiv anzeigen. Die eigentliche zentrale Installation,
   Host-/Guest-Read-Publikation und native Gate-Verknüpfung bleiben offen.
   Host-Roboterarbeit muss zusätzlich reale aktuelle Peer-/Fleet-/Foot-
   Kollision berücksichtigen, nicht bloß eine sichtbare Beobachtung.
4. Host-Jetpack muss tatsächlich in der bestehenden autoritativen Bewegung
   nach Kauf laufen; V18 liest nur dessen echten bestätigten Zustand und die
   separate echte korrespondierende Host-Body-/Vehicle-Pose, kein Guest-Boost.
5. E250: echte V17-Host/Gast-Verbindung/Rejoin mit bereits bezahlten Robotern,
   fortlaufender tatsächlicher Arbeit, aktualisierten Original-Posen und
   Kollision, Reserve/Power/Stop des tatsächlichen Host-Jetpacks, Body-/Seat-
   Wechsel, fehlende/alte/ausgetauschte Quell- und Lease-Frames, keine extra
   Zahlung und keine Doppelausführung. Kein Test oder Build auf Jans PC.

## Tatsächlicher V17-Host-Roboterquellpfad

Die bisherige `RobotScene` wird ausschließlich im freigegebenen,
ausgewählten V17-Host erweitert. Solo behält seinen bisherigen Pfad;
Guest und ältere Hosts erhalten keine Roboterautorität. Im Host ist
fehlende Peer-Evidenz keine freie Fläche: `HostPeerBodyRead` stammt aus
dem tatsächlichen Host-Kontrollschritt, mit aktueller Bindung, Source,
Weltzeit/Owner-Frame und bestätigter Körperpose oder explizit keiner
aktiven Peer-Bindung. Bis zur tatsächlichen Topologie-Freigabe gibt es
keine neuen Arbeits-/Kontrollfreigaben. Bei Verlust von Quelle,
Stations-Rebind, Original-HD-Geometrie, aktuellem Objektstempel oder
Fleet-Körperread lehnt die Scene ab.

Der konkrete Adapter `RobotScene::combined_host_source` prüft das vom
Owner ausgewählte Original-Track-Profil gegen diese aktuelle Scene.
Der bestehende bezahlte Owner und die echte Scene bleiben die einzigen
Kauf-/Arbeits-/Heat-Quellen; Host-Neukauf nur ohne aktiven Peer (statische
Roster-Lease). Jede freigegebene Bewegung verwendet unverändert die
vorhandene echte Track-Auflage, FrostSurface, 0,25m-Sweep, Stations-
Reservierung sowie tatsächliche Fleet-/Roboter-/Szenenblocker. Zusätzlich
werden aus bestätigten Actor-/Peer-Fußpositionen und den tatsächlichen
Steh-/Duckhöhen konservative Körperkugeln (0,30m-Kapsel + 0,05m Pad)
gebildet. Diese begrenzen die inverse Roboter-Bewegung und verdecken den
echten gerichteten Heat-Ray bei Bedarf; kein neuer Kontakt, keine
zusätzliche Auszahlung, keine Guest-Simulation. Die bereits vorhandene
V17-Host-Fußbewegung prüft die tatsächliche bezahlte Roboterpräsentation
reziprok. Der zentrale Owner-/Industry-/V18-ACK-Anschluss muss dieselben
Quellen tatsächlich verwenden; eigenständiger Source-Stand ist keine
native Freigabe. E250: echte Peer/Robot-Sweeps, Verbindungs-/Rejoin-
Grenzen, blockierte bzw. freigegebene Jobs und positive bestätigte
Receipts über tatsächliche Original-Szenen prüfen. Keine Tests/Builds
auf Jans Rechner durchgeführt.
