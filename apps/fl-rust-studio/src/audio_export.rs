use super::*;
use fl_rust_audio::recording::{transcode_float_wav, WavFormat, WavSink};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
        Arc,
    },
};

const MAX_EXPORT_ASSET_FRAMES: usize = 64_000_000;
const RENDER_BLOCK: usize = 128;

struct ExportTask {
    result: mpsc::Receiver<Result<PathBuf, String>>,
    progress: Arc<AtomicU32>,
    cancel: Arc<AtomicBool>,
}

pub(super) struct Exporter {
    pub(super) open: bool,
    sample_rate: u32,
    format: WavFormat,
    normalize: bool,
    tail_seconds: f32,
    stems: bool,
    task: Option<ExportTask>,
}

impl Default for Exporter {
    fn default() -> Self {
        Self {
            open: false,
            sample_rate: 48_000,
            format: WavFormat::Float32,
            normalize: true,
            tail_seconds: 2.0,
            stems: false,
            task: None,
        }
    }
}

impl Drop for Exporter {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.cancel.store(true, Ordering::Release);
        }
    }
}

impl Studio {
    pub(super) fn exporter_window(&mut self, ctx: &egui::Context) {
        let finished = self.exporter.task.as_ref().and_then(|task| {
            match task.result.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Export worker stopped unexpectedly".into()))
                }
                Err(mpsc::TryRecvError::Empty) => None,
            }
        });
        if let Some(result) = finished {
            self.exporter.task.take();
            self.status = match result {
                Ok(path) => format!("WAV export complete: {}", path.display()),
                Err(error) => format!("WAV export failed: {error}"),
            };
        }

        let running = self.exporter.task.is_some();
        let mut open = self.exporter.open || running;
        let mut start_export = false;
        if open {
            egui::Window::new(tr(self.russian, "Export audio", "Экспорт аудио"))
                .open(&mut open)
                .default_size([420.0, 340.0])
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(tr(
                        self.russian,
                        "Render the arrangement offline without recording the live output.",
                        "Офлайн-рендер аранжировки без записи сигнала с аудиоустройства.",
                    ));
                    if self.exporter.task.is_none() {
                        ui.checkbox(
                            &mut self.exporter.stems,
                            tr(
                                self.russian,
                                "Export mixer stems (Master + used inserts)",
                                "Экспортировать дорожки микшера (Master + используемые Insert)",
                            ),
                        );
                        if self.exporter.stems {
                            ui.small(tr(
                                self.russian,
                                "Each used mixer insert is rendered separately with its own effects and send routing.",
                                "Каждый используемый Insert будет отрендерен отдельно со своими эффектами и посылами.",
                            ));
                        }
                    }
                    ui.separator();

                    if let Some(task) = &self.exporter.task {
                        let value = f32::from_bits(task.progress.load(Ordering::Relaxed))
                            .clamp(0.0, 1.0);
                        ui.add(egui::ProgressBar::new(value).show_percentage());
                        ui.horizontal(|ui| {
                            ui.label(tr(
                                self.russian,
                                "Rendering in background",
                                "Рендер выполняется в фоне",
                            ));
                            if ui.button(tr(self.russian, "Cancel", "Отмена")).clicked() {
                                task.cancel.store(true, Ordering::Release);
                            }
                        });
                        ui.small(tr(
                            self.russian,
                            "Large projects may take time; the audio device remains available.",
                            "Большие проекты могут рендериться дольше; аудиоустройство остаётся доступным.",
                        ));
                    } else {
                        ui.horizontal(|ui| {
                            ui.label(tr(self.russian, "Sample rate", "Частота дискретизации"));
                            egui::ComboBox::from_id_salt("export_rate")
                                .selected_text(format!("{} Hz", self.exporter.sample_rate))
                                .show_ui(ui, |ui| {
                                    for rate in [44_100, 48_000, 88_200, 96_000, 192_000] {
                                        ui.selectable_value(
                                            &mut self.exporter.sample_rate,
                                            rate,
                                            format!("{rate} Hz"),
                                        );
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr(self.russian, "WAV format", "Формат WAV"));
                            egui::ComboBox::from_id_salt("export_format")
                                .selected_text(format_name(self.exporter.format))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut self.exporter.format,
                                        WavFormat::Pcm16,
                                        "PCM 16-bit",
                                    );
                                    ui.selectable_value(
                                        &mut self.exporter.format,
                                        WavFormat::Pcm24,
                                        "PCM 24-bit",
                                    );
                                    ui.selectable_value(
                                        &mut self.exporter.format,
                                        WavFormat::Float32,
                                        "Float 32-bit",
                                    );
                                });
                        });
                        ui.checkbox(
                            &mut self.exporter.normalize,
                            tr(self.russian, "Peak normalize to -0.2 dBFS", "Нормализация пика до −0,2 dBFS"),
                        );
                        ui.add(
                            egui::Slider::new(&mut self.exporter.tail_seconds, 0.0..=30.0)
                                .suffix(" s")
                                .text(tr(self.russian, "Effect tail", "Хвост эффектов")),
                        );
                        ui.separator();
                        let busy = self.media.busy();
                        let unsupported_plugins =
                            !cfg!(windows) && !self.plugin_manager.assignments.is_empty();
                        if busy {
                            ui.label(tr(
                                self.russian,
                                "Wait for media import to finish before exporting.",
                                "Перед экспортом дождитесь завершения импорта аудио.",
                            ));
                        }
                        if !self.plugin_manager.assignments.is_empty() {
                            ui.label(tr(
                                self.russian,
                                "This project contains native CLAP plugins.",
                                "В проекте используются нативные CLAP-плагины.",
                            ));
                            #[cfg(not(windows))]
                            ui.colored_label(
                                egui::Color32::YELLOW,
                                tr(
                                    self.russian,
                                    "CLAP rendering is currently available only in the Windows build.",
                                    "Рендеринг CLAP сейчас доступен только в сборке Windows.",
                                ),
                            );
                        }
                        if ui
                            .add_enabled(
                                !busy && !unsupported_plugins,
                                egui::Button::new(if self.exporter.stems {
                                    tr(self.russian, "Export stems…", "Экспортировать дорожки…")
                                } else {
                                    tr(self.russian, "Export WAV…", "Экспортировать WAV…")
                                }),
                            )
                            .clicked()
                        {
                            start_export = true;
                        }
                    }
                    ui.separator();
                    ui.label(status_text(self.russian, &self.status));
                });
        }

        self.exporter.open = open || self.exporter.task.is_some();
        if !start_export {
            if self.exporter.task.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(80));
            }
            return;
        }

        if self.media.busy() {
            self.status = tr(
                self.russian,
                "Media import is still running",
                "Импорт аудио ещё выполняется",
            )
            .into();
            return;
        }
        let stems = self.exporter.stems;
        let destination = if stems {
            let Some(folder) = rfd::FileDialog::new().pick_folder() else {
                return;
            };
            folder
        } else {
            let Some(mut path) = rfd::FileDialog::new()
                .add_filter("WAV audio", &["wav"])
                .set_file_name("Mixdown.wav")
                .save_file()
            else {
                return;
            };
            if !path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
            {
                path.set_extension("wav");
            }
            if path.exists()
                && rfd::MessageDialog::new()
                    .set_title("Overwrite WAV?")
                    .set_description(format!("Replace {}?", path.display()))
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    != rfd::MessageDialogResult::Yes
            {
                return;
            }
            path
        };

        #[cfg(windows)]
        if !self.plugin_manager.assignments.is_empty()
            && rfd::MessageDialog::new()
                .set_title("Render native CLAP plugins?")
                .set_description("The export will load and execute native plugin binaries saved in this project. Continue only if you trust every assigned plugin.")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
        {
            return;
        }

        let project = self.project_data();
        let rate = self.exporter.sample_rate;
        let format = self.exporter.format;
        let normalize = self.exporter.normalize;
        let tail_seconds = self.exporter.tail_seconds.clamp(0.0, 30.0);
        let progress = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let cancel = Arc::new(AtomicBool::new(false));
        let worker_progress = progress.clone();
        let worker_cancel = cancel.clone();
        let (tx, rx) = mpsc::channel();

        let spawned = std::thread::Builder::new()
            .name("flrust-offline-render".into())
            .spawn(move || {
                let result = if stems {
                    export_stems(
                        project,
                        &destination,
                        rate,
                        format,
                        normalize,
                        tail_seconds,
                        &worker_progress,
                        &worker_cancel,
                    )
                } else {
                    export_project(
                        project,
                        &destination,
                        rate,
                        format,
                        normalize,
                        tail_seconds,
                        None,
                        &worker_progress,
                        &worker_cancel,
                    )
                };
                let _ = tx.send(result);
            });
        match spawned {
            Ok(_) => {
                self.exporter.task = Some(ExportTask {
                    result: rx,
                    progress,
                    cancel,
                });
                self.status = tr(
                    self.russian,
                    "Preparing offline render…",
                    "Подготовка офлайн-рендера…",
                )
                .into();
                self.exporter.open = true;
            }
            Err(error) => self.status = format!("Cannot start export worker: {error}"),
        }
    }
}


fn used_stem_buses(project: &ProjectFile) -> Vec<usize> {
    let mut used = [false; 32];
    for channel in 0..32 {
        if project.active.get(channel).copied().unwrap_or(false) {
            if let Some(&bus) = project.routing.get(channel) {
                if bus < 32 {
                    used[bus] = true;
                }
            }
        }
    }
    for region in &project.audio {
        if region.clip.valid() && region.clip.bus < 32 {
            used[region.clip.bus] = true;
        }
    }
    // Include downstream insert buses that receive sends from an already-used bus.
    for _ in 0..32 {
        let before = used;
        for from in 0..32 {
            if !before[from] {
                continue;
            }
            if let Some(sends) = project.sends.get(from) {
                for (to, gain) in sends.iter().copied().enumerate() {
                    if to < 32 && gain.is_finite() && gain > 0.0 {
                        used[to] = true;
                    }
                }
            }
        }
        if before == used {
            break;
        }
    }
    used.iter()
        .enumerate()
        .filter_map(|(bus, present)| present.then_some(bus))
        .collect()
}

fn safe_stem_filename(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, ' ' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches(|character| matches!(character, ' ' | '.' | '_'));
    let cleaned: String = cleaned.chars().take(48).collect();
    if cleaned.is_empty() { "Insert".into() } else { cleaned }
}

fn export_stems(
    project: ProjectFile,
    parent: &Path,
    sample_rate: u32,
    format: WavFormat,
    normalize: bool,
    tail_seconds: f32,
    progress: &AtomicU32,
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    check_cancel(cancel)?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let buses = used_stem_buses(&project);
    let total = buses.len() + 1; // Full master plus each used insert.
    let staging = tempfile::Builder::new()
        .prefix(".flrust-stems-")
        .tempdir_in(parent)
        .map_err(|error| error.to_string())?;

    for index in 0..total {
        check_cancel(cancel)?;
        let stem_bus = if index == 0 { None } else { Some(buses[index - 1]) };
        let filename = match stem_bus {
            None => "Master.wav".to_owned(),
            Some(bus) => {
                let name = project
                    .bus_names
                    .get(bus)
                    .map(String::as_str)
                    .unwrap_or("Insert");
                format!("{:02} - {}.wav", bus + 1, safe_stem_filename(name))
            }
        };
        let item_progress = AtomicU32::new(0.0_f32.to_bits());
        let target = staging.path().join(filename);
        export_project(
            project.clone(),
            &target,
            sample_rate,
            format,
            normalize,
            tail_seconds,
            stem_bus,
            &item_progress,
            cancel,
        )?;
        let fraction = f32::from_bits(item_progress.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        set_progress(progress, (index as f32 + fraction) / total as f32);
    }

    check_cancel(cancel)?;
    let staging_path = staging.keep();
    let mut suffix = 1usize;
    loop {
        let name = if suffix == 1 {
            "FL Rust Stems".to_owned()
        } else {
            format!("FL Rust Stems ({suffix})")
        };
        let destination = parent.join(name);
        if destination.exists() {
            suffix += 1;
            continue;
        }
        match std::fs::rename(&staging_path, &destination) {
            Ok(()) => {
                set_progress(progress, 1.0);
                return Ok(destination);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                suffix += 1;
            }
            Err(error) => {
                let _ = std::fs::remove_dir_all(&staging_path);
                return Err(error.to_string());
            }
        }
    }
}

#[cfg(test)]
mod stem_export_tests {
    use super::*;

    #[test]
    fn stem_list_contains_active_routes_and_downstream_sends() {
        let mut project = ProjectFile::empty();
        project.active.fill(false);
        project.active[3] = true;
        project.routing[3] = 2;
        project.sends.resize(32, [0.0; 32]);
        project.sends[2][4] = 0.5;
        project.sends[4][7] = 0.25;
        assert_eq!(used_stem_buses(&project), vec![2, 4, 7]);
    }

    #[test]
    fn stem_list_includes_playlist_bus() {
        let mut project = ProjectFile::empty();
        project.active.fill(false);
        project.audio.push(media::Region {
            path: PathBuf::from("audio.wav"),
            clip: fl_rust_audio::audio_clip::AudioClip {
                start: 0.0, length: 4.0, offset: 0.0, track: 0, bus: 9,
                gain: 1.0, pan: 0.0, fade_in: 0.0, fade_out: 0.0,
            },
        });
        assert_eq!(used_stem_buses(&project), vec![9]);
    }

    #[test]
    fn stem_filename_is_safe_and_never_empty() {
        assert_eq!(safe_stem_filename("Bass / Lead"), "Bass _ Lead");
        assert_eq!(safe_stem_filename("..."), "Insert");
    }
}

fn format_name(format: WavFormat) -> &'static str {
    match format {
        WavFormat::Pcm16 => "PCM 16-bit",
        WavFormat::Pcm24 => "PCM 24-bit",
        WavFormat::Float32 => "Float 32-bit",
    }
}

fn set_progress(progress: &AtomicU32, value: f32) {
    progress.store(value.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Acquire) {
        Err("Export cancelled".into())
    } else {
        Ok(())
    }
}

fn decode_sample(
    path: &Path,
    remaining_frames: usize,
    cancel: &AtomicBool,
) -> Result<Sample, String> {
    let mut frames = Vec::new();
    let mut packet_rate = 0u32;
    let rate = fl_rust_audio::sampler::decode(path, |packet, rate| {
        if cancel.load(Ordering::Acquire) {
            return Err("Export cancelled".into());
        }
        if packet_rate != 0 && packet_rate != rate {
            return Err("Source changes sample rate mid-stream".into());
        }
        packet_rate = rate;
        if frames.len().saturating_add(packet.len()) > remaining_frames {
            return Err("Project media exceeds the 64-million-frame offline cache limit".into());
        }
        frames.try_reserve(packet.len())?;
        frames.extend_from_slice(packet);
        Ok(())
    })
    .map_err(|error| error.to_string())?;
    if frames.is_empty() || rate == 0 || packet_rate != rate {
        return Err(format!("{}: empty or invalid audio source", path.display()));
    }
    Ok(Sample { frames, rate })
}

fn export_project(
    mut project: ProjectFile,
    destination: &Path,
    sample_rate: u32,
    format: WavFormat,
    normalize: bool,
    tail_seconds: f32,
    stem_bus: Option<usize>,
    progress: &AtomicU32,
    cancel: &AtomicBool,
) -> Result<PathBuf, String> {
    check_cancel(cancel)?;
    if sample_rate == 0 || !(20.0..=300.0).contains(&project.bpm) {
        return Err("Invalid project tempo or output sample rate".into());
    }
    fl_rust_audio::plugin_host::project::validate(&project.plugins).map_err(str::to_owned)?;
    if let Some(bus) = stem_bus {
        if bus >= 32 || project.mixer.len() != 33 {
            return Err("Invalid mixer stem selection".into());
        }
        for strip in project.mixer.iter_mut().take(32) {
            strip.solo = false;
        }
        project.mixer[bus].solo = true;
    }
    if project.active.len() != 32
        || project.gain.len() != 32
        || project.pan.len() != 32
        || project.routing.len() != 32
        || project.sampler.len() != 32
        || project.synths.len() != 32
        || project.mixer.len() != 33
        || project.effects.len() != 33
    {
        return Err("Project channel or mixer dimensions are invalid".into());
    }

    let mut engine = Box::new(Engine::new(sample_rate, project.bpm));
    engine.enable_parameter_smoothing(true);
    if !engine.swap_automation(project.automation.clone()).is_empty() {
        return Err("Project contains invalid automation".into());
    }
    if !engine.set_tempo_map(
        project
            .tempo_map
            .iter()
            .map(|point| (point.step, point.bpm))
            .collect(),
    ) {
        return Err("Project contains an invalid tempo map".into());
    }
    restore_sends(&mut engine, &project)?;

    let mut asset_frames = 0usize;
    for channel in 0..32 {
        check_cancel(cancel)?;
        if !engine.route(channel, project.routing[channel]) {
            return Err(format!("Channel {} has an invalid mixer route", channel + 1));
        }
        engine.set_channel_active(channel, project.active[channel]);
        if !project.active[channel] {
            continue;
        }
        if !engine.set_gain(channel, project.gain[channel])
            || !engine.set_pan(channel, project.pan[channel])
            || !engine.set_sampler(channel, project.sampler[channel])
            || !engine.set_synth(channel, project.synths[channel])
        {
            return Err(format!("Channel {} contains invalid settings", channel + 1));
        }
        let pitch = project.pitch.get(channel).copied().unwrap_or(0.0);
        if !engine.set_pitch(channel, pitch) {
            return Err(format!("Channel {} has invalid pitch", channel + 1));
        }
        engine.set_mute(channel, project.muted.get(channel).copied().unwrap_or(false));
        engine.set_solo(channel, project.solo.get(channel).copied().unwrap_or(false));

        if let Some(kind) = project.drums.get(channel).copied().flatten() {
            if kind >= 4 {
                return Err(format!("Channel {} has an invalid drum source", channel + 1));
            }
            let sample = drum(kind);
            asset_frames = asset_frames.saturating_add(sample.frames.len());
            if asset_frames > MAX_EXPORT_ASSET_FRAMES {
                return Err("Project media exceeds the offline memory limit".into());
            }
            let _ = engine.set_sample(channel, sample);
        } else if let Some(path) = project.sample_paths.get(channel).and_then(Option::as_ref) {
            let sample = decode_sample(path, MAX_EXPORT_ASSET_FRAMES - asset_frames, cancel)?;
            asset_frames = asset_frames.saturating_add(sample.frames.len());
            let _ = engine.set_sample(channel, sample);
        }
    }

    for (bus, strip) in project.mixer.iter().copied().enumerate() {
        if !engine.set_mixer(bus, strip) {
            return Err(format!("Mixer bus {} contains invalid settings", bus + 1));
        }
    }
    for row in &mut project.effects {
        row.resize(10, Fx::default());
    }
    for (bus, row) in project.effects.iter().enumerate() {
        if row.len() != 10 {
            return Err("Invalid mixer effect layout".into());
        }
        for (slot, effect) in row.iter().copied().enumerate() {
            if !engine.set_fx(bus, slot, effect) {
                return Err(format!("Invalid effect at bus {}, slot {}", bus + 1, slot + 1));
            }
        }
    }

    if project.patterns.is_empty() || project.patterns.len() > 64 {
        return Err("Project has no valid pattern bank".into());
    }
    for (index, source) in project.patterns.iter().enumerate() {
        check_cancel(cancel)?;
        if ![16, 32, 64].contains(&source.steps)
            || source.triggers.len() != 32
            || source.notes.len() != 32
            || source.triggers.iter().any(|row| row.len() != 64)
            || source.notes.iter().any(|row| row.len() > 128)
        {
            return Err(format!("Pattern {} is malformed", index + 1));
        }
        let mut pattern = Pattern::default();
        pattern.steps = source.steps;
        for channel in 0..32 {
            pattern.triggers[channel].copy_from_slice(&source.triggers[channel]);
            for (note_index, note) in source.notes[channel].iter().copied().enumerate() {
                pattern.notes[channel][note_index] = Some(note);
            }
        }
        if !engine.store_pattern(index, pattern) {
            return Err(format!("Pattern {} contains invalid notes", index + 1));
        }
    }

    if project.clips.len() > 128
        || project.clips.iter().any(|clip| {
            project.patterns.get(clip.pattern).map_or(true, |pattern| !clip.valid_for(pattern.steps))
        })
    {
        return Err("Arrangement contains invalid pattern clips".into());
    }
    let mut arrangement = [None; 128];
    for (index, clip) in project.clips.iter().copied().enumerate() {
        arrangement[index] = Some(clip);
    }
    if project.pattern_id >= project.patterns.len()
        || !engine.set_arrangement(arrangement)
        || !engine.select_pattern(project.pattern_id)
    {
        return Err("Unable to prepare project arrangement".into());
    }

    if project.audio.len() > 128
        || project.audio.iter().any(|region| !region.clip.valid() || region.path.as_os_str().is_empty())
    {
        return Err("Arrangement contains invalid audio clips".into());
    }
    let mut samples: HashMap<PathBuf, Arc<Sample>> = HashMap::new();
    let mut loaded_audio = Vec::with_capacity(project.audio.len());
    for region in &project.audio {
        check_cancel(cancel)?;
        let sample = if let Some(existing) = samples.get(&region.path) {
            existing.clone()
        } else {
            let decoded = decode_sample(
                &region.path,
                MAX_EXPORT_ASSET_FRAMES - asset_frames,
                cancel,
            )?;
            asset_frames = asset_frames.saturating_add(decoded.frames.len());
            let decoded = Arc::new(decoded);
            samples.insert(region.path.clone(), decoded.clone());
            decoded
        };
        loaded_audio.push(fl_rust_audio::audio_clip::LoadedClip {
            clip: region.clip,
            sample,
        });
    }
    let _retired_clips = engine.swap_audio_clips(loaded_audio);

    let has_arrangement = !project.clips.is_empty() || !project.audio.is_empty();
    engine.set_loop(false);
    engine.set_song(has_arrangement);
    if !has_arrangement && !engine.select_pattern(0) {
        return Err("Unable to select pattern for rendering".into());
    }
    engine.play();

    let pattern_end = project
        .clips
        .iter()
        .map(|clip| clip.start.saturating_add(clip.effective_length(project.patterns[clip.pattern].steps)))
        .max()
        .unwrap_or(0);
    let audio_end = project
        .audio
        .iter()
        .map(|region| ((region.clip.start + region.clip.length) * 4.0).ceil() as usize)
        .max()
        .unwrap_or(0);
    let end_step = if has_arrangement {
        pattern_end.max(audio_end)
    } else {
        project.patterns[project.pattern_id].steps
    };
    if end_step == 0 {
        return Err("Nothing to render: the arrangement is empty".into());
    }
    if end_step > 4096 {
        return Err("Arrangement extends beyond the supported 4096-step timeline".into());
    }
    let timeline = fl_rust_audio::timeline::Timeline::new(
        project.bpm,
        project.tempo_map.iter().map(|point| (point.step, point.bpm)),
    );
    let content_seconds = timeline.time(end_step as f64 / 4.0);
    let content_frames = (content_seconds * sample_rate as f64).ceil() as u64;
    let tail_frames = (tail_seconds.max(0.0) as f64 * sample_rate as f64).ceil() as u64;
    let total_frames = content_frames.saturating_add(tail_frames);
    if content_frames == 0 || total_frames > (u32::MAX as u64 - 64) / 8 {
        return Err("Render is empty or too long for a standard WAV file".into());
    }

    #[cfg(windows)]
    let mut plugins = if project.plugins.is_empty() {
        None
    } else {
        Some(build_plugins(&project, sample_rate)?)
    };
    #[cfg(not(windows))]
    if !project.plugins.is_empty() {
        return Err("Offline CLAP rendering is currently supported only by the Windows build".into());
    }

    let scratch = tempfile::NamedTempFile::new().map_err(|error| error.to_string())?;
    let (scratch_file, scratch_path) = scratch.into_parts();
    let mut sink = WavSink::from_file(scratch_file, sample_rate, WavFormat::Float32)
        .map_err(|error| error.to_string())?;
    let mut peak = 0.0_f32;
    let mut block = [[0.0_f32; 2]; RENDER_BLOCK];

    let render_result = (|| -> Result<(), String> {
        let mut rendered = 0u64;
        while rendered < content_frames {
            check_cancel(cancel)?;
            let count = (content_frames - rendered).min(RENDER_BLOCK as u64) as usize;
            #[cfg(windows)]
            if let Some(live) = plugins.as_mut() {
                engine.render_with_inserts(&mut block[..count], live.graph.as_mut());
                for instance in &mut live.instances {
                    instance.service_main_thread();
                }
            } else {
                engine.render_block(&mut block[..count]);
            }
            #[cfg(not(windows))]
            engine.render_block(&mut block[..count]);

            for frame in &block[..count] {
                let clean = [
                    if frame[0].is_finite() { frame[0] } else { 0.0 },
                    if frame[1].is_finite() { frame[1] } else { 0.0 },
                ];
                peak = peak.max(clean[0].abs()).max(clean[1].abs());
                sink.write(clean).map_err(|error| error.to_string())?;
            }
            rendered += count as u64;
            set_progress(
                progress,
                0.84 * rendered as f32 / content_frames.max(1) as f32,
            );
        }

        let mut tailed = 0u64;
        while tailed < tail_frames {
            check_cancel(cancel)?;
            let count = (tail_frames - tailed).min(RENDER_BLOCK as u64) as usize;
            #[cfg(windows)]
            if let Some(live) = plugins.as_mut() {
                engine.render_tail_with_inserts(&mut block[..count], live.graph.as_mut());
                for instance in &mut live.instances {
                    instance.service_main_thread();
                }
            } else {
                engine.render_tail_block(&mut block[..count]);
            }
            #[cfg(not(windows))]
            engine.render_tail_block(&mut block[..count]);

            for frame in &block[..count] {
                let clean = [
                    if frame[0].is_finite() { frame[0] } else { 0.0 },
                    if frame[1].is_finite() { frame[1] } else { 0.0 },
                ];
                peak = peak.max(clean[0].abs()).max(clean[1].abs());
                sink.write(clean).map_err(|error| error.to_string())?;
            }
            tailed += count as u64;
            set_progress(
                progress,
                0.84 + 0.06 * tailed as f32 / tail_frames.max(1) as f32,
            );
        }
        sink.finish().map_err(|error| error.to_string())?;
        Ok(())
    })();

    #[cfg(windows)]
    let plugin_errors = if let Some(live) = plugins.take() {
        let LivePlugins { mut graph, instances } = live;
        let errors = graph.errors();
        graph.stop_all();
        drop(graph);
        drop(instances);
        errors
    } else {
        0
    };
    #[cfg(not(windows))]
    let plugin_errors = 0;

    render_result?;
    if plugin_errors > 0 {
        return Err(format!(
            "CLAP processing failed {plugin_errors} time(s); output was discarded"
        ));
    }
    check_cancel(cancel)?;

    let gain = if normalize && peak > 0.0 {
        0.98 / peak
    } else {
        1.0
    };
    let parent = destination.parent().unwrap_or_else(|| Path::new("."));
    let output_temp = tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    let (output_file, output_path) = output_temp.into_parts();
    let converted = transcode_float_wav(
        scratch_path.as_ref(),
        output_file,
        sample_rate,
        format,
        gain,
        || cancel.load(Ordering::Acquire),
        |done, total| {
            let fraction = if total == 0 { 1.0 } else { done as f32 / total as f32 };
            set_progress(progress, 0.90 + fraction * 0.10);
        },
    )
    .map_err(|error| error.to_string())?;
    if converted != total_frames {
        return Err(format!(
            "Render frame count mismatch: expected {total_frames}, wrote {converted}"
        ));
    }
    check_cancel(cancel)?;
    output_path
        .persist(destination)
        .map_err(|error| error.error.to_string())?;
    drop(scratch_path);
    set_progress(progress, 1.0);
    Ok(destination.to_owned())
}

#[cfg(windows)]
struct LivePlugins {
    graph: Box<fl_rust_audio::plugin_host::graph::ClapInserts>,
    instances: Vec<fl_rust_audio::plugin_host::clap::Instance>,
}

#[cfg(windows)]
fn build_plugins(project: &ProjectFile, sample_rate: u32) -> Result<LivePlugins, String> {
    use fl_rust_audio::plugin_host::{
        clap::Module,
        graph::ClapInserts,
        project::{validate, Destination},
    };
    use std::{collections::HashMap, rc::Rc};

    validate(&project.plugins).map_err(str::to_owned)?;
    let mut modules = HashMap::new();
    let mut instances = Vec::with_capacity(project.plugins.len());
    let mut graph = Box::new(ClapInserts::new());

    for assignment in &project.plugins {
        let path = assignment.path.canonicalize().map_err(|error| error.to_string())?;
        let module = if let Some(existing) = modules.get(&path) {
            Rc::clone(existing)
        } else {
            let opened = Rc::new(unsafe { Module::open(&path) }?);
            modules.insert(path.clone(), opened.clone());
            opened
        };
        let mut instance = module.instantiate(&assignment.plugin_id)?;
        if !assignment.state.is_empty() {
            instance
                .load_state(&assignment.state)
                .map_err(str::to_owned)?;
        }
        let parameters: Vec<_> = instance.parameters().into_iter().take(512).collect();
        for (id, value) in &assignment.parameter_values {
            if parameters.iter().any(|parameter| parameter.id == *id) {
                instance
                    .set_parameter(*id, *value)
                    .map_err(|error| format!("{} parameter {id}: {error}", assignment.plugin_id))?;
            }
        }
        instance.activate(sample_rate as f64, RENDER_BLOCK as u32)?;
        let handle = instance.audio_handle().map_err(str::to_owned)?;
        let attached = match assignment.destination {
            Destination::Instrument(channel) => {
                graph.attach_instrument(channel as usize, handle)
            }
            Destination::Insert { bus, slot } => {
                graph.attach_slot(bus as usize, slot as usize, handle)
            }
        };
        if !attached {
            return Err(format!("Cannot attach CLAP plugin {}", assignment.plugin_id));
        }
        if !graph.set_initial_bypass(assignment.destination, assignment.bypass) {
            return Err(format!("Cannot configure bypass for {}", assignment.plugin_id));
        }
        instances.push(instance);
    }

    let mut edges = [0u32; 32];
    for from in 0..32 {
        if let Some(row) = project.sends.get(from) {
            for (to, gain) in row.iter().copied().enumerate().take(32) {
                if gain > 0.0 {
                    edges[from] |= 1u32 << to;
                }
            }
        }
    }
    let order = fl_rust_audio::latency::topological_order(edges)
        .ok_or("Mixer send graph contains a cycle")?;
    let direct = std::array::from_fn(|bus| project.direct.get(bus).copied().unwrap_or(true));
    let routes = std::array::from_fn(|channel| project.routing[channel]);
    if !graph.prepare_pdc(order, edges, direct, routes) {
        return Err("Could not prepare CLAP plugin latency compensation".into());
    }
    graph.start_all();
    if graph.errors() > 0 {
        let errors = graph.errors();
        graph.stop_all();
        return Err(format!("One or more CLAP plugins failed to start ({errors} error(s))"));
    }
    Ok(LivePlugins { graph, instances })
}
