# Glütchens Feldbuch · native Lunex-Stilprobe

**Isolierter Entwurf auf `7016d11`, kein Bestandteil des ausgelieferten Menüs.** Der alte Stationsterminal-Look ist in den [nativen E33-Originalbildern](../../abnahme/E33.md) dokumentiert. Hier wird bewusst eine andere Oberfläche ausprobiert: ein gebundenes Feldbuch mit Stoffkante, gezeichneten Bewegungslaschen und einem Glütchen-Aufkleber. Alle Texte, Felder, Zustände und Beschriftungen sind echte laufende Widgets; kein Bild enthält ein Menü als Screenshot.

## Anschauen

[Bildtafel](Feldbuch-Ueberblick.jpg) · [Startseite, 1280 × 720](captures/01-feldbuch.png) · [ungültige Einladung](captures/02-einladung.png) · [Darstellung, Aprikosenabend](captures/03-einstellungen.png) · [Readback-Protokoll](captures/framebuffer.tsv) · [Quellgrafiken und Kontraste](art.md).

```powershell
$env:CARGO_TARGET_DIR = 'C:\dev\eisplanet-graphics-target'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
cargo run --locked --offline --example studio_cozy_ui
# Reproduktion: neuer absoluter Ausgabeordner, kein bestehender
cargo run --locked --offline --example studio_cozy_ui -- --proof C:\Temp\cozy-ui-new
```

- **Lunex:** vorhandener Git-Pin `15fdc857`, Bevy 0.20.1. Eingabefreier Lunex-Layoutbaum liefert die Blattgrenzen; der native UI-Baum richtet Seite und Bildmaßstab am verfügbaren Bildschirm aus. Ein UI-Ziel, dieselbe 3D-Kamera.
- **Bedienung:** Native Bevy-`Button`, `Activate`, `TextInput`, `EditableText`, `TabIndex`, modale `TabGroup`, `InputFocus`, `InteractionDisabled`. Maus, Tab, Enter und Escape sind angeschlossen. Fokus hat eine eigene grafische Kontur; bei Fehler zusätzlich Unterstreichung, Ausrufezeichen und lesbarer Hinweis. Eine inaktive Aktion hat keinen Tab-Eintrag. Der Rückweg stellt auf der Startseite den vorherigen Eintrag wieder her.
- **Echte Resultate in der Probe:** Einladung öffnen → `ABCD` über native Textbearbeitung eingeben → tatsächlichen Bearbeitungswert, Fokus auf dem Code und gesperrtes Beitreten prüfen → zurück → Einstellungen öffnen → Himmel umschalten. Der Abendwechsel betrifft den E169/E235-Himmel und die native Beleuchtung; die zweite Einstellung beruhigt den Aufkleber. Kein Übertragen auf echte Preferences und kein Netzwerkzugriff.
- **Bilder:** Je Seite ein echter 720p-GPU-Readback. 29 geladene GLB-Instanzen (bestehende Lichtung, geblühter Vordergrund, Scout); native E235-Shader und Original-Fotometrie, leichte Farbkorrektur nur für diese Kamera. Die Assets bleiben unverändert. `--proof` bedient die echten ECS-Widgets per `Activate` und `TextEdit`, nicht über Betriebssystem-Maus oder Fensterfokus. Bildbreite, Datenlänge, helle Papier- und Himmelsprobe werden vor der Ausgabe geprüft: ein schwarzer GPU-Warmup zählt **nicht** als Nachweis.
- **Grenze:** Gestaltungstest, keine neue produktive Route, keine zweite Spielewelt/Spieluhr. „Solo spielen“, „Runde hosten“ und formell ausgefüllte Einladungen enden hier in einer gekennzeichneten lokalen Zielansicht, nicht in einer echten Sitzung. Nicht geprüft: reale Verbindung, Ultrawide, OS-Inputroute, Audio, Spielperformance oder E191-/E226-Abnahme. Bei Übernahme die vorhandene Core-Session, Validierung und Einstellungen beibehalten; nur Skin und Layout anbinden.
