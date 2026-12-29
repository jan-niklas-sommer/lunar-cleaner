# E249 compact Extended network identity (source only)

The explicit compact network selection is separate from historical leaf
Extended and separately selected compact Solo. `ExtendedProfileIdentity`
computes its digest from the existing already validated immutable Extended
terms, then the new `ExplicitCompactExtendedNetworkStorageV1` salt plus the
actual compact snapshot and V12 wire versions. No purported numeric hash is
accepted. Normal HD/Station and compact Solo cannot enter this selection;
repeated or crossed storage selection fails. Existing legacy/Extended/Solo
identity bytes and salts remain unchanged. The typed outer checkpoint also
rejects unreplicated normal/Station/storage terms before selecting the identity.

Five original V6 `FrozenTierTerms` and radius are retained as exact finite
bits after the existing validation. A selected network storage identity
reconstructs those exact originals and runs `FleetWireLimits::from_frozen_terms`
again with the newly computed digest, including all actual physical/economy
limits. No guessed table, old digest, changed vehicle profiles or runtime
ownership terms. Existing local-only normal/compact Solo drops wire inputs.
`with_compact_network_storage(self)` and `compact_network_storage(&self)` are
the opaque typed outer checkpoint API. `GlobalCoopWorld::for_extended_network`
uses this actual token for its compact `surface_ok`/guest V12 selection and
validates exact fleet digest; restore installs that rebound V6 table.

The existing old compact tool-only validation still rejects configured and
external spend. A distinct actual typed compact Extended fresh bind uses the
opaque selected identity and its real configured capability. The internal
`restore_compact_extended_checkpoint_scoped` consumes the single complete
already typed-validated detached core's replica and wallet; the old public
restore refuses this selection. The new adapter independently verifies actual
compact frost/paid correction bits, profile, world, catalogue, exact wallet
gross and actual owned-tool subtotal floor, with no raw external-spend amount.
Only the outer typed checkpoint validates all actual shared external receipts;
that validation must precede the internal restore. Fresh cannot introduce
external expenditure. The lower transport freezes explicit selected configured
mode for every paid-frontier check; old compact defaults remain direct-only,
noncompact unchanged, restored configured cooldown includes true configured
periods, V6 rebound table installed and V12 selected on Guest. No extra wallet,
frost, clock, authority or receipt route.

No local tests/build/GPU/network run; E250 grouped colleague validation must
verify distinct identities, exact V6 profile/dimensions, old fixture bytes,
foreign/wrong storage rejection, actual configured positive/zero/object/due
compact receipts, typed complete shared ledger restore and old-mode rejection,
actual compact Host/Gast checkpoint/rejoin and all retained authority terms.
Native/bridge activation and real tests are next separate gates.
