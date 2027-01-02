use super::*;

fn note_name(key: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[(key % 12) as usize], key / 12 - 1)
}

impl eframe::App for Studio {
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(
            storage,
            "workspace_v1",
            &Workspace {
                shortcuts: self.shortcuts,
                audio_preferences: self.audio_preferences.clone(),
                language_chosen: self.language_chosen,
                reduced_motion: self.reduced_motion,
                russian: self.russian,
                theme: self.theme,
                midi_filter: self.midi_filter,
                midi_fixed_route: self.midi_fixed_route,
                midi_route: self.midi_route,
                mixer_docked: self.mixer_docked,
                piano_docked: self.piano_docked,
                workspace_tab: self.workspace_tab,
                rack_docked: self.rack_docked,
                rack_compact: self.rack_compact,
                piano_max: self.piano_max,
                rack_pin: self.rack_pin,
                mixer_pin: self.mixer_pin,
                browser_favorites: self.browser_favorites.clone(),
                folder: self.folder.clone(),
                zoom: self.zoom,
                low: self.low_performance,
                browser: self.browser,
                rack: self.rack_open,
                piano: self.piano_open,
                mixer: self.mixer_open,
                synth: self.synth_open,
            },
        );
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll_preview();
        self.poll_audio(ctx);
        self.poll_midi();
        if self.midi_connection.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(8));
        }
        while let Ok(sample) = self.retired.pop() {
            drop(sample);
        }
        if self.last_backup.elapsed().as_secs() >= 120 {
            self.last_backup = std::time::Instant::now();
            if self.dirty() {
                let path = self
                    .project_path
                    .as_ref()
                    .map(|p| p.with_extension("autosave.flrust"))
                    .unwrap_or_else(recovery_path);
                if let Err(e) = storage::write(&path, self.project_data(), false) {
                    self.status = format!("Autosave failed: {e}");
                }
            }
        }
        if self.resource_at.elapsed().as_secs() >= 1 {
            self.resource_at = std::time::Instant::now();
            if let Ok(pid) = sysinfo::get_current_pid() {
                self.resources
                    .refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid]), true);
                if let Some(p) = self.resources.process(pid) {
                    self.cpu_percent = p.cpu_usage();
                    self.ram_bytes = p.memory();
                }
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        self.shortcuts(ctx);
        self.menu_bar(ctx);
        self.transport(ctx);
        self.browser_panel(ctx);
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(status_text(self.russian, &self.status));
                ui.separator();
                ui.label(format!("CPU {:.1}% (one core = 100%)", self.cpu_percent));
                ui.label(format!("RAM {:.1} MiB", self.ram_bytes as f64 / 1048576.0));
                let load = f32::from_bits(self.meter.dsp_load.load(Ordering::Relaxed));
                ui.label(format!("DSP {:.1}%", load));
                let overruns = self.meter.deadline_overruns.load(Ordering::Relaxed);
                let errors = self.meter.driver_errors.load(Ordering::Relaxed);
                if load >= 100.0 || errors > 0 {
                    ui.colored_label(
                        egui::Color32::LIGHT_RED,
                        tr(
                            self.russian,
                            "Audio overload / error",
                            "Перегрузка / ошибка аудио",
                        ),
                    );
                }
                ui.label(format!(
                    "{}: {}",
                    tr(self.russian, "Overruns", "Превышения срока"),
                    overruns
                ));
            });
        });
        let mut rack_open = self.rack_open;
        if rack_open && !self.rack_docked {
            egui::Window::new("Channel Rack")
                .open(&mut rack_open)
                .movable(!self.rack_pin)
                .resizable(true)
                .min_width(360.0)
                .default_size([900.0, 540.0])
                .show(ctx, |ui| self.rack_ui(ui));
        }
        self.rack_open = rack_open;
        self.synth_editor(ctx);

        if !self.language_chosen {
            egui::Window::new("Language / Язык")
                .id(egui::Id::new("first_language"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    if ui.button("English").clicked() {
                        self.russian = false;
                        self.language_chosen = true;
                    }
                    if ui.button("Русский").clicked() {
                        self.russian = true;
                        self.language_chosen = true;
                    }
                });
        }
        self.settings_window(ctx);
        self.audio_editor_window(ctx);
        self.automation_window(ctx);
        self.session_tools(ctx);
        self.recording_window(ctx);
        self.exporter_window(ctx);
        self.project_health_window(ctx);
        let mut mixer_open = self.mixer_open;
        if mixer_open && !self.mixer_docked {
            egui::Window::new("Mixer")
                .open(&mut mixer_open)
                .movable(!self.mixer_pin)
                .resizable(true)
                .min_width(360.0)
                .default_size([1050.0, 480.0])
                .show(ctx, |ui| self.mixer_ui(ui));
        }
        self.mixer_open = mixer_open;
        self.effect_editor(ctx);
        egui::SidePanel::left("pattern_bank")
            .default_width(190.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.heading(tr(self.russian, "Patterns", "Паттерны"));
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("+ New").on_hover_text("Create an empty pattern").clicked() {
                        self.create_pattern();
                    }
                    if ui.small_button("Duplicate").clicked() {
                        self.duplicate_pattern();
                    }
                    if ui.small_button("Delete").clicked() {
                        self.delete_pattern(self.pattern_id);
                    }
                });
                ui.label(format!("{} / 64", self.bank.len()));
                if let Some(name) = self.pattern_names.get_mut(self.pattern_id) {
                    ui.label(tr(self.russian, "Pattern name", "Название паттерна"));
                    ui.text_edit_singleline(name);
                }
                if ui.button(tr(self.russian, "Open Piano Roll", "Открыть Piano Roll")).clicked() {
                    self.open_piano_roll();
                }
                ui.separator();
                let mut selected = None;
                let mut open_roll = false;
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for i in 0..self.bank.len() {
                        let label = format!("{:02}  {}", i + 1, self.pattern_names[i]);
                        let response = ui.selectable_label(i == self.pattern_id, label);
                        if response.double_clicked() {
                            selected = Some(i);
                            open_roll = true;
                        } else if response.clicked() {
                            selected = Some(i);
                        }
                    }
                });
                if let Some(id) = selected {
                    self.choose_pattern(id);
                    if open_roll { self.open_piano_roll(); }
                }
            });
        egui::SidePanel::right("studio_inspector")
            .default_width(286.0)
            .min_width(248.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(tr(self.russian, "Inspector", "Инспектор"));
                    ui.label(egui::RichText::new("●").color(egui::Color32::LIGHT_GREEN));
                });
                ui.separator();
                let total_notes = self.notes.iter().map(Vec::len).sum::<usize>();
                let active_channels = self.active.iter().filter(|&&active| active).count();
                ui.group(|ui| {
                    ui.label(egui::RichText::new(self.pattern_names.get(self.pattern_id).map(String::as_str).unwrap_or("Pattern")).strong());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} steps", self.steps));
                        ui.label(format!("{} notes", total_notes));
                        ui.label(format!("{} channels", active_channels));
                    });
                    ui.small(format!("{:.1} BPM · {} patterns · {} clips", self.bpm, self.bank.len(), self.clips.len()));
                    ui.horizontal(|ui| {
                        if ui.button("Open Piano Roll").clicked() { self.open_piano_roll(); }
                        if ui.button("New pattern").clicked() { self.create_pattern(); }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if let Some((note_ch, note_index, mut note)) = self.note_selected
                        .and_then(|(channel, index)| self.notes.get(channel).and_then(|notes| notes.get(index)).copied().map(|note| (channel, index, note)))
                    {
                        let mut changed = false;
                        ui.group(|ui| {
                            ui.label(egui::RichText::new("Selected note").strong());
                            ui.label(format!("{} · channel {}", note_name(note.key), note_ch + 1));
                            changed |= ui.add(egui::DragValue::new(&mut note.key).range(21..=108).prefix("Pitch ")).changed();
                            changed |= ui.add(egui::DragValue::new(&mut note.step).range(0..=self.steps.saturating_sub(1)).prefix("Start ")).changed();
                            let max_length = self.steps.saturating_sub(note.step).max(1);
                            changed |= ui.add(egui::DragValue::new(&mut note.length).range(1..=max_length).prefix("Length ")).changed();
                            changed |= ui.add(egui::Slider::new(&mut note.velocity, 0.0..=1.0).text("Velocity")).changed();
                            ui.horizontal(|ui| {
                                if ui.button("−1 step").clicked() {
                                    note.step = note.step.saturating_sub(1);
                                    changed = true;
                                }
                                if ui.button("+1 step").clicked() {
                                    note.step = (note.step + 1).min(self.steps.saturating_sub(note.length));
                                    changed = true;
                                }
                            });
                        });
                        if changed {
                            note.length = note.length.min(self.steps.saturating_sub(note.step)).max(1);
                            let mut notes = self.notes[note_ch].clone();
                            if note_index < notes.len() {
                                notes[note_index] = note;
                                self.commit_notes(note_ch, notes);
                            }
                        }
                        ui.separator();
                    }
                    egui::CollapsingHeader::new(tr(self.russian, "Selected clip", "Выбранный клип")).default_open(true).show(ui, |ui| {
                    if let Some(index) = self.playlist_selected_clip.filter(|&i| i < self.clips.len()) {
                        let mut clip = self.clips[index];
                        let pattern_steps = self.bank[clip.pattern].steps;
                        let mut start = clip.start;
                        let mut length = clip.effective_length(pattern_steps);
                        let mut offset = clip.offset;
                        let mut changed = false;
                        ui.label(self.pattern_names[clip.pattern].as_str());
                        changed |= ui.add(egui::DragValue::new(&mut start).range(0..=4095).prefix("Start ")).changed();
                        let max_length = 4096usize.saturating_sub(start).max(1);
                        changed |= ui.add(egui::DragValue::new(&mut length).range(1..=max_length).prefix("Length ")).changed();
                        changed |= ui.add(egui::DragValue::new(&mut offset).range(0..=pattern_steps.saturating_sub(1)).prefix("Source ")).changed();
                        let reset_crop = ui.button(tr(self.russian, "Reset crop", "Сбросить обрезку")).clicked();
                        if reset_crop { offset = 0; length = pattern_steps; changed = true; }
                        if changed {
                            clip.start = start.min(4095);
                            clip.offset = offset.min(pattern_steps.saturating_sub(1));
                            clip.length = if clip.offset == 0 && length == pattern_steps { 0 } else { length };
                            let mut clips = self.clips.clone();
                            clips[index] = clip;
                            self.commit_clips(clips);
                        }
                        ui.small(format!("Visible {} steps · source pattern {} steps", clip.effective_length(pattern_steps), pattern_steps));
                        ui.horizontal(|ui| {
                            if ui.button("← Bar").clicked() && clip.start >= 16 {
                                clip.start -= 16;
                                let mut clips = self.clips.clone(); clips[index] = clip; self.commit_clips(clips);
                            }
                            if ui.button("Bar →").clicked() && clip.start + clip.effective_length(pattern_steps) + 16 <= 4096 {
                                clip.start += 16;
                                let mut clips = self.clips.clone(); clips[index] = clip; self.commit_clips(clips);
                            }
                        });
                        if ui.button(tr(self.russian, "Open Piano Roll", "Открыть Piano Roll")).clicked() {
                            self.choose_pattern(clip.pattern); self.open_piano_roll();
                        }
                    } else {
                        ui.label(tr(self.russian, "Select a Playlist clip to edit its position, length and crop.", "Выберите клип в Playlist, чтобы менять позицию, длину и обрезку."));
                    }
                });
                ui.separator();
                egui::CollapsingHeader::new(tr(self.russian, "Pattern", "Паттерн")).default_open(true).show(ui, |ui| {
                    ui.label(self.pattern_names[self.pattern_id].as_str());
                    ui.horizontal_wrapped(|ui| {
                        for steps in [16, 32, 64] {
                            if ui.selectable_label(self.steps == steps, format!("{steps} steps")).clicked() {
                                self.set_pattern_steps(steps);
                            }
                        }
                    });
                    ui.label(format!("{} notes · {} active channels", self.notes.iter().map(Vec::len).sum::<usize>(), self.active.iter().filter(|&&v| v).count()));
                    ui.horizontal(|ui| {
                        if ui.button("Duplicate").clicked() { self.duplicate_pattern(); }
                        if ui.button("New").clicked() { self.create_pattern(); }
                    });
                    if ui.button(tr(self.russian, "Open Piano Roll", "Открыть Piano Roll")).clicked() { self.open_piano_roll(); }
                });
                ui.separator();
                egui::CollapsingHeader::new(tr(self.russian, "Selected channel", "Выбранный канал")).default_open(true).show(ui, |ui| {
                    let ch = self.selected.min(31);
                    ui.label(self.names[ch].as_str());
                    let mut active = self.active[ch];
                    if ui.checkbox(&mut active, tr(self.russian, "Enabled", "Включён")).changed() && self.send(Command::Active(ch, active)) {
                        self.active[ch] = active;
                    }
                    let mut gain = self.gain[ch];
                    if ui.add(egui::Slider::new(&mut gain, 0.0..=2.0).text("Gain")).changed() && self.send(Command::Gain(ch, gain)) {
                        self.gain[ch] = gain;
                    }
                    let mut pan = self.pan[ch];
                    if ui.add(egui::Slider::new(&mut pan, -1.0..=1.0).text("Pan")).changed() && self.send(Command::Pan(ch, pan)) {
                        self.pan[ch] = pan;
                    }
                    let mut muted = self.muted[ch];
                    if ui.checkbox(&mut muted, tr(self.russian, "Mute", "Без звука")).changed() && self.send(Command::Mute(ch, muted)) {
                        self.muted[ch] = muted;
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Piano Roll").clicked() { self.open_piano_roll(); }
                        if ui.button("Mixer").clicked() { self.mixer_open = true; }
                    });
                });
                ui.separator();
                egui::CollapsingHeader::new(tr(self.russian, "Workspace", "Рабочая область")).default_open(false).show(ui, |ui| {
                    if ui.button("Channel Rack").clicked() { self.rack_open = true; }
                    if ui.button("Browser").clicked() { self.browser = !self.browser; }
                    if ui.button("Automation").clicked() { self.automation_open = true; }
                    if ui.button("Session Launcher").clicked() { self.session_open = true; }
                });
                ui.separator();
                ui.small(format!("{} patterns · {} clips · {} audio regions", self.bank.len(), self.clips.len(), self.media.items.len()));
                });
            });
        if self.rack_open && self.rack_docked {
            egui::TopBottomPanel::bottom("docked_channel_rack")
                .resizable(true)
                .default_height(260.0)
                .min_height(100.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.heading("Channel Rack");
                        if ui.button("Close").clicked() {
                            self.rack_open = false;
                        }
                    });
                    self.rack_ui(ui);
                });
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.workspace_tab, 0, "Playlist");
                if self.piano_open && self.piano_docked {
                    ui.selectable_value(&mut self.workspace_tab, 1, "Piano Roll");
                }
                if self.mixer_open && self.mixer_docked {
                    ui.selectable_value(&mut self.workspace_tab, 2, "Mixer");
                }
            });
            if self.workspace_tab == 1 && self.piano_open && self.piano_docked {
                self.piano_ui(ui);
                return;
            }
            if self.workspace_tab == 2 && self.mixer_open && self.mixer_docked {
                self.mixer_ui(ui);
                return;
            }
            self.workspace_tab = 0;
            self.playlist_ui(ui);
        });
        let mut open = self.piano_open;
        if open && !self.piano_docked {
            let mut window = egui::Window::new("Piano Roll")
                .open(&mut open)
                .default_size([1100.0, 680.0])
                .resizable(true)
                .min_width(420.0);
            if self.piano_max {
                let rect = ctx.available_rect().shrink(8.0);
                window = window
                    .fixed_pos(rect.min)
                    .fixed_size(rect.size())
                    .movable(false)
                    .resizable(false);
            }
            window.show(ctx, |ui| {
                self.piano_ui(ui);
            });
        }
        self.piano_open = open;
        ctx.request_repaint_after(std::time::Duration::from_millis(
            if self.low_performance || self.reduced_motion {
                if self.meter.step.load(Ordering::Relaxed) == 0 {
                    500
                } else {
                    150
                }
            } else if self.meter.step.load(Ordering::Relaxed) == 0 {
                250
            } else {
                33
            },
        ));
    }
}
