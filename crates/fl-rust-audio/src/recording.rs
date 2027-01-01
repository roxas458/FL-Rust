use std::{fs::File, io::BufWriter, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WavFormat {
    Pcm16,
    Pcm24,
    Float32,
}

/// Disk-backed stereo WAV writer; never called from a realtime audio callback.
pub struct WavSink {
    writer: hound::WavWriter<BufWriter<File>>,
    frames: u64,
    format: WavFormat,
}

impl WavSink {
    /// Backwards-compatible Float32 writer used by the live input recorder.
    pub fn new(path: &Path, rate: u32) -> Result<Self, Box<dyn std::error::Error>> {
        if rate == 0 {
            return Err("Invalid sample rate".into());
        }
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        Self::from_file(file, rate, WavFormat::Float32)
    }

    /// Build a WAV writer over an already-created file. Ownership transfers to the sink.
    pub fn from_file(
        file: File,
        rate: u32,
        format: WavFormat,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if rate == 0 {
            return Err("Invalid sample rate".into());
        }
        let (bits_per_sample, sample_format) = match format {
            WavFormat::Pcm16 => (16, hound::SampleFormat::Int),
            WavFormat::Pcm24 => (24, hound::SampleFormat::Int),
            WavFormat::Float32 => (32, hound::SampleFormat::Float),
        };
        let writer = hound::WavWriter::new(
            BufWriter::new(file),
            hound::WavSpec {
                channels: 2,
                sample_rate: rate,
                bits_per_sample,
                sample_format,
            },
        )?;
        Ok(Self {
            writer,
            frames: 0,
            format,
        })
    }

    pub fn write(&mut self, frame: [f32; 2]) -> Result<(), hound::Error> {
        for value in frame {
            let finite = if value.is_finite() { value } else { 0.0 };
            match self.format {
                WavFormat::Pcm16 => self
                    .writer
                    .write_sample((finite.clamp(-1.0, 1.0) * 32767.0).round() as i16)?,
                WavFormat::Pcm24 => self.writer.write_sample(
                    (finite.clamp(-1.0, 1.0) * 8_388_607.0).round() as i32,
                )?,
                // Floating-point WAV preserves headroom above 0 dBFS.
                WavFormat::Float32 => self.writer.write_sample(finite)?,
            }
        }
        self.frames += 1;
        Ok(())
    }

    pub fn finish(self) -> Result<u64, hound::Error> {
        self.writer.finalize()?;
        Ok(self.frames)
    }
}

/// Convert the exporter's temporary stereo Float32 WAV to a delivery format.
/// The output file is owned and finalized by this function.
pub fn transcode_float_wav(
    input: &Path,
    output: File,
    rate: u32,
    format: WavFormat,
    gain: f32,
    cancelled: impl Fn() -> bool,
    mut progress: impl FnMut(u64, u64),
) -> Result<u64, Box<dyn std::error::Error>> {
    if !gain.is_finite() || gain < 0.0 {
        return Err("Invalid export gain".into());
    }
    let mut reader = hound::WavReader::open(input)?;
    let spec = reader.spec();
    if spec.channels != 2
        || spec.sample_rate != rate
        || spec.bits_per_sample != 32
        || spec.sample_format != hound::SampleFormat::Float
    {
        return Err("Intermediate render is not the expected stereo Float32 WAV".into());
    }

    let total = reader.duration() as u64;
    let mut samples = reader.samples::<f32>();
    let mut sink = WavSink::from_file(output, rate, format)?;
    let mut frames = 0u64;
    loop {
        if frames % 4096 == 0 {
            if cancelled() {
                return Err("Export cancelled".into());
            }
            progress(frames, total);
        }
        let Some(left) = samples.next() else {
            break;
        };
        let left = left?;
        let right = samples.next().ok_or("Incomplete stereo frame")??;
        sink.write([left * gain, right * gain])?;
        frames += 1;
    }
    sink.finish()?;
    progress(frames, total);
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("take.wav");
        let mut s = WavSink::new(&p, 48000).unwrap();
        s.write([0.25, -0.5]).unwrap();
        assert_eq!(s.finish().unwrap(), 1);
        assert!(WavSink::new(&p, 48000).is_err());
        assert_eq!(
            crate::sampler::Sample::load(p).unwrap().frames,
            vec![[0.25, -0.5]]
        );
    }

    #[test]
    fn exports_pcm_and_float_headers_and_samples() {
        let d = tempfile::tempdir().unwrap();
        for (name, format, bits, sample_format) in [
            ("pcm16.wav", WavFormat::Pcm16, 16, hound::SampleFormat::Int),
            ("pcm24.wav", WavFormat::Pcm24, 24, hound::SampleFormat::Int),
            ("float.wav", WavFormat::Float32, 32, hound::SampleFormat::Float),
        ] {
            let path = d.path().join(name);
            let file = File::create(&path).unwrap();
            let mut sink = WavSink::from_file(file, 44100, format).unwrap();
            sink.write([0.5, -0.25]).unwrap();
            assert_eq!(sink.finish().unwrap(), 1);
            let reader = hound::WavReader::open(path).unwrap();
            let spec = reader.spec();
            assert_eq!(spec.channels, 2);
            assert_eq!(spec.sample_rate, 44100);
            assert_eq!(spec.bits_per_sample, bits);
            assert_eq!(spec.sample_format, sample_format);
        }
    }

    #[test]
    fn transcode_normalizes_and_rejects_cancel() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("source.wav");
        let file = File::create(&input).unwrap();
        let mut source = WavSink::from_file(file, 48000, WavFormat::Float32).unwrap();
        source.write([0.25, -0.5]).unwrap();
        source.finish().unwrap();

        let output = File::create(d.path().join("normalized.wav")).unwrap();
        assert_eq!(
            transcode_float_wav(
                &input,
                output,
                48000,
                WavFormat::Float32,
                2.0,
                || false,
                |_, _| {}
            )
            .unwrap(),
            1
        );
        let normalized = crate::sampler::Sample::load(d.path().join("normalized.wav")).unwrap();
        assert_eq!(normalized.frames, vec![[0.5, -1.0]]);

        let cancelled = File::create(d.path().join("cancelled.wav")).unwrap();
        assert!(
            transcode_float_wav(
                &input,
                cancelled,
                48000,
                WavFormat::Pcm16,
                1.0,
                || true,
                |_, _| {}
            )
            .is_err()
        );
    }
}
