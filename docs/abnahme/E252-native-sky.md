# E252/E235 – echter dynamischer gemalter Himmel (Quellstand)

Native explizite Feldbuch-Route: vorhandene E169/E235 `StudioSkyPlugin`,
`SkyPresentation`, `PaintedSky` und Originalshader/-Relief. Genau ein
Hintergrundmesh auf der vorhandenen Kameraebene; keine neue Kamera,
Umweltlichtquelle, Tagesuhr oder Wetterberechnung. Historische explizite
FOREST_VISUAL_MOOD-Vorschau bleibt statisch. Fehlende originale Shader führen
zum bestehenden Fallback, nicht zu einem generischen Ersatz.

Die unveränderte reine E126-Sonnenberechnung liegt nun im gemeinsam verwendeten
`daylight_core.rs`; alte E126-Wrapper und feste Legacy-Ticks bleiben geschützt.
Die aktuelle bestätigte E249-Phase (auch authentifizierter Gast), tatsächliche
Station/Observer und derselbe E264-Wetterframe ergeben die tatsächliche relative
Sonne, Himmelsbasis, lokale Phase und aufgehellten Cozy-Key. Die bestehenden
freigegebenen Tag/Abend/Nacht-Farben werden über echte Sonnenhöhe kontinuierlich
gemischt. Der Wetteradapter wird einmal auf die Basis angewandt, kein zweiter
Sonnen-/Key-/Clock-Owner. Bei fehlender gültiger Bestätigung, Weltwechsel,
Menü oder nicht belegtem Observer wird der native Hintergrund deaktiviert.
Sitzendes Solo nutzt die aktuelle tatsächliche Fleet-Kamera statt einer alten
Fußpose; weder Fahrzeug-Innenraumabschattung noch Gast-Fahrzeugsteuerung
werden erfunden. Gebundene exakte Solar-Versorgungstermine werden in E268/E269
mit dem gleichen reinen E126-Kern integriert; kein Wetter-/Grafikparameter darf
Geld oder Energie beeinflussen. Abweichende gefrorene Termprofile müssen
authentifiziert abgestimmt sein; keine Gäste-TOML-Schätzung.

Offen im gemeinsamen E250/E256-Nachweis: echtes Bild, Tag→Abend→Nacht,
blizzard und Uhrgleichheit, Autofahrt/UFO/Cockpit, tatsächliche klare Übergänge
bei Kamera-/LOD-/Menüwechsel, Leistungsprofil; SSAO-Hardware/TAA-Floating-Origin,
indirekte Beleuchtung/IBL und Reflexionsproben bleiben eigene E252-Teilgates.
Kein Compile, keine CPU-/GPU-/Native-/Hörprüfung in diesem Quellschritt.
