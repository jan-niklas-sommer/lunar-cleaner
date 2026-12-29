# E256 – Tatsächlicher nativer Feldbuch-Visualanschluss

**Reiner Quellstand.** Kein Build, kein Lauf, keine GPU-/CPU-Tests, keine
Bilder-, Leistungs- oder Hörabnahme. Der normale Produktstart bleibt
unverändert. Die bisher explizite historische/Legacy-Audio-/Proof-/Fleet-
Route bleibt erhalten; neuer Anschluss nur bei `FOREST_FIELDBOOK=1`.

## E251/E252/E254: vorhandene Cozy-Rig-Basis

Der echte Feldbuchpfad benutzt jetzt ohne weiteren Schalter das vorhandene
Balanced-Profil: gleiche bestehende Kamera, DirectionalLight, klare
Farb-/Ambient-/Fog-/Bloom- und Water-Basis. `FOREST_VISUAL_PROFILE=low|balanced|high`
bleibt ausdrücklich überschreibbar; alte Entwicklungs-/Proof-Routen erhalten
keinen neuen Default. SSAO/TAA bleiben wie bisher nicht automatisch
freigeschaltet. Die vorhandene Wetness-Receipt-Bindung und statische
kohärente Wasser-Sky-Fallback-Farbe bleiben; kein SSR-/GPU-Nachweis behauptet.

## E263/E253: echter lokaler Werkzeugdarsteller, sichere Lichtgrenze

- Vorhandener `ToolPresentation` einmal für die tatsächliche Feldbuch-Session:
  Original E226 Tool/Hand-Modelle, vorhandene gemeinsame E263 Paint/Animate/
  Mount-Szene. Bestehende Handkamera-Nahgrenze 0,04 m am selben GlobalCamera
  wird wie zuvor an PostStartup gesetzt. Der einzige bestehende native Dispatcher liefert echten
  `ControlsTick.solo_scene`, bestätigte Körperkamera und ausgewählten Katalog,
  real gefilterte Eingabe. E263-Sample benutzt die bereits ermittelte echte
  Ground-/Object-/Miss-/Blocked-Klassifikation; kein zweiter Picker oder
  zusätzlich aufgelöstes Ziel. Ground-Normal aus tatsächlichem kanonischen
  Terrain-Sample, Object-Normal/Punkt aus echtem sichtbarem Deform-Hit.
- Fresh Cue nur passende positive direkte Quittung bzw. aktueller bestätigter
  Objekt-Mark-Outcome; keine Zuordnung verzögerter configured-due-Ereignisse
  zu aktuellem Kontakt. Trigger aus tatsächlich konsumiertem direktem Impuls,
  kein neuer ToolUse-Takt im Adapter. Host hat echte ausgewählte Ausrüstung,
  aber noch keinen publizierten lokalen Ziel-Witness; fehlender Kontakt
  blockiert Effekte. Gast ohne tatsächliche Tool-Identität bekommt keinen
  erfundenen Equip-/Aiming-/Receipt-Zustand. Fehlender Sample, Pause, Karte,
  Rebind/Leave/Fault verstecken die alte Darstellung; bestehende reduzierte
  Motion wird an den Animate-Owner weitergereicht.
- `global_tool_presentation.rs` exportiert lediglich echten post-Mount
  `MountedToolRead` (tatsächlicher `Outlets`-Anker, aktueller Frame/ID,
  Animate-Opacity), kein neuer Mount. E253 vorhandener vierteiliger
  begrenzter PointLight-Pool empfängt je aktiven Frame denselben vorbereiteten
  echten Tool-Sample und passenden MountedToolRead, mit stabiler Session-/
  Mountgeneration. Kein kamerazentrierter erfundener Auslass.
- **Keine behaupteten sichtbaren Wärmelampen**: trotz tatsächlichem Kontakt/
  aktueller Mount-Geometrie fehlt ein konservativer autorisierter Nachweis
  eines wirklich offenen Volumens um die shadowless Lampen. Beide Open-Flags
  bleiben strikt false; der existierende Pool erzeugt dort kein Licht. Keine
  Aufnahme eines geheimen zweiten Hit-/Wärme-Queries und kein Licht durch
  Wände/Decken. Echte offene Quellen-/Kontaktvolumenprüfung und sichtbare
  Emission-/Lichtwirkung bleiben gesonderte Integrations-/Abnahmegates.

## E255: authored Rauch, echte Frost-/Story-Witnesses

Nach tatsächlichem GLB-Load und WorldInstance-Ready werden ausschließlich
exakt bestätigte Original-Hütten-Rauch-Primitives vor der normalen generischen
Tag-Verarbeitung geprüft. Die sichtbare Native-Gate verlangt diese exakten
Witnesses; fehlende oder fehlerhafte Hütte bleibt verborgen, kein pauschales
Ignore für Vegetation, Schnee oder Dach. Unveränderte Original-GLBs.
Der vorhandene `GlobalLivingNature::sync` verwendet nach echtem Frost-/Decor-
Tick die gleichen realen `NativeObjectVisuals.buildings` und Marks, gleiches
Layout/Frost/Story und bestätigte tatsächliche Fußposition, **nur** wenn
`confirmed_world_time()` und das echte E127 Windfeld vorliegen. Die vier
echten Kaminteile müssen vom existierenden Deform-Owner als vollständig
freigelegt belegt sein; Dorf-habitable allein genügt nicht. Nicht bewiesene
Baumkronen bleiben statisch (`canopy_exposed=false`). Keine erfundenen
Gras-/Fahrzeugkontakte. Native Guest ohne echte Story erhält keinen
Kaminenvironment-Status. Auf echte Reset-/Guest-Binding-Wechsel/fehlende
Readiness werden kosmetische Bindungen gelöscht. Ausschließlich kosmetische
Transform-/Visibility-Änderungen erscheinen bewusst mit der normalen
Propagation des Folgeframes, keine zweite globale Propagation und kein Hitreg-
Einfluss. Keine zusätzliche Villages-/Fensterlicht-Autorität.

## E264: ausschließlich bestätigte echte feste Zeit

`FOREST_WEATHER=1` verlangt das exakt verifizierte separate `--weather`
Asset-Staging (alle sieben vorhandenen Originalpfade), Default aus. Ein
bereits installierter älterer Session-Owner ohne aktuelle validierte
`confirmed_world_time()` liefert **kein** neues Wetter, keine Fake-Clock,
keine Wall-Time-Phase und keinen Gast-Zeit-Ersatz. Der pure WeatherField wird
nur einmal je tatsächlicher erweiterter Session-/Gast-Lebensdauer aus ihrem
Profil, Layout und derselben kanonischen FrostSurface aufgebaut. `phase_tick`
plus das echte feste WORLD_TICK_HZ sind die E127/E264 Phase. Keine
`host_tick`-/Renderframe-Zeitbasis erfunden. Das echte Windfeld kann dann die
sicheren E255-Kosmetik-Zeugen auch ohne deklaratives Wetter-Assetprofil nähren.
Sichtbare WeatherPresentation nur aktuell bestätigter Körperkamera und
konservativ eindeutig freier Außenbereich: echte current Scene/Support-Region
mit **keinem** registrierten Gebäude (kein Schätzen von Kabinen-/Dachabstand).
Bei Gebäuden/fehlender echter Schutzraum-/Cockpit-Witness keine lokale
Schutz-/Whiteout-/Visier-/Präzipitations-Behauptung. Das bestehende eine
CozyRig passt echte E264 optische Whiteout-/Key-/Ambient-/Wasser-Fallback-
Werte immer auf unveränderte Base an; kein kumulativer Multiplikator, kein
zweiter Key. Vorhandenes E176 GroundLow, echter E177 optionaler Visier-Rand
an genau der bestehenden Kamera-UI. Keine separate volumetrische GPU-Fog-
Option oder gemachte Solar-/Sky-Clock. Kein erfundener Sturmton; E270 tatsächliche
Weather-/Shelter-Ambience-/Skyowner-Bindung bleibt offen. Originale E235
Himmelvarianten/Materialbelege gelten nur für ihren nachgewiesenen früheren
Umfang, nicht als jetziger realer Sky-Owner.

## Gemeinsame spätere Abnahme

- Realen Native-Feldbuch-Build/Asset-Staging laden, Tool-Mount und echter
  Positiv-/Miss-/Blocked-/Release-/Wiederaufnahme-VFX, aktuelle Ground-/Object-
  Markierung, exakter echter offener Lichtvolumen-Witness, Near/Far/Lod,
  echte Kamin-/Schneeteile sowie klare Rückkehr/Guest-Grenzen prüfen.
- Tatsächlich erweiterte persistent bestätigte Weltzeit, cold resume/Guest-
  V5-Profil, reale Außen-/Innenraum-Schutz- und Kameraübergänge, echter
  Blizzard/Fog/Visier, Low/Balanced/High, ursprüngliche E235-Sky-/E180-Audio-
  Owner-Integration und gezielte Performanceprobe (keine Wiederholung bloßer
  Standalone-Belege). Keine fertig-Behauptung für E253/E255/E256/E264 bis die
  echten technischen, Sicht- und Hörgates vorliegen.
