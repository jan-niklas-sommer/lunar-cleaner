# E249 — ein gemeinsamer Globe-Spielzustand

Dies ist ein Integrationsbaustein, kein neues Spiel, kein zweiter Desktop-Startpfad.
Der native Einstieg registriert **genau eine** `GlobalSessionBridge` Resource, neben
den bereits existierenden unveränderlichen Terrain-, Layout- und Support-Ressourcen.
Solo und Host besitzen je genau eine autoritative Frostfläche, eine Wallet und
einen Story-Adapter. Der Gast besitzt nur die vorhandene unveränderliche Replica;
eine abgelehnte/alte Sitzung zeigt keine veralteten Frostwerte und zahlt nichts aus.

## Native Anbindung

1. Das vorhandene Profil und die deterministische Homebase-Spawnposition in
   `SessionStart` übergeben. Normal/Sandbox explizit setzen. Neu:
   `fresh_solo`, `fresh_host` (IPv4-Bindadresse) oder `join_guest` (echtes Ticket).
   Fortsetzen: `resume_solo` / `resume_host` mit vertrauenswürdigem Mindest-Frontier;
   Host zusätzlich mit optional festgehaltener Netzwerkidentität.
2. Bestehende Eingabe, Shop-Zugriffsentscheidung, Geländekollision und
   Szenenblocker einmal pro Simulationsframe an `tick` übergeben. Solo verwendet
   den bestehenden Gameplay-Tick. Host/Gast verwenden dessen identische
   Bewegungsintegration mit tatsächlicher Bodenkontaktstrecke. Keine separate
   zweite Heat-/Wallet-/Story-Simulation mehr registrieren. Die Hostseite
   übergibt ausschließlich aus authentifizierter Peer-Simulation und
   Szenenabfrage abgeleitetes `trusted_guest`; die Gastseite kann mit dem
   vorhandenen Display-Rhythmus ein lokales Heat-Intent auslösen. Die Hostseite
   bleibt zuständig für Reichweite, Gerät, Aim und Takt. Authentifizierte
   Bewegungsnachrichten via send_guest_movement (vor passendem Heat-Intent, gleicher Fokus-/Shop-gefilterter Input) und die bestehende HostFrameResult-Dispatch-API sind
   im nativen Einstieg zu verdrahten; dieser Baustein ersetzt nicht den
   vorhandenen Peer-Gateway.
3. Render, Audio und HUD lesen `surface`, `area_m2`, `camera` sowie
   `SessionTick` inklusive realer Bodenkontaktstrecke und Story-Ausgaben.
   `economy`/`story_hud` liefern bei Gast absichtlich None. Kein erfundener
   Gast-Kontostand. Die Story-Ausgaben sind keine weitere Auszahlung.
4. F5 nach dem autoritativen Tick: `save_checkpoint(path, layout)`. Benutzt
   exakt denselben Frost-, Wallet-, Story- und Host-Frontier-Zustand, atomar über
   den existierenden Global-Checkpoint-Codec. Keine zweite Persistence.
   Gast schreibt keine Host-Saves. Wiederaufnahme validiert Modus, Profil,
   Netzwerkidentität, Frontier und Story und beginnt am vorhandenen Home-Spawn;
   kein erfundener gespeicherter Spielerpose-Checkpoint.
5. `authority_fault` bzw. `fault()` sichtbar behandeln: bereits bestätigte
   Receipts sind nicht rückgängig zu machen. Weitere Tick-/Save-Aufrufe werden
   danach blockiert; kein stillschweigender Fortschritt mit defektem Story-Ledger.

## Grenzen / Restabnahmen

- Dieses Profil nutzt die bestehende feine 262144-Face-Auflösung. Die
  separate 32768-Fahrzeug-Beta wird nicht stillschweigend migriert, und
  Fahrzeug-/Garage-State ist hier nicht eingebunden. Der bestehende
  Checkpoint-Validator verweigert nicht wiederherstellbare externe Fahrzeug-
  Ausgaben; erst die separat abgestimmte typisierte Garage-/Ledger-Integration
  kann diese korrekt speichern.
- Die Story-Spiegelung folgt jedem real akzeptierten Receipt (auch Null-Receipt
  im Host-Frontier) vor dem nächsten Receipt. Es gibt keine zweite Auszahlung.
  Host/Gast-Verbindung, Retry und Rejoin benutzen die bestehenden Adapter.
- Test: `cargo test --example forest_global_session_cpu global_session_tests -- --nocapture --test-threads=1`
  isoliert, echte localhost TCP/WebSocket-Worker, temporäre eigene Save-Dateien,
  echtes versioniertes Balancing aus Git. Kein produktiver Save, kein GPU.
- Native Einbindung der einen Resource, authentifizierte Bewegung im
  produktiven Hostframe, sichtbare Gast-Story-/Wallet-Projektion, Garage/Vehicle
  und gemeinsamer Zwei-Rechner-Playtest bleiben separate Integrationsabnahmen.
CPU-Nachweis (isolierter rustc-Link gegen gemeinsamen Dependency-Cache und die
zugeordneten Runtime-/Coop-Schnittstellen): 2/2 bestanden, 20,77 s. Solo: 31
Receipts, 0,30926445761296906 m², Feuerstock 0,3 bezahlt, 24225 Byte atomarer
Checkpoint, identische Wiederholung und Restore. Host: 31 Receipts,
0,3092618592618052 m², dasselbe Upgrade bezahlt, kalter Host-Neustart erhöht
Peer-Sitzung, die neue Gastsitzung 2 erhält dieselben Frost-/Area-Daten.
Story, Frost und Wallet stimmen exakt, kein zusätzlicher Fortschritt; Gast
kann keine Datei erzeugen. Native GPU-/Zwei-Rechner-Probe ausstehend.
