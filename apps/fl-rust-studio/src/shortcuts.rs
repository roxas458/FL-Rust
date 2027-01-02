use super::*;
impl Studio {
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        let piano_active = self.piano_open && (!self.piano_docked || self.workspace_tab == 1);
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::N)) {
                self.new_project();
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::O)) {
                self.open_project();
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
                self.save_project(ctx.input(|i| i.modifiers.shift));
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
                self.history(ctx.input(|i| i.modifiers.shift));
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
                self.history(true);
            }
            if piano_active && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
                self.multi = (0..self.notes[self.selected].len()).collect();
                self.multi_channel = self.selected;
                self.note_selected = None;
            }
            if piano_active && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::C)) {
                let indices: Vec<usize> = if self.multi_channel == self.selected && !self.multi.is_empty() {
                    self.multi.clone()
                } else { self.note_selected.filter(|(channel, _)| *channel == self.selected).map(|(_, index)| vec![index]).unwrap_or_default() };
                self.clipboard = copy_note_selection(&self.notes[self.selected], &indices);
                if !self.clipboard.is_empty() {
                    self.piano_cursor_step = indices.iter().filter_map(|&i| self.notes[self.selected].get(i))
                        .map(|note| note.step + note.length).max().unwrap_or(0).min(self.steps.saturating_sub(1));
                }
            }
            if piano_active && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::X)) {
                let indices: Vec<usize> = if self.multi_channel == self.selected && !self.multi.is_empty() {
                    self.multi.clone()
                } else { self.note_selected.filter(|(channel, _)| *channel == self.selected).map(|(_, index)| vec![index]).unwrap_or_default() };
                self.clipboard = copy_note_selection(&self.notes[self.selected], &indices);
                let removed: std::collections::HashSet<usize> = indices.into_iter().collect();
                let notes = self.notes[self.selected].iter().enumerate()
                    .filter_map(|(index, note)| (!removed.contains(&index)).then_some(*note)).collect();
                self.commit_notes(self.selected, notes);
                self.multi.clear();
                self.note_selected = None;
            }
            if piano_active && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V)) {
                let ch = self.selected;
                let (notes, added, next_anchor) = paste_note_clipboard(&self.notes[ch], &self.clipboard, self.piano_cursor_step, self.steps);
                if !added.is_empty() {
                    self.commit_notes(ch, notes);
                    self.multi = added;
                    self.multi_channel = ch;
                    self.piano_cursor_step = next_anchor;
                    self.note_selected = None;
                }
            }
            if piano_active && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::D)) {
                let ch = self.selected;
                let indices: Vec<usize> = if self.multi_channel == ch && !self.multi.is_empty() {
                    self.multi.clone()
                } else { self.note_selected.filter(|(channel, _)| *channel == ch).map(|(_, index)| vec![index]).unwrap_or_default() };
                if !indices.is_empty() {
                    self.clipboard = copy_note_selection(&self.notes[ch], &indices);
                    self.piano_cursor_step = indices.iter().filter_map(|&i| self.notes[ch].get(i))
                        .map(|note| note.step + note.length).max().unwrap_or(self.piano_cursor_step).min(self.steps.saturating_sub(1));
                }
                let (notes, added, next_anchor) = paste_note_clipboard(&self.notes[ch], &self.clipboard, self.piano_cursor_step, self.steps);
                if !added.is_empty() {
                    self.commit_notes(ch, notes);
                    self.multi = added;
                    self.multi_channel = ch;
                    self.piano_cursor_step = next_anchor;
                    self.note_selected = None;
                }
            }
            if piano_active && ctx.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
                if !self.multi.is_empty() {
                    let removed: std::collections::HashSet<usize> = self.multi.iter().copied().collect();
                    let notes = self.notes[self.selected].iter().enumerate()
                        .filter_map(|(index, note)| (!removed.contains(&index)).then_some(*note)).collect();
                    self.commit_notes(self.selected, notes);
                    self.multi.clear();
                    self.note_selected = None;
                }
            }

            if ctx.input(|i| i.key_pressed(shortcut_key(self.shortcuts[0]))) {
                self.playlist = true;
            }
            if ctx.input(|i| i.key_pressed(shortcut_key(self.shortcuts[1]))) {
                self.rack_open = !self.rack_open;
            }
            if ctx.input(|i| i.key_pressed(shortcut_key(self.shortcuts[2]))) {
                self.piano_open = !self.piano_open;
            }
            if ctx.input(|i| i.key_pressed(shortcut_key(self.shortcuts[3]))) {
                self.mixer_open = !self.mixer_open;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                if self.transport_playing {
                    if self.send(Command::Stop) { self.transport_playing = false; }
                } else if self.save_pattern() && self.send(Command::Play) {
                    self.transport_playing = true;
                }
            }
            if !piano_active && self.workspace_tab == 0 {
                if ctx.input(|i| i.modifiers.command && (i.key_pressed(egui::Key::D) || i.key_pressed(egui::Key::B))) { self.duplicate_selected_clip(); }
                if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::C)) { self.copy_selected_clip(); }
                if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V)) { self.paste_playlist_clip(); }
                if ctx.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) { self.delete_selected_clip(); }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F8)) { self.automation_open = !self.automation_open; }
            if ctx.input(|i| i.key_pressed(egui::Key::F10)) { self.session_open = !self.session_open; }
            if ctx.input(|i| i.key_pressed(egui::Key::F11)) { self.audio_editor.open = !self.audio_editor.open; }
            if ctx.input(|i| i.key_pressed(egui::Key::F12)) { self.settings_open = !self.settings_open; }
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                if self.send(Command::Stop) { self.transport_playing = false; }
            }
        }
    }
}
