fn chunks_per_tick(game: &mut Game<'_>, packet: &C) -> ::core::ops::ControlFlow<Result<()>> {
    if !matches!(packet, C::ChunkBatchFinished(_)) {
        return ::core::ops::ControlFlow::Continue(());
    }
    game.send(S::ChunkBatchReceived(play::ChunkBatchReceived {
        chunks_per_tick: ::fast_chunks::CHUNKS_PER_TICK,
    }));
    ::core::ops::ControlFlow::Break(Ok(()))
}
