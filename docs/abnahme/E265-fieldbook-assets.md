# E265 – native Feldbuch-Assetabschluss

Die isolierte Wald-Stage-CLI erhält ausdrücklich --fieldbook. Für diese
Variante werden genau die 17 getrackten Original-PNGs aus
assets/studio/cozy/menus/ zusätzlich zum bestehenden Assetabschluss vorgesehen
(Fonts waren bereits Pflicht). Der Manifestmarker forest-fieldbook-v1
bindet diese Auswahl; Staging und unabhängiger Paketprüfer verweigern fehlende,
teilweise oder unangekündigte Feldbuchquellen. Alte Standardmanifeste bleiben
ohne Feldbuch unverändert, neuer Modus benötigt frisches Zielverzeichnis.
Feldbuch- und HD-Baum-Opt-in sind unabhängig. Fleet-CLI delegiert bestehende
Base.main() und übernimmt somit den Schalter.

Erst nach Freigabe CPU-/Paket-Sammelrunde: stage mit --fieldbook --rev <commit>
in ein neues isoliertes Ziel, verify-only mit demselben Modus. Den unabhängigen
Paketprüfer mit --fieldbook und passenden echten Native-Belegen aufrufen.
Keine Dateien kopiert, kein Paket gebaut, keine Tests ausgeführt.

Korrektur: zusaetzlich ein getrackter 18. Asset-Eintrag, fieldbook-profile.txt mit exakt forest-fieldbook-v1 + LF, um das native Assetprofil ohne neue serde_json-Abhaengigkeit zu belegen. Stage und unabhängiger Prüfer vergleichen dessen exakte Bytes. Originale 17 PNGs unveraendert.

E270 erweitert den ausdruecklichen Feldbuchabschluss um exakt sechs getrackte Original-Menue-WAVs. Marker und 17 PNGs bleiben unveraendert. Keine Wiedergabe oder Dateikopie.
