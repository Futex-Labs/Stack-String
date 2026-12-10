/// Computes the combined buffer size of two [`crate::Str`]s for [`crate::Str::concat_str`].
pub const CONCAT_SIZE<const A: usize, const B: usize>: usize = A + B;
