# FL-Rust changelog

## 0.9.0 — Offline production render

- Add background offline stereo WAV rendering from saved project state.
- Add PCM 16-bit, PCM 24-bit and Float32 delivery formats, with sample-rate selection and optional peak normalization.
- Render pattern arrangements and audio regions against project tempo maps, mixer routing, automation, sampler settings, synthesizers and native effect chains.
- Add configurable post-arrangement tails so native delay/reverb and Windows CLAP instruments/effects can release naturally.
- Add cancellation, progress reporting, bounded media decoding and temporary-file output to protect an existing destination from incomplete renders.
- Extend the shared recording sink with a selectable WAV format and add format/transcode regression tests.
- Keep the regular recording path Float32-compatible.

### Current limitations

- Offline CLAP rendering is Windows-only. Third-party plug-in behavior still requires validation against the actual plug-in and host environment.
- Project media decoding is capped at 64 million stereo frames in the offline cache.
- Hardware playback and third-party plug-in compatibility are not verified by the CI build.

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
