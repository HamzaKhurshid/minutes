/// How many frames of silence to add before the next sound, so a track that was interrupted stays in step
/// with the clock. Times are in seconds on a clock that does not run while the Mac sleeps.
/// Differences under 0.1 s are normal timing noise and are left alone.
func silenceFrames(startedAt: Double, now: Double, written: Int64, incoming: Int64, rate: Double = 16000) -> Int64 {
    let missing = Int64((now - startedAt) * rate) - written - incoming
    return missing > Int64(rate / 10) ? missing : 0
}
