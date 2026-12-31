import copy
import unittest
from pathlib import Path
from verify import FLEET, MODEL, STATION, Rejected, verify_events


def example():
    """Synthetic unit fixture only: never actual native evidence."""
    records = []
    slot = Path("test-private-slot")
    digest = "a" * 64
    def add(event, **kw):
        records.append(dict(event=event, pid=42, generation=2, world="test-world",
                            seq=len(records) + 1, **kw))
    def live(stage):
        path = ("forest/claude/infrastructure/workshop/workshop_right_lod0.glb" if stage == 1
                else "forest/claude/infrastructure/hangar/hangar_left.glb")
        add("station_live", stage=stage, receipt_seq=stage, root_visible=True, support_ready=True,
            source_path=path, source_fnv64="b"*16, foundation_witness="c"*16)
    add("released", role="Solo", base_ready=True, stage=0, resume=False, balance_cents=50_000_000)
    balance=50_000_000
    for stage, price in STATION.items():
        add("station_paid", stage=stage, receipt_seq=stage, price_cents=price,
            before_cents=balance, after_cents=balance-price)
        balance-=price
        live(stage)
    for tier, price in FLEET.items():
        add("vehicle_paid", tier=tier, receipt_seq=tier+1, price_cents=price,
            before_cents=balance, after_cents=balance-price)
        balance-=price
        add("vehicle_enter", tier=tier, position=[0,0,0], original_model_ready=True,
            source_fnv64="d"*16, source_path="models/waldflotte/"+MODEL[tier]+"_lod0.glb")
        add("vehicle_pose", tier=tier, position=[1.1,0,0], current_seat=True)
        add("vehicle_exit", tier=tier, foot_ready=True)
    add("vehicle_enter", tier=4, position=[1.1,0,0], original_model_ready=True,
        source_fnv64="d"*16, source_path="models/waldflotte/"+MODEL[4]+"_lod0.glb")
    add("vehicle_exit", tier=4, foot_ready=True)
    add("save", stage=2, owned=list(FLEET), slot=str(slot), checkpoint_sha256=digest, balance_cents=balance)
    add("released", role="Solo", base_ready=True, stage=2, resume=True,
        balance_cents=balance, owned=list(FLEET), seat=None, checkpoint_sha256=digest)
    live(1)
    live(2)
    return records, slot, digest


class Acceptance(unittest.TestCase):
    def validate(self, records, slot, digest):
        return verify_events(records, 42, slot, digest)

    def test_synthetic_complete(self):
        r,s,d=example()
        self.assertEqual(self.validate(r,s,d)["vehicle_count"], 5)

    def test_no_hook(self):
        r,s,d=example()
        with self.assertRaises(Rejected):
            self.validate([],s,d)

    def test_bad_station_gates(self):
        for field,value in (("root_visible",False),("support_ready",False),("foundation_witness",""),
                            ("source_path","fake.glb"),("receipt_seq",99)):
            r,s,d=example()
            next(x for x in r if x["event"]=="station_live")[field]=value
            with self.subTest(field=field), self.assertRaises(Rejected):
                self.validate(r,s,d)

    def test_no_actual_debit(self):
        r,s,d=example()
        e=next(x for x in r if x["event"]=="vehicle_paid")
        e["after_cents"]=e["before_cents"]
        with self.assertRaises(Rejected):
            self.validate(r,s,d)

    def test_no_motion(self):
        r,s,d=example()
        next(x for x in r if x["event"]=="vehicle_pose")["position"]=[0.1,0,0]
        with self.assertRaises(Rejected):
            self.validate(r,s,d)

    def test_no_original(self):
        r,s,d=example()
        next(x for x in r if x["event"]=="vehicle_enter")["original_model_ready"]=False
        with self.assertRaises(Rejected):
            self.validate(r,s,d)

    def test_foreign_world(self):
        r,s,d=example()
        r[-1]["world"]="another-world"
        with self.assertRaises(Rejected):
            self.validate(r,s,d)

    def test_restored_witness_differs(self):
        r,s,d=example()
        r[-1]["foundation_witness"]="e"*16
        with self.assertRaises(Rejected):
            self.validate(r,s,d)

    def test_no_resume_or_current_file_changed(self):
        r,s,d=example()
        for data,sha in ((r[:-3],d),(r,"f"*64)):
            with self.assertRaises(Rejected):
                self.validate(data,s,sha)

    def test_duplicate_receipt(self):
        r,s,d=example()
        [x for x in r if x["event"]=="vehicle_paid"][1]["receipt_seq"]=1
        with self.assertRaises(Rejected):
            self.validate(r,s,d)

    def test_stale_process(self):
        r,s,d=example()
        r[-1]["pid"]=43
        with self.assertRaises(Rejected):
            self.validate(r,s,d)


if __name__=="__main__":
    unittest.main()
