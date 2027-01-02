use super::*;
impl Studio {
    pub(super) fn project_data(&self) -> ProjectFile {
        let patterns = self
            .bank
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let p = if i == self.pattern_id {
                    self.snapshot()
                } else {
                    *p
                };
                ProjectPattern {
                    steps: p.steps,
                    triggers: p.triggers.iter().map(|r| r.to_vec()).collect(),
                    notes: p
                        .notes
                        .iter()
                        .map(|r| r.iter().flatten().copied().collect())
                        .collect(),
                }
            })
            .collect();
        ProjectFile {
            plugins:self.plugin_manager.assignments.clone(),
            session_slots:self.session_slots,
            session_quant: self.session_quant,
            audio: self.media.items.clone(),
            automation:self.automation.clone(),
            pre_masks: self.pre_masks.to_vec(),
            solo_safe: self.solo_safe.to_vec(),
            bus_groups: self.bus_groups.to_vec(),
            bus_names: self.bus_names.to_vec(),
            bus_colors: self.bus_colors.to_vec(),
            sends: self.sends.to_vec(),
            direct: self.direct.to_vec(),
            tempo_map: self.tempo_map.clone(),
            drums: self.drums.to_vec(),
            pitch: self.pitch.to_vec(),
            muted: self.muted.to_vec(),
            solo: self.solo.to_vec(),
            format_version: 1,
            bpm: self.bpm,
            pattern_id: self.pattern_id,
            patterns,
            pattern_names: self.pattern_names.clone(),
            clips: self.clips.clone(),
            names: self.names.to_vec(),
            active: self.active.to_vec(),
            gain: self.gain.to_vec(),
            pan: self.pan.to_vec(),
            routing: self.routing.to_vec(),
            mixer: self.mixer.to_vec(),
            effects: self.effects.iter().map(|r| r.to_vec()).collect(),
            synths: self.synths.to_vec(),
            sampler: self.settings.to_vec(),
            sample_paths: self.sample_paths.to_vec(),
        }
    }
    pub(super) fn save_project(&mut self, as_new: bool) {
        if self.media.importing() {
            self.status = "Import in progress. Save when all clips are visible.".into();
            return;
        }
        #[cfg(windows)]
        if self.plugin_manager.state_dirty {
            self.status = "CLAP parameter values are stored, but plugin-internal state may be newer. Use Capture current plugin states before saving for a complete snapshot.".into();
        }
        let path = if as_new || self.project_path.is_none() {
            rfd::FileDialog::new()
                .add_filter("FL Rust project", &["flrust"])
                .set_file_name("Untitled.flrust")
                .save_file()
        } else {
            self.project_path.clone()
        };
        let Some(mut path) = path else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("flrust");
        }
        let result = storage::write(&path, self.project_data(), true);
        match result {
            Ok(()) => {
                #[cfg(windows)]
                let plugin_note=if self.plugin_manager.state_dirty{" (CLAP parameter values saved; full plugin state snapshot may be stale)"}else{""};
                #[cfg(not(windows))]
                let plugin_note="";
                self.status = format!("Saved {}{}", path.display(),plugin_note);
                self.project_path = Some(path);
                self.saved_snapshot = serde_json::to_vec(&self.project_data()).ok();
            }
            Err(e) => self.status = format!("Save failed: {e}"),
        }
    }
    pub(super) fn recover(&mut self, path: &std::path::Path) {
        let result = storage::read(path);
        match result {
            Ok(p) => match self.restore_project(p, path) {
                Ok(()) => {
                    self.project_path = None;
                    self.saved_snapshot = None;
                    self.status = "Recovered project; use Save As".into();
                }
                Err(e) => self.status = e,
            },
            Err(e) => self.status = e.to_string(),
        }
    }
    pub(super) fn dirty(&self) -> bool {
        serde_json::to_vec(&self.project_data()).ok() != self.saved_snapshot
    }
    pub(super) fn confirm_replace(&self) -> bool {
        (!self.media.busy() && !self.dirty())
            || rfd::MessageDialog::new()
                .set_title("Unsaved project")
                .set_description("Discard unsaved changes? Save your project first if needed.")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }
    pub(super) fn new_project(&mut self) {
        if !self.confirm_replace() {
            return;
        }
        let p = ProjectFile::empty();
        match self.restore_project(p, std::path::Path::new("Untitled.flrust")) {
            Ok(()) => {
                self.project_path = None;
                self.saved_snapshot = serde_json::to_vec(&self.project_data()).ok();
                self.status = "New project".into();
            }
            Err(e) => self.status = e,
        }
    }
    pub(super) fn open_project(&mut self) {
        if !self.confirm_replace() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("FL Rust project", &["flrust"])
            .pick_file()
        else {
            return;
        };
        let result = storage::read(&path);
        match result {
            Ok(p) => match self.restore_project(p, &path) {
                Ok(()) => {
                    self.project_path = Some(path);
                    self.saved_snapshot = serde_json::to_vec(&self.project_data()).ok();
                }
                Err(e) => self.status = format!("Open failed: {e}"),
            },
            Err(e) => self.status = format!("Open failed: {e}"),
        }
    }
    pub(super) fn restore_project(
        &mut self,
        mut p: ProjectFile,
        path: &std::path::Path,
    ) -> Result<(), String> {
        if [p.drums.len(), p.pitch.len(), p.muted.len(), p.solo.len()]
            .iter()
            .any(|&n| n != 0 && n != 32)
            || p.drums.iter().flatten().any(|&d| d >= 4)
            || p.pitch.iter().any(|v| !(-24.0..=24.0).contains(v))
        {
            return Err("Invalid channel metadata".into());
        }
        fl_rust_audio::plugin_host::project::validate(&p.plugins).map_err(str::to_owned)?;
        if p.session_slots.iter().flatten().flatten().any(|&i|i>=p.patterns.len()){return Err("Invalid session slot".into());}
        if !p.session_quant.is_finite() || !(0.25..=64.0).contains(&p.session_quant) { return Err("Invalid Session launch quantization".into()); }
        if p.format_version != 1
            || !(20.0..=300.0).contains(&p.bpm)
            || p.patterns.is_empty()
            || p.patterns.len() > 64
            || p.pattern_names.len() != p.patterns.len()
            || p.pattern_id >= p.patterns.len()
            || p.clips.len() > 128
            || [
                p.names.len(),
                p.active.len(),
                p.gain.len(),
                p.pan.len(),
                p.routing.len(),
                p.synths.len(),
                p.sampler.len(),
                p.sample_paths.len(),
            ]
            .iter()
            .any(|&n| n != 32)
            || p.mixer.len() != 33
            || p.effects.len() != 33
            || p.effects.iter().any(|r| r.len() != 8 && r.len() != 10)
        {
            return Err("Invalid project dimensions or version".into());
        }
        let mut bank = Vec::new();
        for src in &p.patterns {
            if ![16, 32, 64].contains(&src.steps)
                || src.triggers.len() != 32
                || src.notes.len() != 32
                || src.triggers.iter().any(|r| r.len() != 64)
                || src.notes.iter().any(|r| {
                    r.len() > 128
                        || r.iter().any(|n| {
                            n.key > 127
                                || n.step >= src.steps
                                || n.length == 0
                                || n.length > src.steps
                                || !(0.0..=1.0).contains(&n.velocity)
                        })
                })
            {
                return Err("Invalid pattern".into());
            }
            let mut pat = Pattern::default();
            pat.steps = src.steps;
            for ch in 0..32 {
                pat.triggers[ch].copy_from_slice(&src.triggers[ch]);
                for (i, n) in src.notes[ch].iter().enumerate() {
                    pat.notes[ch][i] = Some(*n);
                }
            }
            bank.push(pat);
        }
        if p.clips
            .iter()
            .any(|c| c.pattern >= bank.len() || !c.valid_for(bank[c.pattern].steps))
        {
            return Err("Invalid playlist clip".into());
        }
        let mut engine = Box::new(Engine::new(self.meter.rate.load(Ordering::Relaxed), p.bpm));
        engine.enable_parameter_smoothing(true);
        if !engine.swap_automation(p.automation.clone()).is_empty(){return Err("Invalid automation".into());}
        if !engine.set_tempo_map(p.tempo_map.iter().map(|t| (t.step, t.bpm)).collect()) {
            return Err("Invalid tempo map".into());
        }
        for file in p.sample_paths.iter_mut().flatten() {
            if file.is_relative() {
                *file = path
                    .parent()
                    .unwrap_or(std::path::Path::new("."))
                    .join(&*file);
            }
        }
        let mut waves = std::array::from_fn(|_| Vec::new());
        let mut info = [(0, 0); 32];
        let mut missing = 0;
        restore_sends(&mut engine, &p)?;
        for ch in 0..32 {
            engine.set_channel_active(ch, p.active[ch]);
            if !engine.route(ch, p.routing[ch]) {
                return Err("Invalid routing".into());
            }
            if p.active[ch] {
                if !engine.set_gain(ch, p.gain[ch])
                    || !engine.set_pan(ch, p.pan[ch])
                    || !engine.set_sampler(ch, p.sampler[ch])
                    || !engine.set_synth(ch, p.synths[ch])
                {
                    return Err("Invalid channel parameters".into());
                }
                engine.set_pitch(ch, p.pitch.get(ch).copied().unwrap_or(0.0));
                engine.set_mute(ch, p.muted.get(ch).copied().unwrap_or(false));
                engine.set_solo(ch, p.solo.get(ch).copied().unwrap_or(false));
                if let Some(kind) = p.drums.get(ch).copied().flatten() {
                    let s = drum(kind);
                    waves[ch] = waveform(&s);
                    info[ch] = (s.frames.len(), s.rate);
                    engine.set_sample(ch, s);
                } else if let Some(file) = &p.sample_paths[ch] {
                    match Sample::load(file) {
                        Ok(s) => {
                            waves[ch] = waveform(&s);
                            info[ch] = (s.frames.len(), s.rate);
                            engine.set_sample(ch, s);
                        }
                        Err(_) => missing += 1,
                    }
                }
            }
        }
        for row in &mut p.effects {
            row.resize(10, Fx::default());
        }
        for bus in 0..33 {
            if !engine.set_mixer(bus, p.mixer[bus]) {
                return Err("Invalid mixer".into());
            }
            for slot in 0..10 {
                if !engine.set_fx(bus, slot, p.effects[bus][slot]) {
                    return Err("Invalid effect".into());
                }
            }
        }
        for (i, pat) in bank.iter().enumerate() {
            if !engine.store_pattern(i, *pat) {
                return Err("Invalid pattern bank".into());
            }
        }
        let mut clips = [None; 128];
        for (i, c) in p.clips.iter().enumerate() {
            clips[i] = Some(*c);
        }
        if !engine.set_arrangement(clips) || !engine.select_pattern(p.pattern_id) {
            return Err("Invalid arrangement".into());
        }
        if p.audio.len() > 128
            || p.audio
                .iter()
                .any(|r| !r.clip.valid() || r.path.as_os_str().is_empty())
        {
            return Err("Invalid audio clip".into());
        }
        engine.stop();
        engine.set_loop(true);
        engine.set_song(!p.audio.is_empty());
        if !self.send(Command::Restore(engine)) {
            return Err("Audio command queue unavailable".into());
        }
        self.disconnect_midi();
        self.media = media::Media::restore(p.audio, path);
        self.tempo_map = p.tempo_map;
        self.plugin_manager.assignments=p.plugins;
        self.session_slots=p.session_slots;
        self.session_quant=p.session_quant;
        self.automation=p.automation;
        self.bpm = p.bpm;
        self.refresh_timeline();
        self.bank = bank;
        self.pattern_names = p.pattern_names;
        self.pattern_id = p.pattern_id;
        self.steps = self.bank[self.pattern_id].steps;
        self.pattern = self.bank[self.pattern_id].triggers;
        self.notes = std::array::from_fn(|ch| {
            self.bank[self.pattern_id].notes[ch].iter().flatten().copied().collect()
        });
        self.clips = p.clips;
        self.names = p.names.try_into().unwrap();
        self.active.copy_from_slice(&p.active);
        self.gain.copy_from_slice(&p.gain);
        self.pan.copy_from_slice(&p.pan);
        self.pre_masks =
            std::array::from_fn(|i| p.pre_masks.get(i).copied().unwrap_or(0) & !(1u32 << i));
        self.solo_safe = std::array::from_fn(|i| p.solo_safe.get(i).copied().unwrap_or(false));
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.bus_groups = std::array::from_fn(|i| p.bus_groups.get(i).copied().unwrap_or(0).min(8));
        self.bus_names = std::array::from_fn(|i| {
            p.bus_names
                .get(i)
                .cloned()
                .unwrap_or_else(|| format!("Insert {}", i + 1))
        });
        self.bus_colors =
            std::array::from_fn(|i| p.bus_colors.get(i).copied().unwrap_or([100, 145, 110]));
        self.routing.copy_from_slice(&p.routing);
        self.sends = std::array::from_fn(|i| p.sends.get(i).copied().unwrap_or([0.0; 32]));
        self.direct = std::array::from_fn(|i| p.direct.get(i).copied().unwrap_or(true));
        self.mixer.copy_from_slice(&p.mixer);
        for bus in 0..33 {
            self.effects[bus].copy_from_slice(&p.effects[bus]);
        }
        self.synths.copy_from_slice(&p.synths);
        self.settings.copy_from_slice(&p.sampler);
        self.sample_paths = p.sample_paths.try_into().unwrap();
        self.waves = waves;
        self.info = info;
        self.drums = std::array::from_fn(|i| p.drums.get(i).copied().flatten());
        self.pitch = std::array::from_fn(|i| p.pitch.get(i).copied().unwrap_or(0.0));
        self.muted = std::array::from_fn(|i| p.muted.get(i).copied().unwrap_or(false));
        self.solo = std::array::from_fn(|i| p.solo.get(i).copied().unwrap_or(false));
        self.song = !self.media.items.is_empty();
        self.looping = true;
        self.selected = self.active.iter().position(|v| *v).unwrap_or(0);

        self.multi.clear();
        self.note_selected = None;
        self.note_drag = None;
        self.clip_drag = None;
        self.playlist_selected_clip = None;
        self.playlist_clip_clipboard = None;
        self.piano_cursor_step = 0;
        self.status = format!("Project loaded; missing samples: {missing}");
        Ok(())
    }
}


#[derive(Clone, Default)]
pub(super) struct ProjectHealthReport {
    pub(super) checked: usize,
    pub(super) missing: Vec<String>,
}

impl Studio {
    pub(super) fn inspect_project_assets(&mut self) {
        let project = self.project_data();
        let mut report = ProjectHealthReport::default();

        for (channel, path) in project.sample_paths.iter().enumerate() {
            if let Some(path) = path {
                report.checked += 1;
                if !path.is_file() {
                    report.missing.push(format!(
                        "Channel {} sample: {}",
                        channel + 1,
                        path.display()
                    ));
                }
            }
        }
        for (index, region) in project.audio.iter().enumerate() {
            report.checked += 1;
            if !region.path.is_file() {
                report.missing.push(format!(
                    "Playlist audio {}: {}",
                    index + 1,
                    region.path.display()
                ));
            }
        }
        for assignment in &project.plugins {
            report.checked += 1;
            if !assignment.path.exists() {
                report.missing.push(format!(
                    "CLAP plugin {}: {}",
                    assignment.plugin_id,
                    assignment.path.display()
                ));
            }
        }
        self.project_health = Some(report);
    }

    pub(super) fn project_health_window(&mut self, ctx: &egui::Context) {
        let Some(report) = self.project_health.clone() else {
            return;
        };
        let mut open = true;
        egui::Window::new(tr(
            self.russian,
            "Project asset check",
            "Проверка ресурсов проекта",
        ))
        .open(&mut open)
        .default_size([620.0, 360.0])
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "{}: {}",
                    tr(self.russian, "References checked", "Проверено ресурсов"),
                    report.checked
                ));
                ui.separator();
                if report.missing.is_empty() {
                    ui.colored_label(
                        egui::Color32::LIGHT_GREEN,
                        tr(self.russian, "All linked assets found", "Все связанные ресурсы найдены"),
                    );
                } else {
                    ui.colored_label(
                        egui::Color32::LIGHT_RED,
                        format!(
                            "{} {}",
                            report.missing.len(),
                            tr(self.russian, "missing", "отсутствует")
                        ),
                    );
                }
            });
            ui.separator();
            if report.missing.is_empty() {
                ui.label(tr(
                    self.russian,
                    "This project is ready to open with its linked media and plugin files.",
                    "Все связанные аудиофайлы и файлы плагинов доступны.",
                ));
            } else {
                ui.label(tr(
                    self.russian,
                    "These files could not be found. Relink or restore them before playback or export.",
                    "Эти файлы не найдены. Восстановите их или перепривяжите перед воспроизведением и экспортом.",
                ));
                egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
                    for item in &report.missing {
                        ui.label(item);
                    }
                });
            }
            ui.separator();
            ui.small(tr(
                self.russian,
                "CLAP plug-in binaries are external dependencies and are not copied when collecting project assets.",
                "Файлы CLAP-плагинов остаются внешними зависимостями и не копируются при сборе ресурсов проекта.",
            ));
        });
        if !open {
            self.project_health = None;
        }
    }

    pub(super) fn collect_project_with_assets(&mut self) {
        if self.media.busy() {
            self.status = tr(
                self.russian,
                "Wait for media import to finish before collecting the project.",
                "Дождитесь завершения импорта аудио перед сбором проекта.",
            )
            .into();
            return;
        }
        let Some(mut destination) = rfd::FileDialog::new()
            .add_filter("FL Rust project", &["flrust"])
            .set_file_name("Project.flrust")
            .save_file()
        else {
            return;
        };
        if !destination
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("flrust"))
        {
            destination.set_extension("flrust");
        }
        if destination.exists()
            && rfd::MessageDialog::new()
                .set_title("Replace project?")
                .set_description(format!("Replace {}?", destination.display()))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
        {
            return;
        }

        let (project, assets_dir, copied) =
            match copy_project_assets(self.project_data(), &destination) {
                Ok(result) => result,
                Err(error) => {
                    self.status = format!("Collect project failed: {error}");
                    return;
                }
            };
        let saved_project = project.clone();
        match storage::write(&destination, project, true) {
            Ok(()) => {
                let parent = destination
                    .parent()
                    .unwrap_or(std::path::Path::new("."))
                    .to_owned();

                // Rebase the live project onto the copied assets as well. This prevents
                // a later ordinary Save from writing the old external source paths back.
                self.sample_paths = std::array::from_fn(|channel| {
                    saved_project
                        .sample_paths
                        .get(channel)
                        .and_then(Option::as_ref)
                        .map(|path| if path.is_absolute() { path.clone() } else { parent.join(path) })
                });

                let old_items = self.media.items.clone();
                let old_sources = std::mem::take(&mut self.media.sources);
                let mut new_audio = saved_project.audio.clone();
                let mut new_sources = std::collections::HashMap::new();
                for (old, new) in old_items.iter().zip(new_audio.iter_mut()) {
                    if new.path.is_relative() {
                        new.path = parent.join(&new.path);
                    }
                    if let Some(source) = old_sources.get(&old.path) {
                        new_sources.insert(new.path.clone(), source.clone());
                    }
                }
                self.media.sources = new_sources;
                self.media.replace(new_audio);

                self.project_path = Some(destination.clone());
                self.saved_snapshot = serde_json::to_vec(&self.project_data()).ok();
                self.status = if let Some(folder) = assets_dir {
                    format!(
                        "Portable project saved: {} ({} unique media files in {})",
                        destination.display(),
                        copied,
                        folder.display()
                    )
                } else {
                    format!("Project saved: {} (no external media files)", destination.display())
                };
            }
            Err(error) => {
                if let Some(folder) = assets_dir {
                    let _ = std::fs::remove_dir_all(folder);
                }
                self.status = format!("Collect project failed: {error}");
            }
        }
    }
}

/// Copy all sampler and Playlist source files beside a new project file.
/// Duplicate references share one copied file; CLAP binaries remain external.
fn copy_project_assets(
    mut project: ProjectFile,
    destination: &std::path::Path,
) -> Result<(ProjectFile, Option<std::path::PathBuf>, usize), String> {
    use std::collections::{HashMap, HashSet};
    use std::path::{Path, PathBuf};

    let mut sources = Vec::<PathBuf>::new();
    sources.extend(project.sample_paths.iter().flatten().cloned());
    sources.extend(project.audio.iter().map(|region| region.path.clone()));

    let mut canonical_to_name = HashMap::<PathBuf, String>::new();
    let mut used_names = HashSet::<String>::new();
    let mut copies = Vec::<(PathBuf, String)>::new();

    for source in sources {
        let canonical = std::fs::canonicalize(&source)
            .map_err(|error| format!("{}: {error}", source.display()))?;
        if !canonical.is_file() {
            return Err(format!("Not a regular media file: {}", source.display()));
        }
        if canonical_to_name.contains_key(&canonical) {
            continue;
        }
        let file_name = unique_media_filename(&canonical, &mut used_names);
        canonical_to_name.insert(canonical.clone(), file_name.clone());
        copies.push((canonical, file_name));
    }

    if copies.is_empty() {
        return Ok((project, None, 0));
    }

    let parent = destination.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let stem = destination
        .file_stem()
        .and_then(|value| value.to_str())
        .filter(|value| !value.trim().is_empty())
        .unwrap_or("Project");
    let base_folder = format!("{}_assets", safe_folder_name(stem));
    let mut suffix = 1usize;
    let (assets_dir, folder_name) = loop {
        let name = if suffix == 1 {
            base_folder.clone()
        } else {
            format!("{base_folder}_{suffix}")
        };
        let path = parent.join(&name);
        match std::fs::create_dir(&path) {
            Ok(()) => break (path, name),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                suffix += 1;
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    };

    let copy_result = (|| -> Result<(), String> {
        for (source, name) in &copies {
            std::fs::copy(source, assets_dir.join(name)).map_err(|error| {
                format!("Copy {} failed: {error}", source.display())
            })?;
        }

        let rewrite = |path: &mut PathBuf| -> Result<(), String> {
            let canonical = std::fs::canonicalize(&*path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let name = canonical_to_name
                .get(&canonical)
                .ok_or_else(|| format!("Media reference was not collected: {}", path.display()))?;
            *path = Path::new(&folder_name).join(name);
            Ok(())
        };

        for path in project.sample_paths.iter_mut().flatten() {
            rewrite(path)?;
        }
        for region in &mut project.audio {
            rewrite(&mut region.path)?;
        }
        Ok(())
    })();

    if let Err(error) = copy_result {
        let _ = std::fs::remove_dir_all(&assets_dir);
        return Err(error);
    }

    Ok((project, Some(assets_dir), copies.len()))
}

fn unique_media_filename(
    path: &std::path::Path,
    used: &mut std::collections::HashSet<String>,
) -> String {
    let name = path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "media.bin".into());
    let stem = path
        .file_stem()
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "media".into());
    let extension = path
        .extension()
        .map(|value| value.to_string_lossy().into_owned())
        .filter(|value| !value.is_empty());

    let mut candidate = name;
    let mut index = 2usize;
    loop {
        if used.insert(candidate.to_lowercase()) {
            return candidate;
        }
        candidate = match &extension {
            Some(extension) => format!("{stem} ({index}).{extension}"),
            None => format!("{stem} ({index})"),
        };
        index += 1;
    }
}

fn safe_folder_name(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else if character.is_whitespace() {
                '_'
            } else {
                '_'
            }
        })
        .collect();
    let cleaned = cleaned.trim_matches('_');
    if cleaned.is_empty() {
        "Project".into()
    } else {
        cleaned.chars().take(64).collect()
    }
}

#[cfg(test)]
mod project_asset_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn collects_and_deduplicates_sampler_and_playlist_sources() {
        let directory = tempfile::tempdir().unwrap();
        let source = directory.path().join("loop.wav");
        std::fs::write(&source, b"test media bytes").unwrap();

        let mut project = ProjectFile::empty();
        project.sample_paths[0] = Some(source.clone());
        project.audio.push(media::Region {
            path: source.clone(),
            clip: fl_rust_audio::audio_clip::AudioClip {
                start: 0.0,
                length: 4.0,
                offset: 0.0,
                track: 0,
                bus: 0,
                gain: 1.0,
                pan: 0.0,
                fade_in: 0.0,
                fade_out: 0.0,
            },
        });

        let destination = directory.path().join("Song.flrust");
        let (collected, assets_dir, count) =
            copy_project_assets(project, &destination).unwrap();
        assert_eq!(count, 1);
        let assets_dir = assets_dir.unwrap();
        assert!(assets_dir.join("loop.wav").is_file());
        assert_eq!(collected.sample_paths[0].as_deref(), Some(Path::new("Song_assets/loop.wav")));
        assert_eq!(collected.audio[0].path, Path::new("Song_assets/loop.wav"));
    }

    #[test]
    fn preserves_same_named_files_from_different_directories() {
        let directory = tempfile::tempdir().unwrap();
        let a = directory.path().join("a");
        let b = directory.path().join("b");
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::write(a.join("take.wav"), b"one").unwrap();
        std::fs::write(b.join("take.wav"), b"two").unwrap();

        let mut project = ProjectFile::empty();
        project.sample_paths[0] = Some(a.join("take.wav"));
        project.sample_paths[1] = Some(b.join("take.wav"));
        let (collected, assets_dir, count) =
            copy_project_assets(project, &directory.path().join("Song.flrust")).unwrap();
        assert_eq!(count, 2);
        let assets_dir = assets_dir.unwrap();
        assert_ne!(collected.sample_paths[0], collected.sample_paths[1]);
        assert_eq!(std::fs::read(assets_dir.join("take.wav")).unwrap(), b"one");
        assert_eq!(std::fs::read(assets_dir.join("take (2).wav")).unwrap(), b"two");
    }

    #[test]
    fn missing_source_aborts_without_creating_asset_folder() {
        let directory = tempfile::tempdir().unwrap();
        let mut project = ProjectFile::empty();
        project.sample_paths[0] = Some(directory.path().join("missing.wav"));
        assert!(
            copy_project_assets(project, &directory.path().join("Song.flrust")).is_err()
        );
        assert!(!directory.path().join("Song_assets").exists());
    }
}
