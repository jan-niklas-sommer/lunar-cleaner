# E191 – produktive Feldbuch-Menüs (Core, erster Integrationsschritt)

**Stand:** Feature von Main 427f071, formale Cozy-Übergabe 33e173c / Designstand 267a1c5. Doti liefert und wartet die Grafikmaster. Claude behält Fahrzeuge, Werkzeuge, Gebäude und seine vorhandenen Materialien. Nur Core-Menüpräsentation und diese Abnahmeakte geändert. Keine Studio-, Modell-, Shader-, Manifest-, Netz- oder Spielregeländerung.

## Tatsächlicher Adapter

Home, Host (mit optionalem Port & Spielstand), Gast/Einladung (inkl. Connecting, Lost, Cancel), Pause/Funkstation (Solo, Host, Guest) zeigen das linke Leinen-Feldbuch über der jeweils bereits bestehenden realen Welt. Keine zweite Kamera, kein eigener Menüzustand und keine Registrierung des Studio-Beispiel-Plugins. Eine einzige bestehende session::MenuRoot + TabGroup, dieselben MenuAction/WidgetKey und dieselben nativen Button/TextInput-Entitäten. Der Rahmen sitzt im vorhandenen Lunex-ShellPanel (max. 560 × 680 logische px), der eigene ScrollArea-Inhalt bleibt vollständig zugänglich und behält bei Status-/Textänderungen seine Scrollposition; echte Seitenwechsel setzen sie wie bisher zurück. Die Welt rechts bleibt sichtbar, im Spiel mit leicht gedimmtem Hintergrund. Das vorhandene animierte Glütchen (E149) bleibt im Header. Keine eingebrannten Menütexte, Preise oder Verbindungsdaten.

Der private Adapter cozy in src/ui/session.rs dekoriert **nur** neu gebaute Buch-Nachfahren einmalig; ersetzt deren StyledButton/StyledField-Paint-Marker, niemals die nativen Widgets, Aktionen, Fokusschlüssel, Eingaben oder deren Validatoren. Die bestehenden Core-Systeme bleiben allein verantwortlich für:

- Save/Load, tatsächliche Solo-/Host-/Join-Anfragen, Startargumente;
- Join-/Port-Validierung, Frische/Normalisierung, Abbruch, Retry, Tunnel/Clipboard, keine Verbindung durch bloßes Vorhandensein einer Lasche;
- Focus/Tab/Enter, Return-Targets, UiSignals, Eingabepersistenz bei Neuaufbau;
- Settings-Transaktion samt Abbruch/Preview sowie E233s bewusste Modal-/Reconnect-Ownership;
- Build-ID, E187/E191 lokaler Bericht mit exklusivem Modal, E234 Testprofil-/Netz-/Save-Schutz, Shop und dessen Host-Quittungen.

Der lokale Hot/Pressed/Disabled-Painter nutzt die tatsächlichen Bevy-Widgetzustände (Disabled hat Vorrang). Tinte/Papier/Mint/Apricot folgen der abgenommenen Doti-Palette. Die fünf Laschenzustände und doppelte Fokuslinie stammen direkt aus der Doti-Lieferung; 9-Slice der 440 × 72-Master schützt die gezeichneten Enden in kurzen Feldern/Laschen. Das Fehlsignal und der aktuelle Fokus sind zwei unabhängige, nicht klickbare Overlays. Lesbarer Fallback mit Tintenrand/Fehlerborder bei noch nicht geladenen Bildern; AssetServer meldet fehlende Assets. Native Edit-/Cursor-/Selection-Komponenten, Textstyle und die vorhandene Reduced-Motion-Steuerung bleiben erhalten. Nur lokale Typo (Display 42 px, übrige dynamische Fira-Rollen) und Farbanpassung fremder vorhandener Karten. Der globale ThemePlugin bleibt für Settings, Bestätigungen, Shop und alles Übrige unverändert.

Settings, Save-/Leave-Bestätigungen und Report bleiben absichtlich im bestehenden funktionierenden Stil, bis ihre eigene visuelle Integration samt vollständigem Datenumfang geprüft worden ist. HUD/Shop/Map/Foto gehören nicht zu diesem Slot. Keine Rückstufung auf eine Studio-Demoseite.

## Exakter zusätzlicher Runtimevertrag

AssetServer lädt ausschließlich diese 14 vorhandenen Dateien (alle unter **assets/studio/cozy/menus/**; keine Wildcards, keine Autorenquellen):

| Datei | Zweck | Originalformat px |
| --- | --- | --- |
| fieldbook.png | Leinenband/Papier/Lappen | 600 × 704 |
| button-primary.png | Primärlasche | 440 × 72 |
| button-rest.png | Normallasche | 440 × 72 |
| button-hot.png | Hover | 440 × 72 |
| button-down.png | Pressed | 440 × 72 |
| button-disabled.png | gesperrte Lasche | 440 × 72 |
| focus-ring.png | Tastaturfokus/Tab | 440 × 72 |
| error-ring.png | fehlerhafte Eingabe | 440 × 72 |
| icon-solo.png | Solo/Laden | 64 × 64 |
| icon-duo.png | Host/Join | 64 × 64 |
| icon-settings.png | Einstellungen | 64 × 64 |
| icon-back.png | Zurück | 64 × 64 |
| postcard-radio.png | Host/Funkstation | 438 × 123 |
| postcard-camp.png | Solo-Pause | 438 × 123 |

Die PNG-Header und Git-Pfade aller 14 sind auf 427f071 direkt geprüft (Originale somit vorhanden), Farben der SVG-Master eingesehen. Die Dekorationen sind nicht pickbar und enthalten keine Texte, Keys, Kontostände oder Netzwerkdaten. Kein glutchen-sticker.png, postcard-field.png, postcard-thaw.png, keine Trim-Referenz, keine neue Iconfamilie für HUD/Shop in diesem Adapter. Keine doppelte Fonts/Heateratlas-Aufnahme. Exakt diese zusätzlichen Pfade müssen **erst bei tatsächlicher Core-Integration** durch Root/Doti im Runtime-Manifest und Paketprüfer ergänzt werden; diese Reservierung ändert beides bewusst nicht. Das Studio-Verzeichnis bleibt optional außerhalb des tatsächlich benutzten Runtimebestands.

## Verifikation und offene Gates

**Vorher-Referenz:** bestehender produktiver E33-Menübeleg docs/abnahme/E33-native/E33-Menue-Ueberblick.jpg (dunkle technisch-konsoleartige Menüs), dokumentierter E191-Lauf 769cc64 in docs/abnahme/E191-native-769cc64, davon vier sichtbare und zwei verworfene schwarze PNGs. Zielreferenz: Doti docs/studio/cozy/menus/Feldbuch-Menuefamilie.jpg (acht native 720p Studio-Lunex-Szenen; rein lesende Vorschau, **keine** echte Core-Sitzung).

**Dieser Feature-Stand:** tatsächliches Entwickler-Diff, Rustfmt-Syntaxparse (Edition 2024) und git diff --check ohne Befund. Keine Cargo-/GPU-Ausführung durch diesen Slot, in Absprache mit Root. Neue CPU-Tests im tatsächlichen session.rs (Treiber ist der vorhandene Core-Observer/Rebuild/Validation/Request-Queue, nicht Studio):

1. e191_cozy_art_paths_and_button_precedence: abgeschlossene Assetliste, Disabled > Pressed > Hover > Idle.
2. e191_cozy_real_home_host_join_native_keys_and_validation: echte neu gebaute Home-/Host-/Join-Widgets mit stabilen Keys, Tab/Focus, tatsächlicher Host-Request port=0, bei ungültigem Port echte InteractionDisabled + ohne TabIndex + unabhängiger Tintenfokus und Fehlerborder; tatsächlicher normalisierter Join-Request, Connecting/Fall/Back behalten Eingaben, Home-Lasche erhält Rückfokus. Test setzt den Editiertext in CPU, kein behaupteter physischer Tastatur-/Clipboard-Nachweis.
3. e191_cozy_real_pause_scroll_rebuild_and_modal_ownership: echte Host-Pause-Kontrollen, Rebuild behält Scroll, echte Options/Change/Back-Transaktion, Leave-Confirm gibt alleinige Ownership, Guest-Lost/EN, keine Host-Aktionen beim Gast; Reportmodal entfernt die Core-Buch- und Widgetentitäten vollständig. Der Test eröffnet keine echten Netzwerkverbindungen und liest/schreibt keinen persönlichen Speicherplatz.

**Diese Tests sind vorbereitet, nicht als bestanden behauptet.** Root führt den kombinierten Build und die CPU-Suite aus, korrigiert tatsächliche Regressionen, prüft die minimal erforderlichen nativen Belege.

**Pflicht-Nativabnahme offen:** Auf dem exakt eingefrorenen kombinierten Build mit passenden Assetmanifesten und isoliertem E234-Marker (kein produktiver Speicherstand, keine privaten Einladungen im Beleg):
- tatsächliches Home mit/ohne Spielstand, Build-ID und lokale Aktionen; Host + Advanced Port, Join gültig/ungültig + Connecting/Lost/Back, Fokusbild/Disabled/Enter/Escape;
- tatsächliche Host-/Guest-Pause mit Einladung, Fortsetzen und Rückkehr; E233 Settings beim Wiederverbinden; Save-/Leave-/Report-Abschirmung und E191 lokaler EN/DE-Apply/Abbruch;
- 720p + Ultrawide, lange deutsche Texte, EN, UI-Skalierung und reduzierte Bewegung: Lesbarkeit, kein abgeschnittener Inhalt, echtes Fokusscrollen, sichtbare Papierränder, keine überdeckten Felder und host-confirmed Zustände. Gegen Zielbild und vorhandene Baseline vergleichen; keine Akzeptanz aus reinem Studio-Render.
- Neue Paper+Ink-Sichtprobe statt altem ausschließlich Cyan-/Schwarztest für echte Buchseiten (Settings/Report alte Gate-Art). Helle Schnee-/Weltszene darf nicht als Menü gelten. Tatsächliche semantische Zustände + PNG-Abmessungen + Farbe + kritische Sichtprüfung. Das separate E191-COZY-REVIEW-GATE liegt in einem anderen reservierten Slot.
- Nachweis der genau 14 neu konsumierten Paketdateien und abschließender technischer Paketprüfung über zuständige Doti-Schnittstelle.

Persönliches Playtest-Feedback ist kein Gate. Fehlende echte technische/Sichtnachweise sind es. **E191 bleibt offen.** Keine Akustik-/Modellabnahme behauptet, keine GPU- oder Performancezahl erfunden.


### Reale native Erstprobe / korrigierter Scheduler

Build a0189f1, SHA256 35DC3B1B419C53849DB5F8D0F7AE2D9A070BEF6ABD6BD42803CB6E420CADC32A, erste E191 Prepare-Probe mit cozy gate: Exit2 vor sichtbarer UI, kein Capture/kein Receipt. Frische diagnostische Wiederholung mit isoliertem Profil und Prozess-Log erreichte echten Vulkan-Renderer/Windows-Fenster, dann **Exit101** vor brauchbarem Bild: Bevy-ECS-Schedule PostUpdate hat FocusChangeEvents/UiSystems::PostLayout und vorm UiSystems::Prepare gleichzeitig angeordnete Paint-Systeme, transitive Zyklusbedingung. Kein positiver nativer UI-Nachweis. d41507f registriert den reinen Paint erst nach nativer Focus-Aktualisierung, ohne unsinniges vor-Prepare; bewahrt reale Actions/Layouts/Fokus. Headless UI-Regression verwendet nun dieselbe Registrierung und echte UI/Fokus-Setordnung. Nachfolgende CPU-/Native-Pruefung erforderlich; kein erfundener Pass.


**Zentraler realer CPU-Nachtest 7268533/d41507f:** 533 bestanden, 0 fehlgeschlagen, 11 ignoriert, 10,67 s Gesamttest, einschliesslich derselben drei Core-Feldbuch-ECS-Tests mit jetzt gemeinsamer echter Painter-Reihenfolge/Focus-Set-Graph. Tatsachlicher nativer Nachtest noch ausstehend.


### Native Sichtkorrektur nach tatsächlicher 720p-Erstprobe aafa60f

Das reale unveränderte Readback e191-native-cozy-aafa60f/proof/rejected-main-de-05.png (1280 × 720, isoliertes E234-Profil) wurde eingesehen. Das Leinenbuch und die Landschaft/Laschen sind tatsächlich sichtbar. Zwei konkrete Qualitätsmängel bleiben im **verworfenen** Bild: Glütchen überdeckt die letzten Buchstaben des Titels, und die funktionierenden Texte auf den Laschen/Abschnitten wirken zu klein und leicht. Root meldet gemessenen Body-Ink-Anteil 0,006608 gegenüber 0,015 der Studio-Referenz. Keine erfolgreiche Nativabnahme aus dieser Aufnahme ableiten.

Ursache der Titelüberdeckung: die prozentualen horizontalen Book-Paddings werden (Taffy/CSS) gegen den breiten *umgebenden* Viewport aufgelöst. Im Bild bleibt dadurch nur ungefähr x168–440 für den Inhalt des fast 560 px breiten Buches. Auf Ultrawide würde dieser Fehler stärker. Statt prozentualer Bildschirmabstände jetzt 70/58 logische px bezogen auf die tatsächlich maximale Buchbreite; die bestehende UiScale/Lunex-Breitenbegrenzung gilt weiterhin. Erwarteter Innenbereich am gleichen 720p-Fenster ungefähr x88–512. Title 42 px unverändert, Glütchen weiterhin animiert 96 px und auf eigener Flexbreite. Reale Textspalte hat 260 px Flex-Basis und darf schrumpfen/wrappen; bei engem Fenster bricht der Header-Mascot kontrolliert auf die nächste Zeile um. Der Pausenheader erhält denselben Überdeckungs-Schutz. Kein Weglassen und kein Verkleinern der Beschriftung/Mascot-Signale.

Schriftkorrektur auf den tatsächlich vorhandenen nativen Texten: Aktionsbeschriftung 18 px mit dem bereits im Core eingebetteten Fira Sans Bold (echte vorhandene ThemePlugin-Fontzuordnung); Fließtext 18, Caption 16, Seitenlabels Mono Medium 15 logische px, Titel wie zuvor 42. Normale Textglyphen in der originalen dunklen Stationstinte #173D42; Rust für Fehler und dunkles Teal für echten Verbindungsstatus bleiben semantisch unterscheidbar. Keine eingefrorenen Texte, zusätzlichen Fontdateien, ungerechtfertigten Raster-/Farbflächen oder Gate-Tricks. Alle Aktions-IDs, Fokus, Controls und Modaltransaktionen bleiben unverändert. Root-Schedulerkorrektur d41507f unberührt.

Gezielte zusätzliche ECS-Regression e191_cozy_real_book_local_padding_and_readable_type_roles prüft die tatsächliche Home-Hierarchie, begrenzte Buch-Innenmaße statt Viewport-Prozente, unveränderte Titelgröße, wrapfähigen Header, eigenständigen 96px-Mascot-Container und tatsächliche 18px-Bold-Fontrolle der nativen Aktionsbeschriftungen. Rustfmt-Syntaxparse / diff-check erneut durchgeführt; kein Cargo-/GPU-Lauf durch diesen Slot, daher diese Regression und die visuelle Wirkung noch nicht als bestanden behauptet. Der separate Gate-Slot ist über geänderten Inhaltsbereich und Satzspiegel informiert. Die nächste integrierte 720p-/Ultrawide-Prüfung mit tatsächlichem Fokus und DE/EN (insbesondere lange Texte und 1,3 UiScale) muss echte Freistellung und Lesbarkeit bestätigen. E191 bleibt offen.

### Reale korrigierte native Abnahme a494da9

560 CPU-Tests bestanden, 0 fehlgeschlagen, 12 ignoriert. Prepare und Restart auf
exakt eingefrorenem Build a494da9e99acd4522feb6b28fa683bd23e816427, 1280x720:
beide Exit 0, 4+2 akzeptierte und visuell einzeln geprüfte Originalbilder.
Titel vollständig sichtbar, Glütchen separat, DE/EN-Aktionsglyphen klar.
Frühe ungepaintete Frames zweimal korrekt verworfen. EN/Balanced/Arrows
über Neustart erhalten; nur expliziter lokaler Bericht (zwei Dateien), kein
Screenshot, schmutziger Entwurf verworfen. Belege: [Originalbilder und
Receipts](../review/e191/a494da9/README.md). Settings/Report weiterhin technische
Oberfläche; Report bleibt DE unter EN, daher weitere Styling-/Sprachprüfung.
Host/Gast/Pause/HUD, Ultrawide und tatsächliches Release-Paket weiter offen.
