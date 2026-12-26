# Frostline 01 · Industrial Metal

Das gemeinsame E150-Trim ist für metermaßstäbliche, stilisierte Bauteile der Eiswelt gezeichnet: kühles Email, gebläute Flansche und eine sparsame orange Servicemarkierung. Kein heruntergeladenes Material, keine Schriftdatei, kein KI-Bitmap und keine Engine-Erweiterung erforderlich. [Sichtvergleich und Messung](../../../../docs/review/e150/README.md).

## Vier Materialregister

| Zeile ab Bildoberkante | Benutzung |
|---|---|
| 0 · Emailblech | Gefaltete Saumkante, eingeprägte Serviceplakette mit zwei warmen Strichen. Im hinteren U-Register unbedruckter Lack für die Rückläufe der Schale. |
| 1 · Flansch | Versenkte Sechslobenschrauben, Metallsitz, polierte Scheibe. U 0,5–1,0 ist der schraubenfreie Rücklauf; keine angeschnittenen Schrauben auf Stirnseiten. |
| 2 · Stanzdeckel | Zusammengehörige Luftschlitze mit geneigter Lippe, Vertiefung und sauberem Rand. Kleine Details bleiben im Normal-/Rauheitskanal statt in Geometrie-Dekoration. |
| 3 · Nickelnaht | Schuppenförmig überlappende Schweißraupe mit leichter Anlassfarbe und ohne eingebranntes Glanzlicht. Halbperiodisch für den geschlossenen Brennerbund. |

**UV-Vertrag für alle E15x-Familien:** PNG je 512 × 512. U wiederholt horizontal, V klemmt. Vier 128-px-Streifen, davon je 96 Zeichenfläche + **16 px lokal extrudierter Rand** oben und unten. Sichere V-Texelzentren einer Zeile i: `(i*128+16.5)/512 … (i*128+111.5)/512`. Einen Chart nie über zwei Register entfalten. Nominal 1024 px/m für hero-nahe Teile, also 0,5 m pro voller U-Periode. Für große Objekte Material baukantentreu aufteilen oder U wiederholen, nicht willkürlich V quetschen. Abweichungen für kleine konische Teile und flache Fasen angeben. UV-Koordinaten und Tangenten gehören ans Mesh, nicht an eine überlagerte, coplanare Fläche.

**Export:** `base_color.png` sRGB; `normal.png` linear, tangent-space +Y/OpenGL, flach ≈ (128,128,255), kein invertierter Grünkanal; `orm.png` linear R=Occlusion, G=perceptual Roughness, B=Metallic. Optionale `emissive.png` ist sRGB. Alpha bei farbigen Decals ausschließlich Deckung. Verschleißsemantik gehört an einzelne Modellprimitiven bzw. eine eigene lokale Maske/UV1, nicht an globale Materialnamen. Am Brenner heißen die äußeren Gehäuseteile Body/InsetBand/VentCassette/RetainingFerrule; HeatGlyphTrim ist der Zierring, nicht ein Synonym für die ganze Stahlfläche.

glTF: externe relative Bild-URIs, UV0, explizite TANGENT.xyzw, normales PBR/Metallic-Roughness, Occlusion und Metallic-Roughness teilen ein ORM-Bild. Sampler REPEAT / CLAMP_TO_EDGE, LINEAR / LINEAR_MIPMAP_LINEAR. Kein materialabhängiges Bild aus einem zweiten Ordner mit gleichem Dateinamen nachladen. Bevy behandelt nur die kanonischen Dateinamen unter `materials/trims/**` und der richtigen Farbformat-/Bildgröße. Bei 512, 256, 128, 64, 32 bleibt mindestens 1 kompletter Guard-Texel; keine sich vermischenden 16/8/4/2/1-Stufen. Farbfilter in linearem Licht (bei RGBA mit vormultiplizierter Filterung); Normalen mitteln + renormalisieren; ORM kanalweise linear. Es gibt keine laufenden Filter-/Kopierkosten pro Frame; neue oder neu geladene Bilder werden einmal vorbereitet.

## Bearbeiten und reproduzieren (Repo-Wurzel)

```text
python assets/materials/trims/common/atlas.py
python assets/materials/trims/common/burner.py
python assets/materials/trims/common/check.py
cargo test --locked trim_mips
```

`atlas.py` (NumPy, Pillow) enthält die vier editierbaren, periodischen Register mit eigenen Pigment-, Schicht-, Höhen- und Rauheitsparametern. `burner.py` (Standardbibliothek) regeneriert ausschließlich den Bunsenbrenner aus dem bestehenden Handmodell-Generator. Der komplette Projektgenerator verwendet dieselbe Finish-Funktion. Die Schale trägt einen eingesetzten dunklen Lüftungsdeckel und außenliegende Flansche; die Bolzen sind Bestandteil des Flanschmaterials, nicht darübergeklebt. Der konische Bund verbindet den ursprünglichen offenen Zwischenraum zwischen Schale und stilisierter Spitze. Sein UV-Schnitt liegt explizit auf der Umfangsnaht, V folgt der Bogenlänge des tatsächlichen Stufenprofils. Kein technischer Funktionsnachbau.

**Herkunft:** Originale Projektarbeit auf bestehender Eisplanet-Geometrie. [ambientCG](https://docs.ambientcg.com/license/) und [Poly Haven](https://polyhaven.com/license) als freie CC0-Texturquellen geprüft, nicht übernommen: generischer Fotostahl liefert hier weder zusammenhängende Serviceplatten noch maßstäbliche Nähte. Keine Fremd-Attribution für die generierten PNGs. Dateivertrag gemäß [Khronos glTF 2.0](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html), Referenzimport Bevy 0.20.1 und Blender 5.2. Die glTF-Spezifikation und Projekte sind Referenzen, nicht eingebettete Assets.
