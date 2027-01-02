use super::*;

pub(super) fn move_group(
    original: &[PianoNote],
    indices: &[usize],
    dx: i32,
    dy: i32,
    steps: usize,
) -> Vec<PianoNote> {
    let mut out = original.to_vec();
    let selected: Vec<PianoNote> = indices.iter().filter_map(|&i| original.get(i).copied()).collect();
    if selected.is_empty() { return out; }
    let min_dx = selected.iter().map(|n| -(n.step as i32)).max().unwrap_or(0);
    let max_dx = selected.iter().map(|n| steps.saturating_sub(n.step + n.length) as i32).min().unwrap_or(0);
    let min_dy = selected.iter().map(|n| 21 - n.key as i32).max().unwrap_or(0);
    let max_dy = selected.iter().map(|n| 108 - n.key as i32).min().unwrap_or(0);
    let dx = dx.clamp(min_dx, max_dx);
    let dy = dy.clamp(min_dy, max_dy);
    for &i in indices {
        if let Some(note) = out.get_mut(i) {
            note.step = (note.step as i32 + dx) as usize;
            note.key = (note.key as i32 + dy) as u8;
        }
    }
    out
}

pub(super) fn copy_note_selection(notes: &[PianoNote], indices: &[usize]) -> Vec<PianoNote> {
    let mut copied: Vec<PianoNote> = indices.iter().filter_map(|&i| notes.get(i).copied()).collect();
    let Some(origin) = copied.iter().map(|note| note.step).min() else { return copied; };
    for note in &mut copied { note.step -= origin; }
    copied.sort_by_key(|note| (note.step, note.key));
    copied
}

pub(super) fn paste_note_clipboard(
    existing: &[PianoNote], clipboard: &[PianoNote], anchor: usize, steps: usize,
) -> (Vec<PianoNote>, Vec<usize>, usize) {
    let mut out = existing.to_vec();
    let mut added = Vec::new();
    let mut next_anchor = anchor;
    for note in clipboard {
        if out.len() >= 128 { break; }
        let start = anchor.saturating_add(note.step);
        if start >= steps { continue; }
        let mut pasted = *note;
        pasted.step = start;
        pasted.length = pasted.length.min(steps - start).max(1);
        out.push(pasted);
        added.push(out.len() - 1);
        next_anchor = next_anchor.max(pasted.step + pasted.length);
    }
    (out, added, next_anchor.min(steps.saturating_sub(1)))
}

#[cfg(test)]
mod editing_tests {
    use super::*;
    fn note(key: u8, step: usize, length: usize) -> PianoNote {
        PianoNote { key, step, length, velocity: 0.8 }
    }
    #[test]
    fn group_move_is_order_independent_and_clamped_for_all_notes() {
        let notes = [note(60, 2, 1), note(64, 6, 2), note(107, 12, 3)];
        let forward = move_group(&notes, &[0, 1, 2], 99, 99, 16);
        let reverse = move_group(&notes, &[2, 1, 0], 99, 99, 16);
        assert_eq!(forward, reverse);
        assert!(forward.iter().all(|n| n.step + n.length <= 16 && (21..=108).contains(&n.key)));
        assert_eq!(forward[1].step - forward[0].step, 4);
        assert_eq!(forward[2].key, 108);
    }
    #[test]
    fn copy_normalizes_note_positions() {
        let notes = [note(60, 8, 2), note(64, 12, 1), note(67, 20, 3)];
        let copied = copy_note_selection(&notes, &[2, 0, 1]);
        assert_eq!(copied.iter().map(|n| n.step).collect::<Vec<_>>(), [0, 4, 12]);
    }
    #[test]
    fn paste_uses_anchor_and_clips_at_pattern_end() {
        let copied = [note(60, 0, 4), note(64, 4, 4)];
        let (pasted, indices, next) = paste_note_clipboard(&[], &copied, 8, 16);
        assert_eq!(indices, [0, 1]);
        assert_eq!(pasted.iter().map(|n| n.step).collect::<Vec<_>>(), [8, 12]);
        assert_eq!(next, 15);
        let (clipped, indices, _) = paste_note_clipboard(&[], &copied, 14, 16);
        assert_eq!(indices, [0]);
        assert_eq!(clipped[0].length, 2);
    }
}
