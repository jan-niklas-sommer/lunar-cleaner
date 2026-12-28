# E249 – Host-autorisierte Bewegungs- und Kamerabrücke

## Umfang / Grenzen

Eigenständiges, in der globalen Waldplanet-Vorschau einbindbares Bevy-Resource: `GlobalPeerMovement`. Keine zweite Physik, kein neues Draht- oder Saveformat. Die bestehende `GlobalMovement` verwendet dieselben `MovementSettings`, Earth-Terrain, `WorldSupport` und die übergebene native Hindernisabfrage.

- Ausschließlich der authentifizierte Host-Transport liefert `SessionBinding`; ein Gast sendet nur Bewegungseingabe, relative Blickänderung und monoton lückenlose Eingabefolge. Keine Weltpose, Zeit, Spawnposition oder Kamera aus dem Gastpaket.
- Bewegung läuft nur durch den monotonen Host-Tick, mit bestehenden Delta-/Schrittgrenzen und zusätzlich maximal 4096 gemeinsamen Substeps. Paketflut erzeugt keine zusätzliche Bewegung; bei Überschreiten des Limits wird die gesamte Eingabecharge neutralisiert. Blickrate begrenzt, Sprung nur bei steigender Flanke. Fehlende Eingabe verfällt standardmäßig nach 0,25 s; zu langer Host-Frame neutralisiert neue/alte Eingaben.
- Sitzung, Peer und Welt müssen passen. Doppelte/veraltete Sequenzen und Lücken werden abgelehnt. Neue Sitzungsnummer erforderlich; alte Disconnects können die neue Sitzung nicht löschen. Maximal 64 bekannte Peers inkl. Session-Grenzen, keine unbegrenzte Historie.
- Rejoin nutzt nur letzten nachweislich sicheren geerdeten Hostzustand, sofern aktuelle Auflage, Terrain und Hindernisse noch passen. Sonst geprüfter Fallback des Hosts. Ungültiger Spawn publiziert nichts.
- `TrustedPeerCamera` ist ein nicht deserialisierbarer Hostbeleg für eine aktuelle tatsächlich simulierte Kamera. Er beweist noch keine Sichtlinie, Kontakt oder Ausrüstung. Bei neuer ungesimulierter Eingabe, Sitzungstrennung, Verfall, Flut oder ungültiger Pose fehlt der Beleg. Eine kopierte alte Kamera wird bei erneuter Validierung ebenfalls verworfen.

## CPU-Nachweis

Fokussierter direkter Rustc-Testlauf, wiederverwendeter bestehender Bevy-Cache, ohne GPU: **45/45 erfolgreich**, 58,72 s. Einstieg `examples/forest_global_peer_movement_cpu.rs` (Produktionsmodule über Pfad eingebunden).

| Prüffall | Gemessener Nachweis |
|---|---|
| 10 Eingaben vor Host-Tick / Host-Zeit | 1,50000000 m; kein Paketbewegungsschritt, Verfall 0,25 s, Stall 0 m, Replay/Lücke/alte Sitzung abgelehnt |
| Blick/Sprung/Flood | Blick 0,62831853 rad; Flut ohne Bewegung; genau 2 Sprungflanken, kein Wiederholen gehaltenen Sprungs |
| Rejoin | geerdeter Checkpoint mit 0,000000000 m Fehler; Luftzustand verworfen; sicherer Fallback; alte Sitzung abgelehnt |
| Seed 42 | Cube-Seam 43,035420 m (0→5); Försterhütte-Pforte hinein/retour 24,639758 m; Wand blockiert; 101 Ticks |
| Seed 95 | Cube-Seam 31,562858 m; Kräuterhütte-Pforte hinein/retour 26,208901 m; Wand blockiert; 115 Ticks |
| Seed 237 | Cube-Seam 33,072843 m; Försterhütte-Pforte hinein/retour 19,158969 m; Wand blockiert; 81 Ticks |
| Wasser / externes natives Hindernis | 0,070002 m zur Wassergrenze; Bewegung stoppt davor; 0,116667 m bis nativer Sperre; keine Kamera bei ungültiger Pose |
| Zwei Auth-Peers auf derselben realen Welt | unabhängige 0,35000000 / 0,15000000 m; eigene Augenhöhe; Kameraentzug nur für getrennten Peer |
| bestehende Layout-/Auflagen-Regression | 288 reale Gebäude, max. Stufe 0,227067 m, keine Fehler |
| bestehender WS-Transport-Regression | zwei Loopback-Verbindungen, Host-Sequenz 3, 0,029933803 m², alter Session-Key abgelehnt, keine doppelte Auszahlung |

Letzte Zeile ist eine Regression des bestehenden Transports, **kein** Nachweis für neue Bewegungs-Wire-Integration.

## Übergabe an zentrale Einbindung

1. Ressource mit `GlobalPeerMovement::new(world, &terrain, movement_settings, PeerMovementPolicy::default())` anlegen und dasselbe Terrain + Auflagen verwenden.
2. Auf bestätigtem Transport-Connected ausschließlich hostautorisierte Binding und hostgewählten Spawn an `connect(binding, &terrain, &support, HostSpawn { direction, heading, pitch }, native_obstacle)` geben. Native Callback-Signatur: `FnMut(SessionBinding, DVec3 /* foot_body */, f64 /* body_height */) -> bool`; true = blockiert. Native Callback ist read-only.
3. Gast-Eingaben nach Rollen-, Auth- und Session-Prüfung an `submit(binding, PeerMovementIntent { sequence, movement })`; Bewegungsequenz separat von bestehender Wärme-/Receipt-Sequenz, pro neuer Sitzung beginnt sie bei 1. Keine Session oder Pose aus Gastpayload übernehmen. Lücken sind explizite Fehler; Wire muss geordnete Zustellung/Rejoin entsprechend gewährleisten.
4. Einmal pro Host-Frame `tick(&terrain, &support, host_frame_seq, host_dt_s, native_obstacle)`, auch ohne neue Eingaben. `PeerTick.snapshot` kann ausschließlich zur Darstellung weitergegeben werden, nicht zur Autorisierung. Falls Host-Frame fehlschlägt keine alten Kamera- oder Bewegungsbelege behalten.
5. Für Peer-Kontakt/Aim: `camera_for_aim(binding).and_then(|w| peers.validate_camera_witness(w))`. Kontakt, Sichtlinie, Reichweite und tatsächliche Ausrüstung separat mit nativer Hostszene aus dieser Kamera ermitteln. Kein Vertrauen in Gastpose/-ziel. Ohne gültigen Beleg oder tatsächlichen Kontakt vorhandenes PeerAim auf None setzen. `disconnect(binding)` nur bei bestätigtem Disconnect; altes Binding darf neue Sitzung nicht löschen.
6. Host-Neustart nutzt bereits vorhandene persistente Session-Frontier für neue Nummern, sicheren hostgewählten Spawn; Bewegungs-Checkpoint dieser Ressource liegt nur im Speicher.

**Rest-Gate:** Aufnahme des Moduls in produktives Preview, bestehende Wire-Rolle und Session-Lifecycle anbinden; echte native Multiplayer-Wege (zwei Fenster/Hosts), Remote-Avatar und Host-Kamera-Kontakt/Thaw, Rejoin/Neustart über tatsächliche Wire-Eingabe prüfen. Kein visueller oder produktiver Koop-Abschluss beansprucht.
