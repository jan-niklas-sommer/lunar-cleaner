"""Eigene Dorfklaenge fuer E334/E332/E333: reine Synthese, keine Fremdaufnahme.
Aufruf: <python mit numpy> klang.py   (Laufzeit wenige Sekunden)"""
from pathlib import Path
import wave
import numpy as np
SR = 32_000
HIER = Path(__file__).resolve().parent

def filtern(x, tief, hoch, steil=4):
    f = np.maximum(1., np.fft.rfftfreq(len(x), 1/SR))
    return np.fft.irfft(np.fft.rfft(x)/np.sqrt((1+(tief/f)**steil)*(1+(f/hoch)**steil)), len(x))

def schreiben(name, x, rms_db, spitze_db=-3.):
    x = x-x.mean(); x = x*10**(rms_db/20)/np.sqrt((x**2).mean())
    s = 10**(spitze_db/20); x = s*np.tanh(x/s)                      # weiche Spitzen, kein hartes Clipping
    with wave.open(str(HIER/name), 'wb') as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(SR); w.writeframes((x*32767).astype('<i2').tobytes())
    print(f'{name:18s} {len(x)/SR:5.2f} s  rms {20*np.log10(np.sqrt((x**2).mean())):6.1f}  spitze {20*np.log10(abs(x).max()):5.1f} dBFS  naht {abs(x[0]-x[-1]):.4f}')

def feuer(r):
    """8,5 s Schleife: alle Teile laufen ueber das Ende hinweg weiter."""
    n = int(8.5*SR); y = np.zeros(n); t = np.arange(n)/n*2*np.pi
    zug = 1+.28*np.sin(3*t+.4)+.2*np.sin(7*t+2)+.13*np.sin(16*t+1)  # ruhiger, periodischer Luftzug
    y += .75*filtern(r.standard_normal(n), 60, 260)*zug
    y += .16*filtern(r.standard_normal(n), 500, 2600)*zug**2
    def setzen(k, a, g):
        i = (a+np.arange(len(k))) % n; np.add.at(y, i, g*k)
    a = 0.
    while a < 8.5:                                                  # feines Knistern in Schueben
        dicht = .035+.16*(1-.5*(1+np.sin(2*np.pi*a/8.5*4+1)))
        a += r.exponential(dicht); l = int(r.uniform(.002, .009)*SR); k = r.standard_normal(l)*np.exp(-np.arange(l)/l*r.uniform(4, 8))
        setzen(filtern(np.pad(k, 64), 900, r.uniform(3500, 9000)), int(a*SR), r.lognormal(-1.1, .75)*1.5)
    for _ in range(9):                                              # wenige tiefere Holzknacker
        l = int(.05*SR); tt = np.arange(l)/SR; f = r.uniform(420, 1100)
        k = (np.sin(2*np.pi*f*tt)*np.exp(-tt*95)+.6*r.standard_normal(l)*np.exp(-tt*420)); setzen(k, r.integers(n), r.uniform(.5, 1.2))
    return y

def schlag(r, f0, spalt):
    """Axt in Hartholz: kurzer Aufprall, gedaempfte Biegemoden, manchmal fallende Scheite."""
    n = int(.62*SR); t = np.arange(n)/SR; y = np.zeros(n)
    for v, g, d in ((1, 1., 30), (1.73, .55, 46), (2.61, .34, 70), (3.9, .2, 105), (5.4, .1, 150)):
        y += g*np.sin(2*np.pi*f0*v*r.uniform(.985, 1.015)*t+r.uniform(0, 1))*np.exp(-t*d)
    y += .9*filtern(r.standard_normal(n), 250, 3800)*np.exp(-t*150)+.5*np.sin(2*np.pi*82*t)*np.exp(-t*34)
    if spalt:
        for a, f in ((.17, 610), (.26, 720), (.335, 540)):
            i = int((a+r.uniform(-.015, .015))*SR); u = t[:n-i]; y[i:] += r.uniform(.16, .3)*(np.sin(2*np.pi*f*u)+.5*np.sin(2*np.pi*f*2.3*u))*np.exp(-u*85)
    y *= np.minimum(1, t/.0008); y[-1600:] *= np.cos(np.linspace(0, np.pi/2, 1600))**2
    return y

def platsch(r):
    n = int(.5*SR); t = np.arange(n)/SR; y = .3*filtern(r.standard_normal(n), 900, 4200)*np.exp(-t*38)
    for a, f, g in ((.012, 620, 1.), (.075, 940, .45), (.14, 1250, .22)):  # Luftblasen klingen aufwaerts
        i = int(a*SR); u = t[:n-i]; y[i:] += g*np.sin(2*np.pi*(f*u+f*2.6*u*u))*np.exp(-u*42)*np.minimum(1, u/.003)
    y *= np.minimum(1, t/.004)
    y[-1600:] *= np.cos(np.linspace(0, np.pi/2, 1600))**2
    return y

if __name__ == '__main__':
    r = np.random.default_rng(330)
    schreiben('lagerfeuer.wav', feuer(r), -25.)
    for i, (f, s) in enumerate(((196, 0), (214, 1), (183, 0))): schreiben(f'axt_{i}.wav', schlag(r, f, s), -23.)
    schreiben('schwimmer.wav', platsch(r), -27.)
