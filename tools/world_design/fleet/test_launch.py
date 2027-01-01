import json
import os
from pathlib import Path
from types import SimpleNamespace
import tempfile
import unittest
from unittest.mock import patch

import launch


class FleetLaunchTests(unittest.TestCase):
    def test_adaptive_snow_explicit_medium_interactive_only(self):
        root=Path("E:/stage");slot=Path("C:/private/v2") / launch.V2_SLOT_NAME
        opts=dict(generation_v2=True,station_qa=True,station_final_art_preview=True,budget500k=True)
        strict=launch.frozen_env({launch.ADAPTIVE_SNOW_FLAG:launch.ADAPTIVE_SNOW_VALUE},root,slot,"medium",**opts)
        self.assertNotIn(launch.ADAPTIVE_SNOW_FLAG,strict)
        candidate=launch.frozen_env({},root,slot,"medium",adaptive_snow=True,**opts)
        self.assertEqual(candidate,{**strict,launch.ADAPTIVE_SNOW_FLAG:launch.ADAPTIVE_SNOW_VALUE})
        with self.assertRaisesRegex(ValueError,"Contradictory inherited"):
            launch.frozen_env({launch.ADAPTIVE_SNOW_FLAG.lower():"preview-045"},root,slot,"medium",adaptive_snow=True,**opts)
        for size in ("small","large"):
            with self.assertRaisesRegex(ValueError,"Adaptive snow"):
                launch.frozen_env({},root,slot,size,adaptive_snow=True,**opts)
        for key in ("generation_v2","station_qa","station_final_art_preview","budget500k"):
            with self.assertRaisesRegex(ValueError,"Adaptive snow"):
                launch.frozen_env({},root,slot,"medium",adaptive_snow=True,**{**opts,key:False})
        with self.assertRaisesRegex(ValueError,"Adaptive snow"):
            launch.frozen_env({},root,slot,"medium",adaptive_snow=True,station_autoproof=True,**opts)

    def test_adaptive_source_pin_is_actual_exact_mode(self):
        old=b'var_os("FOREST_SNOW_INTERIOR") Some(v) if v == "preview-045" => COARSE_VISUAL_TOLERANCE'
        exact=b'var_os("FOREST_SNOW_INTERIOR") Some(v) if v == "adaptive-grid-8" => COARSE_VISUAL_TOLERANCE FOREST_SNOW_INTERIOR_MODE adaptive-grid-8 real visual raster'
        with patch.object(launch,"git",return_value=old):
            with self.assertRaisesRegex(ValueError,"no actual adaptive-grid-8"):
                launch.verify_adaptive_snow_source(Path("repo"),"a"*40)
        with patch.object(launch,"git",return_value=exact) as lookup:
            launch.verify_adaptive_snow_source(Path("repo"),"a"*40)
            lookup.assert_called_once_with(Path("repo"),"show","a"*40+":src/forest_planet/global_frost_render.rs")

    def test_adaptive_native_rechecks_environment_and_records_provenance(self):
        with tempfile.TemporaryDirectory() as temp:
            base=Path(temp);home=base/"home";home.mkdir();assets=base/"assets";assets.mkdir()
            manifest=assets/launch.MANIFEST;manifest.parent.mkdir();manifest.write_bytes(b"manifest")
            exe=base/"game.exe";exe.write_bytes(b"fake only in mock")
            run=home/"private-v2";slot=run/launch.V2_SLOT_NAME
            env=launch.frozen_env({"USERPROFILE" if os.name=="nt" else "HOME":str(home)},assets,slot,"medium",True,True,station_final_art_preview=True,adaptive_snow=True,budget500k=True)
            selection={"generation":"v2","planet_size":"medium","rev":"a"*40,"exe_sha256":launch.sha(exe),
                       "asset_stage_rev":launch.FINAL_ART_STAGE_REV,"asset_manifest_sha256":launch.sha(manifest),
                       "slot":str(slot),"station_qa":True,"station_autoproof":False,"test_budget":True,
                       "station_final_art_preview":True,"canonical_release_approved":False,"adaptive_snow":True}
            with patch.object(launch,"preflight_manifest",return_value={"source_commit":launch.FINAL_ART_STAGE_REV}),patch.object(launch,"verify_art_payload"),patch.object(launch.subprocess,"Popen") as popen:
                for invalid in [{**selection,"adaptive_snow":False},{**selection,"planet_size":"large"},{**selection,"test_budget":False}]:
                    with self.assertRaises(ValueError):
                        launch.launch_native(exe,run,env,False,invalid)
                with self.assertRaisesRegex(ValueError,"role/environment/private slot changed"):
                    launch.launch_native(exe,run,{**env,launch.ADAPTIVE_SNOW_FLAG:"preview-045"},False,selection)
                with self.assertRaisesRegex(ValueError,"preflight selection"):
                    launch.launch_native(exe,run,env,False)
                popen.assert_not_called();self.assertFalse(run.exists())
                popen.return_value.pid=765
                self.assertEqual(launch.launch_native(exe,run,env,False,selection),0)
                self.assertEqual(popen.call_args.kwargs["env"][launch.ADAPTIVE_SNOW_FLAG],launch.ADAPTIVE_SNOW_VALUE)
                receipt=json.loads((run/"launch.json").read_text())
                self.assertTrue(receipt["selection"]["adaptive_snow"])
                self.assertFalse(receipt["native_gameplay_proof"])

    def test_adaptive_cli_rejects_other_modes_before_build(self):
        base=["--repo","missing","--exe","missing","--assets","missing","--run-dir","missing","--adaptive-snow"]
        valid=["--station-qa","--generation-v2","--station-final-art-preview","--budget500k","--detach","--size","medium"]
        with patch.object(launch,"build_pin") as pin,patch.object(launch.subprocess,"Popen") as popen:
            for choice in [[],valid[:-1]+["large"],valid[:-1]+["small"],valid+["--prepare-budget"],valid+["--station-autoproof"],valid+["--station-save-restore"],valid[:3]+valid[4:]]:
                self.assertEqual(launch.main(base+choice),1)
            pin.assert_not_called();popen.assert_not_called()

    def test_isolated_native_environment(self):
        root, slot = Path("E:/stage"), Path("E:/new-run/fleet" + ".forest-globe-paged-extended-solo-checkpoint")
        env = launch.frozen_env({"Forest_Fieldbook_Compact_Solo": "1", "FOREST_SANDBOX": "1",
                                 "FOREST_SESSION_ROLE": "host", "FOREST_GLOBAL_GAMEPLAY_PROOF": "fake",
                                 "FOREST_BOOK_COMPACT_SOLO_SLOT": "old", "KEEP": "yes"}, root, slot, "small")
        expected = {"FOREST_" + flag for flag in launch.FLAGS} | {
            "FOREST_ASSET_ROOT", "FOREST_BOOK_PAGED_SOLO_SLOT", "FOREST_PLANET_SIZE", "FOREST_SESSION_NETWORK_SCOPE"}
        self.assertEqual({k for k in env if k.upper().startswith("FOREST_")}, expected)
        self.assertEqual(len(expected), 19)
        self.assertEqual(env["KEEP"], "yes")
        self.assertEqual(env["FOREST_BOOK_PAGED_SOLO_SLOT"], str(slot))
        self.assertEqual(env["FOREST_SESSION_NETWORK_SCOPE"], "local")

    def test_explicit_v2_flags_all_sizes_and_distinct_slot(self):
        root = Path("E:/stage")
        for size in ("small", "medium", "large"):
            slot = Path("C:/private/v2") / launch.V2_SLOT_NAME
            env = launch.frozen_env({"KEEP":"yes"}, root, slot, size, generation_v2=True)
            expected = {"FOREST_" + flag for flag in launch.FLAGS} | {
                "FOREST_ASSET_ROOT", "FOREST_PLANET_SIZE", "FOREST_SESSION_NETWORK_SCOPE",
                "FOREST_PLANET_GENERATION_V2", launch.V2_SLOT_KEY}
            self.assertEqual({k for k in env if k.startswith("FOREST_")}, expected)
            self.assertEqual(len(expected), 20)
            self.assertEqual(env[launch.V2_SLOT_KEY], str(slot))
            self.assertNotIn(launch.V1_SLOT_KEY, env)
            self.assertEqual(env["FOREST_PLANET_GENERATION_V2"], "1")
            self.assertEqual(env["FOREST_PLANET_SIZE"], size)
            self.assertEqual(env["FOREST_SESSION_NETWORK_SCOPE"], "local")
        with self.assertRaisesRegex(ValueError, "slot filename"):
            launch.frozen_env({}, root, slot.with_name(launch.SLOT_NAME), "medium", True)
        with self.assertRaisesRegex(ValueError, "slot filename"):
            launch.frozen_env({}, root, slot, "medium", False)

    def test_station_qa_flag_is_explicit_v2_only(self):
        root=Path("E:/stage")
        slot=Path("C:/private/v2") / launch.V2_SLOT_NAME
        normal=launch.frozen_env({},root,slot,"medium",True)
        qa=launch.frozen_env({},root,slot,"medium",True,True)
        self.assertEqual(qa, {**normal,"FOREST_STATION_NATIVE_QA":"1"})
        with self.assertRaisesRegex(ValueError,"explicit V2 Solo"):
            launch.frozen_env({},root,slot.with_name(launch.SLOT_NAME),"medium",False,True)
        with self.assertRaisesRegex(ValueError,"Incompatible V2"):
            launch.frozen_env({"FOREST_STATION_NATIVE_QA":"1"},root,slot,"medium",True)
        with self.assertRaisesRegex(ValueError,"Contradictory inherited"):
            launch.frozen_env({"FOREST_STATION_NATIVE_QA":"0"},root,slot,"medium",True,True)
        self.assertNotIn("FOREST_STATION_NATIVE_QA",launch.frozen_env({"FOREST_STATION_NATIVE_QA":"1"},root,slot.with_name(launch.SLOT_NAME),"medium"))

    def test_autoproof_explicit_qa_v2_only(self):
        root=Path("E:/stage")
        slot=Path("C:/private/v2") / launch.V2_SLOT_NAME
        normal=launch.frozen_env({},root,slot,"large",True,True)
        proof=launch.frozen_env({},root,slot,"large",True,True,True)
        self.assertEqual(proof,{**normal,"FOREST_STATION_NATIVE_AUTOPROOF":"1"})
        with self.assertRaisesRegex(ValueError,"explicit Station QA V2"):
            launch.frozen_env({},root,slot,"large",True,False,True)
        with self.assertRaisesRegex(ValueError,"Incompatible V2"):
            launch.frozen_env({"FOREST_STATION_NATIVE_AUTOPROOF":"1"},root,slot,"large",True,True)
        with self.assertRaisesRegex(ValueError,"Contradictory inherited"):
            launch.frozen_env({"FOREST_STATION_NATIVE_AUTOPROOF":"0"},root,slot,"large",True,True,True)

    def test_art_profile_requires_explicit_autoproof_and_inherited_opt_in(self):
        root=Path("E:/stage");slot=Path("C:/private/v2") / launch.V2_SLOT_NAME
        prior=launch.frozen_env({},root,slot,"large",True,True,True)
        art=launch.frozen_env({},root,slot,"large",True,True,True,True)
        self.assertEqual(art,{**prior,launch.ART_FLAG:"1"})
        for flags in [(True,True,False),(True,False,True),(False,True,True)]:
            with self.assertRaisesRegex(ValueError,"Art stage requires"):
                launch.frozen_env({},root,slot,"large",*flags,True)
        with self.assertRaisesRegex(ValueError,"Incompatible V2"):
            launch.frozen_env({launch.ART_FLAG:"1"},root,slot,"large",True,True,True)
        with self.assertRaisesRegex(ValueError,"Contradictory inherited"):
            launch.frozen_env({launch.ART_FLAG:"0"},root,slot,"large",True,True,True,True)

    def test_final_art_selection_cannot_alias_historical_art_or_ordinary_launch(self):
        root=Path("E:/stage");slot=Path("C:/private/v2") / launch.V2_SLOT_NAME
        prior=launch.frozen_env({},root,slot,"large",True,True,True)
        final=launch.frozen_env({},root,slot,"large",True,True,True,False,True)
        self.assertEqual(final,{**prior,launch.FINAL_ART_FLAG:"1"})
        self.assertNotIn(launch.ART_FLAG, final)
        with self.assertRaisesRegex(ValueError,"mutually exclusive"):
            launch.frozen_env({},root,slot,"large",True,True,True,True,True)
        with self.assertRaisesRegex(ValueError,"requires explicit"):
            launch.frozen_env({},root,slot,"large",True,True,False,False,True)
        with self.assertRaisesRegex(ValueError,"Incompatible V2"):
            launch.frozen_env({launch.ART_FLAG:"1"},root,slot,"large",True,True,True,False,True)
        with self.assertRaisesRegex(ValueError,"Incompatible V2"):
            launch.frozen_env({launch.FINAL_ART_FLAG:"1"},root,slot,"large",True,True,True,True)
        self.assertNotIn(launch.FINAL_ART_FLAG,launch.frozen_env({launch.FINAL_ART_FLAG:"1"},root,slot.with_name(launch.SLOT_NAME),"large"))

    def test_final_art_cli_wrong_modes_refuse_before_any_native(self):
        base=["--repo","missing","--exe","missing","--assets","missing","--run-dir","missing","--station-final-art-stage"]
        valid=["--station-qa","--generation-v2","--station-autoproof","--budget500k","--wait"]
        with patch.object(launch,"build_pin") as pin, patch.object(launch.subprocess,"Popen") as popen:
            for choice in [[],valid+["--station-art-stage"],valid+["--station-full-stage"],valid+["--prepare-budget"],valid[:-1]+["--detach"],valid[:-2]+["--wait"]]:
                self.assertEqual(launch.main(base+choice),1)
            pin.assert_not_called();popen.assert_not_called()

    def test_final_art_source_row_is_exact_distinct_original(self):
        faa=launch.art_pins(launch.ART_STAGE_REV);final=launch.art_pins(launch.FINAL_ART_STAGE_REV)
        self.assertNotEqual(faa[0],final[0]);self.assertNotEqual(faa[3:],final[3:])
        self.assertEqual(final[3:],(launch.FINAL_ART_SHA,launch.FINAL_ART_BYTES,launch.FINAL_ART_BLOB))
        # A reviewed latest native source cannot silently use an old authored GLB.
        m={"source_commit":launch.FINAL_ART_STAGE_REV,"files":{launch.ART_SOURCE:{"git_blob":launch.FINAL_ART_BLOB}}}
        tree=f"100644 blob {launch.ART_BLOB}\t{launch.ART_SOURCE}\0".encode()
        with patch.object(launch,"git",return_value=tree),self.assertRaisesRegex(ValueError,"differs from verified runtime asset"):
            launch.v2_stage_compatibility(Path("E:/repo"),launch.ART_STAGE_REV,m)

    def test_interactive_final_art_preview_has_no_autoexit_or_proof_flag(self):
        root=Path("E:/stage");slot=Path("C:/private/v2") / launch.V2_SLOT_NAME
        ordinary=launch.frozen_env({},root,slot,"medium",True,True)
        preview=launch.frozen_env({},root,slot,"medium",True,True,False,False,False,True)
        self.assertEqual(preview,ordinary)
        self.assertNotIn("FOREST_STATION_NATIVE_AUTOPROOF",preview)
        self.assertNotIn(launch.FINAL_ART_FLAG,preview)
        for flags in [(True,True,True,False,False,True),(True,True,False,True,False,True),(True,True,False,False,True,True),(True,False,False,False,False,True)]:
            with self.assertRaises(ValueError):
                launch.frozen_env({},root,slot,"medium",*flags)
        with self.assertRaisesRegex(ValueError,"Incompatible V2"):
            launch.frozen_env({"FOREST_STATION_NATIVE_AUTOPROOF":"1"},root,slot,"medium",True,True,False,False,False,True)

    def test_interactive_preview_conflicts_before_build_or_native(self):
        base=["--repo","missing","--exe","missing","--assets","missing","--run-dir","missing","--station-final-art-preview"]
        valid=["--station-qa","--generation-v2","--budget500k","--detach"]
        with patch.object(launch,"build_pin") as pin,patch.object(launch.subprocess,"Popen") as popen:
            for choice in [[],valid+["--station-autoproof"],valid+["--station-final-art-stage"],valid+["--station-full-stage"],valid+["--station-art-stage"],valid+["--prepare-budget"],valid[:-1]+["--wait"],valid[:-2]+["--detach"]]:
                self.assertEqual(launch.main(base+choice),1)
            pin.assert_not_called();popen.assert_not_called()

    def test_interactive_preview_rechecks_exact_art_and_detaches_without_proof(self):
        with tempfile.TemporaryDirectory() as work:
            root=Path(work).resolve();home=root/"home";home.mkdir();assets=root/"assets";assets.mkdir()
            manifest=assets/launch.MANIFEST;manifest.parent.mkdir();manifest.write_bytes(b"mock pinned final manifest")
            run=home/"private-final-preview";exe=root/"game.exe";exe.write_bytes(b"mock reviewed final binary")
            slot=run/launch.V2_SLOT_NAME
            env=launch.frozen_env({"USERPROFILE" if os.name=="nt" else "HOME":str(home)},assets,slot,"medium",True,True,False,False,False,True)
            selected={"generation":"v2","planet_size":"medium","rev":"a"*40,"exe_sha256":launch.sha(exe),
                      "asset_stage_rev":launch.FINAL_ART_STAGE_REV,"asset_manifest_sha256":launch.sha(manifest),"slot":str(slot),
                      "station_qa":True,"station_autoproof":False,"test_budget":True,"station_final_art_preview":True,"canonical_release_approved":False}
            with patch.object(launch,"preflight_manifest",return_value={"source_commit":launch.FINAL_ART_STAGE_REV}) as preflight, \
                 patch.object(launch,"verify_art_payload") as verify,patch.object(launch.subprocess,"Popen") as popen:
                popen.return_value.pid=765
                with self.assertRaisesRegex(ValueError,"detach"):
                    launch.launch_native(exe,run,env,True,selected)
                with self.assertRaisesRegex(ValueError,"cannot claim canonical release"):
                    launch.launch_native(exe,run,env,False,{**selected,"canonical_release_approved":True})
                wrong={**env,"FOREST_STATION_NATIVE_AUTOPROOF":"1"}
                with self.assertRaisesRegex(ValueError,"role/environment/private slot changed"):
                    launch.launch_native(exe,run,wrong,False,selected)
                verify.side_effect=ValueError("actual stage drift")
                with self.assertRaisesRegex(ValueError,"stage drift"):
                    launch.launch_native(exe,run,env,False,selected)
                popen.assert_not_called();self.assertFalse(run.exists())
                verify.side_effect=None
                self.assertEqual(launch.launch_native(exe,run,env,False,selected),0)
                preflight.assert_called_with(assets,launch.FINAL_ART_STAGE_REV)
                actual=json.loads((run/"launch.json").read_text())
                self.assertEqual(actual["selection"],selected);self.assertFalse(actual["native_gameplay_proof"])
                self.assertFalse((run/"exit.json").exists());popen.return_value.wait.assert_not_called()

    def test_save_proof_opt_in_requires_exact_final_art_and_valid_cold_pins(self):
        root=Path("E:/stage");slot=Path("C:/private/v2") / launch.V2_SLOT_NAME
        ordinary=launch.frozen_env({},root,slot,"medium",True,True,True,False,True)
        create=launch.frozen_env({},root,slot,"medium",True,True,True,False,True,False,True)
        cold=launch.frozen_env({},root,slot,"medium",True,True,True,False,True,False,False,True,"a"*64,"b"*64)
        self.assertEqual(create,{**ordinary,launch.SAVE_CREATE_FLAG:"1"})
        self.assertEqual(cold,{**ordinary,launch.SAVE_RESTORE_FLAG:"1",launch.SAVE_CHECKPOINT_SHA:"a"*64,launch.SAVE_SNAPSHOT_SHA:"b"*64})
        for flags in [(True,True,True,False,True,False,True,True,"a"*64,"b"*64),
                      (True,True,True,False,False,False,True,False,None,None),
                      (True,True,True,False,True,False,False,True,"a","b"),
                      (True,True,True,False,True,False,True,False,"a"*64,None)]:
            with self.assertRaises(ValueError):
                launch.frozen_env({},root,slot,"medium",*flags)
        with self.assertRaisesRegex(ValueError,"Incompatible V2"):
            launch.frozen_env({launch.SAVE_RESTORE_FLAG:"1"},root,slot,"medium",True,True,True,False,True)

    def test_save_cli_invalid_modes_refuse_before_native_or_build(self):
        base=["--repo","missing","--exe","missing","--assets","missing","--run-dir","missing","--station-save-create"]
        valid=["--station-qa","--generation-v2","--station-autoproof","--station-final-art-stage","--budget500k","--wait"]
        with patch.object(launch,"build_pin") as pin,patch.object(launch.subprocess,"Popen") as popen:
            for choice in [[],valid+["--station-save-restore"],valid[:-1]+["--detach"],valid+["--prepare-budget"],valid[:-3]+["--budget500k","--wait"]]:
                self.assertEqual(launch.main(base+choice),1)
            pin.assert_not_called();popen.assert_not_called()

    def test_cold_restore_requires_exact_prior_proof_receipt_and_private_files(self):
        with tempfile.TemporaryDirectory() as work:
            root=Path(work).resolve();home=root/"home";home.mkdir();run=home/"private-save-proof";run.mkdir();assets=root/"assets";assets.mkdir()
            slot=run/launch.V2_SLOT_NAME;slot.write_bytes(b"mock actual game checkpoint")
            snapshot=run/launch.SAVE_SNAPSHOT_NAME;snapshot.write_bytes(b"mock actual read-only canonical snapshot")
            log=run/"native.log";err=run/"native-err.log";err.write_bytes(b"")
            checkpoint,snapshot_sha=launch.sha(slot),launch.sha(snapshot);rev="a"*40;exe_hash="b"*64;profile="1"*16;pid=1234
            selection={"generation":"v2","planet_size":"medium","rev":rev,"exe_sha256":exe_hash,"asset_stage_rev":launch.FINAL_ART_STAGE_REV,
                       "asset_manifest_sha256":launch.FINAL_ART_MANIFEST_SHA,"test_budget":True,"slot":str(slot),"station_qa":True,
                       "station_autoproof":True,"station_final_art_stage":True,"station_save_create":True,"canonical_release_approved":False}
            start={"status":"process_spawned_unverified","pid":pid,"native_gameplay_proof":False,"window_ready_verified":False,
                   "stdout":str(log),"stderr":str(err),"selection":selection}
            def write_receipts():
                (run/"launch.json").write_text(json.dumps(start),encoding="utf-8")
                (run/"exit.json").write_text(json.dumps({**start,"status":"process_exited","exit_code":0}),encoding="utf-8")
            save={"event":"save","generation":2,"pid":pid,"world":profile,"stage":0,"balance_cents":50000000,"slot":str(slot),"owned":[],"checkpoint_sha256":checkpoint,"seq":2}
            def write_log(events):
                log.write_text("\n".join("WORLD_STATION_QA "+json.dumps(e) for e in events)+"\n"+
                    f"WORLD_STATION_SAVE_PROOF CREATE_PASS scope=fresh_save_leave_no_heat size=medium seed=42 profile={profile} source=0 area_bits=0000000000000000 balance_bits=411e848000000000 checkpoint_sha256={checkpoint} snapshot_sha256={snapshot_sha} actual_save_receipts=2 heat_verified=false paid_fleet_verified=false\n",encoding="utf-8")
            write_receipts();write_log([save,{**save,"seq":3}]);
            if os.name=="nt":
                write_log([{**save,"slot":"\\\\?\\"+str(slot)},{**save,"seq":3,"slot":"\\\\?\\"+str(slot)}])
                self.assertEqual(launch.proof_restore_receipts(run,"medium",rev,exe_hash),(checkpoint,snapshot_sha))
            env={"USERPROFILE" if os.name=="nt" else "HOME":str(home)}
            self.assertEqual(launch.proof_restore_run_path(run,assets,env),run)
            self.assertEqual(launch.proof_restore_receipts(run,"medium",rev,exe_hash),(checkpoint,snapshot_sha))
            with self.assertRaisesRegex(ValueError,"non-creation/user preview"):
                launch.proof_restore_receipts(run,"small",rev,exe_hash)
            selection["station_save_create"]=False;selection["station_final_art_preview"]=True;write_receipts()
            with self.assertRaisesRegex(ValueError,"non-creation/user preview"):
                launch.proof_restore_receipts(run,"medium",rev,exe_hash)
            selection["station_save_create"]=True;selection["station_final_art_preview"]=False;write_receipts()
            write_log([save]);
            with self.assertRaisesRegex(ValueError,"two native save receipts"):
                launch.proof_restore_receipts(run,"medium",rev,exe_hash)
            write_log([save,{**save,"seq":3}]);slot.write_bytes(b"silent drift")
            with self.assertRaisesRegex(ValueError,"checkpoint or diagnostic snapshot bytes changed"):
                launch.proof_restore_receipts(run,"medium",rev,exe_hash)
            slot.write_bytes(b"mock actual game checkpoint")
            (run/"restore-native.log").write_bytes(b"existing prior attempt")
            with self.assertRaisesRegex(ValueError,"already attempted"):
                launch.proof_restore_run_path(run,assets,env)

    def test_cold_launch_appends_only_restore_logs_and_preserves_create_files(self):
        with tempfile.TemporaryDirectory() as work:
            root=Path(work).resolve();home=root/"home";home.mkdir();run=home/"private-save-proof";run.mkdir();assets=root/"assets";assets.mkdir()
            manifest=assets/launch.MANIFEST;manifest.parent.mkdir();manifest.write_bytes(b"mock pinned asset manifest")
            exe=root/"game.exe";exe.write_bytes(b"mock exact native executable")
            slot=run/launch.V2_SLOT_NAME;slot.write_bytes(b"mock preexisting game checkpoint");snap=run/launch.SAVE_SNAPSHOT_NAME;snap.write_bytes(b"mock canonical proof snapshot")
            before={"native.log":b"original create native log","native-err.log":b"original create stderr","launch.json":b"original create receipt","exit.json":b"original create exit"}
            for name,data in before.items():(run/name).write_bytes(data)
            checkpoint,snapshot=launch.sha(slot),launch.sha(snap)
            env=launch.frozen_env({"USERPROFILE" if os.name=="nt" else "HOME":str(home)},assets,slot,"medium",True,True,True,False,True,False,False,True,checkpoint,snapshot)
            selected={"generation":"v2","planet_size":"medium","rev":"a"*40,"exe_sha256":launch.sha(exe),"asset_stage_rev":launch.FINAL_ART_STAGE_REV,
                      "asset_manifest_sha256":launch.sha(manifest),"slot":str(slot),"station_qa":True,"station_autoproof":True,
                      "test_budget":True,"station_final_art_stage":True,"station_save_restore":True,"checkpoint_sha256":checkpoint,"snapshot_sha256":snapshot,"canonical_release_approved":False}
            with patch.object(launch,"proof_restore_receipts",return_value=(checkpoint,snapshot)),patch.object(launch,"preflight_manifest",return_value={"source_commit":launch.FINAL_ART_STAGE_REV}),patch.object(launch,"verify_art_payload"),patch.object(launch.subprocess,"Popen") as popen:
                popen.return_value.pid=765;popen.return_value.wait.return_value=0
                self.assertEqual(launch.launch_native(exe,run,env,True,selected),0)
                for name,data in before.items():self.assertEqual((run/name).read_bytes(),data)
                self.assertEqual(launch.sha(slot),checkpoint);self.assertEqual(launch.sha(snap),snapshot)
                receipt=json.loads((run/"restore-exit.json").read_text())
                self.assertEqual(receipt["selection"],selected);self.assertEqual(receipt["exit_code"],0)
                self.assertFalse(receipt["native_gameplay_proof"])
                with self.assertRaisesRegex(ValueError,"already attempted"):
                    launch.launch_native(exe,run,env,True,selected)
                self.assertEqual(popen.call_count,1)

    def test_art_cli_incompatible_modes_refuse_before_native_or_source_lookup(self):
        base=["--repo","missing","--exe","missing","--assets","missing","--run-dir","missing","--station-art-stage"]
        valid=["--station-qa","--generation-v2","--station-autoproof","--budget500k","--wait"]
        with patch.object(launch,"build_pin") as pin, patch.object(launch.subprocess,"Popen") as popen:
            for choice in [[],valid+["--station-full-stage"],valid+["--prepare-budget"],valid[:-1]+["--detach"],valid[:-2]+["--wait"]]:
                self.assertEqual(launch.main(base+choice),1)
            pin.assert_not_called();popen.assert_not_called()

    def test_art_stage_exact_manifest_provenance_and_payload_closure(self):
        with tempfile.TemporaryDirectory() as work:
            root=Path(work).resolve();manifest=root/launch.MANIFEST;manifest.parent.mkdir()
            glb=root/launch.ART_PATH;glb.parent.mkdir();glb.write_bytes(b"mock pinned winterwald original")
            balance=root/"balancing.toml";balance.write_bytes(b"mock 500k")
            marker=root/launch.BUDGET_PROOF;marker.write_bytes(b"mock proof")
            alias=root/"forest/original.glb";alias.write_bytes(b"mock original alias")
            row={"path":launch.ART_PATH,"bytes":glb.stat().st_size,"sha256":launch.sha(glb),"git_blob":launch.ART_BLOB}
            m={"source_commit":launch.ART_STAGE_REV,"nature_profile":"owner-hd-candidate","tree_source_commit":launch.TREE,
               "generator_profile":"forest-stationary-gas-electric-v1",
               "native_qa_extension":{"profile":launch.ART_PROFILE,"canonical_base_rows":launch.FULL_ROWS,"canonical_release_approved":False,"added_original_source":launch.ART_SOURCE},
               "files":{launch.ART_SOURCE:row,"assets/balancing.toml":{"path":"balancing.toml"},
                        "runtime/alias":{"path":"forest/original.glb","bytes":alias.stat().st_size,"sha256":launch.sha(alias),"source_commit":launch.TREE}}}
            manifest.write_text(json.dumps(m),encoding="utf-8")
            with patch.multiple(launch, ART_ROWS=3,ART_SOURCE_ROWS=2,ART_ALIAS_ROWS=1, ART_BYTES=glb.stat().st_size,
                                ART_MANIFEST_SHA=launch.sha(manifest),ART_BALANCE_SHA=launch.sha(balance),ART_BUDGET_SHA=launch.sha(marker),ART_SHA=launch.sha(glb)):
                self.assertEqual(launch.preflight_manifest(root,launch.ART_STAGE_REV),m)
                launch.verify_art_payload(root,m)
                with self.assertRaisesRegex(ValueError,"needs "+launch.FULL_STAGE_REV):
                    launch.preflight_manifest(root,launch.FULL_STAGE_REV)
                extra=root/"extra.txt";extra.write_bytes(b"unverified")
                with self.assertRaisesRegex(ValueError,"extra files"):
                    launch.verify_art_payload(root,m)
                extra.unlink()
                extra_dir=root/"extra_dir";extra_dir.mkdir()
                with self.assertRaisesRegex(ValueError,"extra files/directories"):
                    launch.verify_art_payload(root,m)
                extra_dir.rmdir()
                original_alias=alias.read_bytes();alias.write_bytes(b"changed actual payload")
                with self.assertRaisesRegex(ValueError,"Test stage drift"):
                    launch.verify_art_payload(root,m)
                alias.write_bytes(original_alias)
                original_glb=glb.read_bytes();glb.write_bytes(b"drift")
                with self.assertRaisesRegex(ValueError,"measured pin mismatch"):
                    launch.preflight_manifest(root,launch.ART_STAGE_REV)
                glb.unlink()
                with self.assertRaisesRegex(ValueError,"Missing or redirected asset"):
                    launch.preflight_manifest(root,launch.ART_STAGE_REV)
                glb.write_bytes(original_glb)
                m["native_qa_extension"]["canonical_release_approved"]=True
                manifest.write_text(json.dumps(m),encoding="utf-8")
                with patch.object(launch,"ART_MANIFEST_SHA",launch.sha(manifest)), self.assertRaisesRegex(ValueError,"QA-only extension provenance"):
                    launch.preflight_manifest(root,launch.ART_STAGE_REV)
                m["native_qa_extension"]["canonical_release_approved"]=False
                row["git_blob"]="a"*40
                manifest.write_text(json.dumps(m),encoding="utf-8")
                with patch.object(launch,"ART_MANIFEST_SHA",launch.sha(manifest)), self.assertRaisesRegex(ValueError,"Winterwald Git source row"):
                    launch.preflight_manifest(root,launch.ART_STAGE_REV)

    def test_art_stage_immutable_git_rows_are_not_fabricated(self):
        row={"git_blob":launch.ART_BLOB}
        manifest={"source_commit":launch.ART_STAGE_REV,"files":{launch.ART_SOURCE:row,
                    "runtime/alias":{"git_blob":"b"*40,"source_commit":launch.TREE,"source_path":"assets/old.glb"}}}
        trees={launch.ART_STAGE_REV:f"100644 blob {launch.ART_BLOB}\t{launch.ART_SOURCE}\0".encode(),
               launch.TREE:f"100644 blob {'b'*40}\tassets/old.glb\0".encode()}
        with patch.object(launch,"git",side_effect=lambda _repo,*args:trees[args[-1]]),patch.object(launch,"ART_SOURCE_ROWS",1),patch.object(launch,"ART_ALIAS_ROWS",1):
            self.assertEqual(launch.v2_stage_compatibility(Path("E:/repo"),launch.ART_STAGE_REV,manifest),1)
            row["git_blob"]="c"*40
            with self.assertRaisesRegex(ValueError,"differs from verified runtime asset"):
                launch.v2_stage_compatibility(Path("E:/repo"),launch.ART_STAGE_REV,manifest)

    def test_v2_rejects_protected_inherited_roles_network_and_slots(self):
        root, slot = Path("E:/stage"), Path("C:/private/v2") / launch.V2_SLOT_NAME
        for key,value in (("Forest_Book_Paged_Solo_Slot","old"), (launch.V2_SLOT_KEY,"wrong"),
                          ("FOREST_SESSION_ROLE","host"), ("FOREST_SESSION_NETWORK_SCOPE","trusted_lan"),
                          ("FOREST_FIELDBOOK_COMPACT_SOLO","1"), ("FOREST_FIELDBOOK_HD_COMBINED_V17","1"),
                          ("FOREST_PLANET_JOIN_FILE","ticket"), ("FOREST_GLOBAL_GAMEPLAY_PROOF","0"),
                          ("FOREST_PRODUCT_ROOT","product"), ("FOREST_PLANET_GENERATION_V2","0")):
            with self.subTest(key=key), self.assertRaises(ValueError):
                launch.frozen_env({key:value},root,slot,"medium",True)
        # Equal reviewed V2 input is fine; explicitly disabled historical
        # mode is removed, never reintroduced into the actual child.
        env=launch.frozen_env({launch.V2_SLOT_KEY:str(slot),"FOREST_FIELDBOOK_COMPACT_SOLO":"0"},root,slot,"medium",True)
        self.assertNotIn("FOREST_FIELDBOOK_COMPACT_SOLO",env)

    def test_v2_build_pin_requires_reviewed_new_source_and_measured_exe(self):
        repo=Path(__file__).resolve().parents[3]
        with tempfile.TemporaryDirectory() as work:
            exe=Path(work)/"test.exe";exe.write_bytes(b"mock-new-build")
            actual_hash=launch.sha(exe)
            with self.assertRaisesRegex(ValueError,"requires explicit full reviewed"):
                launch.build_pin(repo,exe,True,None,None)
            with self.assertRaisesRegex(ValueError,"old measured V1"):
                launch.build_pin(repo,exe,True,launch.REV,actual_hash)
            with self.assertRaisesRegex(ValueError,"old measured V1"):
                launch.build_pin(repo,exe,True,"a"*40,launch.EXE_HASH)
            with self.assertRaisesRegex(ValueError,"require explicit --generation-v2"):
                launch.build_pin(repo,exe,False,"a"*40,actual_hash)
            revision="a"*40
            def source(_repo,*args):
                if args[0]=="rev-parse":return (revision+"\n").encode()
                return (b"FOREST_PLANET_GENERATION_V2 with_curated_layout" if "forest_planet_global_play" in args[1]
                        else b"FOREST_BOOK_PAGED_V2_SOLO_SLOT")
            with patch.object(launch,"git",side_effect=source), patch.object(launch.subprocess,"run",return_value=SimpleNamespace(returncode=0)):
                self.assertEqual(launch.build_pin(repo,exe,True,revision,actual_hash),(revision,actual_hash))
                with self.assertRaisesRegex(ValueError,"differs from measured reviewed build"):
                    launch.build_pin(repo,exe,True,revision,"b"*64)

    def test_v2_stage_source_rows_match_reviewed_tree_not_alias_guess(self):
        tree=b"100644 blob aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\tassets/balancing.toml\0"
        manifest={"files":{"assets/balancing.toml":{"git_blob":"a"*40},
                           "art/original_alias":{"git_blob":"b"*40,"source_commit":launch.TREE}}}
        with patch.object(launch,"git",return_value=tree):
            self.assertEqual(launch.v2_stage_compatibility(Path("E:/repo"),"c"*40,manifest),1)
            manifest["files"]["assets/balancing.toml"]["git_blob"]="d"*40
            with self.assertRaisesRegex(ValueError,"differs from verified runtime asset"):
                launch.v2_stage_compatibility(Path("E:/repo"),"c"*40,manifest)

    def test_complete_source_and_actual_immutable_alias_tree(self):
        manifest={"source_commit":launch.FULL_STAGE_REV,"files":{
            "assets/exact": {"git_blob":"a"*40},
            "runtime/alias": {"git_blob":"b"*40,"source_commit":launch.TREE,"source_path":"authored/original"}}}
        rows={launch.FULL_STAGE_REV:b"100644 blob "+b"a"*40+b"\tassets/exact\0",
              launch.TREE:b"100644 blob "+b"b"*40+b"\tauthored/original\0"}
        def read(_repo,*args): return rows[args[-1]]
        with patch.object(launch,"git",side_effect=read), patch.object(launch,"FULL_SOURCE_ROWS",1), patch.object(launch,"FULL_ALIAS_ROWS",1):
            self.assertEqual(launch.v2_stage_compatibility(Path("E:/repo"),launch.FULL_STAGE_REV,manifest),1)
            manifest["files"]["runtime/alias"]["source_path"]="invented"
            with self.assertRaisesRegex(ValueError,"immutable Git source"):
                launch.v2_stage_compatibility(Path("E:/repo"),launch.FULL_STAGE_REV,manifest)

    def test_budget_is_exact_one_literal(self):
        repo = Path(__file__).resolve().parents[3]
        baseline = launch.git(repo, "show", launch.REV + ":assets/balancing.toml")
        changed = launch.budget_bytes(baseline)
        self.assertNotEqual(baseline, changed)
        self.assertEqual(changed.replace(b"startgeld = 500000.0", b"startgeld = 0.01"), baseline)
        self.assertEqual(len(changed) - len(baseline), 4)
        with self.assertRaises(ValueError):
            launch.budget_bytes(changed)

    def test_old_stage_fails_closed(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work).resolve()
            path = root / launch.MANIFEST
            path.parent.mkdir()
            path.write_text(json.dumps({"source_commit": "old", "nature_profile": "owner-hd-candidate", "tree_source_commit": launch.TREE}), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "needs 7613b688"):
                launch.preflight_manifest(root)
            with self.assertRaisesRegex(ValueError, "Invalid runtime asset path"):
                launch.safe_path(root, "../escape")

    def test_optical_exact_current_fingerprint_failures_are_reported(self):
        repo = Path(__file__).resolve().parents[3]
        bad = launch.optical_audit(repo)
        self.assertEqual(len(bad), 11)
        self.assertTrue(any(x.startswith("native-ice-contact:") for x in bad))

    def test_native_private_run_contract(self):
        with tempfile.TemporaryDirectory() as work:
            base = Path(work).resolve()
            home = base / "home"
            home.mkdir()
            parent = home / "private"
            parent.mkdir()
            root = base / "stage"
            outside = base / "outside"
            outside.mkdir()
            env = {"USERPROFILE" if os.name == "nt" else "HOME": str(home)}
            good = parent / "new-run"
            self.assertEqual(launch.private_run_path(good, root, env), good)
            self.assertFalse(good.exists())
            with self.assertRaisesRegex(ValueError, "inside current user home"):
                launch.private_run_path(outside / "new-run", root, env)
            with self.assertRaisesRegex(ValueError, "parent must already exist"):
                launch.private_run_path(home / "missing" / "new-run", root, env)
            with self.assertRaisesRegex(ValueError, "absolute"):
                launch.private_run_path(Path("relative") / "run", root, env)
            good.mkdir()
            with self.assertRaisesRegex(ValueError, "must be absent"):
                launch.private_run_path(good, root, env)

    @unittest.skipUnless(os.name == "nt", "Windows native USERPROFILE contract")
    def test_real_external_e_drive_rejected(self):
        outside = Path(r"E:\lunar-cleaner-playtests")
        if not outside.is_dir():
            self.skipTest("E: playtest root not present")
        run = outside / "fleet-private-path-negative-test"
        with self.assertRaisesRegex(ValueError, "inside current user home"):
            launch.private_run_path(run, outside / "stage")
        self.assertFalse(run.exists())

    def test_wait_records_native_crash_without_ready_claim(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work).resolve()
            home = root / "home"
            home.mkdir()
            run = home / "run"
            exe = root / "native.exe"
            env = {"USERPROFILE" if os.name == "nt" else "HOME": str(home), "FOREST_ASSET_ROOT": str(root / "assets")}
            class FailedNative:
                pid = 123
                def wait(self):
                    return 101
            def fake_spawn(*args, **kwargs):
                kwargs["stdout"].write(b"native started\n")
                kwargs["stderr"].write(b"homebase panic\n")
                return FailedNative()
            with patch.object(launch.subprocess, "Popen", side_effect=fake_spawn):
                self.assertEqual(launch.launch_native(exe, run, env, wait=True), 101)
            self.assertIn(b"homebase panic", (run / "native-err.log").read_bytes())
            self.assertIn(b"native started", (run / "native.log").read_bytes())
            self.assertEqual(json.loads((run / "launch.json").read_text())["status"], "process_spawned_unverified")
            result = json.loads((run / "exit.json").read_text())
            self.assertEqual(result["exit_code"], 101)
            self.assertEqual(result["status"], "process_exited")
            self.assertFalse(result["window_ready_verified"])
            self.assertFalse(result["native_gameplay_proof"])

    def test_v2_launch_receipt_exact_selection_and_no_overwrite(self):
        with tempfile.TemporaryDirectory() as work:
            root=Path(work).resolve();home=root/"home";home.mkdir();assets=root/"assets";assets.mkdir()
            manifest=assets/launch.MANIFEST;manifest.parent.mkdir();manifest.write_bytes(b"actual mock pinned manifest")
            run=home/"private-v2";exe=root/"game.exe";exe.write_bytes(b"mock V2 binary")
            slot=run/launch.V2_SLOT_NAME
            env=launch.frozen_env({"USERPROFILE" if os.name=="nt" else "HOME":str(home)},assets,slot,"medium",True,True)
            selected={"generation":"v2","planet_size":"medium","rev":"a"*40,"exe_sha256":launch.sha(exe),
                      "asset_stage_rev":launch.REV,"asset_manifest_sha256":launch.sha(manifest),"slot":str(slot),"station_qa":True}
            with patch.object(launch.subprocess,"Popen") as popen:
                popen.return_value.pid=765;popen.return_value.wait.return_value=101
                # Cannot forward a V1 slot key or substitute selection in the post-preflight gap.
                wrong=dict(env);wrong[launch.V1_SLOT_KEY]=str(run/launch.SLOT_NAME)
                with self.assertRaisesRegex(ValueError,"role/environment/private slot changed"):
                    launch.launch_native(exe,run,wrong,True,selected)
                popen.assert_not_called();self.assertFalse(run.exists())
                wrong=dict(env);wrong.pop("FOREST_STATION_NATIVE_QA")
                with self.assertRaisesRegex(ValueError,"role/environment/private slot changed"):
                    launch.launch_native(exe,run,wrong,True,selected)
                popen.assert_not_called();self.assertFalse(run.exists())
                self.assertEqual(launch.launch_native(exe,run,env,True,selected),101)
                self.assertEqual(json.loads((run/"exit.json").read_text())["selection"],selected)
                self.assertFalse(json.loads((run/"exit.json").read_text())["native_gameplay_proof"])
                # A second launch cannot overwrite the exact prior run/log/private slot.
                with self.assertRaisesRegex(ValueError,"must be absent"):
                    launch.launch_native(exe,run,env,True,selected)
                self.assertEqual(popen.call_count,1)

    def test_autoproof_refuses_wrong_budget_detach_and_child_flag(self):
        with tempfile.TemporaryDirectory() as work:
            root=Path(work).resolve();home=root/"home";home.mkdir();assets=root/"assets";assets.mkdir()
            manifest=assets/launch.MANIFEST;manifest.parent.mkdir();manifest.write_bytes(b"mock original manifest")
            run=home/"actual-station-proof";exe=root/"game.exe";exe.write_bytes(b"mock actual binary")
            slot=run/launch.V2_SLOT_NAME
            env=launch.frozen_env({"USERPROFILE" if os.name=="nt" else "HOME":str(home)},assets,slot,"small",True,True,True)
            balance=assets/"balancing.toml";balance.write_bytes(b"mock 500k balance")
            marker=assets/launch.BUDGET_PROOF;marker.write_bytes(b"mock budget proof")
            selected={"generation":"v2","planet_size":"small","rev":"a"*40,"exe_sha256":launch.sha(exe),
                      "asset_stage_rev":launch.FULL_STAGE_REV,"asset_manifest_sha256":launch.sha(manifest),"slot":str(slot),
                      "station_qa":True,"station_autoproof":True,"test_budget":True,"station_full_stage":True}
            with patch.object(launch.subprocess,"Popen") as popen, patch.object(launch,"FULL_MANIFEST_SHA",launch.sha(manifest)), \
                 patch.object(launch,"FULL_BALANCE_SHA",launch.sha(balance)), \
                 patch.object(launch,"FULL_BUDGET_SHA",launch.sha(marker)):
                for choice,wait in (({**selected,"test_budget":False},True),(selected,False)):
                    with self.assertRaisesRegex(ValueError,"dedicated 500k"):
                        launch.launch_native(exe,run,env,wait,choice)
                old={**selected,"station_full_stage":False,"asset_stage_rev":launch.REV}
                with self.assertRaisesRegex(ValueError,"not historical 821"):
                    launch.launch_native(exe,run,env,True,old)
                wrong=dict(env);wrong.pop("FOREST_STATION_NATIVE_AUTOPROOF")
                with self.assertRaisesRegex(ValueError,"role/environment/private slot changed"):
                    launch.launch_native(exe,run,wrong,True,selected)
                balance.write_bytes(b"silent drift")
                with self.assertRaisesRegex(ValueError,"measured pin mismatch"):
                    launch.launch_native(exe,run,env,True,selected)
                popen.assert_not_called();self.assertFalse(run.exists())

    def test_detach_never_fabricates_exit_or_window(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work).resolve()
            home = root / "home"
            home.mkdir()
            run = home / "run"
            env = {"USERPROFILE" if os.name == "nt" else "HOME": str(home), "FOREST_ASSET_ROOT": str(root / "assets")}
            with patch.object(launch.subprocess, "Popen") as popen:
                popen.return_value.pid = 456
                self.assertEqual(launch.launch_native(root / "native.exe", run, env, wait=False), 0)
                popen.return_value.wait.assert_not_called()
            self.assertFalse((run / "exit.json").exists())
            self.assertFalse(json.loads((run / "launch.json").read_text())["window_ready_verified"])

    def test_launch_cannot_start_on_bad_executable(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work).resolve()
            repo = Path(__file__).resolve().parents[3]
            fake = root / "bad.exe"
            fake.write_bytes(b"not game")
            with patch.object(launch.subprocess, "Popen") as popen:
                # Git is separately verified so no subprocess mock accidentally
                # substitutes its actual result in this negative launch test.
                with patch.object(launch, "git", return_value=launch.REV.encode()):
                    result = launch.main(["--repo", str(repo), "--exe", str(fake),
                                          "--assets", str(root / "assets"), "--run-dir", str(root / "run"), "--launch"])
                self.assertEqual(result, 1)
                popen.assert_not_called()
            self.assertFalse((root / "run").exists())


if __name__ == "__main__":
    unittest.main()
