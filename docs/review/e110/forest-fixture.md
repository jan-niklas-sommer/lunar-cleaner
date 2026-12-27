# E110 – Native Wald-Audio-Prüfszene

Der zusätzliche Review-Fall `ice-sound:forest` ist ausschließlich für einen
frischen isolierten `--solo --volume`-Lauf mit `EISPLANET_REVIEW_FRAMES=6000`
und explizitem neuem PNG-Pfad bestimmt. Er ändert weder normale Spielregeln,
Assets, Produktionsmischer noch Speicherstand. Seed 42, echtes eingefrorenes
Habitat/Manifest, bevorzugt die bereits unabhängig gerenderte reale
Nadelwald-Region um HexId 852, aber **alle** Kandidaten werden unabhängig
über das reguläre Seedgitter, BiomeSampler, Habitat und `review_site`
ausgewählt. Drei trockene, tatsächlich vorhandene Tree-Kandidaten, getrennte
Kronen und sichere bodengebundene Hörposition. E97 bucht die echten drei
Freilegungsmasken in einem normalen geprüften thermischen Abtrag (Cause::Dev
als explizite beschleunigte Prüfszenen-Vorbereitung; kein Audio-Bon im
TickVolume). `RegrowthEvaluator.evaluate` muss dieselben IDs, Ground-Anker,
Skalierung und `Released` liefern. Keine künstliche NatureTint, Bauminstanz,
Spielmasse, Ledger-Zuweisung oder Audio-Request.

Native tatsächliche Aufnahme:

```powershell
& tools/audio/review_e110.ps1 -Mode Forest -Exe <frozen-eisplanet.exe> `
    -ExpectedSha <sha256> -Commit <commit> -RunDir <new-directory>
```

Der vorhandene exklusive PID-/Startzeit-Guard, isoliertes APPDATA und
LOCALAPPDATA, tatsächlicher eigenprozessbezogener WASAPI-Loopback,
aufgezeichnete native Sink-Positionen und Sicherheits-Timeouts gelten auch
hier. Kein Systemlautstärke-/Mute-Wechsel, kein Mikrofon, kein anderes Spiel
beenden. `-WithoutCapture` nur Diagnose; keine PCM-Abnahme.

- Vor der Freilegung: unveränderte Eisauflage, realer stehender Spieler,
  sichtbarer aktueller Nahboden, mindestens 1 s ohne Waldstimme, `view-before.png`.
- E97: echter positiver Mengen-/Geldbeleg der beschleunigten Vorbereitung;
  nicht als normale Spielleistung oder Geräusch gewertet. Passive Hörphase
  danach muss Abtragsmenge/Geldertrag unverändert lassen.
- Produktion: ≥3 echte veröffentlichte Conifer/Fungal `GrowthStage::Released`
  Tree-Tints innerhalb 90 m, räumlicher positiver Wind-Sink mit fortschreitender
  Position am tatsächlichen Mittelpunkt; erste einzelne reale räumliche
  Naturstimme nach 4–6 s Produktionstimer (mit enger nativer Latenztoleranz)
  aus einem exakten echten Baumanker. Der Spieler bleibt nachweisbar am
  tatsächlichen Boden, nicht im Wagen oder in Freiflugkamera. Drei wirkliche
  gerenderte identische Modelle mit sichtbarem Mesh und Nahboden sind
  Bedingung für `view-active.png`.
- Nach ≥8 s: explizite Test-Ortsverlegung zum realen Eis-Bodenpunkt etwa
  145 m von der Dreiergruppe entfernt (keine Behauptung über Gehzeit oder
  Wegfindung). <3 hörbare lokale freigegebene Bäume, keine hängende Waldstimme
  nach 2 s, echte Endaufnahme `view.png`. Nachweis unveränderter Eis-/Geldbilanz.
- `audit_forest_capture.py` prüft tatsächliche Event-Reihenfolge, WAV-Format,
  aktive Wind-/Ruf-Fenster, Vorher/Nachher-Pegel, keine Übersteuerung oder
  WASAPI-Discontinuities. Stille ist weder vor noch nach Wald zwingend, denn
  normale Umgebungsgeräusche bleiben bestehen. Keine aus WAV-Assets simulierte
  Hörprobe und kein subjektives Hörurteil.

**Status:** Implementierte Prüf-Szene und Regressionstest, noch nicht im
laufenden Spiel geprüft. Hauptagent integriert und testet den exakten Build
mit exklusivem GPU-/Audio-Slot; danach tatsächliche Bilder, PCM und Ergebnis
hier ergänzen. Ein Quellcode-/Parser-Check ist kein abgeschlossener E110-Beleg.
