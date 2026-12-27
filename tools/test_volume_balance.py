"""E111: CPU-only Vertragsproben für den Bericht, keine Spielzeitmessung."""
import contextlib
import io
import math
import tomllib
import unittest

import balancing as b


class Volumenbericht(unittest.TestCase):
    def setUp(self):
        with b.DATEI.open("rb") as f:
            self.data = tomllib.load(f)
        self.strata = self.data["eisschichten"]
        self.material = self.strata["materialien"]

    def test_sperre_schneidet_nur_tieferen_praefix_ab(self):
        # Auch eine erneut weiche Schicht *unter* der Sperre darf nicht zählen.
        layers = [{"material": key, "dicke_m": 1.0} for key in ("schnee", "schwarzeis", "schnee")]
        s = b.saeulenarbeit(layers, self.material, "atem")
        self.assertEqual(s.sperre, "schwarzeis")
        self.assertEqual((s.gesamt_m3, s.erreichbar_m3), (3.0, 1.0))
        self.assertEqual(s.erreichbar_geld, self.material["schnee"]["erloes_pro_m3"])
        self.assertIsNone(s.vollrate(1.0))
        hart = b.saeulenarbeit(layers[1:], self.material, "atem")
        self.assertEqual((hart.erreichbar_m3, hart.erreichbar_geld), (0, 0))

    def test_aktuelle_tiefsaeule_und_durchgaengige_familie(self):
        layers = self.strata["tiefgletscher"]
        for family, stop, m3, geld in (("atem", "schwarzeis", 8.17, 282.25),
                                        ("funke", "kristalleis", 9.37, 402.25)):
            with self.subTest(family=family):
                s = b.saeulenarbeit(layers, self.material, family)
                self.assertEqual(s.sperre, stop)
                self.assertAlmostEqual(s.erreichbar_m3, m3)
                self.assertAlmostEqual(s.erreichbar_geld, geld)
        s = b.saeulenarbeit(layers, self.material, "flamme")
        self.assertIsNone(s.sperre)
        self.assertEqual((s.gesamt_m3, s.gesamt_geld), (s.erreichbar_m3, s.erreichbar_geld))
        self.assertGreater(s.vollrate(1.0), 0)

    def test_e100_je_impuls_je_geschoss_und_je_sekunde(self):
        # Bei je 1,5 Mikro-SWE wird je Emission auf 2 gerundet (Rust f64::round).
        # Vier Schläge, zwei Geschosse oder eine kontinuierliche Sekunde.
        hand = {"m2_pro_s": 0.0002, "intervall_s": 0.25}
        projektil = {"projektil": "p", "intervall_s": 0.5}
        for tool, shots, tiefe, want in ((hand, {}, 0.03, 8),
                (projektil, {"p": {"flaeche_m2": 1.0}}, 0.0000015, 4),
                ({"m2_pro_s": 1.0}, {}, 0.0000015, 2)):
            with self.subTest(tool=tool):
                self.assertAlmostEqual(b.waermerate("probe", tool, shots, tiefe) * 1e6, want)
        self.assertEqual(b.rund_positiv(math.nextafter(0.5, 0)), 0)
        self.assertEqual(b.rund_positiv(0.5), 1)
        with self.assertRaisesRegex(ValueError, "Mikro-SWE"):
            b.waermerate("zu_klein", hand, {}, 0.00001)

    def test_e97_effizienzraster_unterscheidet_null_von_unabbildbar(self):
        def eta(value):
            return b.wirkungsgrad({"effizienz": {"atem": value}}, "atem")
        self.assertEqual(eta(0), 0)
        self.assertEqual(eta(0.0000015), 0.000002)
        with self.assertRaisesRegex(ValueError, "Wärmeraster"):
            eta(0.0000001)

    def test_bericht_zeigt_sperre_nicht_nullverdienst_und_keine_bonus_verdopplung(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            b.volumen_balance(self.data)
        self.assertIn("Vollabtrag gesperrt bei schwarzeis; davor 8.17 m³, 282.25 Geld", out.getvalue())
        # Preise bleiben unverändert. Nur der lokale Bericht bekommt einen Schalter.
        self.strata["rest_bezahlen"] = False
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            b.volumen_balance(self.data)
        rows = [r for r in out.getvalue().splitlines() if "Vollabtrag direkt" in r]
        self.assertEqual(len(rows), 4)
        self.assertTrue(all("Automatikrest höchstens 0.00; Bonus" in r for r in rows))

    def test_gerundeter_e97_feldabschluss(self):
        # Rust: 99,99996 % -> 1.000.000 ppm = 100 %, also kein automatischer Rest.
        self.data["welt"]["abschluss_prozent"] = 99.99996
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            b.volumen_balance(self.data)
        rows = [r for r in out.getvalue().splitlines() if "Vollabtrag direkt" in r]
        self.assertEqual(len(rows), 4)
        self.assertTrue(all("Automatikrest höchstens 0.00;" in r for r in rows))


if __name__ == "__main__":
    unittest.main()
