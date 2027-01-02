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
    fn fit_to_major_and_minor_scale() {
        assert_eq!(fit_key_to_scale(61, 0, 1), 60);
        assert_eq!(fit_key_to_scale(64, 0, 2), 63);
        assert_eq!(fit_key_to_scale(64, 0, 0), 64);
    }
}
