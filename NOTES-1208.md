# NOTES-1208 (lisp worker)
- L-c: done (plugin default_sysvars: MODEMACRO etc. as "" strings). Plugin is its own cargo workspace; target ocs-target-lisp-prs.
- L-h: plugin-side (command "_.UNDO" ...) handling in rust_lisp.rs normalize/execute_command_args.
- L-d: root causes: (1) plugin joins (command) args with " " -> host splits words, layer names with spaces break; (2) host VplayerCommand is one-line/one-shot (F needs names in same input).
- L-h done (ee3c8e04e). L-d done: host VplayerCommand is now a step machine (F/T/C/L/LW/TR -> [value] -> names (ONE input) -> All/Select/Current/Enter, loop until Enter); one-line form kept; Select takes hex handles / picks; new DocumentEdit::VpLayerUpdateIn/OverrideIn; VPLAYER starts with no active viewport (Current then errors); plugin quotes whitespace tokens for VPLAYER and keeps VPLAYER "active" across (command) calls until an Enter; host execute_command queue uses quote-aware split.
- Not verified: GUI / live plugin->host round trip (only unit + app-level tests). UNDO Mark/Back are no-ops (Back does not undo). Lone (command "_.UNDO") + later (command "_BE") in two calls not supported.
