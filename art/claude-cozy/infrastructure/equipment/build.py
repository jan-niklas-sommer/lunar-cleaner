"""Handschuhe (Ich-Ansicht) und Jetpack. python -B equipment/build.py [--lod N] [--nur name]"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from figur import *
def handschuh(l, t): m = Cozy(l); m.node('Grip_'+t); hand(m, 'Grip_'+t, 1 if t == 'R' else -1, 'Mustard'); return m
def jetpack(l):
    m = Cozy(l); m.node('Back_Mount')
    m.extr('Leather', rect(-.168, -.228, .168, .228, .06, 7), -.008, .052, (0, 0, 0), X, Y, Z, bevel=.022, seg=4)
    if m.bis(1):
        for y in (-.115, .0, .115): m.box('WoodDark', (0, y, -.0035), (.24, .010, .012), .004, seg=1)
    m.extr('Trim', rect(-.186, -.236, .186, .222, .075, 8), .040, .094, (0, 0, 0), X, Y, Z, bevel=.014, seg=3)
    # Bauchiges Gehaeuse mit rundem Dach
    m.extr('Mustard', fillet([(-.165, -.185, .05), (.165, -.185, .05), (.165, .13, .10), (.105, .232, .07), (-.105, .232, .07), (-.165, .13, .10)], 0, 9), .080, .212, (0, 0, 0), X, Y, Z, bevel=.045, seg=7)
    m.extr('Cream', rect(-.172, -.192, .172, -.118, .035, 6), .084, .219, (0, 0, 0), X, Y, Z, bevel=.022, seg=4)
    m.box('Leather', (0, -.206, .118), (.33, .068, .165), .030, seg=4, cs=5)
    flake(m, (0, .130, .211), X, Y, Z, .52, 0) if m.bis(1) else m.disc('Accent', (0, .135, .208), Z, .055, .010)
    # Anzeige mit drei Eisbalken an den bisherigen Stellen
    m.extr('Trim', rect(-.093, -.098, .093, .008, .030, 7), .19, .2385, (0, 0, 0), X, Y, Z, [rect(-.078, -.083, .078, -.007, .018, 5)], .007, 3); m.extr('Screen', rect(-.081, -.086, .081, -.004, .018, 5), .195, .2245, (0, 0, 0), X, Y, Z, bevel=.002, seg=1)
    for x in (-.048, 0, .048): m.box('Crystal', (x, -.045, .230), (.034, .046, .017), .006)
    m.tube('Trim', [(-.082, .215, .13), (-.082, .283, .13), (.082, .283, .13), (.082, .215, .13)], .0115, 10, .025); m.lathe('Leather', [(0, -.055), (.015, -.055), (.017, -.049), (.017, .049), (.015, .055), (0, .055)], (0, .283, .13), X, 18, 45)
    for s in (-1, 1):
        m.use('Back_Mount')
        # Tragegurte in den bisherigen Auflagen
        sweep(m, 'Leather', [(s*.158, .140, .070), (s*.16, .225, .036), (s*.16, .258, .004), (s*.16, .257, -.045), (s*.16, .215, -.078), (s*.16, .165, -.084)], X, .052, .020, .4, n=2); sweep(m, 'Leather', [(s*.158, -.130, .070), (s*.16, -.200, .020), (s*.16, -.222, -.024), (s*.16, -.212, -.072)], X, .046, .018, .4, n=2)
        m.box('Brass', (s*.16, .197, .052), (.070, .048, .026), .009); m.box('Brass', (s*.16, .196, -.082), (.062, .036, .024), .008)
        # Drehlager der Duesen, Schlauch endet am Lagergehaeuse
        m.box('Trim', (s*.166, -.060, .165), (.050, .105, .115), .018, seg=3); m.tube('Steel', [(s*.18, -.060, .200), (s*.228, -.060, .200)], .021, 16)
        m.tube('Copper', [(s*.11, .185, .125), (s*.184, .185, .125), (s*.184, .100, .150), (s*.184, -.02, .160)], .0105, 10, .035); m.disc('Brass', (s*.180, -.022, .160), Y, .017, .024, .004, 14)
        if l == 0:
            for q in (-.095, .16): schraube(m, (s*.120, q, .2105), Z, .008, .005)
        m.use('Joint_Nozzle_'+('R' if s > 0 else 'L'))
        m.lathe('Tank', [(0, .110), (.030, .108), (.060, .093), (.080, .062), (.086, .025), (.086, -.066), (.075, -.092), (.050, -.104), (0, -.104)], (0, 0, 0), Y, 34, 50)
        for y in (-.050, .010): ring(m, 'Cream' if y < 0 else 'Trim', (0, y, 0), Y, .084, .0915, .022, 34, .003)
        m.lathe('E154_HeatFinish', [(.036, -.098), (.048, -.100), (.050, -.112), (.056, -.122), (.074, -.158), (.076, -.171), (.070, -.171), (.066, -.158), (.040, -.122), (0, -.122)], (0, 0, 0), Y, 30, 35)
        ring(m, 'E151_OpticalRing_Warm', (0, -.140, 0), Y, .040, .0535, .010, 24, .002)
        m.disc('Cream', (0, .054, .066), norm((0, .12, 1)), .034, .024, .006, 24); m.disc('Accent', (0, .054, .066), norm((0, .12, 1)), .020, .030, .005, 20); m.disc('Accent', (0, .096, 0), Y, .022, .017, .005, 18)
    return m
if __name__ == '__main__':
    N = sys.argv[sys.argv.index('--nur')+1].split(',') if '--nur' in sys.argv else ('hand_l', 'hand_r', 'jetpack')
    for k in N: lods(jetpack if k == 'jetpack' else (lambda l, t=k[-1].upper(): handschuh(l, t)), 'equipment', k, lambda l, k=k: f'equipment/{k}_lod{l}.glb', **(K if k != 'jetpack' else {}))
