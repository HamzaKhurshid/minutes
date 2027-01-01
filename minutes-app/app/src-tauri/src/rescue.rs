//! Keeping recordings safe: stopping the recorder cleanly, repairing audio files that were cut off, and
//! finding meetings that were left unfinished when Minutes closed.
use serde_json::Value;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

/// Asks a recorder to stop and waits for it to finish its files. Kills it only after `limit`.
/// Returns true when it finished by itself.
pub fn finish_child(child: &mut Child, limit: Duration) -> bool {
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(b"stop\n");
        let _ = si.flush();
    }
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) if t0.elapsed() < limit => std::thread::sleep(Duration::from_millis(50)),
            _ => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// Where the sound starts in a wav, the size its header claims, and the size really there.
fn data_chunk(f: &mut File) -> std::io::Result<Option<(u64, u64, u64)>> {
    let len = f.metadata()?.len();
    let mut head = vec![];
    f.seek(SeekFrom::Start(0))?;
    Read::by_ref(f).take(64 * 1024).read_to_end(&mut head)?;
    if head.len() < 12 || &head[..4] != b"RIFF" || &head[8..12] != b"WAVE" { return Ok(None); }
    let mut pos = 12usize;
    while pos + 8 <= head.len() {
        let size = u32::from_le_bytes([head[pos + 4], head[pos + 5], head[pos + 6], head[pos + 7]]) as u64;
        let start = pos as u64 + 8;
        if &head[pos..pos + 4] == b"data" { return Ok(Some((start, size, len.saturating_sub(start)))); }
        pos = (start + size + (size & 1)) as usize;
    }
    Ok(None)
}

/// Corrects the sizes in the header of a wav whose recorder never got to close it. Returns true if it was changed.
pub fn repair_wav(path: &Path) -> std::io::Result<bool> {
    let mut f = OpenOptions::new().read(true).write(true).open(path)?;
    let Some((start, claimed, real)) = data_chunk(&mut f)? else { return Ok(false) };
    let real = real - real % 2;
    if real == 0 || (claimed > 0 && claimed <= real) { return Ok(false); }
    f.seek(SeekFrom::Start(4))?;
    f.write_all(&((start + real - 8) as u32).to_le_bytes())?;
    f.seek(SeekFrom::Start(start - 4))?;
    f.write_all(&(real as u32).to_le_bytes())?;
    Ok(true)
}

/// Length of a 16 kHz mono 16-bit wav in seconds.
pub fn wav_seconds(path: &Path) -> f64 {
    let chunk = File::open(path).and_then(|mut f| data_chunk(&mut f)).ok().flatten();
    chunk.map(|(_, claimed, real)| claimed.min(real) as f64 / 32000.0).unwrap_or(0.0)
}

/// Meeting folders still marked as recording or being transcribed, oldest first.
pub fn unfinished(root: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(root) else { return vec![] };
    let mut out: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|d| {
        let meta = std::fs::read_to_string(d.join("meta.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
        meta.map(|m| matches!(m["status"].as_str(), Some("recording" | "processing"))).unwrap_or(false)
    }).collect();
    out.sort();
    out
}

/// Takes the "only one Minutes at a time" lock, trying for up to `wait` (a restarting Minutes needs a
/// moment to close). Hold on to the file to keep it; macOS releases it when the app ends, even in a crash.
pub fn single_instance(path: &Path, wait: Duration) -> Option<File> {
    let f = OpenOptions::new().create(true).truncate(false).write(true).open(path).ok()?;
    let t0 = Instant::now();
    loop {
        if f.try_lock().is_ok() { return Some(f); }
        if t0.elapsed() >= wait { return None; }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// What to do with a running recording when a detected call ends.
#[derive(Debug, PartialEq)]
pub enum AfterCall { Stop, Remind, Nothing }

/// `auto` is None when nothing is being recorded, else whether the recording was started for the detected
/// call. A recording you started yourself is yours to stop, so you only get a reminder.
pub fn after_call(auto: Option<bool>) -> AfterCall {
    match auto {
        Some(true) => AfterCall::Stop,
        Some(false) => AfterCall::Remind,
        None => AfterCall::Nothing,
    }
}

/// What to do when a call is detected.
#[derive(Debug, PartialEq)]
pub enum OnCall { Ask, Record, Ignore }

/// `remembered` is the saved choice for this app ("always" or "never"), if any.
pub fn on_call(remembered: Option<&str>, ask_before: bool) -> OnCall {
    match remembered { Some("always") => OnCall::Record, Some("never") => OnCall::Ignore, _ if ask_before => OnCall::Ask, _ => OnCall::Record }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{wav_has_sound, wav_samples, write_wav};
    use std::process::{Command, Stdio};
    use std::time::Instant;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("minutes-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn sh(script: &str) -> Child {
        Command::new("/bin/sh").args(["-c", script]).stdin(Stdio::piped()).spawn().unwrap()
    }

    #[test]
    fn recorder_gets_to_save_before_it_closes() {
        let d = tmp("finish");
        let saved = d.join("saved");
        let mut c = sh(&format!("read cmd; sleep 0.2; echo $cmd > '{}'", saved.display()));
        assert!(finish_child(&mut c, Duration::from_secs(5)));
        assert_eq!(std::fs::read_to_string(saved).unwrap().trim(), "stop");
    }

    #[test]
    fn recorder_that_hangs_is_killed_after_the_limit() {
        let mut c = sh("exec sleep 30");
        let t = Instant::now();
        assert!(!finish_child(&mut c, Duration::from_millis(300)));
        assert!(t.elapsed() >= Duration::from_millis(300) && t.elapsed() < Duration::from_secs(5));
        assert!(c.try_wait().unwrap().is_some(), "still running");
    }

    /// The header macOS leaves while recording: a filler chunk, and a data size of 0.
    fn cut_off_wav(path: &Path, samples: &[i16]) {
        write_wav(path, samples).unwrap();
        let good = std::fs::read(path).unwrap();
        let mut b = good[..36].to_vec();
        b[4..8].copy_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(b"FLLR"); b.extend_from_slice(&8u32.to_le_bytes()); b.extend_from_slice(&[0; 8]);
        b.extend_from_slice(b"data"); b.extend_from_slice(&0u32.to_le_bytes());
        b.extend_from_slice(&good[44..]);
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn cut_off_recording_is_readable_after_repair() {
        let p = tmp("repair").join("mic.wav");
        let samples = vec![1234i16; 32000];
        cut_off_wav(&p, &samples);
        assert!(wav_samples(&p).is_empty(), "the test file should start out broken");
        assert!(repair_wav(&p).unwrap());
        assert_eq!(wav_samples(&p), samples);
        assert_eq!(wav_seconds(&p), 2.0);
        let b = std::fs::read(&p).unwrap();
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize, b.len() - 8);
    }

    #[test]
    fn healthy_or_foreign_files_are_left_alone() {
        let d = tmp("healthy");
        let p = d.join("mic.wav");
        write_wav(&p, &[7i16; 16000]).unwrap();
        let before = std::fs::read(&p).unwrap();
        assert!(!repair_wav(&p).unwrap());
        assert_eq!(std::fs::read(&p).unwrap(), before);
        let other = d.join("notes.wav");
        std::fs::write(&other, b"this is not audio at all").unwrap();
        assert!(!repair_wav(&other).unwrap());
        assert_eq!(std::fs::read(&other).unwrap(), b"this is not audio at all");
    }

    #[test]
    fn only_unfinished_meetings_are_found() {
        let d = tmp("unfinished");
        for (id, status) in [("3", "processing"), ("1", "recording"), ("2", "ready"), ("4", "failed")] {
            std::fs::create_dir_all(d.join(id)).unwrap();
            std::fs::write(d.join(id).join("meta.json"), format!("{{\"status\":\"{status}\"}}")).unwrap();
        }
        std::fs::create_dir_all(d.join("5")).unwrap();
        assert_eq!(unfinished(&d), vec![d.join("1"), d.join("3")]);
    }

    #[test]
    fn second_copy_cannot_take_the_lock_until_the_first_closes() {
        let p = tmp("lock").join("lock");
        let first = single_instance(&p, Duration::ZERO);
        assert!(first.is_some());
        assert!(single_instance(&p, Duration::from_millis(200)).is_none());
        drop(first);
        assert!(single_instance(&p, Duration::ZERO).is_some());
    }

    #[test]
    fn a_call_ending_does_not_stop_a_manual_recording() {
        assert_eq!(after_call(Some(true)), AfterCall::Stop);
        assert_eq!(after_call(Some(false)), AfterCall::Remind);
        assert_eq!(after_call(None), AfterCall::Nothing);
    }

    #[test]
    fn calls_are_recorded_without_asking_when_asking_is_off() {
        assert_eq!(on_call(None, true), OnCall::Ask);
        assert_eq!(on_call(None, false), OnCall::Record);
        assert_eq!(on_call(Some("never"), false), OnCall::Ignore);
        assert_eq!(on_call(Some("always"), true), OnCall::Record);
    }

    #[test]
    fn someone_who_speaks_briefly_in_a_long_meeting_is_heard() {
        let d = tmp("brief");
        // 10 minutes of silence with 3 seconds of speech (0.5% of the meeting)
        let mut s = vec![0i16; 600 * 16000];
        for (i, v) in s[100 * 16000..103 * 16000].iter_mut().enumerate() { *v = if i % 2 == 0 { 3000 } else { -3000 }; }
        write_wav(&d.join("a.wav"), &s).unwrap();
        assert!(wav_has_sound(&d.join("a.wav")));
        // a single click is not speech
        let mut s = vec![0i16; 60 * 16000];
        for v in s[16000..17600].iter_mut() { *v = 9000; }
        write_wav(&d.join("b.wav"), &s).unwrap();
        assert!(!wav_has_sound(&d.join("b.wav")));
    }
}
