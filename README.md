# FL Rust Studio 0.9.0

A native Rust digital audio workstation in active development. The workspace contains the FL Rust Studio desktop application and a separate, reusable audio engine. Licensed under MIT.

## Composition workflow

- **Playlist:** arrange pattern clips and linked audio regions on a beat-based timeline.
- **Channel Rack and Piano Roll:** build step patterns and edit MIDI notes, velocity and timing.
- **Sampler and Synth:** load WAV/MP3/FLAC/OGG/M4A sources or use the built-in synthesizer.
- **Mixer:** route channels through inserts and sends, use pre/post sends, solo-safe, EQ, automation and native effects.
- **MIDI:** connect external devices, record notes, import compositions and export channel MIDI.
- **CLAP (Windows):** discover, assign and host native CLAP instruments and effects. Plugin binaries execute native code, so only load plugins you trust.

## Offline WAV export

Choose **File → Export WAV…** to render a project without recording the live output. The renderer runs on a worker thread, reports progress, supports cancellation and leaves the live audio device available.

Export controls:

- Sample rates: 44.1, 48, 88.2, 96 and 192 kHz.
- Stereo WAV: PCM 16-bit, PCM 24-bit or 32-bit floating point.
- Optional peak normalization to approximately −0.2 dBFS.
- Configurable effect tail from 0 to 30 seconds. Native delay/reverb and external CLAP instrument/effect tails are processed after the arrangement ends.
- Output is first rendered to a temporary file and then atomically moved into place, so an interrupted export does not leave a half-written destination WAV.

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
