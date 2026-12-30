"""The offline clip must preserve the native camera's frame clock."""
from pathlib import Path
import tempfile
import unittest

import clip


class NativeFrames(unittest.TestCase):
    def test_exact_native_capture_clock(self):
        with tempfile.TemporaryDirectory() as folder:
            frames = Path(folder)
            (frames / "time-ms.txt").write_text("0\n199\n542\n", encoding="ascii")
            for n in range(3):
                (frames / f"{n:04}.png").touch()
            text, count, ms = clip.timeline(frames)
            self.assertEqual((count, ms), (3, 542))
            self.assertEqual(text.splitlines(), [
                "ffconcat version 1.0", "file '0000.png'", "duration 0.199",
                "file '0001.png'", "duration 0.343", "file '0002.png'",
            ])

    def test_missing_frame_or_broken_timebase_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            frames = Path(folder)
            (frames / "0000.png").touch()
            (frames / "0001.png").touch()
            for data in ("", "0\n", "1\n100\n", "0\n100\n140\n", "0\n0\n", "0\n-2\n"):
                with self.subTest(data=data), self.assertRaises(ValueError):
                    (frames / "time-ms.txt").write_text(data, encoding="ascii")
                    clip.timeline(frames)


if __name__ == "__main__":
    unittest.main()
