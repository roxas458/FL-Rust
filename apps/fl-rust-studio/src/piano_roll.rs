use super::*;
impl Studio {
    pub(super) fn piano_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.checkbox(
                &mut self.piano_docked,
                tr(self.russian, "Dock", "Закрепить"),
            );
            if ui
                .button(if self.piano_max {
                    "Restore window"
                } else {
                    "Maximize"
                })
                .clicked()
            {
                self.piano_max = !self.piano_max;
            }
            if ui
                .button(tr(self.russian, "Reset zoom", "Сбросить масштаб"))
                .clicked()
            {
                self.piano_zoom = 1.0;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(self.russian, "Pattern", "Паттерн"));
            let mut pattern = self.pattern_id;
            egui::ComboBox::from_id_salt("piano_pattern_selector")
                .selected_text(self.pattern_names.get(self.pattern_id).map(String::as_str).unwrap_or("Pattern"))
                .show_ui(ui, |ui| {
                    for (i, name) in self.pattern_names.iter().enumerate() {
                        ui.selectable_value(&mut pattern, i, name);
                    }
                });
            if pattern != self.pattern_id { self.choose_pattern(pattern); }
            ui.label(tr(self.russian, "Channel", "Канал"));
            let mut channel = self.selected;
            egui::ComboBox::from_id_salt("piano_channel_selector")
                .selected_text(&self.names[self.selected])
                .show_ui(ui, |ui| {
                    for i in 0..32 {
                        if self.active[i] { ui.selectable_value(&mut channel, i, &self.names[i]); }
                    }
                });
            if channel != self.selected {
                self.selected = channel;
                self.multi.clear();
                self.note_selected = None;
            }
        });
        let ch = self.selected;
        if self.multi_channel != ch {
            self.multi.clear();
            self.multi_channel = ch;
        }
        self.multi.retain(|&i| i < self.notes[ch].len());
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(tr(self.russian, "Select all", "Выделить всё"))
                .clicked()
            {
                self.multi = (0..self.notes[ch].len()).collect();
            }
            if ui
                .button(tr(self.russian, "Delete selected", "Удалить выделенное"))
                .clicked()
            {
                let notes = self.notes[ch]
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !self.multi.contains(i))
                    .map(|(_, n)| *n)
                    .collect();
                self.commit_notes(ch, notes);
                self.multi.clear();
            }
            for (label, delta) in [("Transpose +1", 1), ("Transpose -1", -1), ("Octave +", 12), ("Octave -", -12)] {
                if ui.button(label).clicked() {
                    let mut notes = self.notes[ch].clone();
                    for &i in &self.multi {
                        notes[i].key = (notes[i].key as i32 + delta).clamp(21, 108) as u8;
                    }
                    self.commit_notes(ch, notes);
                }
            }
            if ui.button("Duplicate selection").clicked() && !self.multi.is_empty() {
                let originals: Vec<PianoNote> = self.multi.iter().filter_map(|&i| self.notes[ch].get(i).copied()).collect();
                if let (Some(start), Some(end)) = (originals.iter().map(|n| n.step).min(), originals.iter().map(|n| n.step + n.length).max()) {
                    let span = end.saturating_sub(start);
                    let mut notes = self.notes[ch].clone();
                    if span > 0 && notes.len() + originals.len() <= 128 {
                        for mut note in originals {
                            note.step = note.step.saturating_add(span);
                            if note.step + note.length <= self.steps { notes.push(note); }
                        }
                        self.commit_notes(ch, notes);
                    }
                }
            }
            if ui.button("Reverse selection").clicked() && !self.multi.is_empty() {
                let mut notes = self.notes[ch].clone();
                let selected: Vec<usize> = self.multi.iter().copied().filter(|&i| i < notes.len()).collect();
                if let (Some(start), Some(end)) = (selected.iter().map(|&i| notes[i].step).min(), selected.iter().map(|&i| notes[i].step + notes[i].length).max()) {
                    for i in selected {
                        let note = &mut notes[i];
                        note.step = start + end.saturating_sub(note.step + note.length);
                    }
                    self.commit_notes(ch, notes);
                }
            }
            if ui.button("Legato selection").clicked() && !self.multi.is_empty() {
                let mut notes = self.notes[ch].clone();
                let mut selected: Vec<usize> = self.multi.iter().copied().filter(|&i| i < notes.len()).collect();
                selected.sort_by_key(|&i| (notes[i].step, notes[i].key));
                let starts: Vec<usize> = selected.iter().map(|&i| notes[i].step).collect();
                for (rank, &i) in selected.iter().enumerate() {
                    let next = starts.iter().copied().find(|&step| step > notes[i].step).unwrap_or(self.steps);
                    notes[i].length = next.saturating_sub(notes[i].step).max(1).min(self.steps - notes[i].step);
                }
                self.commit_notes(ch, notes);
            }
            if ui.button("Quick chop").on_hover_text("Split selected notes at the current Piano Roll snap; with no selection, split all notes").clicked() {
                let indices = if self.multi_channel == ch && !self.multi.is_empty() {
                    self.multi.clone()
                } else {
                    self.note_selected.filter(|(channel, _)| *channel == ch).map(|(_, index)| vec![index]).unwrap_or_default()
                };
                let (notes, selected) = piano_tools::quick_chop(&self.notes[ch], &indices, self.piano_snap);
                if notes != self.notes[ch] {
                    self.commit_notes(ch, notes);
                    self.multi = selected;
                    self.multi_channel = ch;
                    self.note_selected = self.multi.first().copied().map(|i| (ch, i));
                    self.status = format!("Chopped notes into {} slices", self.multi.len());
                }
            }
            if ui.button("Glue").on_hover_text("Join touching or overlapping notes of the same pitch").clicked() {
                let indices = if self.multi_channel == ch && !self.multi.is_empty() {
                    self.multi.clone()
                } else {
                    self.note_selected.filter(|(channel, _)| *channel == ch).map(|(_, index)| vec![index]).unwrap_or_default()
                };
                let (notes, selected) = piano_tools::glue_notes(&self.notes[ch], &indices);
                if notes != self.notes[ch] {
                    self.commit_notes(ch, notes);
                    self.multi = selected;
                    self.multi_channel = ch;
                    self.note_selected = self.multi.first().copied().map(|i| (ch, i));
                    self.status = format!("Glued notes · {} selected", self.multi.len());
                }
            }
            if ui.button("Fit to scale").clicked() {
                let mut notes = self.notes[ch].clone();
                for &i in &self.multi {
                    if let Some(note) = notes.get_mut(i) { note.key = piano_tools::fit_key_to_scale(note.key, self.scale_root, self.scale_mode); }
                }
                self.commit_notes(ch, notes);
            }
            if ui.button("Invert pitches").clicked() && !self.multi.is_empty() {
                let mut notes = self.notes[ch].clone();
                let selected: Vec<usize> = self.multi.iter().copied().filter(|&i| i < notes.len()).collect();
                if let (Some(low), Some(high)) = (selected.iter().map(|&i| notes[i].key).min(), selected.iter().map(|&i| notes[i].key).max()) {
                    for i in selected { notes[i].key = low + high - notes[i].key; }
                    self.commit_notes(ch, notes);
                }
            }
            if ui.button("Strum →").clicked() && self.multi.len() > 1 {
                let mut notes = self.notes[ch].clone();
                piano_tools::strum_selected(&mut notes, &self.multi, 1, self.steps);
                self.commit_notes(ch, notes);
            }
            if ui.button("Quantize 1/4").clicked() {
                let mut notes = self.notes[ch].clone();
                for &i in &self.multi {
                    let n = &mut notes[i];
                    n.step = ((n.step + 2) / 4 * 4).min(self.steps.saturating_sub(n.length));
                }
                self.commit_notes(ch, notes);
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut self.ghost_notes,
                tr(self.russian, "Ghost notes", "Призрачные ноты"),
            );
            egui::ComboBox::from_id_salt("scale_mode")
                .selected_text(["Chromatic", "Major", "Minor"][self.scale_mode])
                .show_ui(ui, |ui| {
                    for (i, name) in ["Chromatic", "Major", "Minor"].iter().enumerate() {
                        ui.selectable_value(&mut self.scale_mode, i, *name);
                    }
                });
            ui.add(egui::Slider::new(&mut self.scale_root, 0..=11).text("Root"));
            ui.add(egui::Slider::new(&mut self.quant_grid, 1..=16).text("Quantize steps"));
            if ui.button("Quantize").clicked() {
                let mut notes = self.notes[ch].clone();
                for &i in &self.multi {
                    let n = &mut notes[i];
                    n.step = quantize_step(n.step, n.length, self.steps, self.quant_grid);
                }
                self.commit_notes(ch, notes);
            }
            for (label, intervals) in [
                ("Major chord", &[4u8, 7][..]),
                ("Minor chord", &[3u8, 7][..]),
                ("Major 7", &[4u8, 7, 11][..]),
                ("Minor 7", &[3u8, 7, 10][..]),
                ("Dominant 7", &[4u8, 7, 10][..]),
                ("Sus4", &[5u8, 7][..]),
            ] {
                if ui.button(label).clicked() {
                    let mut notes = self.notes[ch].clone();
                    for &i in &self.multi {
                        let n = self.notes[ch][i];
                        for &interval in intervals {
                            if n.key + interval <= 108 && notes.len() < 128 {
                                let mut added = n;
                                added.key += interval;
                                if !notes
                                    .iter()
                                    .any(|x| x.key == added.key && x.step == added.step)
                                {
                                    notes.push(added);
                                }
                            }
                        }
                    }
                    self.commit_notes(ch, notes);
                }
            }
            ui.add(egui::Slider::new(&mut self.arp_spacing, 1..=8).text("Arp spacing"));
            ui.add(egui::Slider::new(&mut self.arp_gate, 1..=16).text("Arp gate"));
            for (label, mode) in [("Arp ↑", 0), ("Arp ↓", 1), ("Arp ↕", 2), ("Arp Random", 3)] {
                if ui.add_enabled(self.multi.len() > 1, egui::Button::new(label)).clicked() {
                    let (notes, selected) = piano_tools::arpeggiate_selected(
                        &self.notes[ch], &self.multi, mode, self.arp_spacing, self.arp_gate, self.steps,
                    );
                    if notes != self.notes[ch] {
                        self.commit_notes(ch, notes);
                        self.multi = selected;
                        self.multi_channel = ch;
                        self.note_selected = self.multi.first().copied().map(|index| (ch, index));
                    }
                }
            }
            if ui.button(if self.scale_mode == 2 { "Generate i–VI–III–VII" } else { "Generate I–V–vi–IV" }).clicked() {
                let mut notes = self.notes[ch].clone();
                let generated = piano_tools::chord_progression(self.scale_root, self.scale_mode, self.steps, self.note_velocity);
                let before = notes.len();
                for note in generated {
                    if notes.len() >= 128 { break; }
                    if !notes.iter().any(|existing| existing.key == note.key && existing.step == note.step) {
                        notes.push(note);
                    }
                }
                if notes.len() > before {
                    self.commit_notes(ch, notes);
                    self.multi = (before..self.notes[ch].len()).collect();
                    self.multi_channel = ch;
                    self.note_selected = self.multi.first().copied().map(|index| (ch, index));
                    self.status = format!("Generated {} chord notes", self.multi.len());
                }
            }
            if ui.button("Humanize timing").clicked() {
                let mut notes = self.notes[ch].clone();
                for &i in &self.multi {
                    let n = &mut notes[i];
                    let delta = ((i.wrapping_mul(37) + n.key as usize) % 3) as isize - 1;
                    n.step = n
                        .step
                        .saturating_add_signed(delta)
                        .min(self.steps.saturating_sub(n.length));
                }
                self.commit_notes(ch, notes);
            }
            if ui.button("Humanize velocity").clicked() {
                let mut notes = self.notes[ch].clone();
                for &i in &self.multi {
                    let n = &mut notes[i];
                    let delta = ((i
                        .wrapping_mul(37)
                        .wrapping_add(n.step * 17 + n.key as usize)
                        % 21) as f32
                        - 10.0)
                        / 100.0;
                    n.velocity = (n.velocity + delta).clamp(0.01, 1.0);
                }
                self.commit_notes(ch, notes);
            }
        });
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("Piano Roll — {} / {}", self.pattern_names[self.pattern_id], self.names[ch]))
                    .strong()
                    .color(egui::Color32::LIGHT_GREEN),
            );
            ui.label(format!(
                "{} notes · {} selected",
                self.notes[ch].len(),
                self.multi.len()
            ));
        });
        if let Some((c, i)) = self.note_selected {
            if c == ch && i < self.notes[ch].len() {
                let mut notes = self.notes[ch].clone();
                if ui
                    .add(
                        egui::Slider::new(&mut notes[i].velocity, 0.0..=1.0)
                            .text("Selected velocity"),
                    )
                    .changed()
                {
                    self.commit_notes(ch, notes);
                }
            }
        }
        ui.horizontal(|ui| {
            for (i, name) in ["Draw", "Paint", "Select", "Delete"].into_iter().enumerate() {
                ui.selectable_value(&mut self.piano_tool, i, name);
            }
            egui::ComboBox::from_id_salt("piano_snap_grid")
                .selected_text(format!("Snap: {} step", self.piano_snap))
                .show_ui(ui, |ui| {
                    for (steps, label) in [(1, "1/16"), (2, "1/8"), (4, "1/4"), (8, "1/2"), (16, "Bar")] {
                        ui.selectable_value(&mut self.piano_snap, steps, label);
                    }
                });
            if ui.button("Copy").clicked() {
                let indices = if self.multi_channel == ch && !self.multi.is_empty() { self.multi.clone() }
                    else { self.note_selected.filter(|(channel, _)| *channel == ch).map(|(_, index)| vec![index]).unwrap_or_default() };
                self.clipboard = copy_note_selection(&self.notes[ch], &indices);
                self.status = if self.clipboard.is_empty() { "Select notes before copying".into() } else { format!("Copied {} notes", self.clipboard.len()) };
            }
            if ui.button("Cut").clicked() {
                let indices = if self.multi_channel == ch && !self.multi.is_empty() { self.multi.clone() }
                    else { self.note_selected.filter(|(channel, _)| *channel == ch).map(|(_, index)| vec![index]).unwrap_or_default() };
                if !indices.is_empty() {
                    self.clipboard = copy_note_selection(&self.notes[ch], &indices);
                    let removed: std::collections::HashSet<usize> = indices.into_iter().collect();
                    let notes = self.notes[ch].iter().enumerate()
                        .filter_map(|(index, note)| (!removed.contains(&index)).then_some(*note)).collect();
                    self.commit_notes(ch, notes);
                    self.multi.clear();
                    self.note_selected = None;
                    self.status = format!("Cut {} notes", self.clipboard.len());
                }
            }
            if ui.add_enabled(!self.clipboard.is_empty(), egui::Button::new("Paste")).clicked() {
                let (notes, added, next) = paste_note_clipboard(&self.notes[ch], &self.clipboard, self.piano_cursor_step, self.steps);
                if !added.is_empty() {
                    self.commit_notes(ch, notes);
                    self.multi = added; self.multi_channel = ch; self.piano_cursor_step = next;
                }
            }
            if ui.small_button("−").on_hover_text("Zoom out (Ctrl + mouse wheel)").clicked() {
                self.piano_zoom = (self.piano_zoom / 1.15).clamp(0.5, 4.0);
            }
            if ui.small_button("+").on_hover_text("Zoom in (Ctrl + mouse wheel)").clicked() {
                self.piano_zoom = (self.piano_zoom * 1.15).clamp(0.5, 4.0);
            }
            if ui.small_button("Fit").on_hover_text("Reset Piano Roll view").clicked() {
                self.piano_zoom = 1.0;
                self.piano_offset = 0;
            }
            ui.add(egui::Slider::new(&mut self.piano_zoom, 0.5..=4.0).text("Zoom"));
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.note_length, 1..=self.steps).text("Length (steps)"));
            ui.add(egui::Slider::new(&mut self.note_velocity, 0.0..=1.0).text("Velocity"));
        });
        self.piano_cursor_step = self.piano_cursor_step.min(self.steps.saturating_sub(1));
        ui.label(format!("Paste position: step {} · click the grid to change", self.piano_cursor_step + 1));
        let cell = egui::vec2(24.0 * self.piano_zoom, 20.0 * self.piano_zoom);
        let visible_steps = ((ui.available_width() - 64.0) / cell.x).floor().max(1.0) as usize;
        let max_offset = self.steps.saturating_sub(visible_steps);
        self.piano_offset = self.piano_offset.min(max_offset);
        ui.add(egui::Slider::new(&mut self.piano_offset, 0..=max_offset).text("Horizontal scroll"));
        let offset = self.piano_offset as f32 * cell.x;
        let grid_height = (ui.available_height() - 132.0).max(100.0);
        egui::ScrollArea::vertical()
            .id_salt("piano_vertical")
            .max_height(grid_height)
            .show(ui, |ui| {
                let (r, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width().max(65.0), 88.0 * cell.y),
                    egui::Sense::click_and_drag(),
                );
                let grid_clip =
                    egui::Rect::from_min_max(egui::pos2(r.left() + 64.0, r.top()), r.max)
                        .intersect(ui.clip_rect());
                let grid_p = ui.painter().with_clip_rect(grid_clip);
                let p = ui.painter();
                let first = ((ui.clip_rect().top() - r.top()) / cell.y)
                    .floor()
                    .clamp(0.0, 87.0) as usize;
                let last = ((ui.clip_rect().bottom() - r.top()) / cell.y)
                    .ceil()
                    .clamp(0.0, 87.0) as usize;
                for row in first..=last {
                    let key = 108 - row as u8;
                    let y = r.top() + row as f32 * cell.y;
                    if y + cell.y < ui.clip_rect().top() || y > ui.clip_rect().bottom() {
                        continue;
                    }
                    let black = [1, 3, 6, 8, 10].contains(&(key % 12));
                    let color = if black {
                        egui::Color32::from_gray(45)
                    } else {
                        egui::Color32::from_gray(205)
                    };
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(r.left(), y),
                            egui::vec2(if black { 44.0 } else { 62.0 }, cell.y - 1.0),
                        ),
                        1.0,
                        color,
                    );
                    p.text(
                        egui::pos2(r.left() + 4.0, y + 10.0),
                        egui::Align2::LEFT_CENTER,
                        format!(
                            "{}{}",
                            [
                                "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"
                            ][(key % 12) as usize],
                            key / 12 - 1
                        ),
                        egui::FontId::proportional(11.0),
                        if black {
                            egui::Color32::WHITE
                        } else {
                            egui::Color32::BLACK
                        },
                    );
                    for step in
                        self.piano_offset..self.steps.min(self.piano_offset + visible_steps + 2)
                    {
                        let x = r.left() + 64.0 - offset + step as f32 * cell.x;
                        if x + cell.x < ui.clip_rect().left() || x > ui.clip_rect().right() {
                            continue;
                        }
                        grid_p.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(x, y),
                                cell - egui::vec2(1.0, 1.0),
                            ),
                            0.0,
                            egui::Color32::from_gray(
                                if !in_scale(key, self.scale_root, self.scale_mode) {
                                    35
                                } else if step / 4 % 2 == 0 {
                                    49
                                } else {
                                    57
                                },
                            ),
                        );
                    }
                }
                if self.ghost_notes {
                    for other in 0..32 {
                        if other == ch || !self.active[other] {
                            continue;
                        }
                        for n in &self.notes[other] {
                            if !(21..=108).contains(&n.key) || n.step >= self.steps {
                                continue;
                            }
                            let pos = egui::pos2(
                                r.left() + 64.0 - offset + n.step as f32 * cell.x,
                                r.top() + (108 - n.key) as f32 * cell.y,
                            );
                            grid_p.rect_filled(
                                egui::Rect::from_min_size(
                                    pos,
                                    egui::vec2(
                                        n.length.min(self.steps - n.step) as f32 * cell.x - 1.0,
                                        cell.y - 2.0,
                                    ),
                                ),
                                2.0,
                                egui::Color32::from_gray(85),
                            );
                        }
                    }
                }
                for (index, n) in self.notes[ch].iter().enumerate() {
                    if !(21..=108).contains(&n.key) || n.step >= self.steps {
                        continue;
                    }
                    let pos = egui::pos2(
                        r.left() + 64.0 - offset + n.step as f32 * cell.x,
                        r.top() + (108 - n.key) as f32 * cell.y,
                    );
                    let note_rect = egui::Rect::from_min_size(
                        pos,
                        egui::vec2(n.length.min(self.steps - n.step) as f32 * cell.x - 1.0, cell.y - 2.0),
                    );
                    grid_p.rect_filled(
                        note_rect,
                        2.0,
                        if self.multi.contains(&index) {
                            egui::Color32::GOLD
                        } else {
                            egui::Color32::from_rgb(50, (90.0 + 130.0 * n.velocity) as u8, 130)
                        },
                    );
                    grid_p.line_segment(
                        [egui::pos2(note_rect.right() - 3.0, note_rect.top() + 3.0), egui::pos2(note_rect.right() - 3.0, note_rect.bottom() - 3.0)],
                        egui::Stroke::new(1.0, egui::Color32::from_white_alpha(150)),
                    );
                    grid_p.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(note_rect.right() - 6.0, note_rect.top() + 2.0),
                            egui::vec2(4.0, (note_rect.height() - 4.0).max(2.0)),
                        ),
                        1.0,
                        egui::Color32::from_white_alpha(70),
                    );
                }
                let current = self.meter.step.load(Ordering::Relaxed);
                if current > 0 && current as usize <= self.steps {
                    let x = r.left() + 64.0 - offset + (current - 1) as f32 * cell.x;
                    grid_p.line_segment(
                        [egui::pos2(x, r.top()), egui::pos2(x, r.bottom())],
                        egui::Stroke::new(1.5_f32, egui::Color32::GOLD),
                    );
                }
                if let Some(pos) = response.interact_pointer_pos() {
                    if pos.x < r.left() + 64.0 && r.contains(pos) && response.clicked() {
                        let key = 108 - ((pos.y - r.top()) / cell.y).floor().clamp(0.0, 87.0) as u8;
                        self.send(Command::Audition(ch, key, self.note_velocity));
                    }
                    if pos.x >= r.left() + 64.0 && r.contains(pos) {
                        let step = ((pos.x - r.left() - 64.0 + offset) / cell.x).floor().max(0.0) as usize;
                        let snap = self.piano_snap.max(1);
                        let snapped_step = (step / snap * snap).min(self.steps.saturating_sub(1));
                        self.piano_cursor_step = snapped_step;
                        let key = 108 - ((pos.y - r.top()) / cell.y).floor().clamp(0.0, 87.0) as u8;
                        let hit = self.notes[ch].iter().rposition(|n| {
                            n.key == key && step >= n.step && step < n.step + n.length
                        });
                        if response.secondary_clicked()
                            || (self.piano_tool == 3 && (response.clicked() || response.dragged()))
                        {
                            let mut notes = self.notes[ch].clone();
                            if let Some(i) = hit {
                                notes.remove(i);
                                self.commit_notes(ch, notes);
                            }
                            self.note_selected = None;
                        } else if (response.clicked()
                            || (self.piano_tool == 1 && response.dragged()))
                            && step < self.steps
                        {
                            if let Some(i) = hit {
                                self.note_selected = Some((ch, i));
                                self.multi_channel = ch;
                                if ui.input(|v| v.modifiers.shift) {
                                    if self.multi.contains(&i) {
                                        self.multi.retain(|&j| j != i);
                                    } else {
                                        self.multi.push(i);
                                    }
                                } else {
                                    self.multi = vec![i];
                                }
                            } else if self.piano_tool < 2 && self.notes[ch].len() < 128 {
                                let mut notes = self.notes[ch].clone();
                                notes.push(PianoNote {
                                    key,
                                    step: snapped_step,
                                    length: self.note_length.min(self.steps - snapped_step),
                                    velocity: self.note_velocity,
                                });
                                self.commit_notes(ch, notes);
                            }
                        }
                        if response.drag_started() && self.piano_tool == 2 {
                            let origin = pos - response.drag_delta();
                            let origin_step = ((origin.x - r.left() - 64.0 + offset) / cell.x)
                                .floor().max(0.0) as usize;
                            let origin_key = 108 - ((origin.y - r.top()) / cell.y)
                                .floor().clamp(0.0, 87.0) as u8;
                            if let Some(i) = self.notes[ch].iter().rposition(|n| {
                                n.key == origin_key && origin_step >= n.step && origin_step < n.step + n.length
                            }) {
                                let shift = ui.input(|input| input.modifiers.shift);
                                if self.multi_channel != ch || !self.multi.contains(&i) {
                                    if shift && self.multi_channel == ch {
                                        self.multi.push(i);
                                    } else {
                                        self.multi = vec![i];
                                    }
                                }
                                self.multi_channel = ch;
                                self.note_selected = Some((ch, i));
                                if self.multi.len() > 1 && self.multi.contains(&i) {
                                    self.group_drag = Some((ch, self.notes[ch].clone(), self.multi.clone()));
                                } else {
                                    let note = self.notes[ch][i];
                                    let edge = r.left() + 64.0 - offset + (note.step + note.length) as f32 * cell.x;
                                    self.note_drag = Some((ch, i, note, edge - origin.x < 10.0));
                                }
                                self.selection_origin = None;
                            } else {
                                self.selection_origin = Some(origin);
                                self.multi.clear();
                                self.multi_channel = ch;
                            }
                        }
                        if self.piano_tool == 2 && response.dragged() {
                            if let Some(origin) = self.selection_origin {
                                let area = egui::Rect::from_two_pos(origin, pos);
                                p.rect_filled(
                                    area,
                                    0.0,
                                    egui::Color32::from_rgba_unmultiplied(220, 180, 60, 45),
                                );
                                self.multi = self.notes[ch]
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, n)| {
                                        let nr = egui::Rect::from_min_size(
                                            egui::pos2(
                                                r.left() + 64.0 - offset + n.step as f32 * cell.x,
                                                r.top() + (108i32 - n.key as i32) as f32 * cell.y,
                                            ),
                                            egui::vec2(n.length as f32 * cell.x, cell.y),
                                        );
                                        area.intersects(nr)
                                    })
                                    .map(|(i, _)| i)
                                    .collect();
                            }
                        }
                        if response.drag_started() && self.piano_tool == 0 {
                            let origin = pos - response.drag_delta();
                            let start_step = ((origin.x - r.left() - 64.0 + offset) / cell.x)
                                .floor()
                                .max(0.0) as usize;
                            let start_key = 108
                                - ((origin.y - r.top()) / cell.y).floor().clamp(0.0, 87.0) as u8;
                            if let Some(i) = self.notes[ch].iter().rposition(|n| {
                                n.key == start_key && start_step >= n.step && start_step < n.step + n.length
                            }) {
                                let n = self.notes[ch][i];
                                let edge = r.left() + 64.0 - offset + (n.step + n.length) as f32 * cell.x;
                                if self.multi_channel == ch && self.multi.len() > 1 && self.multi.contains(&i) {
                                    self.group_drag = Some((ch, self.notes[ch].clone(), self.multi.clone()));
                                } else {
                                    self.note_drag = Some((ch, i, n, edge - origin.x < 8.0));
                                    self.note_selected = Some((ch, i));
                                }
                            } else if self.piano_tool == 0 && start_step < self.steps && self.notes[ch].len() < 128 {
                                let snap = self.piano_snap.max(1);
                                let step = (start_step / snap * snap).min(self.steps.saturating_sub(1));
                                let note = PianoNote { key: start_key, step, length: self.note_length.min(self.steps - step), velocity: self.note_velocity };
                                let mut notes = self.notes[ch].clone();
                                notes.push(note);
                                self.commit_notes(ch, notes);
                                let index = self.notes[ch].len().saturating_sub(1);
                                self.note_selected = Some((ch, index));
                                self.multi = vec![index];
                                self.multi_channel = ch;
                                self.note_drag = Some((ch, index, note, true));
                            }
                        }
                        if response.dragged() {
                            if let Some((c, original, indices)) = self.group_drag.clone() {
                                if c == ch {
                                    let snap = self.piano_snap.max(1) as f32;
                                    let dx = ((response.drag_delta().x / cell.x / snap).round() as i32) * snap as i32;
                                    let dy = -(response.drag_delta().y / cell.y).round() as i32;
                                    let notes = move_group(&original, &indices, dx, dy, self.steps);
                                    self.commit_notes(ch, notes);
                                }
                            }
                            if let Some((c, i, n, resize)) = self.note_drag {
                                if c == ch && i < self.notes[ch].len() {
                                    let snap = self.piano_snap.max(1) as f32;
                                    let dx = ((response.drag_delta().x / cell.x / snap).round() as i32) * snap as i32;
                                    let dy = -(response.drag_delta().y / cell.y).round() as i32;
                                    let mut notes = self.notes[ch].clone();
                                    let mut next = n;
                                    if resize {
                                        next.length = (n.length as i32 + dx)
                                            .clamp(1, (self.steps - n.step).max(1) as i32)
                                            as usize;
                                    } else {
                                        next.step = (n.step as i32 + dx)
                                            .clamp(0, self.steps.saturating_sub(n.length) as i32)
                                            as usize;
                                        next.key = (n.key as i32 - dy).clamp(21, 108) as u8;
                                    }
                                    if next != notes[i] {
                                        notes[i] = next;
                                        self.commit_notes(ch, notes);
                                    }
                                }
                            }
                        }
                    }
                }
                let (scroll, modifiers) = ui.input(|i| (i.raw_scroll_delta, i.modifiers));
                if response.hovered() && (modifiers.ctrl || modifiers.command) && scroll.y.abs() > 0.0 {
                    if let Some(pointer) = response.interact_pointer_pos() {
                        let local_x = (pointer.x - r.left() - 64.0).max(0.0);
                        let anchor_step = (local_x + offset) / cell.x;
                        self.piano_zoom = (self.piano_zoom * (1.0 + scroll.y * 0.002)).clamp(0.5, 4.0);
                        let new_cell_x = 24.0 * self.piano_zoom;
                        let next_offset = anchor_step - local_x / new_cell_x;
                        self.piano_offset = next_offset.round().clamp(0.0, self.steps.saturating_sub(1) as f32) as usize;
                    }
                } else if response.hovered() && modifiers.shift && scroll.y.abs() > 0.0 {
                    let delta = (scroll.y / 36.0).round() as isize;
                    self.piano_offset = self.piano_offset.saturating_sub_signed(delta).min(max_offset);
                }
                if response.drag_stopped() {
                    self.note_drag = None;
                    self.group_drag = None;
                    self.selection_origin = None;
                }
            });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("VELOCITY").strong());
            if ui.button("Normalize selected").clicked() {
                let mut notes = self.notes[ch].clone();
                for &i in &self.multi {
                    if let Some(n) = notes.get_mut(i) {
                        n.velocity = 0.8;
                    }
                }
                self.commit_notes(ch, notes);
            }
        });
        let (vr, edit) = ui.allocate_exact_size(
            egui::vec2(ui.available_width().max(65.0), 100.0),
            egui::Sense::click_and_drag(),
        );
        ui.painter()
            .rect_filled(vr, 2.0, egui::Color32::from_gray(24));
        for level in [0.25, 0.5, 0.75, 1.0] {
            let y = vr.bottom() - level * vr.height();
            ui.painter().line_segment(
                [egui::pos2(vr.left() + 64.0, y), egui::pos2(vr.right(), y)],
                egui::Stroke::new(0.5_f32, egui::Color32::DARK_GRAY),
            );
            ui.painter().text(
                egui::pos2(vr.left() + 4.0, y),
                egui::Align2::LEFT_TOP,
                format!("{:.0}%", level * 100.0),
                egui::FontId::monospace(10.0),
                egui::Color32::GRAY,
            );
        }
        for (index, n) in self.notes[ch].iter().enumerate() {
            let x = vr.left() + 64.0 - offset + n.step as f32 * cell.x;
            let y = vr.bottom() - n.velocity * vr.height();
            if x < vr.left() + 64.0 || x > vr.right() {
                continue;
            }
            ui.painter().line_segment(
                [egui::pos2(x, vr.bottom()), egui::pos2(x, y)],
                egui::Stroke::new(
                    3.0_f32,
                    if self.multi.contains(&index) {
                        egui::Color32::GOLD
                    } else {
                        egui::Color32::LIGHT_GREEN
                    },
                ),
            );
        }
        if (edit.clicked() || edit.dragged())
            && let Some(pos) = edit.interact_pointer_pos()
        {
            if pos.x >= vr.left() + 64.0 {
                let step = ((pos.x - vr.left() - 64.0 + offset) / cell.x) as usize;
                let velocity = ((vr.bottom() - pos.y) / vr.height()).clamp(0.0, 1.0);
                let mut notes = self.notes[ch].clone();
                for n in &mut notes {
                    if n.step == step {
                        n.velocity = velocity;
                    }
                }
                if notes != self.notes[ch] {
                    self.commit_notes(ch, notes);
                }
            }
        }
    }
}
