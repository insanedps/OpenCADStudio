# C15 table cell editor above panels
- Cause: src/app/view/mod.rs pushed overlay::table_cell_editor_overlay onto viewport_stack AFTER the Table Cell panel, context/quad menus etc., so the (viewport-sized) canvas drew over them.
- Fix: push it right after model_input_layer (top of the canvas layer), before every panel/menu overlay. The canvas is vp_size and the stack clips to the viewport, so it never reaches under docked panels.
- Test: table_inplace_widget_tests::table_cell_editor_is_drawn_below_the_table_cell_panel (tiny-skia screenshot with/without editor; fails on old code, passes on new).
- Not changed: in-place MText editor (non-table) stays pushed late (its toolbar is part of it); not part of this bug. Open question: should it also move?
- Not verified: real GUI (wgpu) by eye.
