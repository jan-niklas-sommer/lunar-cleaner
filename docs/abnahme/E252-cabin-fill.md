# E252 – örtliche warme indirekte Hüttenbeleuchtung (Kandidat, Quellstand)

- Kleines natives Bevy-0.20.1-`IrradianceVolume`, kein zweiter Kamin, PointLight,
  Licht-/Wetterowner, Modell, Materialersatz, Gameplay- oder Physikzustand.
  Ein einziger tatsächlich begangener, erwärmter Holzinnenraum mit bestätigtem
  E248-Wärme-Status und existierendem originalen `VillageWarmLight`; nicht aus
  freigeschmolzenem Schnee oder einer erfundenen Lampe abgeleitet. Gäste nur
  mit ihrem tatsächlichen aktuellen authentifizierten Story- und Objektread.
- E264s vorhandener Dach-Dreiecksnachweis derselben aktuellen Base-Szene und
  tatsächlich begehbarer Innenraum des E246-Supports, aktives stabiles
  Decor-Root, BaseSlot, sichtbarer LOD und real propagierter Gebäudetransform
  zwingend. Für die HD-Normalroute außerdem bestehender gleicher
  `NativeBookVisibilityReady`/Foot-Stamp, keine zweite Kollisionsprüfung.
  Probe fällt bei fehlendem aktuellen Nachweis, Pause/Map/Shop/Laden,
  Verlassen, falschem/kaltem Besucherhaus oder fehlendem Gerätesupport weg.
- Höchstens ein 3D-Texturhandle/Probe (8³ × 6 RGB-Ambient-Cube-Flächen,
  RGBA8Unorm, 12 KiB Rohdaten). Analytischer warmer diffuser Fill aus realem
  Quelllicht mit dezentem Distanzabfall, räumlich innerhalb der konservativen
  echten authored Raumgrenzen; Randtexel schwarz, weil Bevy die Probegewichte
  normalisiert. Gleiche sechs Richtungs-Flächen (Bevy 0.20.1 Shader nutzt
  Welt-Normale; lokale globale Rebase-Rotation verfälscht daher nie die Farbe).
  Keine Mesh-/Materialmutation, kein Schattenbudget, kein Cubemap-Render,
  kein Bake, kein Raytracing. Herkunftswechsel erzeugt nur das eine kleine
  Asset, Verlust entfernt es. Kurzes weiches Einblenden; fehlender Nachweis
  schaltet sofort ab. Vor Visibility/Extraction aktualisiert, keine globale
  Objektsuche oder Probe-Schleife über Häuser. Die vorhandene Raumklassifikation wird nur beim bereits bedeckt gemeldeten Beobachter erneut mit der aktuellen Dach-/Scene-Autorität abgeglichen. Das bisherige PBR-Key/Ambient-Rig bleibt
  unverändert; die Probe ist bewusst eine lokale diffuse Approximation, kein
  vollständiges globales Beleuchtungssystem und keine Außen-IBL/SSR.
- Quell-API `forest_session_cabin_fill::install` für die vorhandene native
  Visualregistrierung; benötigt den schmalen `SupportedBuilding`-Getter der
  echten E246-Innenraumgrenzen. Expliziter High-Kandidat
  `FOREST_CABIN_FILL_CANDIDATE=1` mit vorhandenem `FOREST_WEATHER=1` für
  den realen Dachnachweis. Low/Balanced/Default/Altprobe unverändert.
  Der unveränderliche Getter ist an den bestehenden E246-Support gebunden; die Visualregistrierung wird getrennt am tatsächlichen Owner angebunden.
- E250: Compile/echte 3D-Textur- und Binding-Prüfung, gleiche warme Hütte und
  unveränderte kalte Hütte (Tag/Nacht), Möblierung/Holz, gleiche Außenansicht,
  Türschwelle, Kamera-/Floating-Origin-/LOD-Wechsel, Pause/Rejoin/Restore,
  Low/High-Effekt aus/an auf gleicher Route; Farb-/Leck-, Pop- und Framezeit-
  Kontrolle. Quelle enthält Rand-/Atlas-/isotrope Richtungsregression,
  nicht ausgeführt. Kein Native-, GPU-, Bild-, Performance- oder Test-PASS
  behauptet; gesamte E252-Abnahme offen.
