use super::*;
impl Studio {
    pub(super) fn transport(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("transport").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for song in [false, true] {
                    if ui
                        .selectable_label(self.song == song, if song { "SONG" } else { "PAT" })
                        .clicked()
                        && self.save_pattern()
                        && self.send(Command::Song(song))
                    {
                        self.song = song;
                    }
                }
                if toolbar_icon(ui, 0, self.transport_playing, "Play (Space)").clicked()
                    && self.save_pattern()
                    && self.send(Command::Play)
                {
                    self.transport_playing = true;
                }
                if toolbar_icon(ui, 1, false, "Stop (Space / Esc)").clicked()
                    && self.send(Command::Stop)
                {
                    self.transport_playing = false;
                }
                if ui
                    .selectable_label(self.midi_record, "REC")
                    .on_hover_text("Record MIDI notes")
                    .clicked()
                {
                    self.midi_record = !self.midi_record;
                }
                if ui.button("Automation (F8)").clicked(){self.automation_open = !self.automation_open;}
                if ui.button("Session (F10)").clicked(){self.session_open = !self.session_open;}
                if ui.button("Audio Editor (F11)").clicked(){self.audio_editor.open = !self.audio_editor.open;}
                if ui.button("Audio REC").clicked() { self.recorder.open = true; }
                ui.separator();
                let mut looping = self.looping;
                if ui.checkbox(&mut looping, "Loop").changed() && self.send(Command::Loop(looping))
                {
                    self.looping = looping;
                }
                let beat = f32::from_bits(self.meter.beat.load(Ordering::Relaxed)) as f64;
                let secs = if self.song {
                    self.timeline().time(beat)
                } else {
                    beat * 60. / self.bpm
                };
                ui.label(
                    egui::RichText::new(format!(
                        "{:02}:{:02}.{:03}",
                        secs as u64 / 60,
                        secs as u64 % 60,
                        (secs.fract() * 1000.0) as u64
                    ))
                    .monospace()
                    .size(24.0),
                );
                if ui.small_button("Tap").on_hover_text("Tap a rhythm to set project tempo").clicked() {
                    let now = std::time::Instant::now();
                    self.tap_times.retain(|tap| now.duration_since(*tap).as_secs_f32() <= 5.0);
                    self.tap_times.push(now);
                    if self.tap_times.len() > 6 {
                        self.tap_times.remove(0);
                    }
                    if self.tap_times.len() >= 2 {
                        let intervals: Vec<f32> = self.tap_times.windows(2)
                            .map(|pair| pair[1].duration_since(pair[0]).as_secs_f32())
                            .filter(|seconds| *seconds > 0.0)
                            .collect();
                        if !intervals.is_empty() {
                            let average = intervals.iter().sum::<f32>() / intervals.len() as f32;
                            let tapped_bpm = (60.0 / average).clamp(20.0, 300.0) as f64;
                            if self.send(Command::Bpm(tapped_bpm)) {
                                self.bpm = tapped_bpm;
                                self.refresh_timeline();
                                self.status = format!("Tempo set to {:.1} BPM", tapped_bpm);
                            }
                        }
                    }
                }
                let mut bpm = self.bpm;
                if ui
                    .add(
                        egui::DragValue::new(&mut bpm)
                            .range(20.0..=300.0)
                            .suffix(" BPM"),
                    )
                    .changed()
                    && self.send(Command::Bpm(bpm))
                {
                    self.bpm = bpm;
                    self.refresh_timeline();
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                if toolbar_icon(ui, 2, self.playlist, "Playlist (F5)").clicked() {
                    self.playlist = true;
                }
                if toolbar_icon(ui, 3, self.rack_open, "Channel Rack (F6)").clicked() {
                    self.rack_open = !self.rack_open;
                }
                if toolbar_icon(ui, 4, self.piano_open, "Piano Roll (F7)").clicked() {
                    self.piano_open = !self.piano_open;
                }
                if toolbar_icon(ui, 5, self.mixer_open, "Mixer (F9)").clicked() {
                    self.mixer_open = !self.mixer_open;
                }
                if toolbar_icon(ui, 6, self.synth_open, "FL Rust Synth").clicked() {
                    self.synth_open = !self.synth_open;
                }
                ui.separator();
                ui.menu_button("Workspace", |ui| {
                    ui.label(egui::RichText::new("LAYOUT PRESETS").small().strong());
                    if ui.button("Arrangement").clicked() {
                        self.browser = true;
                        self.playlist = true;
                        self.workspace_tab = 0;
                        self.rack_open = false;
                        self.piano_open = false;
                        self.mixer_open = false;
                        self.rack_docked = false;
                        self.piano_docked = false;
                        self.mixer_docked = false;
                        ui.close_menu();
                    }
                    if ui.button("Beatmaking").clicked() {
                        self.browser = true;
                        self.playlist = true;
                        self.rack_open = true;
                        self.rack_docked = true;
                        self.piano_open = true;
                        self.piano_docked = true;
                        self.mixer_open = false;
                        self.mixer_docked = false;
                        self.workspace_tab = 1;
                        ui.close_menu();
                    }
                    if ui.button("Piano editing").clicked() {
                        self.browser = true;
                        self.rack_open = false;
                        self.piano_open = true;
                        self.piano_docked = true;
                        self.mixer_open = false;
                        self.mixer_docked = false;
                        self.workspace_tab = 1;
                        ui.close_menu();
                    }
                    if ui.button("Mixing").clicked() {
                        self.browser = false;
                        self.rack_open = false;
                        self.piano_open = false;
                        self.mixer_open = true;
                        self.mixer_docked = true;
                        self.workspace_tab = 2;
                        ui.close_menu();
                    }
                    if ui.button("Floating windows").clicked() {
                        self.browser = true;
                        self.rack_open = true;
                        self.piano_open = true;
                        self.mixer_open = true;
                        self.rack_docked = false;
                        self.piano_docked = false;
                        self.mixer_docked = false;
                        self.workspace_tab = 0;
                        ui.close_menu();
                    }
                });
                let mut selected = self.pattern_id;
                egui::ComboBox::from_id_salt("transport_pattern")
                    .selected_text(&self.pattern_names[self.pattern_id])
                    .show_ui(ui, |ui| {
                        for (i, name) in self.pattern_names.iter().enumerate() {
                            ui.selectable_value(&mut selected, i, name);
                        }
                    });
                if selected != self.pattern_id {
                    self.choose_pattern(selected);
                }
                ui.label(format!("{} Hz", self.meter.rate.load(Ordering::Relaxed)));
            });
        });
    }
}
