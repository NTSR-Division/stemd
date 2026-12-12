//! Reports the memory MLX holds, and releases its cache.
//!
//! MLX keeps freed buffers in an allocator cache and does not return them to the system. That suits
//! a stream of work, since a track is thousands of allocations of a handful of shapes, but the
//! cache limit defaults to the device's recommended working set, so an idle server can keep most of
//! the machine's memory, almost none of it model weights, and push the machine into swap.
//!
//! Call [`release`] from an idle timer; between tracks it would slow the next track. Do not cap the
//! cache: MLX evicts and re-allocates inside a separation and still holds the whole cap.

/// The bytes MLX holds for arrays that still exist.
pub fn active() -> usize {
    mlx_rs::memory::active_memory().unwrap_or(0)
}

/// The bytes MLX holds for arrays that no longer exist.
pub fn cached() -> usize {
    mlx_rs::memory::cache_memory().unwrap_or(0)
}

/// The most MLX has held at once since the process started.
pub fn peak() -> usize {
    mlx_rs::memory::peak_memory().unwrap_or(0)
}

/// Give back everything MLX is holding for arrays that are gone, and report how
/// much that was. Nothing live is touched, so a loaded model stays loaded.
pub fn release() -> usize {
    let before = cached();
    let _ = mlx_rs::memory::clear_cache();
    before.saturating_sub(cached())
}
