"""Compare the E225 worktree with the pre-synthesis WAVs (Python 3.10+, NumPy).

From the repository root, with the original commit available locally:
    python tools/audio/compare.py
    python tools/audio/compare.py --all --output target/audio-comparison

The default report includes metrics for every changed WAV pair and a selection
of spectrograms. Use --all to render every pair. No playback or mixer involved.
"""
import argparse
import io
from pathlib import Path
import struct
import subprocess
import wave
import zlib

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
BASE = "3ef9957392d59fe22615df51df08a8618020da0b"
RATE, WINDOW, HOP = 48000, 4096, 1024
EXAMPLES = {
    "impact_lava", "impact_plasma", "impact_plasmaball", "ice_hiss",
    "step_ice", "step_ground", "purchase", "victory",
    "jetpack_thrust", "motion_tire_ice", "cessna_prop",
    "flammenwerfer", "robot_large", "plasmabeam",
}


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def measure(data):
    with wave.open(io.BytesIO(data)) as wav:
        if wav.getframerate() != RATE or wav.getsampwidth() != 2:
            raise ValueError("48 kHz PCM16 benötigt")
        samples = np.frombuffer(wav.readframes(wav.getnframes()), "<i2")
        channels = samples.reshape(-1, wav.getnchannels()) / 32768
    mono = channels.mean(axis=1)
    padded = np.pad(mono, (0, max(0, WINDOW - len(mono))))
    frames = np.lib.stride_tricks.sliding_window_view(padded, WINDOW)[::HOP]
    power = abs(np.fft.rfft(frames * np.hanning(WINDOW))) ** 2
    spectrum = power.mean(axis=0)
    if spectrum.sum() == 0:
        raise ValueError("Stille im Analysebereich")
    freq = np.fft.rfftfreq(WINDOW, 1 / RATE)
    weights = spectrum / spectrum.sum()
    metrics = (
        f"{freq @ weights:.0f}",
        f"{100 * weights[freq < 250].sum():.1f}",
        f"{10 * np.log10(np.mean(channels ** 2)):.1f}",
        f"{20 * np.log10(abs(channels).max()):.1f}",
    )
    return len(mono), channels.shape[1], power, metrics


def chunk(tag, data):
    return (struct.pack(">I", len(data)) + tag + data
            + struct.pack(">I", zlib.crc32(tag + data)))


def spectrogram(power, reference):
    """Render a fixed-size PNG with log-frequency rows, without a plotting library."""
    width, height = 336, 160
    # Max pooling retains narrow harmonics at the top of the log scale.
    edges = np.rint(np.geomspace(RATE / 2, 20, height + 1) * WINDOW / RATE).astype(int)
    rows = np.array([power[:, low:max(low + 1, high)].max(axis=1)
                     for high, low in zip(edges, edges[1:])])
    times = np.rint(np.linspace(0, len(power) - 1, width)).astype(int)
    db = 10 * np.log10(np.maximum(rows[:, times] / reference, 1e-7))
    colors = [(9, 14, 33), (28, 54, 105), (32, 164, 176), (255, 222, 107), (255, 255, 252)]
    pixels = np.stack([np.interp(db, [-70, -50, -30, -10, 0], channel)
                       for channel in zip(*colors)], axis=2).astype("uint8")
    raw = b"".join(b"\0" + line.tobytes() for line in pixels)
    header = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--all", action="store_true", help="Render every pair")
    parser.add_argument("--output", type=Path, default=ROOT / "docs/audio")
    args = parser.parse_args()
    paths = git("diff", "--name-only", "--diff-filter=M", BASE, "--", "assets/audio")
    files = sorted(Path(name) for name in paths.decode().splitlines() if name.endswith(".wav"))
    if not files:
        parser.error("Keine geänderten WAV-Paare gefunden")
    images = args.output / "E225"
    images.mkdir(parents=True, exist_ok=True)
    table, plots = [], []
    for path in files:
        before = measure(git("show", f"{BASE}:{path.as_posix()}"))
        after = measure((ROOT / path).read_bytes())
        if before[1] != after[1]:
            raise ValueError(f"{path} hat eine andere Kanalzahl")
        name = path.relative_to("assets/audio").as_posix()
        pairs = " | ".join(f"{a} → {b}" for a, b in zip(before[3], after[3]))
        table.append(f"| `{name}` | {pairs} |")
        if args.all or path.stem in EXAMPLES:
            reference = max(before[2].max(), after[2].max())
            links = []
            for label, item in (("Vorher", before), ("Nachher", after)):
                filename = name[:-4].replace("/", "-") + "-" + label.lower() + ".png"
                (images / filename).write_bytes(spectrogram(item[2], reference))
                links.append(f"![{label} {path.stem}](E225/{filename})")
            plots.append(f"| `{path.stem}`<br>{before[0] / RATE:.3f} → {after[0] / RATE:.3f} s | " + " | ".join(links) + " |")
    lines = [
        "# E225 · Vergleich der Rohdateien", "",
        f"{len(table)} WAV-Paare, jeweils Stand `{BASE[:7]}` → aktuelle Fassung. "
        "Erzeugt mit `python tools/audio/compare.py" + (" --all" if args.all else "") + "`. "
        "Die Messwerte erfassen weder die Lautheit im Spiel noch die Erkennbarkeit im Mix.", "",
        "## Spektrogramme", "",
        "Von links nach rechts laufen die vollständigen Analysefenster des jeweiligen Clips. "
        "Die Frequenz steigt von unten nach oben logarithmisch von 20 Hz bis 24 kHz. "
        "Dunkelblau bis Weiß entspricht −70 bis 0 dB relativ zum stärksten Wert beider Bilder eines Paars.", "",
        "| Klang und Dauer | Vorher | Nachher |", "| --- | --- | --- |", *plots, "",
        "## Messwerte", "",
        "PCM16 bei 48 kHz. Spektrum aus dem Kanalmittel mit Hann-Fenstern von 4096 Samples "
        "und Schrittweite 1024. Kurze Clips werden auf ein Fenster mit Nullen ergänzt. "
        "Schwerpunkt und Bassanteil beruhen auf der zeitlich gemittelten FFT-Leistung. "
        "RMS und Spitzenpegel beziehen sich auf alle Originalsamples vor der Fensterung.", "",
        "| Datei unter assets/audio | Schwerpunkt (Hz) | Unter 250 Hz (%) | RMS (dBFS) | Spitze (dBFS) |",
        "| --- | ---: | ---: | ---: | ---: |", *table, "",
    ]
    report = args.output / "E225.md"
    report.write_text("\n".join(lines), encoding="utf-8", newline="\n")
    print(f"{report} ({len(table)} Paare, {len(plots)} Bildpaare)")


if __name__ == "__main__":
    main()
