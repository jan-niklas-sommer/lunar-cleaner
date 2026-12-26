# E91 Schritt 1 – technischer Nachweis Bevy 0.20.1

**Status des Gesamttickets: offen.** Keine Planeten-Engine eingebunden, keine neue Planetenlogik. Der Generatorvergleich aus Schritt 2 folgt separat. Die nachfolgenden Prüfungen sind der technische Upgrade-Nachweis; die visuellen und interaktiven Prüfungen erfolgen anschließend mit der tatsächlich neu gebauten EXE.

## Versions- und Git-Kontrolle

- Isolierter Feature-Branch `feature/e91-bevy-0201`, Basis `044b2eb`; aktuelles `origin/main` `1e0ffdc` mit dem priorisierten E91-Auftrag als konfliktfreier Zwei-Eltern-Merge integriert (`0e6eb4a`). Bestehende Änderungen der vorherigen Qualitätsrunde blieben erhalten. Cargo-Upgrade separat in `1a3fae68cc1dc029d5722b0da121e6e85f337ebd`; keine Änderungen an dem bestehenden Spielcode erforderlich.
- `Cargo.toml`: Bevy exakt `=0.20.1`, bisher einziges explizites Bevy-Feature `serialize` unverändert, auch die optionale `dev`-Weiterleitung `bevy/dynamic_linking` unverändert. Lunex 0.8.0 weiterhin auf exakt `15fdc857d938a7aba138f07424a98890245e9779` gepinnt, `default-features = false` unverändert.
- Gezieltes `cargo update -p bevy --precise 0.20.1`. Vergleich der Paket-Einträge von Cargo.lock: 70 Bevy-Engine-Pakete von 0.20.0 auf 0.20.1 und ausschließlich die notwendige Änderung `ruzstd 0.8.3 → 0.9.1` (`bevy_image 0.20.1` fordert 0.9.0 kompatibel). Die automatische, für das Upgrade nicht erforderliche Neuauswahl von `windows-sys` für `colored 3.1.1` auf den alten kompatiblen Lock-Eintrag zurückgeführt und mit `--locked` erfolgreich verifiziert. Keine hinzugefügten oder entfernten Pakete, Lunex-Lock-Eintrag identisch, eigenständig versioniertes `bevy_mikktspace 1.0.0` unverändert. Keine zweite Bevy-Generation, kein `bevy-planet-engine`-Paket.

## Tatsächlich ausgeführt – 26.12.2026

| Kommando | Ergebnis |
|---|---|
| `cargo tree --locked -i bevy` | Genau `bevy v0.20.1` als Abhängigkeit von Eisplanet. |
| `cargo tree --locked --offline -i bevy_ecs --depth 1` | Genau `bevy_ecs v0.20.1`, darunter die übrigen 0.20.1-Bevy-Komponenten und unverändertes Git-Lunex. |
| `cargo check --locked --offline` | Erfolgreich nach 19,52 s (nach vorherigem initialem Upgrade-Check; lokale Cache-Nutzung). |
| `cargo check --locked --offline --tests` | Erfolgreich nach 16,33 s. |
| `cargo test --locked --offline` | 153 Tests entdeckt: **149 bestanden, 0 fehlgeschlagen, 4 absichtlich ignoriert**, Testlauf 5,35 s, einmalige optimierte Neukompilierung 5 min 07 s. |
| `cargo build --locked --offline` | Erfolgreich, normales Spiel-Binary in 1 min 17 s (Abhängigkeiten bereits neu kompiliert). |

Die ignorierten Tests sind der externe Zertifikatscheck sowie die ausdrücklich optionalen Zeit-/GPU-Upload-/Weltlastmessungen. Die Testabdeckung umfasst Lunex-Layout/Fokus, Start ohne Spielfortschritt, alle 14 Werkzeuge, Speichern/Migration, autoritative Koop-Replikation und die echten lokalen WebSocket-Transporttests inklusive falscher Codes, Host-/Gast-Austausch und Wiederverbindung. Keine Änderung der Spiellogik, keine neue Warnung oder Kompilierungsregression festgestellt; die bereits vorhandenen ungenutzten Importe in `fx/speed.rs` und im Jetpack-Testmodul wurden bewusst nicht als fremder Fix geändert.

## Reproduzierbares Runtime-Artefakt

Build aus dem gepinnten Lockfile, bestehendes optimiertes Dev-Profil, Debug-Symbole aus und Incremental aus wie bei der vorherigen Qualitätsrunde. Separates lokales Review-Verzeichnis `e91-review` mit `eisplanet.exe` und dazugehörigem `assets/` wurde vollständig kopiert (kein Überschreiben des normalen Nutzer-Speicherplatzes). SHA-256 der EXE:

```
4189c31c44ea317392878a43a2d253d1ab3d90570553a6a9698ea23a756bc0ec
```

## Native Menüs im laufenden 0.20.1-Spiel

Fünf echte Spielstarts auf Windows/Vulkan mit der oben gehashten EXE; alle Prozesse beendeten sich erfolgreich. Für den Maus-Test wurden ausschließlich das PID-geprüfte eigene Spielfenster und seine Client-Koordinaten adressiert (WM_MOUSEMOVE/WM_LBUTTONDOWN/WM_LBUTTONUP, 290/449). Der gleiche Weg wurde zuerst auf 0.20.0 geprüft. Der Klick öffnete tatsächlich „Einladung“, fokussierte das Adressfeld und ließ Beitreten bei leeren Eingaben deaktiviert. Kein Netzwerkbeitritt und kein Eingriff in andere Fenster. Die übrigen Fälle nutzten native Tastaturereignisse der bestehenden Review-Hooks.

| Lauf | Frames | p50/p95 ms | Beobachtung |
|---|---:|---|---|
| [Maus, 720p](../review/e91/menu/mouse-join-1280x720.png) | 540 | 16,599 / 18,335 | Adressfeld im Fokus |
| [Tab, 720p](../review/e91/menu/focus-tab-1280x720.png) | 150 | 13,200 / 14,485 | Einstellungen im Fokus |
| [Tab, Ultrawide](../review/e91/menu/focus-tab-2560x1080.png) | 150 | 13,304 / 14,727 | Einstellungen im Fokus |
| [Ungültiges Enter, 720p](../review/e91/menu/join-invalid-1280x720.png) | 150 | 13,281 / 14,769 | Klare Meldung, Adressfeld fokussiert |
| [Ungültiges Enter, Ultrawide](../review/e91/menu/join-invalid-2560x1080.png) | 150 | 13,318 / 14,894 | Wie 720p, keine abgeschnittenen Bedienelemente |

[0.20.0-Mausreferenz](../review/e91/menu/mouse-reference-0200.png) · [Gefilterte Laufzeitprotokolle](../review/e91/menu/review.txt). Alle fünf Bilder visuell geprüft; kein Absturz und keine sichtbare Layoutregression. Die Framezeiten sind Szenenmesspunkte, kein dedizierter Leistungsbenchmark.

## Planetoberfläche und bestehende WESL-Shader

Identische Shader-/Balancing-Assets und jeweils drei echte Solo-Spielprozesse pro Version (1.600 × 900). Die Demo-Maske ist ein ausdrücklich gesetzter Entwicklungszustand; der Atemfall benutzt realen Mausdruck und Melthit in einer Entwicklungsrunde, nicht einen regulär erspielten Kontostand. Die Nachbarroute beginnt mit einem über echte Schmelzlogik erstellten Fixture; zufällige Seeds unterscheiden die Formationen/Flächen.

| Szene | 0.20.0 p50/p95 ms | 0.20.1 p50/p95 ms | Beobachtung |
|---|---|---|---|
| 181 Frames, fast fertige Maske | 13,304 / 14,567 | 13,326 / 14,503 | 97,99 %, 9.459,0 m², identischer PNG-SHA256 |
| 301 Frames, realer Atem | 16,066 / 24,305 | 13,414 / 14,963 | je 175 cm², echter Hit/neue Fläche, Auszahlung 0,02 |
| 401 Frames, Nachbarfelder | 13,286 / 17,646 | 13,330 / 14,451 | echte abgearbeitete Flächen und Gasmarkierung; unterschiedliche Seeds |

[Demo vorher](../review/e91/planet/bevy0200-demo.png) · [Demo nachher](../review/e91/planet/bevy0201-demo.png) · [Atem vorher](../review/e91/planet/bevy0200-breath.png) · [Atem nachher](../review/e91/planet/bevy0201-breath.png) · [Nachbarroute vorher](../review/e91/planet/bevy0200-neighbor.png) · [Nachbarroute nachher](../review/e91/planet/bevy0201-neighbor.png) · [Messwerte und Bild-Hashes](../review/e91/planet/review.txt).

Alle sechs Prozesse Exit 0; keine Fehler/Panics/WESL-Shaderfehlermeldungen, keine fehlenden Materialien, keine neue erkennbare grafische Störung. Die Demo-PNGs sind byte-identisch (SHA256 1CDAEB800B1089BD9982DCF0F8CFD2405E25FDF610A7D37F2786B9DE31EEE649). In der Atemaufnahme stimmen 1.437.625 von 1.440.000 RGB-Pixeln (99,835 %) überein; die 2.375 abweichenden Pixel liegen ausschließlich um den Schmelz-/Effektbereich. Die Aufnahmezeiten unter möglicher Desktop-/Buildlast lassen keine pauschale FPS-Verbesserung ableiten. Generatorvergleich, Abfragekosten und Nahtprüfung des noch nicht verwendeten Planetengenerators bleiben Schritt 2.

## Echter lokaler Host/Gast/Wiedereinstieg

Drei echte Spielstarts in getrennten Prozessen (1280 × 720): Host an einem ephemeren lokalen Port, Gast zuerst verbunden, regulär beendet, zweiter Gast aus demselben isolierten Gastprofil erneut verbunden, wieder beendet. Die temporäre Einladung wurde nur lokal benutzt und anschließend entfernt. Keine privaten Codes in den Belegen. Das zur Laufzeit bereits ergänzte E91-Worktree enthielt lediglich Nachweisdokumente; die gehashte EXE und ihre Assets blieben unverändert.

| Zeit (UTC) | Beobachtung |
|---|---|
| 19:39:12,386 | Host Playing / Connected / 2 Spieler |
| 19:39:14,105 | erster Gast Playing / Connected / 2 Spieler |
| 19:39:18,785 | Host spielt weiter / Waiting / 1 Spieler |
| 19:39:20,385 | Host erneut Connected / 2 Spieler |
| 19:39:22,427 | zweiter Gast Playing / Connected / 2 Spieler |
| 19:39:26,785 | Host spielt weiter / Waiting / 1 Spieler |

Host 2.400 Frames (p50/p95 13,337/14,506 ms), Gast 1 420 Frames (13,276/15,272 ms), Gast 2 420 Frames (13,337/14,328 ms). **Alle drei Exit 0.** Bilder zeigen die gemeinsame Welt mit 4.842 Feldern, 0,00 Geld und regulärem Startwerkzeug. [Host](../review/e91/koop/host.png) · [Gast](../review/e91/koop/guest-first.png) · [Wiedereinstieg](../review/e91/koop/guest-rejoin.png) · [Gefiltertes Laufzeitprotokoll](../review/e91/koop/review.txt). Kein externer Tunnel oder physischer Zwei-PC-/gemeinsamer Hörtest; dafür bleiben die bisherigen Abnahmetickets offen.

**E91 Schritt 1: bestanden.** Exakt 0.20.1, unveränderter Lunex-Pin, bestehende Features und bisheriger Spielcode erhalten; keine in diesen Prüfungen erkennbare Regression, kein notwendiger Codefix. E91 bleibt bis zum separaten Generatorvergleich (Schritt 2) offen. Die Planeten-Engine wurde weder hinzugefügt noch integriert.

## Nachprobe: reguläre erste Anschaffung (nach Integration)

Zusätzlich zum oben verifizierten Step 1 wurden beide unveränderten EXE-Versionen im normalen Solo-Start ohne Demo/Testgeld erneut ausgeführt. Erster 0.20.1-Versuch: nach 66,005 s 0,22 von 0,30 Geld, keine Freischaltung; der Review-Hook hatte trotz `affordable=false bought=false` Exit 0 geliefert. Der Test darf deshalb nicht allein am Prozess-Exit gewertet werden. Der alte Build kaufte bei exakt demselben Hook nach 36,233 s, der zweite 0.20.1-Lauf nach 36,203 s. Beide regulär aus eigenem Tau-Einkommen (Kontostand danach 0,00000). Der erste Hänger war so nicht reproduzierbar; daraus folgt keine nachgewiesene Bevy-Regression. Der ursprüngliche Testpfad hielt W/Breath während des Laufens dauerhaft; bei nur 0,5 m Atem-Reichweite sind Timing-/Trefferabweichungen plausibel. Das wird als eigener Review-Hook-Fix behandelt, nicht künstlich durch zusätzliches Startgeld oder geänderte Wirtschaft.

[0.20.1 Hänger](../review/e91/progression/0201-first-attempt.png) · [0.20.0 Referenz](../review/e91/progression/0200-purchase.png) · [0.20.1 Wiederholung](../review/e91/progression/0201-purchase.png) · [Originale gefilterte Ereignisse](../review/e91/progression/review.txt).
