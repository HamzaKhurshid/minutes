//! Cleaning up the speech engine's lines before they become a transcript:
//! - correct start and end times (the engine's are off around skipped silences),
//! - remove text the engine invents (made-up name labels, repeated loops, words where there was no sound),
//! - split a line where the speaker changes in the middle of it, using the time of every word.

/// Marks that end a sentence, in common scripts.
pub const SENTENCE_END: [char; 9] = ['.', '?', '!', '۔', '؟', '。', '？', '！', '।'];
/// Marks where a line can be split: sentence ends plus commas and semicolons.
const SPLIT_MARKS: [char; 14] = ['.', '?', '!', '۔', '؟', '。', '？', '！', '।', ',', ';', '،', '、', '，'];

/// One word with its time in the track (seconds).
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub a: f64,
    pub b: f64,
    /// The word as written, with its leading space if it had one (" Nick", "'s", ",").
    pub text: String,
}

/// One line from the speech engine.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub a: f64,
    pub b: f64,
    pub text: String,
    /// Word timings, when known. Empty when the text was changed by the clean-up.
    pub words: Vec<Word>,
}

impl Line {
    #[cfg(test)]
    pub fn plain(a: f64, b: f64, text: &str) -> Line { Line { a, b, text: text.to_string(), words: vec![] } }
}

/// Builds words from the engine's tokens (pieces of words). A token starting with a space starts a new
/// word; other tokens (endings like "'s", punctuation) join the word before. Token times are in the engine's
/// own clock, which skips silences, so they are stretched onto the line's real start and end.
pub fn words_from_tokens(tokens: &[(f64, f64, String)], line_a: f64, line_b: f64) -> Vec<Word> {
    let toks: Vec<&(f64, f64, String)> = tokens.iter().filter(|t| !t.2.starts_with("[_") && !t.2.is_empty()).collect();
    if toks.is_empty() { return vec![]; }
    let t0 = toks.iter().map(|t| t.0).fold(f64::MAX, f64::min);
    let t1 = toks.iter().map(|t| t.1).fold(f64::MIN, f64::max);
    let map = |t: f64| if t1 > t0 { line_a + (t - t0) * (line_b - line_a) / (t1 - t0) } else { line_a };
    let mut words: Vec<Word> = vec![];
    for (a, b, text) in toks {
        let starts_word = text.starts_with(' ') || words.is_empty();
        if starts_word {
            words.push(Word { a: map(*a), b: map(*b), text: text.clone() });
        } else if let Some(w) = words.last_mut() {
            w.b = map(*b).max(w.b);
            w.text.push_str(text);
        }
    }
    words
}

fn window_rms(samples: &[i16], s: usize, e: usize, win: usize) -> Vec<f32> {
    samples[s..e].chunks(win).map(|w| (w.iter().map(|&x| (x as f32 / 32768.0).powi(2)).sum::<f32>() / w.len() as f32).sqrt()).collect()
}

/// Moves each line's start forward to where its sound really begins, and its end back to where it really
/// stops. A short leftover at the edge (under 0.6 s, usually the previous or next speaker) is skipped, then
/// a pause of at least 0.5 s marks the edge. Lines that already start and end on speech are left alone.
pub fn fix_times(samples: &[i16], lines: &mut [Line]) {
    if samples.is_empty() { return; }
    let win = 800usize; // 50 ms at 16 kHz
    let secs = |n: usize| n as f64 * 0.05;
    // Returns how many windows to cut from the front of `rms` (0 when the edge is already speech).
    let cut = |rms: &[f32]| -> usize {
        let peak = rms.iter().cloned().fold(0.0f32, f32::max);
        if peak <= 0.0 { return 0; }
        let loud = |k: usize| rms[k] >= peak * 0.1;
        let mut k = 0;
        while k < rms.len() && loud(k) { k += 1; }
        if secs(k) > 0.6 { return 0; }
        let mut q = k;
        while q < rms.len() && !loud(q) { q += 1; }
        if q < rms.len() && secs(q - k) >= 0.5 { q } else { 0 }
    };
    for l in lines.iter_mut() {
        let (s, e) = (((l.a * 16000.0) as usize).min(samples.len()), ((l.b * 16000.0) as usize).min(samples.len()));
        if e <= s + win * 4 { continue; }
        let mut rms = window_rms(samples, s, e, win);
        let front = cut(&rms);
        rms.reverse();
        let back = cut(&rms);
        let n = rms.len();
        if front + back >= n { continue; }
        let new_a = if front > 0 { (s + front * win) as f64 / 16000.0 } else { l.a };
        let new_b = if back > 0 { ((s + (n - back) * win) as f64 / 16000.0).min(l.b) } else { l.b };
        if new_b - new_a >= 0.2 {
            // The word times were spread over the old start and end; spread them over the new ones.
            let (oa, ob) = (l.a, l.b);
            let map = |t: f64| new_a + (t - oa) * (new_b - new_a) / (ob - oa);
            for w in l.words.iter_mut() { w.a = map(w.a); w.b = map(w.b); }
            l.a = new_a; l.b = new_b;
        }
    }
}

fn norm_words(t: &str) -> Vec<String> {
    t.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(String::from).collect()
}

/// "Gernot Wagner: Dark factory…" → "Dark factory…". The engine sometimes writes a made-up name label in
/// front of a line, copied from transcripts it learned from. Only one to three capitalised words followed by
/// a colon at the very start are removed, and only when more text follows.
pub fn strip_name_label(text: &str) -> Option<String> {
    let t = text.trim_start();
    let colon = t.find(':')?;
    if colon == 0 || colon > 40 { return None; }
    let head = &t[..colon];
    let words: Vec<&str> = head.split_whitespace().collect();
    if words.is_empty() || words.len() > 3 { return None; }
    if !words.iter().all(|w| w.chars().next().map(|c| c.is_uppercase()).unwrap_or(false) && w.chars().all(|c| c.is_alphabetic() || c == '-' || c == '\'' || c == '.')) { return None; }
    let rest = t[colon + 1..].trim_start();
    if rest.split_whitespace().count() < 2 { return None; }
    Some(rest.to_string())
}

/// Collapses a phrase the engine repeated three or more times in a row into one copy.
pub fn collapse_repeats(text: &str) -> Option<String> {
    let toks: Vec<&str> = text.split_whitespace().collect();
    let key = |w: &str| w.to_lowercase().trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let keys: Vec<String> = toks.iter().map(|w| key(w)).collect();
    let mut out: Vec<&str> = vec![];
    let mut i = 0;
    let mut changed = false;
    while i < toks.len() {
        let mut skipped = false;
        for n in (2..=12).rev() {
            if i + n * 3 > toks.len() { continue; }
            let unit = &keys[i..i + n];
            if unit.iter().all(|k| k.is_empty()) { continue; }
            let mut reps = 1;
            while i + n * (reps + 1) <= toks.len() && &keys[i + n * reps..i + n * (reps + 1)] == unit { reps += 1; }
            if reps >= 3 {
                out.extend_from_slice(&toks[i..i + n]);
                i += n * reps;
                changed = true;
                skipped = true;
                break;
            }
        }
        if !skipped { out.push(toks[i]); i += 1; }
    }
    if changed { Some(out.join(" ")) } else { None }
}

/// What the clean-up did, for the log.
#[derive(Default, Debug, PartialEq)]
pub struct Cleaned { pub labels: usize, pub repeats: usize, pub duplicates: usize, pub silent: usize }

/// Removes text the engine invented: name labels, repeated loops, a line repeated straight after itself,
/// and lines where the audio has no speech-level sound at all.
pub fn clean(samples: &[i16], lines: Vec<Line>) -> (Vec<Line>, Cleaned) {
    let mut c = Cleaned::default();
    // How loud speech is on this track: the 95th percentile of 50 ms windows.
    let reference = if samples.is_empty() { 0.0 } else {
        let mut r = window_rms(samples, 0, samples.len(), 800);
        r.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        r[(r.len() as f64 * 0.95) as usize % r.len().max(1)]
    };
    let mut out: Vec<Line> = vec![];
    for mut l in lines {
        if let Some(t) = strip_name_label(&l.text) { l.text = t; l.words.clear(); c.labels += 1; }
        if let Some(t) = collapse_repeats(&l.text) { l.text = t; l.words.clear(); c.repeats += 1; }
        if l.text.trim().is_empty() { continue; }
        if reference > 0.0 {
            let (s, e) = (((l.a * 16000.0) as usize).min(samples.len()), ((l.b * 16000.0) as usize).min(samples.len()));
            if e > s {
                let peak = window_rms(samples, s, e, 800).into_iter().fold(0.0f32, f32::max);
                if peak < reference * 0.1 && peak < 0.01 { c.silent += 1; continue; }
            }
        }
        out.push(l);
    }
    // A sentence said twice can be real; the same line three or more times in a row is the engine stuck
    // in a loop, so only the first copy is kept.
    let mut kept: Vec<Line> = Vec::with_capacity(out.len());
    let mut i = 0;
    while i < out.len() {
        let n = norm_words(&out[i].text);
        let mut j = i + 1;
        while n.len() >= 3 && j < out.len() && norm_words(&out[j].text) == n { j += 1; }
        if j - i >= 3 { kept.push(out[i].clone()); c.duplicates += j - i - 1; }
        else { kept.extend_from_slice(&out[i..j]); }
        i = j;
    }
    (kept, c)
}

/// The speaker talking at time t: the turn that contains it, else the nearest turn within 1 second.
fn speaker_at(turns: &[(f64, f64, u32)], t: f64) -> Option<u32> {
    if let Some(x) = turns.iter().find(|(a, b, _)| *a <= t && t <= *b) { return Some(x.2); }
    turns.iter().map(|(a, b, id)| ((if t < *a { a - t } else { t - b }), *id)).filter(|(d, _)| *d <= 1.0)
        .min_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal)).map(|x| x.1)
}

/// The speaker who talks most during a stretch, else the nearest one.
fn main_speaker(turns: &[(f64, f64, u32)], a: f64, b: f64) -> Option<u32> {
    let mut best: Option<(f64, u32)> = None;
    for (ts, te, id) in turns {
        let o = (b.min(*te) - a.max(*ts)).max(0.0);
        if o > 0.0 && best.map(|x| o > x.0).unwrap_or(true) { best = Some((o, *id)); }
    }
    if let Some(b) = best { return Some(b.1); }
    let mid = (a + b) / 2.0;
    turns.iter().map(|(ts, te, id)| ((mid - (ts + te) / 2.0).abs(), *id))
        .min_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal)).map(|x| x.1)
}

/// Gives every line a speaker. When the words of one line belong to different speakers, the line is split
/// where the speaker changes. Very short changes (under 3 words and under a second) are treated as noise.
pub fn split_by_speaker(lines: Vec<Line>, turns: &[(f64, f64, u32)]) -> Vec<(Line, Option<u32>)> {
    let mut out = vec![];
    for l in lines {
        if l.words.len() < 4 || turns.is_empty() {
            let id = main_speaker(turns, l.a, l.b);
            out.push((l, id));
            continue;
        }
        let mut ids: Vec<Option<u32>> = l.words.iter().map(|w| speaker_at(turns, (w.a + w.b) / 2.0)).collect();
        // Words without a speaker take their neighbour's.
        for i in 1..ids.len() { if ids[i].is_none() { ids[i] = ids[i - 1]; } }
        for i in (0..ids.len().saturating_sub(1)).rev() { if ids[i].is_none() { ids[i] = ids[i + 1]; } }
        // Runs of the same speaker: (first word, last word, speaker).
        let runs = |ids: &[Option<u32>]| -> Vec<(usize, usize, Option<u32>)> {
            let mut r: Vec<(usize, usize, Option<u32>)> = vec![];
            for (i, id) in ids.iter().enumerate() {
                match r.last_mut() { Some(x) if x.2 == *id => x.1 = i, _ => r.push((i, i, *id)) }
            }
            r
        };
        // Fold short runs into the run before them (or after, for the first one) until none are left.
        loop {
            let r = runs(&ids);
            if r.len() < 2 { break; }
            let short = r.iter().position(|(a, b, _)| b - a + 1 < 3 && l.words[*b].b - l.words[*a].a < 1.0);
            let Some(k) = short else { break };
            let into = if k > 0 { r[k - 1].2 } else { r[1].2 };
            for i in r[k].0..=r[k].1 { ids[i] = into; }
        }
        // Word times are approximate, so a change of speaker found by time can be a word or two off.
        // When a punctuation mark is within two words of it, move the split to just after that mark.
        let r = runs(&ids);
        for k in 1..r.len() {
            let at = r[k].0; // first word of the next speaker
            let ends = |j: usize| l.words[j - 1].text.trim_end().ends_with(SPLIT_MARKS);
            let lo = (at.saturating_sub(2)).max(r[k - 1].0 + 1);
            let hi = (at + 2).min(r[k].1);
            let best = (lo..=hi).filter(|&j| j > 0 && ends(j)).min_by_key(|&j| (j as i64 - at as i64).abs());
            if let Some(j) = best {
                for i in j.min(at)..j.max(at) { ids[i] = if j < at { r[k].2 } else { r[k - 1].2 }; }
            }
        }
        let r = runs(&ids);
        if r.len() < 2 {
            let id = r.first().and_then(|x| x.2).or_else(|| main_speaker(turns, l.a, l.b));
            out.push((l, id));
            continue;
        }
        let last = r.len() - 1;
        for (k, (wa, wb, id)) in r.iter().enumerate() {
            let words = l.words[*wa..=*wb].to_vec();
            let text = words.iter().map(|w| w.text.as_str()).collect::<String>().trim().to_string();
            let a = if k == 0 { l.a } else { words[0].a };
            let b = if k == last { l.b } else { words[words.len() - 1].b };
            out.push((Line { a, b, text, words }, *id));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(secs: f64, amp: i16) -> Vec<i16> { (0..(secs * 16000.0) as usize).map(|i| if i % 2 == 0 { amp } else { -amp }).collect() }
    fn quiet(secs: f64) -> Vec<i16> { vec![0; (secs * 16000.0) as usize] }

    #[test]
    fn end_time_is_pulled_back_to_the_speech() {
        // speech 0-1 s, then 9 s of silence; the engine said the line ends at 10 s
        let mut s = tone(1.0, 8000); s.extend(quiet(9.0));
        let mut l = vec![Line::plain(0.0, 10.0, "Yes.")];
        fix_times(&s, &mut l);
        assert!(l[0].b > 0.9 && l[0].b < 1.2, "{:?}", l[0]);
    }

    #[test]
    fn start_time_skips_previous_speakers_tail() {
        // 0.3 s tail of someone else, 2 s pause, then 2 s of speech
        let mut s = tone(0.3, 8000); s.extend(quiet(2.0)); s.extend(tone(2.0, 8000));
        let mut l = vec![Line::plain(0.0, 4.3, "Hello there.")];
        fix_times(&s, &mut l);
        assert!((l[0].a - 2.3).abs() < 0.1, "{:?}", l[0]);
    }

    #[test]
    fn name_labels_are_removed() {
        assert_eq!(strip_name_label("Gernot Wagner: Dark factory that comes from actual"), Some("Dark factory that comes from actual".into()));
        assert_eq!(strip_name_label("The plan is: we ship on Friday"), None);
        assert_eq!(strip_name_label("Note: yes"), None);
    }

    #[test]
    fn repeated_loops_collapse() {
        let t = "I'm not sure what happened last month, but I'm not sure what happened last month, but I'm not sure what happened last month, but";
        let c = collapse_repeats(t).unwrap();
        assert!(c.matches("not sure").count() == 1, "{c}");
        assert_eq!(collapse_repeats("we we should go"), None);
    }

    #[test]
    fn silent_and_duplicate_lines_are_dropped() {
        let mut s = tone(2.0, 8000); s.extend(quiet(4.0)); s.extend(tone(2.0, 8000));
        let lines = vec![Line::plain(0.0, 0.6, "Real speech here again."), Line::plain(0.6, 1.2, "Real speech here again."),
                         Line::plain(1.2, 2.0, "Real speech here again."), Line::plain(2.5, 5.5, "Thank you for watching."),
                         Line::plain(6.0, 7.0, "We should ship it."), Line::plain(7.0, 8.0, "We should ship it.")];
        let (out, c) = clean(&s, lines);
        // a loop of three becomes one; a sentence said twice stays; the line in silence goes
        assert_eq!(out.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec!["Real speech here again.", "We should ship it.", "We should ship it."]);
        assert_eq!(c.silent, 1);
        assert_eq!(c.duplicates, 2);
    }

    fn w(a: f64, b: f64, t: &str) -> Word { Word { a, b, text: t.into() } }

    #[test]
    fn line_is_split_where_speaker_changes() {
        let words = vec![w(0.0, 0.4, " is"), w(0.4, 0.8, " that"), w(0.8, 1.2, " right"), w(1.2, 1.4, "?"),
                         w(2.0, 2.4, " Yes"), w(2.4, 2.8, " it"), w(2.8, 3.4, " is"), w(3.4, 4.0, " exactly")];
        let l = Line { a: 0.0, b: 4.0, text: "is that right? Yes it is exactly".into(), words };
        let turns = vec![(0.0, 1.6, 0), (1.8, 4.2, 1)];
        let out = split_by_speaker(vec![l], &turns);
        assert_eq!(out.len(), 2, "{out:?}");
        assert_eq!(out[0].0.text, "is that right ?".replace(" ?", "?"));
        assert_eq!(out[1].0.text, "Yes it is exactly");
        assert_eq!((out[0].1, out[1].1), (Some(0), Some(1)));
    }

    #[test]
    fn split_moves_to_nearby_punctuation() {
        // the speaker change is found one word late ("Yes" still looks like the first speaker)
        let words = vec![w(0.0, 0.4, " is"), w(0.4, 0.8, " that"), w(0.8, 1.2, " right?"), w(1.2, 1.6, " Yes"),
                         w(1.6, 2.4, " it"), w(2.4, 3.0, " is"), w(3.0, 3.6, " exactly")];
        let l = Line { a: 0.0, b: 3.6, text: String::new(), words };
        let out = split_by_speaker(vec![l], &[(0.0, 1.7, 0), (1.7, 3.6, 1)]);
        assert_eq!(out.iter().map(|x| x.0.text.as_str()).collect::<Vec<_>>(), vec!["is that right?", "Yes it is exactly"]);
    }

    #[test]
    fn short_flicker_does_not_split() {
        let words = vec![w(0.0, 0.5, " one"), w(0.5, 1.0, " two"), w(1.0, 1.2, " three"), w(1.2, 1.7, " four"), w(1.7, 2.2, " five")];
        let l = Line { a: 0.0, b: 2.2, text: "one two three four five".into(), words };
        let turns = vec![(0.0, 1.0, 0), (1.0, 1.25, 1), (1.25, 2.2, 0)];
        let out = split_by_speaker(vec![l], &turns);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].1, Some(0));
    }

    #[test]
    fn tokens_join_into_words_on_the_real_clock() {
        let toks = vec![(10.0, 10.2, "[_BEG_]".to_string()), (10.2, 10.5, " He".into()), (10.5, 10.6, "'s".into()), (10.6, 11.0, " nice".into()), (11.0, 11.2, ".".into())];
        let ws = words_from_tokens(&toks, 20.0, 21.0);
        assert_eq!(ws.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), vec![" He's", " nice."]);
        assert!((ws[0].a - 20.0).abs() < 1e-6 && (ws[1].b - 21.0).abs() < 1e-6);
    }
}
