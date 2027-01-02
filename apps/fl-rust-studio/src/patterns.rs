use super::*;

pub(super) fn resize_clip_right(mut clip: Clip, delta: i32, pattern_steps: usize) -> Clip {
    let current = clip.effective_length(pattern_steps) as i32;
    let maximum = 4096usize.saturating_sub(clip.start).max(1) as i32;
    clip.length = (current + delta).clamp(1, maximum) as usize;
    clip
}

pub(super) fn split_clip_at(
    clip: Clip,
    split_step: usize,
    pattern_steps: usize,
) -> Option<(Clip, Clip)> {
    if pattern_steps == 0 || split_step <= clip.start {
        return None;
    }
    let current_length = clip.effective_length(pattern_steps);
    let left_length = split_step.checked_sub(clip.start)?;
    if left_length >= current_length {
        return None;
    }
    let mut left = clip;
    left.length = left_length;
    let mut right = clip;
    right.start = split_step;
    right.offset = (clip.offset + left_length) % pattern_steps;
    right.length = current_length - left_length;
    Some((left, right))
}

pub(super) fn trim_clip_left(mut clip: Clip, delta: i32, pattern_steps: usize) -> Clip {
    if pattern_steps == 0 { return clip; }
    let current = clip.effective_length(pattern_steps);
    let earliest = clip.start as i32;
    let delta = delta.clamp(-earliest, current.saturating_sub(1) as i32);
    clip.start = (clip.start as i32 + delta) as usize;
    clip.length = (current as i32 - delta) as usize;
    clip.offset = (clip.offset as i32 + delta).rem_euclid(pattern_steps as i32) as usize;
    clip
}

impl Studio {
    pub(super) fn snapshot(&self) -> Pattern {
        let mut p = Pattern::default();
        p.steps = self.steps;
        p.triggers = self.pattern;
        for ch in 0..32 {
            for (i, n) in self.notes[ch].iter().take(128).enumerate() {
                p.notes[ch][i] = Some(*n);
            }
        }
        p
    }
    pub(super) fn save_pattern(&mut self) -> bool {
        let p = self.snapshot();
        if self.send(Command::Store(self.pattern_id, Box::new(p))) {
            self.bank[self.pattern_id] = p;
            true
        } else {
            false
        }
    }
    pub(super) fn choose_pattern(&mut self, id: usize) {
        if id >= self.bank.len() || id == self.pattern_id || !self.save_pattern() {
            return;
        }
        self.activate_pattern(id);
    }
    fn activate_pattern(&mut self, id: usize) {
        if id >= self.bank.len() || !self.send(Command::SelectPattern(id)) {
            return;
        }
        let p = self.bank[id];
        self.pattern_id = id;
        self.steps = p.steps;
        self.pattern = p.triggers;
        self.notes = std::array::from_fn(|ch| p.notes[ch].iter().flatten().copied().collect());
        self.note_selected = None;
        self.note_drag = None;
        self.multi.clear();
        self.piano_offset = 0;
    }
    pub(super) fn open_piano_roll(&mut self) {
        self.piano_open = true;
        if self.piano_docked {
            self.workspace_tab = 1;
        }
    }
    pub(super) fn create_pattern(&mut self) {
        if self.bank.len() >= 64 {
            self.status = "Pattern limit reached (64)".into();
            return;
        }
        if !self.save_pattern() { return; }
        let id = self.bank.len();
        let pattern = Pattern::default();
        if self.send(Command::Store(id, Box::new(pattern))) {
            self.bank.push(pattern);
            self.pattern_names.push(format!("Pattern {:02}", id + 1));
            self.activate_pattern(id);
            self.status = format!("Created Pattern {:02}", id + 1);
        }
    }
    pub(super) fn duplicate_pattern(&mut self) {
        if self.bank.len() >= 64 {
            self.status = "Pattern limit reached (64)".into();
            return;
        }
        if !self.save_pattern() { return; }
        let source = self.pattern_id;
        let id = self.bank.len();
        let pattern = self.bank[source];
        if self.send(Command::Store(id, Box::new(pattern))) {
            self.bank.push(pattern);
            let base = self.pattern_names[source].clone();
            self.pattern_names.push(format!("{base} Copy"));
            self.activate_pattern(id);
            self.status = format!("Duplicated {}", base);
        }
    }
    pub(super) fn delete_pattern(&mut self, id: usize) {
        if self.bank.len() <= 1 {
            self.status = "At least one pattern must remain".into();
            return;
        }
        if id >= self.bank.len() || !self.save_pattern() { return; }
        let old_len = self.bank.len();
        let old_selected = self.pattern_id;
        let mut next_bank = self.bank.clone();
        let mut next_names = self.pattern_names.clone();
        next_bank.remove(id);
        next_names.remove(id);
        // Rewrite engine slots before publishing the new index mapping.
        for slot in 0..old_len {
            let value = next_bank.get(slot).copied().unwrap_or_default();
            if !self.send(Command::Store(slot, Box::new(value))) { return; }
        }
        let next_clips: Vec<Clip> = self.clips.iter().filter_map(|clip| {
            if clip.pattern == id { return None; }
            let mut clip = *clip;
            if clip.pattern > id { clip.pattern -= 1; }
            Some(clip)
        }).collect();
        let next_slots = std::array::from_fn(|row| std::array::from_fn(|col| {
            self.session_slots[row][col].and_then(|slot| {
                if slot == id { None } else if slot > id { Some(slot - 1) } else { Some(slot) }
            })
        }));
        let next_selected = if old_selected == id { id.min(next_bank.len() - 1) }
            else if old_selected > id { old_selected - 1 } else { old_selected };
        self.bank = next_bank;
        self.pattern_names = next_names;
        self.session_slots = next_slots;
        self.playlist_selected_clip = None;
        if !self.apply_clips(next_clips) { return; }
        self.activate_pattern(next_selected);
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.clip_drag = None;
        self.status = format!("Deleted pattern; {} patterns remain", self.bank.len());
    }
    pub(super) fn commit_clips(&mut self, clips: Vec<Clip>) {
        let old = self.clips.clone();
        if self.apply_clips(clips) && self.clip_drag.is_none() && self.clips != old {
            self.record_edit(Edit::Arrangement(old, self.clips.clone()));
        }
    }
    pub(super) fn split_selected_clip_at_playhead(&mut self) {
        let Some(index) = self.playlist_selected_clip.filter(|&i| i < self.clips.len()) else {
            self.status = "Select an Arrangement clip first".into();
            return;
        };
        if !self.transport_playing {
            self.status = "Start playback to split at the playhead".into();
            return;
        }
        let clip = self.clips[index];
        let playhead = (f32::from_bits(self.meter.beat.load(Ordering::Relaxed)) * 4.0)
            .floor().max(0.0) as usize;
        let pattern_steps = self.bank[clip.pattern].steps;
        let Some((left, right)) = split_clip_at(clip, playhead, pattern_steps) else {
            self.status = "Move the playhead inside the selected clip to split it".into();
            return;
        };
        if self.clips.len() >= 128 {
            self.status = "Playlist clip limit: 128".into();
            return;
        }
        let mut next = self.clips.clone();
        next[index] = left;
        next.insert(index + 1, right);
        self.commit_clips(next);
        if self.clips.get(index) == Some(&left) && self.clips.get(index + 1) == Some(&right) {
            self.playlist_selected_clip = Some(index + 1);
            self.status = "Split clip at playhead".into();
        }
    }

    pub(super) fn selected_clip_length(&self, clip: Clip) -> usize {
        self.bank.get(clip.pattern).map_or(16, |pattern| clip.effective_length(pattern.steps))
    }
    pub(super) fn set_pattern_steps(&mut self, steps: usize) {
        if ![16, 32, 64].contains(&steps) || steps == self.steps { return; }
        let mut pattern = self.snapshot();
        pattern.steps = steps;
        for channel in 0..32 {
            for step in steps..64 { pattern.triggers[channel][step] = false; }
            let mut compact = [None; 128];
            let mut count = 0usize;
            for mut note in pattern.notes[channel].iter().flatten().copied() {
                if note.step >= steps { continue; }
                note.length = note.length.min(steps - note.step).max(1);
                if count < compact.len() { compact[count] = Some(note); count += 1; }
            }
            pattern.notes[channel] = compact;
        }
        if self.send(Command::Store(self.pattern_id, Box::new(pattern))) {
            if !self.send(Command::SelectPattern(self.pattern_id)) {
                self.status = "Pattern stored, but the audio queue is full; reselect the pattern to apply its new length".into();
                return;
            }
            self.bank[self.pattern_id] = pattern;
            self.steps = steps;
            self.pattern = pattern.triggers;
            self.notes = std::array::from_fn(|ch| pattern.notes[ch].iter().flatten().copied().collect());
            self.multi.clear();
            self.note_selected = None;
            self.piano_cursor_step = self.piano_cursor_step.min(steps.saturating_sub(1));
            self.status = format!("Pattern length changed to {steps} steps");
        }
    }
    pub(super) fn duplicate_selected_clip(&mut self) {
        let Some(index) = self.playlist_selected_clip.filter(|&i| i < self.clips.len()) else {
            self.status = "Select a Playlist clip first".into();
            return;
        };
        if self.clips.len() >= 128 { self.status = "Playlist clip limit: 128".into(); return; }
        let mut clip = self.clips[index];
        clip.start = clip.start.saturating_add(self.selected_clip_length(clip));
        if clip.start.saturating_add(self.selected_clip_length(clip)) > 4096 {
            self.status = "Not enough arrangement space to duplicate this clip".into();
            return;
        }
        let mut next = self.clips.clone();
        next.push(clip);
        let new_index = next.len() - 1;
        self.commit_clips(next);
        if self.clips.get(new_index) == Some(&clip) { self.playlist_selected_clip = Some(new_index); }
    }
    pub(super) fn delete_selected_clip(&mut self) {
        let Some(index) = self.playlist_selected_clip.filter(|&i| i < self.clips.len()) else { return; };
        let mut next = self.clips.clone();
        next.remove(index);
        self.commit_clips(next);
        self.playlist_selected_clip = if self.clips.is_empty() { None } else { Some(index.min(self.clips.len() - 1)) };
    }
    pub(super) fn copy_selected_clip(&mut self) {
        self.playlist_clip_clipboard = self.playlist_selected_clip.and_then(|i| self.clips.get(i).copied());
        if self.playlist_clip_clipboard.is_none() { self.status = "Select a Playlist clip first".into(); }
    }
    pub(super) fn paste_playlist_clip(&mut self) {
        if self.clips.len() >= 128 { self.status = "Playlist clip limit: 128".into(); return; }
        let Some(mut clip) = self.playlist_clip_clipboard else { return; };
        let start = self.playlist_selected_clip.and_then(|i| self.clips.get(i).copied())
            .map(|selected| selected.start.saturating_add(self.selected_clip_length(selected)))
            .unwrap_or_else(|| clip.start.saturating_add(self.selected_clip_length(clip)));
        let snap = self.playlist_snap.max(1);
        clip.start = ((start / snap) * snap).min(4095);
        if clip.start.saturating_add(self.selected_clip_length(clip)) > 4096 {
            self.status = "Not enough arrangement space to paste this clip".into();
            return;
        }
        let mut next = self.clips.clone();
        next.push(clip);
        let new_index = next.len() - 1;
        self.commit_clips(next);
        if self.clips.get(new_index) == Some(&clip) { self.playlist_selected_clip = Some(new_index); }
    }
    pub(super) fn apply_clips(&mut self, clips: Vec<Clip>) -> bool {
        if clips.len() > 128
            || clips
                .iter()
                .any(|c| c.pattern >= self.bank.len() || !c.valid_for(self.bank[c.pattern].steps))
        {
            self.status = "Invalid playlist clip".into();
            return false;
        }
        let mut packed = [None; 128];
        for (i, c) in clips.iter().take(128).enumerate() {
            packed[i] = Some(*c);
        }
        if self.send(Command::Arrangement(packed)) {
            self.clips = clips;
            true
        } else {
            false
        }
    }
}


#[cfg(test)]
mod clip_trim_tests {
    use super::*;
    fn clip() -> Clip { Clip { pattern: 0, start: 32, track: 1, length: 16, offset: 4 } }
    #[test]
    fn split_preserves_source_offset_and_total_visible_length() {
        let original = clip();
        let (left, right) = split_clip_at(original, 40, 16).unwrap();
        assert_eq!(left.start, 32);
        assert_eq!(left.length, 8);
        assert_eq!(left.offset, 4);
        assert_eq!(right.start, 40);
        assert_eq!(right.length, 8);
        assert_eq!(right.offset, 12);
        assert_eq!(left.length + right.length, original.effective_length(16));
    }
    #[test]
    fn split_rejects_clip_edges_and_outside_positions() {
        let original = clip();
        assert!(split_clip_at(original, 32, 16).is_none());
        assert!(split_clip_at(original, 48, 16).is_none());
        assert!(split_clip_at(original, 24, 16).is_none());
    }
    #[test]
    fn right_edge_resizes_without_changing_source_offset() {
        let grown = resize_clip_right(clip(), 8, 16);
        assert_eq!(grown.length, 24);
        assert_eq!(grown.offset, 4);
        let shortened = resize_clip_right(grown, -20, 16);
        assert_eq!(shortened.length, 4);
        assert_eq!(shortened.offset, 4);
    }
    #[test]
    fn left_trim_moves_start_and_source_together() {
        let trimmed = trim_clip_left(clip(), 4, 16);
        assert_eq!(trimmed.start, 36);
        assert_eq!(trimmed.length, 12);
        assert_eq!(trimmed.offset, 8);
        let extended = trim_clip_left(trimmed, -8, 16);
        assert_eq!(extended.start, 28);
        assert_eq!(extended.length, 20);
        assert_eq!(extended.offset, 0);
    }
}
