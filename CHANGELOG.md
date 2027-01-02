# FL-Rust changelog

## 0.15.0 — Visual refresh and production workflow tools

### Visual system
- Rebuild the dark visual theme with deeper graphite surfaces, restrained amber accents, higher-contrast text and clearer widget states.
- Improve toolbar button sizing, hover feedback and active-state outlines.
- Give Channel Rack channels distinct row surfaces and visually group four-step beat sections.

### Piano Roll
- Add Quick Chop to split selected notes (or all notes when nothing is selected) using the current snap interval.
- Add Glue to merge touching or overlapping notes of the same pitch.
- Preserve selection on the generated or merged notes and add regression coverage for chopping and gluing.

### Arrangement and transport
- Add Split at playhead for selected Arrangement clips while preserving source offsets and non-destructive clip lengths.
- Hold Alt while drawing or dragging clips to bypass the larger snap setting and move by individual timeline steps.
- Add Ctrl+B as an additional clip-duplicate shortcut.
- Add Tap Tempo using recent tap intervals and keep BPM in the supported 20–300 range.

### Browser
- Rebuild Browser navigation around All, Project, Plugins, Samples and Starred tabs.
- Star/unstar samples from the folder tree and retain favorites in workspace preferences.
- Add a dedicated searchable favorites list with preview, load and remove actions.
- Improve quick access to project patterns, Playlist, Channel Rack, Piano Roll, the native synth and CLAP manager.


## 0.14.0 — Precision Piano Roll, Arrangement zoom and Inspector

### Piano Roll
- The Select tool can move selected notes directly; dragging empty space still creates a marquee selection.
- Dragging a note's right edge resizes its length. The resize grip is easier to see and hit.
- Added a visible Cut action alongside Copy and Paste.
- Added compact zoom in/out and Fit controls.
- Ctrl/Cmd + mouse wheel zooms around the pointer.
- Selected-note pitch, start, length and velocity can be edited in the right Inspector.

### Playlist
- Ctrl/Cmd + mouse wheel zooms the Arrangement timeline.
- Added zoom-step controls beside the timeline zoom slider.
- Selected clips now show prominent left and right trim grips with a larger edge hit target.
- Left-edge source cropping and right-edge duration resizing remain non-destructive to the source pattern.

### Workspace
- Reworked the right Inspector into a scrollable context panel.
- Added a persistent project overview with pattern length, note count, active channels, tempo, patterns and clips.
- Selected clip, pattern and channel tools are expanded by default.
- Updated the Cargo workspace/lockfile and README version to 0.14.0.


## 0.13.0 — Piano Roll workflow, Arrangement clip editing and Inspector

- Add independent pattern-clip length/source-offset fields with serde defaults so older project files continue to load.
- Add drag handles for moving, right-edge extending and left/right trimming individual Arrangement clips without mutating the shared source pattern; extended clips repeat the source pattern and offline rendering respects the clip duration.
- Improve Piano Roll drawing with click-drag note creation/length editing, configurable snap, zoom and horizontal mouse-wheel panning, visible resize handles and direct Copy/Paste controls.
- Add a persistent right-side Inspector with selected clip crop/position/length controls, pattern length presets and selected-channel gain/pan/enable/mute controls.
- Add regression tests for legacy clip decoding, source-offset wrapping, clip validation, and independent clip edge trimming.

## 0.12.0 — Clip Launcher, Audio Warp and plugin automation

- Add bidirectional Arrangement/Session workflows: rebuild Launcher slots from Arrangement clips, merge Launcher scenes into Arrangement on four-bar boundaries and optionally record quantized Session launches directly into Arrangement.
- Add up to 16 source/target transient markers for pitch-preserving multi-segment Audio Warp in the Audio Editor; process the warp off the UI thread and retain Undo/Redo.
- Add serializable CLAP plugin-parameter automation targets, parameter-editor automation creation, Automation-window point editing and live parameter event scheduling during SONG playback on Windows.
- Validate plugin automation destinations, parameter ranges, point ordering and marker maps; add regression tests for Launcher conversion, recorded launch replacement and Audio Warp marker validation.

## 0.11.0 — Arrangement and MIDI editing upgrade

- Add Playlist clip selection with Duplicate, Copy, Paste and Delete controls plus matching keyboard shortcuts.
- Expand Playlist snap choices to step, eighth-note, beat, half-bar and bar.
- Highlight selected arrangement clips and select newly created or duplicated clips.
- Fix grouped MIDI note movement by clamping the group delta against every selected note, independent of selection order.
- Make Piano Roll copy/cut/paste use relative note positions and a clickable insertion step; pasted notes are selected and repeated paste advances the insertion point.
- Add Ctrl+A, Ctrl+X, Ctrl+V, Ctrl+D and Delete/Backspace MIDI editing shortcuts.
- Add scale fitting, octave transpose, pitch inversion and strum note operations.
- Add regression tests for group movement, note clipboard placement, scale fitting and MIDI bounds.

## Pattern workflow and Piano Roll improvements

- Single-click a Playlist pattern clip to select its pattern; double-click it to open Piano Roll for that exact pattern.
- Double-click a pattern in the pattern bank to select and open it in Piano Roll.
- Add pattern creation, duplication, deletion and inline renaming with a 64-pattern engine limit.
- Keep Playlist clip indices and Session Launcher slots consistent when deleting a pattern; remove clips belonging to the deleted pattern.
- Add pattern and channel selectors inside Piano Roll.
- Add Duplicate Selection, Reverse Selection and Legato Selection note operations.

## Usability pass — transport and workspace shortcuts

- Add a Space-bar Play/Stop toggle and keep its state synchronized with the transport buttons.
- Add F8 Automation, F10 Session Launcher, F11 Audio Editor and F12 Settings shortcuts.
- Add direct transport-toolbar access to Session Launcher and Audio Editor.
- Show the current keyboard shortcut map in Help so essential actions are discoverable.

## 0.10.0 — Project portability and mixer stems

- Add **Collect project with media**: copy linked sampler and Playlist files into a companion assets folder, deduplicate repeated references, resolve filename collisions and save project-relative paths without moving original sources.
- Add a project asset checker for missing sampler media, Playlist audio and CLAP plugin binaries.
- Add batch offline mixer-stem export: full Master plus independently rendered used Insert buses, preserving insert effects, sends and effect tails.
- Stage stem renders in a temporary directory and publish the completed stem folder only after all renders succeed.
- Add tests for asset collection, duplicate media references, filename collisions, missing source protection, used stem routing and safe output naming.
- Preserve the original single-file WAV export workflow and all existing project fields.

### Current limitations

- Offline CLAP rendering is Windows-only. CLAP plug-ins remain external dependencies when collecting project files.
- Project media decoding is capped at 64 million stereo frames in the offline cache.
- Hardware playback and third-party plug-in compatibility are not verified by the CI build.

## 0.9.0 — Offline production render

- Add background offline stereo WAV rendering from saved project state.
- Add PCM 16-bit, PCM 24-bit and Float32 delivery formats, sample-rate selection and optional peak normalization.
- Render pattern arrangements and audio regions against project tempo maps, mixer routing, automation, sampler settings, synthesizers and native effect chains.
- Add configurable post-arrangement effect tails, cancellation, progress reporting and bounded media decoding.

## 0.8.0 — CLAP integration and latency compensation

- Add CLAP plugin discovery, assignments, parameter editing, state capture/restore, live bypass and latency compensation.
- Improve audio-thread plugin lifecycle and project persistence.

## 0.2.0 — Development preview

- Rebrand RustTone Studio as FL-Rust (FL Rust Studio).
- Rename Cargo packages and executable.
- Add the Channel Rack, sampler controls, Piano Roll, Playlist, mixer and native effects.

## 0.1.0 — Initial engine

- Native Rust audio engine and CPAL output.
- Four-channel, 16-step sequencer and transport.
- WAV PCM/float decoding, stereo mixing and channel gain/pan.
- Bounded audio command and sample retirement queues.
