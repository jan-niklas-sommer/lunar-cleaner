# Actual isolated R2000 near-end export (CPU only)

2026-12-27. Exact test source `ab41a87abffed1cbccb049d51b22893b0ca8dc2a`; frozen test executable SHA256 `AEC74321B86BC161AA5AEBDFC63D13206176EE666F1AEC46D8CF419EAF9203B1`; explicit isolated E234 marked Review root and unused e112-export-profile. Test `net::sync::e112_test::e112_native_near_end_export --ignored --exact --nocapture --test-threads=1` with `EISPLANET_REVIEW_E112_NATIVE_EXPORT=1`.

Actual exit 0; one passed, 607 filtered, 92.70s total. Exact freshly written isolated fixture verified by SHA256 `B363F12CF00C7EFE46ABBEA688F90D5BFEC7834B5C2B96985B5B164838EFE2B4` and length 1972475. Kept in approved local isolated root, not committed to game assets or any player slot.

Actual stdout proof after real production save and independent envelope/digest/data readback:

```
E112 R2000 complete generated initial-field sums 38.975s
E112 generated 4841 precompleted + last setup 45.661s
E112 NATIVE EXPORT PASS path=e112-native-fullworld/near-end.eis kind=EISTEST1 version=4 bytes=1972475 checksum=cc93bfcdb5db80da seed=42 radius=2000 fields=4842 completed=4841 last_field=0 last_fraction=0.979999999965 removed_m3=184954987.942692876 wallet=6973322604.387873650 earned=6973322604.387873650 receipt_seq=Some(1) exact_encoded_profile_tiles_account_and_states=true no_network=true no_gpu=true won=false
```

Synthetic near-end accounting is prepared explicitly, not real elapsed playtime. No automatic win, no physical or local native cancellation/rejoin proven by this export, no benchmark or audio test. This is the prepared genuine test input for the separately documented native cancel/staging test. No user Sandbox/profile touched.