# FL Rust Studio 0.15.0

A native Rust digital audio workstation in active development. The workspace contains the FL Rust Studio desktop application and a reusable audio engine. Licensed under MIT.

## Editing, arrangement and workspace workflow

- **Piano Roll:** draw notes by clicking or dragging, move notes directly with the Draw or Select tools, drag the right edge to resize, marquee-select groups, and edit pitch/start/length/velocity in the Inspector. Copy, Cut, Paste, Duplicate, Quick Chop and Glue work with relative timing; Ctrl+C/X/V/D and Ctrl+wheel are supported. Zoom stays anchored to the mouse pointer, and Shift+wheel pans horizontally.
- **Arrangement clips:** clips have independent visible lengths and source offsets, so the highlighted left/right grips can be dragged to crop, trim, extend or resize one instance without changing the source pattern. Extended clips repeat the source pattern; cropped clips retain their source offset when moved or copied. Split clips at the playhead, hold Alt while dragging for fine step movement, and use Ctrl+wheel to zoom the timeline.
- **Right Inspector:** a persistent project overview plus selected-note editing, selected-clip start/length/source controls, reset-crop and bar moves, pattern length presets (16/32/64), and selected-channel gain, pan, enable and mute controls.
- **Browser:** browse project items, instruments and audio folders; star favorite samples for a persistent Starred tab, preview before loading, and drag samples onto Channel Rack channels.
- **Transport:** tap a rhythm to calculate the project tempo, or enter BPM directly.

- **Clip Launcher:** sync Arrangement clips into the 8×8 Launcher, merge Launcher scenes back into Arrangement at four-bar boundaries, and optionally record live Session launches into the Arrangement.
- **Audio Warp:** add up to 16 source/target transient markers to a selected audio region and perform pitch-preserving segment time-warping on a worker thread. Existing global stretch and pitch controls remain available.
- **CLAP automation (Windows):** create automation lanes directly from writable plugin parameters, edit their points in the Automation window and play the parameter curve during SONG playback. Plugin parameter lanes are stored in the project alongside mixer and synth automation.

## Editing workflow

- **Playlist clips:** select clips, duplicate/copy/paste/delete them, change snap between step, eighth-note, beat, half-bar and bar, and double-click a pattern clip to open that exact pattern in Piano Roll.
- **Piano Roll:** copy and cut note groups with relative timing, paste at the clicked grid step, duplicate selected notes, fit notes to the selected scale, transpose by octave, invert pitch contours and strum chords.
- **Pattern bank:** create, duplicate, rename and delete patterns while keeping Playlist and Session Launcher references aligned.

## Composition workflow

- **Playlist:** arrange pattern clips and linked audio regions on a beat-based timeline.
- **Channel Rack and Piano Roll:** build step patterns and edit MIDI notes, velocity and timing.
- **Sampler and Synth:** load WAV/MP3/FLAC/OGG/M4A sources or use the built-in synthesizer.
- **Mixer:** route channels through inserts and sends, use pre/post sends, solo-safe, EQ, automation and native effects.
- **MIDI:** connect external devices, record notes, import compositions and export channel MIDI.
- **CLAP (Windows):** discover, assign and host native CLAP instruments and effects. Plugin binaries execute native code, so only load plugins you trust.

## Project portability and diagnostics

Use **File → Collect project with media…** to create a portable project copy. It gathers sampler sources and Playlist audio into a sibling `<project>_assets` folder, deduplicates files referenced more than once, preserves distinct files that share a filename, rewrites links to relative paths and saves a new `.flrust` project. Original media is never moved or modified.

Use **File → Check project assets** before sharing or rendering. It reports missing sampler files, Playlist audio and CLAP plugin binaries. CLAP plug-ins remain external dependencies: they are not copied into the collected project and must be installed separately on the destination computer.

## Offline WAV export and stems

Choose **File → Export WAV…** to render a project without recording the live output. The renderer runs on a worker thread, reports progress, supports cancellation and leaves the live audio device available.

Export controls:

- Sample rates: 44.1, 48, 88.2, 96 and 192 kHz.
- Stereo WAV: PCM 16-bit, PCM 24-bit or 32-bit floating point.
- Optional peak normalization to approximately −0.2 dBFS.
- Configurable effect tail from 0 to 30 seconds. Native delay/reverb and external CLAP instrument/effect tails are processed after the arrangement ends.
- Output is first rendered to a temporary file and then moved into place, so an interrupted export does not leave a half-written destination WAV.

Enable **Export mixer stems** to render a full `Master.wav` plus separate WAV files for each used mixer insert and its downstream send routing. Stem files are staged in a temporary folder and moved into a new `FL Rust Stems` directory only after every render succeeds.

Offline source decoding is bounded to 64 million stereo frames across the project's cached media (roughly 512 MiB of Float32 audio, excluding application overhead). Very large projects may need their audio regions shortened or split. The intermediate render uses standard RIFF/WAV limits. Offline CLAP rendering is currently supported in the Windows build; projects containing CLAP assignments cannot be rendered on Linux.

## Local development

Install stable Rust with Cargo. Linux builds require ALSA development files and pkg-config.

```sh
cargo test --locked --workspace
cargo build --locked --workspace --release
cargo run --locked --release -p fl-rust-studio
```

The CI workflow tests and builds Windows and Linux release binaries. It does not produce a setup installer.

## License and disclaimer

MIT. FL-Rust is an independent open-source DAW inspired by the workflow of digital audio workstations. It is not affiliated with, endorsed by, or sponsored by Image-Line, and does not contain Image-Line proprietary source code.
