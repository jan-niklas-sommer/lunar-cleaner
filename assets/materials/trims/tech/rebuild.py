"""Regenerate only E151 assets using the original geometry generators.
Does not regenerate E150 Bunsen, Feuerstein, player, terrain, or any vehicle.
"""
from pathlib import Path
import sys
root=Path(__file__).resolve().parents[4]
sys.dont_write_bytecode=True
sys.path.insert(0,str(root/'tools'))
import make_hand_models as hand
import model_art as art
for model in hand.early_models()+hand.heavy_models():
    if model.key not in ('feuerstock','bunsenbrenner'):
        model.export()
art.robot('kleiner_roboter',False)
art.robot('grosser_roboter',True)
art.gas_tap();art.pipe('pipe');art.pipe('coupling',True);art.junction();art.solar();art.battery()