"""Summarize paired E172 samples. Run with Python 3, no dependencies."""
from pathlib import Path
import csv
from math import ceil
from statistics import mean

def report(file):
    groups = {}
    with file.open(encoding="utf-8") as source:
        for row in csv.DictReader(source):
            samples = groups.setdefault((row["build"], row["shot"]), [[], [], []])
            for seq, key in zip(samples, ("frame_ms","main_ms","graph_ms")):
                value = float(row[key])
                if value >= 0:
                    seq.append(value)
    print("build shot     n    frame P50/P95/P99    main P50/P95/P99    GPU P50/P95/P99    GPU n    1% low")
    for (build, shot), fields in groups.items():
        stats = []
        for seq in fields:
            seq.sort()
            stats.append("/".join(f"{seq[ceil(len(seq)*p)-1]:.2f}" for p in (.50,.95,.99)) if seq else "-")
        frames = fields[0]
        low = 1000 / mean(frames[-ceil(.01*len(frames)):])
        print(build, shot, len(frames), *stats, len(fields[2]), f"{low:.2f}", sep="  ")

if __name__ == "__main__":
    report(Path(__file__).with_name("frames.csv"))
