use super::*;
use std::io::Write;

pub(super) fn waveform(s: &Sample) -> Vec<f32> {
    let chunk = (s.frames.len() / 256).max(1);
    s.frames
        .chunks(chunk)
        .map(|c| {
            c.iter()
                .fold(0.0_f32, |p, f| p.max(f[0].abs()).max(f[1].abs()))
        })
        .collect()
}
pub(super) fn detect_transient_slices(frames: &[[f32; 2]], requested: usize) -> Vec<usize> {
    if frames.len() < 2 { return vec![0, frames.len()]; }
    let slices = requested.clamp(2, 16).min(frames.len());
    let block_count = (slices * 16).clamp(32, 256).min(frames.len());
    let block_size = frames.len().div_ceil(block_count);
    let mut energy = Vec::new();
    for block in frames.chunks(block_size) {
        let sum = block.iter().map(|frame| {
            let mono = (frame[0] * frame[0] + frame[1] * frame[1]) * 0.5;
            if mono.is_finite() { mono } else { 0.0 }
        }).sum::<f32>();
        energy.push((sum / block.len().max(1) as f32).sqrt());
    }
    let mut candidates = Vec::new();
    for index in 1..energy.len().saturating_sub(1) {
        let rise = (energy[index] - energy[index - 1]).max(0.0);
        let next_rise = (energy[index + 1] - energy[index]).max(0.0);
        if rise > 0.0001 && rise >= next_rise {
            candidates.push((index * block_size, rise));
        }
    }
    candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
    let min_spacing = (frames.len() / (slices * 2)).max(1);
    let mut boundaries = vec![0, frames.len()];
    for (position, _) in candidates {
        if boundaries.len() >= slices + 1 { break; }
        if position <= min_spacing || frames.len().saturating_sub(position) <= min_spacing {
            continue;
        }
        if boundaries.iter().all(|&existing| existing.abs_diff(position) >= min_spacing) {
            boundaries.push(position);
        }
    }
    for part in 1..slices {
        if boundaries.len() >= slices + 1 { break; }
        let position = frames.len() * part / slices;
        if position > 0 && position < frames.len()
            && boundaries.iter().all(|&existing| existing.abs_diff(position) > 0)
        {
            boundaries.push(position);
        }
    }
    boundaries.sort_unstable();
    boundaries.dedup();
    boundaries
}

pub(super) fn write_stereo_float_wav(
    path: &std::path::Path,
    frames: &[[f32; 2]],
    sample_rate: u32,
) -> std::io::Result<()> {
    if frames.is_empty() || sample_rate == 0 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "WAV requires audio frames and a sample rate"));
    }
    let data_bytes = u32::try_from(frames.len().saturating_mul(8))
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "WAV slice is too large"))?;
    let riff_size = 36u32.checked_add(data_bytes)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "WAV slice is too large"))?;
    let byte_rate = sample_rate.checked_mul(8)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "Unsupported sample rate"))?;
    let mut file = std::fs::File::create(path)?;
    file.write_all(b"RIFF")?;
    file.write_all(&riff_size.to_le_bytes())?;
    file.write_all(b"WAVEfmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&3u16.to_le_bytes())?;
    file.write_all(&2u16.to_le_bytes())?;
    file.write_all(&sample_rate.to_le_bytes())?;
    file.write_all(&byte_rate.to_le_bytes())?;
    file.write_all(&8u16.to_le_bytes())?;
    file.write_all(&32u16.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data_bytes.to_le_bytes())?;
    for frame in frames {
        for sample in frame {
            let clean = if sample.is_finite() { sample.clamp(-1.0, 1.0) } else { 0.0 };
            file.write_all(&clean.to_le_bytes())?;
        }
    }
    file.flush()
}

pub(super) fn drum(kind: usize) -> Sample {
    let rate = 48000;
    let length = [0.35, 0.22, 0.09, 0.25][kind];
    let mut seed = 123456789_u32;
    let mut phase = 0.0_f32;
    let mut previous = 0.0_f32;
    let frames = (0..(length * rate as f32) as usize)
        .map(|i| {
            let t = i as f32 / rate as f32;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (seed as f64 / u32::MAX as f64 * 2.0 - 1.0) as f32;
            let high = (noise - previous) * 0.5;
            previous = noise;
            phase += std::f32::consts::TAU * (45.0 + 110.0 * (-t * 35.0).exp()) / rate as f32;
            let x = match kind {
                0 => phase.sin() * (-t * 15.0).exp(),
                1 => {
                    (noise * 0.75 + (t * 180.0 * std::f32::consts::TAU).sin() * 0.25)
                        * (-t * 23.0).exp()
                }
                2 => high * (-t * 65.0).exp(),
                _ => high * (0.6 * (-t * 20.0).exp() + 0.4 * (-((t - 0.018).abs()) * 160.0).exp()),
            };
            let fade = (t * 1000.0).min(1.0) * ((length - t) * 200.0).clamp(0.0, 1.0);
            [x * fade * 0.85; 2]
        })
        .collect();
    Sample { frames, rate }
}

#[cfg(test)]
mod transient_slice_tests {
    use super::*;
    #[test]
    fn transient_detection_returns_sorted_bounded_slice_points() {
        let mut frames = vec![[0.0, 0.0]; 4096];
        for position in [512usize, 1536, 2560, 3584] {
            for frame in &mut frames[position..position + 48] {
                *frame = [0.9, 0.9];
            }
        }
        let points = detect_transient_slices(&frames, 4);
        assert_eq!(points.first(), Some(&0));
        assert_eq!(points.last(), Some(&frames.len()));
        assert!(points.len() >= 4);
        assert!(points.windows(2).all(|pair| pair[0] < pair[1]));
    }
    #[test]
    fn transient_detection_falls_back_to_even_slices_for_silence() {
        let frames = vec![[0.0, 0.0]; 2048];
        let points = detect_transient_slices(&frames, 4);
        assert_eq!(points, [0, 512, 1024, 1536, 2048]);
    }
}

#[cfg(test)]
mod wav_slice_tests {
    use super::*;
    #[test]
    fn writes_stereo_float_wav_that_sampler_can_reload() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("slice.wav");
        let frames = vec![[0.25, -0.5], [0.75, 0.125], [0.0, 0.0]];
        write_stereo_float_wav(&path, &frames, 44100).unwrap();
        let loaded = Sample::load(&path).unwrap();
        assert_eq!(loaded.rate, 44100);
        assert_eq!(loaded.frames, frames);
    }
}
