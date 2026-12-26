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

**Noch ausstehend in diesem Nachweis:** echtes gestartetes Spiel mit Menü-Maus/Tastatur, WESL-Planetshader, tatsächlicher Host/Gast/Rejoin in zwei lokalen Spielprozessen und Sichtbelege. Der Hauptagent koordiniert diese Prüfungen auf exakt diesem Build und ergänzt deren Ergebnisse. Das Gesamtticket E91 bleibt wegen Schritt 2 ausdrücklich offen; kein ungetesteter Generator wurde übernommen.
