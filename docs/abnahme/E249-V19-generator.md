# E249/E268 – V19 Generator, gemeinsame autoritative Quellroute

30.12.2026. Nur statische Quellanalyse und Syntaxprüfung einzelner geänderter Rust-Dateien; keine Cargo-/GPU-/Spiel-/Zweirechnertests auf Jans PC. Keine alte Save-Migration oder Produktfreigabe.

## Tatsächlich implementiert

- Separater expliziter Kandidat `CompactExtendedHdCombinedGeneratorV19`: ausschließlich ausgewählte kompakte E289-Geometrie, E288-Roboterstrom, verifizierte originale Generatorquelle, private Host-Slots je Größe und separater FRGLBC19-Checkpoint. Historisches V17 ohne Generator bleibt FRGLBC17/FRINDVW1 und darf V19 nicht akzeptieren.
- Authentifizierte FRINDVW2-Industriezeilen, beide exakte bezahlte Gas-/Stromanschlüsse, zwei echte native Leitungen und Originalwurzel, gebundener statischer Nachweis/ACK/Grant, exakte aktuelle Welt- und Lease-Grenze. Eine gemeinsame kanonische Gas-/Strom-/Frost-/Wallet-Instanz; Generator nutzt dieselbe vorhandene Speicherung und echte Roboter-Betriebsgrants. Keine künstliche Zweitwirtschaft.
- Native Start-, Save-/Rejoin-/Quarantäne-, Industrie-, Quellen- und Runtime-Adapter; Host darf nur physisch und finanziell bestätigte Aktionen ausführen, Gast liest authentifizierte Angebotsdaten ausdrücklich als historischen Angebotsstand, aktuelle Roboteraktivität nur bei exaktem aktuellem Nachweis. Keine falsche Live-Anzeige.
- Dormante typisierte private Produkt-V2-Einladungen, exakte Größe/Seed/Profil, explizite LocalOnly/TrustedLan-Auswahl (RFC1918, kein automatisches Öffentlichbinden, keine Geheimnisse in UI/Logs), aktueller privater Host-Continue-Slot. Product APPROVAL bleibt None; normaler Legacy-Default unverändert. Tatsächlicher Produkt-Größen-/Gast-Prebootstrap und freigegebener normaler Produkt-Bin bleiben E271.

## Konkrete noch offene Implementierung (keine bloßen Prüfgates)

- Käufe/Anschlussänderungen/Roboterroster bleiben während eines authentifizierten Peers bewusst gesperrt. Notwendig: separate quiesce/revoke/ACK-Barriere, genau einmaliger kanonischer Kauf nach erneutem physischen Witness, vollständige neue sichtbare Topologie, monotone Lease und sichere Wiederfreigabe. Kein allgemeines Entsperren oder Packet-Replay. Gast-Jetpack/zweite unabhängige Fahrzeugrolle noch nicht implementiert.
- E288 macht alte Engineering-Akku-/Ladeeffekte wirkungslos. E249/E268/E269 echte neue Verbraucher (Vorschlag: bestehender Effizienzfaktor nur auf tatsächlichen Roboter-kW-Verbrauch, keine Preis-/Flächenänderung) und passende Host-Rang-/Checkpoint-/UI-/Simulator-Terme abstimmen; keine bezahlten No-op-Ränge vortäuschen. Entfernte Spielerenergie nicht erneut einführen. Roboterszenen außerhalb der bestätigten lokalen Streambereitschaft bleiben gesichert blockiert, nicht als globale autonome Fortführung ausgegeben. Mobile Versorgung gemäß aktueller Roboter-only-Entscheidung noch abgleichen.
- E289/E249 große fragmentierte Endgame-Daten: kompakte Morton-Repräsentation und 2^32-Endpunkte funktionieren strukturell, aber bisherige 1 Mio. Runs / 200k Mixed / 50 MiB und 64 MiB einzelner Snapshot können reale stark fragmentierte Großwelten am Save/Rejoin hindern; Story-Lane strenger. Objektmarken zusätzlich 262144 global/1024 pro Objekt. Keine Caps einfach anheben oder Fortschritt blockieren. Benötigt ausgewähltes versioniertes, atomar versiegeltes Streaming-/Paging-Protokoll (siehe folgende Skizze), kompakte nachweisbare Objektbedeckung und gleiche Region/Receipt-Frontier.

### Verbindliche Paging-Skizze

Neuer expliziter Profil-/Slot-/Wire-Domain (V17/V19/alte Parser unverändert). Canonical sparse `FrostSurface` liefert sortierte tatsächliche Morton-Run-/Mixed-Zeilen aus einer unveränderlich gepinnten Quelle, ohne Vollmatrix oder gesamte scalar Kopie (COW-Shards oder dauerhafter Cut+Journal). Bounded ≤256 KiB Frames, zusammenhängende Indexfolge, alte/neue Frontier + WorldIdentity + Radius/Raster + exakte Zeilen-/Tile-/Mixed-/Flächenzähler + vollständige geordnete Hashkette. Detached Restore prüft Reihenfolge, Duplikat/Überlappung, exakte Mixed-Skalare, globales Regions-/Wallet-/Receipt-/Story-Resultat, vollständiges Seal; erst dann atomare Installation. Authentifizierter per-Page ACK mit kleinem Fenster, Wiederanlauf bei Gap/Disconnect, danach zusammenhängende autoritative Folge-Deltas oder neuer Snapshot. Save streamt in private temporäre Datei mit Sync+atomarem Replace und monotone Prüfung alter tatsächlicher Zeilen. Story nutzt gleiche echte Zeilen/regionale inkrementelle Summen, keine strengere Vollsnapshot-Grenze. Kein fiktives objektweises Komplettfrei ohne geprüfte physische Bedeckung.

## E250 gemeinsame Prüfung auf Kernteam-PC

Gepinnter einmaliger Compiler/Paket-/Originalasset-/Lizenzlauf; V19 Host/Gast actual private endpoints, echte bezahlte Versorgung/Links, Tag/Nacht, leer/voll, Gas-Liter/kWh, robot-only Energie, aktuelle Aktivität, two-PC simultaneous melt, Save/Rejoin, alte Profile abweisen, Visual/Audio/Controller/Performance. Produkt bleibt nicht freigegeben bis tatsächlicher E265/E271/E250-Nachweis. E249/E268/E271 bleiben offen.

### 30.12. Nachfolgende Paged-Quellwelle

Die alte V19-Domain wird nicht umgedeutet. Neuer tatsächlich ausgewählter Paged Checkpoint/Ground/Story/Object-Transfer und V23-Quiesce sind im Quellcode integriert; die vorstehende Paged-Skizze ist für diese Domain durch die konkreten neuen Source-Adapter ersetzt. Aktueller [Quellstand, Integrationsgrenzen und Abnahme](E249-final-paged-handoff.md). E249 bleibt wegen Station-Wing-/unabhängiger Fahrzeug-/Jetpack-Rollen und wirklicher Endabnahme offen.
