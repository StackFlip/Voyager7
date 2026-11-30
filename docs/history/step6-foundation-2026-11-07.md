# Step 6 foundation checkpoint

This checkpoint does **not** implement roadmap step 6. It adds portable building
blocks for the native settings and inspector integration. The shipping application
still has its previous menu, configuration loading, CLI inventories and shortcuts.

Implemented foundations:

- A bounded keybinding table with the planned `v7_open_settings`, `reload_config`,
  `open_config`, `inspector:toggle`, copy, paste and ignore actions. It supports
  replacing and unbinding individual triggers and resetting the default table.
  The initial trigger grammar covers letters, comma, Insert, Enter, Space and
  Escape with Ctrl, Shift, Alt and Super. It is not the complete Ghostty grammar.
  The application does not use this table yet. Consumers must consume matching
  release events but execute actions only on presses/repeats.
- UTF-8 config editing functions for scalar keys and individual palette indices
  or keybind triggers. Unrelated lines retain their exact bytes, including
  comments, ordering, blank lines and BOM. Edits use the file's LF/CRLF convention;
  duplicate matches collapse at the final match's position. `None` removes matching
  entries. Absent keys append. Newline/NUL value injection and oversized output
  are rejected. This is a pure text transform; disk transactions and validation
  against effective config are the caller's responsibility. Removing an override
  can expose a value from an included or secondary file.
- A 4096-byte circular capture model with pause, clear and escaped control-byte
  output. Storage and writes are bounded. This is not a VT sequence decoder or
  the complete inspector data model.
- Config parsing recognizes a UTF-8 BOM.

The owner-approved future default deviation is `ctrl+comma=v7_open_settings`,
replacing Ghostty's `ctrl+comma=open_config`. The other planned defaults retain
Ghostty's `ctrl+shift+comma=reload_config` and
`ctrl+shift+i=inspector:toggle`; `open_config` remains available for rebinding.
These defaults exist in the portable table but are not wired into the app or
`+list-actions`/`+list-keybinds` in this checkpoint.

## Native integration attempt

The uncommitted native UI experiment was removed from the shipping source after
its desktop probe failed. A patch is retained locally at
`build/step6/native-ui-draft.patch` for investigation. It is an unfinished draft,
not a patch ready to apply: the final diagnostic change also needs its UTF-8 error
conversion fixed before compilation. Its initial Settings list, live reload and
Inspector ring capture do not cover the approved inventory or all inspector panels.

The probe could enumerate the four menu entries on both guests, but failed to
open Settings reliably on Win7 and failed the Settings Apply round trip on Win10.
The attempted captures under `build/step6/` are failed-probe evidence, not the six
requested approval screenshots. No approval is claimed. The scheduled probe tasks
were removed and their owned terminal processes were asked to close.

Still required: native menu/actions and dynamic shortcut labels; complete
keybinding integration and CLI reporting; transactional reload with diagnostics
and font reconfiguration; a Settings editor for every implemented key with enums,
accurate effective values/provenance and validation; all Inspector panels,
keyboard/transport histories and closed-cost measurement; successful desktop
acceptance and six reviewed screenshots on both guests. No new live-apply or
restart behavior is shipped by this foundation checkpoint.

## Validation

Logs for the foundation alone are `build/step6/foundation-*.log`, with exit codes
in `build/step6/foundation-gates.json`. Earlier logs without that prefix include
the rejected native experiment and must not be treated as checkpoint results.
Size and final gate outcomes are recorded below after the runs finish.

Final foundation results: lint and workspace tests pass, including all approved
text goldens and six new foundation tests. The shorthand/quoted-entry test first
failed and then passed after fixing the transform; its red/green logs are
`build/step6/writer-edge-{red,green}.log`. Final post-fix lint and workspace test
logs are `foundation-lint-final.log` and `foundation-tests-final.log`.
The standalone executable is **3,657,216 bytes**, **+512 bytes** against the
supplied 3,656,704-byte baseline, under 5,000,000 bytes. Win7 imports, vm-smoke
(46 replays on each guest) and vm-cli pass on both guests.

The final vm-desktop run passes all functional assertions on both guests. Win7
submission is 13.113 ms; Win10 submission is 18.202 ms and compositor completion
22.687 ms. Its exit status is nonzero solely for the unchanged 17 ms Win10
submission bound. Host load was 41.75/31.84 at the starts of the two guest checks.
No threshold was changed and this timing failure is reported rather than treated
as a functional regression, following the task's loaded-host instruction.
A final process inventory found no `C:\v7\step6\voyager7.exe` instances on either
guest; the owner's separate installed Win10 terminal was left running.
