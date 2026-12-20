# Rune-Issue (Entwurf, nicht eingereicht)

**Status (2026-12-20): nicht eingereicht.** Vor dem Einreichen gesucht: [#997](https://github.com/anomalyco/rune/issues/997) („2D virtual windows: canvases and wide tables mount only what's in view, without re-running `view`“, geschlossen 2026-11-25) beschreibt denselben Fall (viele positionierte Elemente unter `live_offset`, die App fenstert) und hat dafür `El::virtual_items` gebracht, das in unserer rev `98390fe` schon steckt ([[rune-notes]]). Die Frage am Ende des Entwurfs ist damit beantwortet. Der Entwurf bleibt als Messprotokoll.

Entwurf für einen Issue bei [anomalyco/rune](https://github.com/anomalyco/rune). Hintergrund: Schritt 17 Teil 2, [[performance]], [[rune-notes]] („Paint läuft über alle Knoten“). Minimalbeispiel: `tools/rune-issue/live_offset_nodes.rs` (`cargo run --release --example live-offset-nodes`). Der Text unten ist auf Englisch, wie die Issues bei Rune.

---

**Title:** Per-frame paint cost scales with total node count under a `live_offset` layer, not with visible nodes

**Rune rev:** `98390fee5707b65f9a311d12433aa5456f05ad9c` (dev, 2026-12-19) · rustc 1.99.1 · macOS 27.3, Apple M5 · release build

### What we do
A falling-notes piano roll: a tall layer (`absolute` + `live_offset`) inside a clipped viewport (`clip_soft(0.0)`), with one absolutely positioned child per note. During playback only the layer's `Live<[f32; 2]>` offset changes every frame; `view` does not run. Only ~30 children are visible at any time.

### What we see
The per-frame CPU time grows linearly with the **total** number of children, although the number of visible (drawn) children stays constant. In our app (5925 notes, window 1440×900 @2x) that is ~3.6 ms `update` per frame (`FrameEncoded::update_ms`), ~0.8 µs per node; at 120 Hz it is about a third of a core just to move the layer.

### Minimal repro
Headless `Runtime`, 800×600 viewport with `clip_soft(0.0)`, a layer with N rounded rects (one every 20 pt, so ~30 visible), offset set via `Live::set` before each `rt.frame(1/120)`, 60 warm-up frames, 480 measured:

```rust
fn view(s: &State, _: &mut Cx<State>) -> El {
    let layer_h = s.n as f32 * ROW + H;
    let mut layer = el().size(W, layer_h).absolute(0.0, H - layer_h).live_offset(&s.offset);
    for i in 0..s.n {
        let (x, y) = ((i % 20) as f32 * 40.0, layer_h - (i + 1) as f32 * ROW);
        layer = layer.child(el().size(30.0, ROW - 6.0).absolute(x, y).radius(3.0).fill(BLUE));
    }
    el().size(W, H).clip_soft(0.0).fill(BG).child(layer)
}
```

(full file attached: `live_offset_nodes.rs`, ~100 lines, no dependencies besides `rune`)

| N children | frame p50 (µs) | frame p95 (µs) |
|---|---|---|
| 0 | 6 | 7 |
| 250 | 128 | 180 |
| 500 | 216 | 245 |
| 1000 | 426 | 478 |
| 2000 | 874 | 1336 |
| 4000 | 1710 | 1837 |
| 8000 | 3442 | 3666 |

≈ 0.43 µs per child per frame, with a constant ~30 visible.

### Profile (`sample`, N = 8000, top of stack)
```
RuntimeCore::build (PaintBuildCoreExt)                      1415
Scene::presented_slot                                        234
Scene::present_node_capture_resting                          211
RuntimeCore::open_node_layers (PaintBuildLayersCoreExt)      203
paint::keep::shift::note::note_painted                       192
paint::keep::bank::resolve_resting_top_down                   99
PaintKeepBox::type_id                                         91
RuntimeCore::node_eff_color_filters                           87
RuntimeCore::keep_close / keep_open                       85 / 83
BankStamp::from_stationary                                    80
RuntimeCore::try_skip_offscreen_subtree_active               ~75
```
In our app the frame is almost entirely `RuntimeCore::frame_step` → `step_motion` → paint `build` / `keep_*` / `keep_end` → `bank::capture_all`; layout and `view` do not run.

### What we tried
- `RUNE_SPATIAL_NODES=1`: no change (8000: p50 3622 µs). As far as we can tell from `runtime/paint/spatial.rs` it covers scroll and sticky scopes only, and a `live_offset` layer is neither.
- Grouping the children into sections (one container per ~4 s of notes, so whole offscreen subtrees could be skipped): no change. `try_skip_offscreen_subtree_active` seems to run per node, and `try_skip_deferred_cull_run` (bulk skip of offscreen runs) only applies inside eager-cull scroll lists.
- Workaround we ship: mount only the children near the current position and rebuild the view when the position leaves that window (every few seconds). That brings our frame from ~3.6 ms to ~2.4 ms; most of the rest is a fixed per-frame cost.

### Question
Is there a supported way to make a translated layer pay only for its visible children per frame (similar to the scroll fast path), or is `live_offset` on a large layer not the intended pattern? If a scroll container driven by a live value would get the pure-scroll fast path, we would happily switch.
