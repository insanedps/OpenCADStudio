# NOTES-1208 item C: plot in the background

## Done
- `PlotDialogState::default().background_publish` is now `true` (crates/ocs_ui/src/ui/window/plot.rs).
  The plot config is `#[serde(default)]` at struct level, so a config without the field also gets `true`;
  a saved `false` is kept (not migrated, per the task).
- Busy pill label for every plot job (Print all, MultiPlot, single Plot) is "Plotting" (pill renders "Plotting …").
- MultiPlot (single PDF and per-page PDFs) reports page progress through `background_task_with_progress`
  (pill: "Plotting 25 %"). Single-PDF steps every 16-page chunk; per-page PDFs step per file.
- Print all (PRINTALL) has no progress: one `export_plot_pdf_pages` call renders and writes the whole PDF; a hook
  would have to go into `crates/ocs_commands/src/output/pdf_export.rs` (per-page callback). Not cheap, skipped.

## Item 2: can page building move into the worker? Not cleanly. Not done.
Page building (`print_all_pages` -> `plot_layout_pages`, `build_multiplot_pages`, `layout_plot_page_for`,
`*_plot_job`) runs on the UI thread and then hands finished `PdfPageInput`s to the worker.
What blocks moving it:
1. It reads `&Scene` (via `plot_scene_content` -> `scene.plot_wire_groups`, `paper_plot_hatches/images/wipeouts`,
   `plot_wire_depths`, `current_bg`, `paper_limits`, `paper_space_unit_factor`). `Scene` is neither `Clone` nor `Send`
   (`selection: Arc<RefCell<..>>`, camera `RefCell`, tessellation/render caches). A worker would need its own
   `Scene` built from a cloned `Document`, losing the tab's warm state: resolved xrefs, image data caches, loaded
   plot-style tables (memos), tessellation caches, layout state, visibility/reveal state. That risks plot output
   differing from what the same plot gives today (correctness first), and cold tessellation of every layout is
   the expensive part.
2. `print_all_pages` / `plot_layout_pages` MUTATE the tab: `enter_plot_layout` switches the current layout, loads
   layout state, stamps CTAB fields into the document (`stamp_layout_plot_fields`, sets `tab.dirty`), swaps the
   plot dialog and plot style per sheet, restores the camera afterwards. Page building also reads dialog / style
   panel / printer state on `OpenCADStudio` (`dialog_plot_offsets_mm`, `dialog_margins_mm`, `plot_dialog_sheet_mm`,
   `dialog_plot_style`) which are `&self` methods, not free functions.
3. `Document` clone is a deep copy (cost grows with the drawing; fine next to the render, but it is still a
   UI-thread stall and doubles memory for big drawings).
Estimated work (a design task, Fable/Opus-level per rule 1, touches output): (a) split page building into a pure
function `(Scene snapshot, PlotDialogState, style, sheet list) -> Vec<PdfPageInput>` with no `&mut App`;
(b) a `Send` scene snapshot (either make the render caches Arc/Send and the scene `Clone`, or build a fresh
scene in the worker and rehydrate xref/image/style caches); (c) stamp CTAB/layout fields on the clone, not the tab;
(d) per-page progress reporting; (e) golden tests that worker-built pages equal the current UI-built pages for
model, paper-space, window, extents, with viewports and xrefs. Roughly 3 to 5 working days and a risk of
output drift. Cheaper partial step: keep building on the UI thread but split it per layout across
`Task` steps (yield to the event loop between layouts) so the window repaints and the OS does not flag it as
not responding; that needs only (c) and a state machine in `App`, about 1 day. Recommended before the full move.

## Item 3: single plot (PLOT of one layout)
- With `background` (default true, bit 1 of BACKGROUNDPLOT) the PDF/SVG/DWF/raster ENCODING and file write run on a
  worker (`run_plot_work`). The PAGE BUILD (`layout_plot_page` / `*_plot_job` / `direct_plot_page`, i.e.
  `plot_scene_content`: wires, hatches, depths, curve resampling) is done on the UI thread before the worker,
  so a single plot of a big layout still blocks the window for the build time (same blocker as item 2).
- Print to printer (`run_plot_work(true, ...)`) and preview likewise: build on UI thread, spooling in worker.
- With `background` false (user turned it off) everything is synchronous by design.

## Open questions
- Should old saved configs with `background_publish = false` be migrated to true? Not done (task said not required).
- Do the partial "yield between layouts" step first? Needs lead's decision.
