//! What a move gives up, as a store's record keeps it (from `worked.rs` of the solved-positions bot, whose solver part is not here).

/// The hp a turn gives up, in hundredths (12.00 on a bare move: that much or more), and over how many ticks fewer than
/// the record's that was worked out (0 to 3), in the 16 bits where other records have the odds.
pub fn given(hp: f64, fewer: u32) -> f32 {
    ((hp.max(0.0) * 100.0).round().min(16383.0) as u32 | fewer.min(3) << 14) as f32
}

/// What `given` was made of.
pub fn gives(v: f32) -> (f64, u32) {
    (((v as u32) & 16383) as f64 / 100.0, v as u32 >> 14)
}
