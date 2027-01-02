pub(super) fn in_scale(key: u8, root: usize, mode: usize) -> bool {
    let pitch = (key as usize + 12 - root % 12) % 12;
    match mode {
        1 => [0, 2, 4, 5, 7, 9, 11].contains(&pitch),
        2 => [0, 2, 3, 5, 7, 8, 10].contains(&pitch),
        _ => true,
    }
}
pub(super) fn quantize_step(step: usize, length: usize, steps: usize, grid: usize) -> usize {
    let grid = grid.max(1);
    ((step + grid / 2) / grid * grid).min(steps.saturating_sub(length))
}
pub(super) fn fit_key_to_scale(key: u8, root: usize, mode: usize) -> u8 {
    if in_scale(key, root, mode) { return key; }
    for distance in 1..=11u8 {
        if key >= 21 + distance && in_scale(key - distance, root, mode) { return key - distance; }
        if key <= 108 - distance && in_scale(key + distance, root, mode) { return key + distance; }
    }
    key.clamp(21, 108)
}

pub(super) fn quick_chop(
    notes: &[super::PianoNote],
    indices: &[usize],
    slice_steps: usize,
) -> (Vec<super::PianoNote>, Vec<usize>) {
    let selected: std::collections::HashSet<usize> = if indices.is_empty() {
        (0..notes.len()).collect()
    } else {
        indices.iter().copied().filter(|&i| i < notes.len()).collect()
    };
    let slice_steps = slice_steps.max(1);
    let mut output: Vec<(super::PianoNote, bool)> = Vec::with_capacity(notes.len().min(128));
    for (index, note) in notes.iter().copied().enumerate() {
        if !selected.contains(&index) {
            output.push((note, false));
            continue;
        }
        let end = note.step.saturating_add(note.length.max(1));
        let mut start = note.step;
        while start < end && output.len() < 128 {
            let mut segment = note;
            segment.step = start;
            segment.length = end.saturating_sub(start).min(slice_steps).max(1);
            output.push((segment, true));
            start = start.saturating_add(slice_steps);
        }
    }
    output.sort_by_key(|(note, _)| (note.step, note.key));
    let mut selected_indices = Vec::new();
    let result = output.into_iter().enumerate().map(|(index, (note, is_selected))| {
        if is_selected { selected_indices.push(index); }
        note
    }).collect();
    (result, selected_indices)
}

pub(super) fn glue_notes(
    notes: &[super::PianoNote],
    indices: &[usize],
) -> (Vec<super::PianoNote>, Vec<usize>) {
    use std::collections::{BTreeMap, HashSet};
    let selected: HashSet<usize> = if indices.is_empty() {
        (0..notes.len()).collect()
    } else {
        indices.iter().copied().filter(|&i| i < notes.len()).collect()
    };
    let mut by_pitch: BTreeMap<u8, Vec<super::PianoNote>> = BTreeMap::new();
    let mut output: Vec<(super::PianoNote, bool)> = Vec::with_capacity(notes.len());
    for (index, note) in notes.iter().copied().enumerate() {
        if selected.contains(&index) {
            by_pitch.entry(note.key).or_default().push(note);
        } else {
            output.push((note, false));
        }
    }
    for (_, mut group) in by_pitch {
        group.sort_by_key(|note| (note.step, note.length));
        let mut merged: Option<super::PianoNote> = None;
        for note in group {
            if let Some(current) = merged.as_mut() {
                let current_end = current.step.saturating_add(current.length);
                if note.step <= current_end {
                    let note_end = note.step.saturating_add(note.length.max(1));
                    current.length = current.length.max(note_end.saturating_sub(current.step));
                    current.velocity = current.velocity.max(note.velocity);
                    continue;
                }
            }
            if let Some(previous) = merged.replace(note) {
                output.push((previous, true));
            }
        }
        if let Some(previous) = merged {
            output.push((previous, true));
        }
    }
    output.sort_by_key(|(note, _)| (note.step, note.key));
    let mut selected_indices = Vec::new();
    let result = output.into_iter().enumerate().map(|(index, (note, is_selected))| {
        if is_selected { selected_indices.push(index); }
        note
    }).collect();
    (result, selected_indices)
}

pub(super) fn chord_progression(
    root: usize,
    mode: usize,
    steps: usize,
    velocity: f32,
) -> Vec<super::PianoNote> {
    if steps == 0 { return Vec::new(); }
    let scale: [u8; 7] = if mode == 2 {
        [0, 2, 3, 5, 7, 8, 10]
    } else {
        [0, 2, 4, 5, 7, 9, 11]
    };
    let degrees: [usize; 4] = if mode == 2 { [0, 5, 2, 6] } else { [0, 4, 5, 3] };
    let chord_quality: [[u8; 3]; 7] = if mode == 2 {
        [[0, 3, 7], [0, 3, 6], [0, 4, 7], [0, 3, 7], [0, 3, 7], [0, 4, 7], [0, 4, 7]]
    } else {
        [[0, 4, 7], [0, 3, 7], [0, 3, 7], [0, 4, 7], [0, 4, 7], [0, 3, 7], [0, 3, 6]]
    };
    let chord_length = (steps / 4).max(1);
    let mut notes = Vec::with_capacity(12);
    for (chord_index, degree) in degrees.into_iter().enumerate() {
        let start = chord_index * chord_length;
        if start >= steps { break; }
        let root_key = 48u16 + (root % 12) as u16 + scale[degree] as u16;
        let length = chord_length.min(steps - start).max(1);
        for interval in chord_quality[degree] {
            let key = root_key + interval as u16;
            if (21..=108).contains(&key) {
                notes.push(super::PianoNote {
                    key: key as u8,
                    step: start,
                    length,
                    velocity: velocity.clamp(0.01, 1.0),
                });
            }
        }
    }
    notes
}

pub(super) fn arpeggiate_selected(
    notes: &[super::PianoNote],
    indices: &[usize],
    mode: usize,
    spacing: usize,
    gate: usize,
    steps: usize,
) -> (Vec<super::PianoNote>, Vec<usize>) {
    use std::collections::HashSet;
    let selected: HashSet<usize> = indices.iter().copied().filter(|&i| i < notes.len()).collect();
    if selected.len() < 2 || steps == 0 {
        return (notes.to_vec(), Vec::new());
    }
    let mut chord: Vec<super::PianoNote> = selected.iter().map(|&i| notes[i]).collect();
    chord.sort_by_key(|note| (note.key, note.step));
    let anchor = chord.iter().map(|note| note.step).min().unwrap_or(0);
    let mut order: Vec<usize> = (0..chord.len()).collect();
    match mode {
        1 => order.reverse(),
        2 if chord.len() > 2 => {
            order.extend((1..chord.len() - 1).rev());
        }
        3 => {
            let mut seed = chord.iter().fold(0x9E37_79B9u32, |state, note| {
                state.rotate_left(5) ^ (note.key as u32).wrapping_mul(0x45D9_F3B)
            });
            for i in (1..order.len()).rev() {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let j = (seed as usize) % (i + 1);
                order.swap(i, j);
            }
        }
        _ => {}
    }
    let spacing = spacing.max(1);
    let gate = gate.max(1);
    let mut result: Vec<(super::PianoNote, bool)> = notes.iter().copied()
        .enumerate()
        .filter_map(|(index, note)| (!selected.contains(&index)).then_some((note, false)))
        .collect();
    for (rank, chord_index) in order.into_iter().enumerate() {
        if result.len() >= 128 { break; }
        let start = anchor.saturating_add(rank.saturating_mul(spacing));
        if start >= steps { break; }
        let mut note = chord[chord_index];
        note.step = start;
        note.length = gate.min(steps - start).max(1);
        result.push((note, true));
    }
    result.sort_by_key(|(note, _)| (note.step, note.key));
    let mut selected_after = Vec::new();
    let output = result.into_iter().enumerate().map(|(index, (note, is_selected))| {
        if is_selected { selected_after.push(index); }
        note
    }).collect();
    (output, selected_after)
}

pub(super) fn strum_selected(notes: &mut [super::PianoNote], indices: &[usize], spacing: usize, steps: usize) {
    let mut ordered: Vec<usize> = indices.iter().copied().filter(|&i| i < notes.len()).collect();
    ordered.sort_by_key(|&i| (notes[i].step, notes[i].key));
    for (rank, index) in ordered.into_iter().enumerate() {
        let shift = rank.saturating_mul(spacing);
        let note = &mut notes[index];
        note.step = note.step.saturating_add(shift).min(steps.saturating_sub(1));
        note.length = note.length.min(steps.saturating_sub(note.step)).max(1);
    }
}
#[cfg(test)]
mod piano_tools_tests {
    use super::*;

    fn note(key: u8, step: usize, length: usize) -> super::super::PianoNote {
        super::super::PianoNote { key, step, length, velocity: 0.8 }
    }

    #[test]
    fn quick_chop_splits_selected_notes_and_keeps_remainder() {
        let notes = [note(60, 0, 10), note(64, 12, 4)];
        let (chopped, selected) = quick_chop(&notes, &[0], 4);
        assert_eq!(chopped.len(), 4);
        assert_eq!(chopped[0].length, 4);
        assert_eq!(chopped[1].length, 4);
        assert_eq!(chopped[2].length, 2);
        assert_eq!(chopped[3], notes[1]);
        assert_eq!(selected, [0, 1, 2]);
    }
    #[test]
    fn quick_chop_all_notes_when_selection_is_empty() {
        let notes = [note(60, 0, 2), note(64, 4, 8)];
        let (chopped, selected) = quick_chop(&notes, &[], 4);
        assert_eq!(chopped.iter().map(|n| n.length).collect::<Vec<_>>(), [2, 4, 4]);
        assert_eq!(selected, [0, 1, 2]);
    }
    #[test]
    fn glue_joins_touching_notes_of_the_same_pitch_only() {
        let notes = [note(60, 0, 4), note(60, 4, 3), note(64, 0, 4), note(60, 10, 2)];
        let (glued, selected) = glue_notes(&notes, &[0, 1, 3]);
        assert_eq!(glued.len(), 3);
        assert_eq!(glued[0].key, 60);
        assert_eq!(glued[0].step, 0);
        assert_eq!(glued[0].length, 7);
        assert_eq!(glued[1], notes[2]);
        assert_eq!(glued[2], notes[3]);
        assert_eq!(selected, [0, 2]);
    }

    #[test]
    fn scales() {
        assert!(in_scale(60, 0, 1));
        assert!(!in_scale(61, 0, 1));
        assert!(in_scale(63, 0, 2));
    }
    #[test]
    fn quantize_bounds() {
        assert_eq!(quantize_step(7, 2, 16, 4), 8);
        assert_eq!(quantize_step(15, 2, 16, 4), 14);
    }
    #[test]
    fn progression_generates_four_in_key_chords() {
        let notes=chord_progression(0,1,64,0.8);
        assert_eq!(notes.len(),12);
        assert_eq!(notes.iter().map(|n|n.step).collect::<Vec<_>>(),[0,0,0,16,16,16,32,32,32,48,48,48]);
        assert!(notes.iter().all(|n|in_scale(n.key,0,1)));
        assert!(notes.iter().all(|n|n.length==16));
    }
    #[test]
    fn minor_progression_stays_in_minor_scale() {
        let notes=chord_progression(9,2,32,0.7);
        assert_eq!(notes.len(),12);
        assert!(notes.iter().all(|n|in_scale(n.key,9,2)));
    }
    #[test]
    fn arpeggiator_replaces_only_the_selected_notes() {
        let notes=[note(64,0,4),note(60,0,4),note(67,0,4),note(48,8,2)];
        let (arp, selected)=arpeggiate_selected(&notes,&[0,1,2],0,2,1,16);
        assert_eq!(arp.len(),4);
        assert_eq!(arp[0],note(48,8,2));
        let generated:Vec<_>=selected.iter().map(|&i|arp[i]).collect();
        assert_eq!(generated.iter().map(|n|n.key).collect::<Vec<_>>(),[60,64,67]);
        assert_eq!(generated.iter().map(|n|n.step).collect::<Vec<_>>(),[0,2,4]);
        assert!(generated.iter().all(|n|n.length==1));
    }
    #[test]
    fn arpeggiator_down_and_up_down_preserve_pitch_membership() {
        let notes=[note(60,0,4),note(64,0,4),note(67,0,4),note(72,0,4)];
        let (down, down_ids)=arpeggiate_selected(&notes,&[0,1,2,3],1,1,1,16);
        assert_eq!(down_ids.iter().map(|&i|down[i].key).collect::<Vec<_>>(),[72,67,64,60]);
        let (up_down, ids)=arpeggiate_selected(&notes,&[0,1,2,3],2,1,1,16);
        assert_eq!(ids.iter().map(|&i|up_down[i].key).collect::<Vec<_>>(),[60,64,67,72,67,64]);
    }

    #[test]
    fn fit_to_major_and_minor_scale() {
        assert_eq!(fit_key_to_scale(61, 0, 1), 60);
        assert_eq!(fit_key_to_scale(64, 0, 2), 63);
        assert_eq!(fit_key_to_scale(64, 0, 0), 64);
    }
}
