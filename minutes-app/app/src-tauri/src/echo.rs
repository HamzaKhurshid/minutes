//! Removing the meeting sound from your microphone track after a call.
//!
//! When the other speakers come out of your Mac's speakers, your microphone hears them too. macOS can remove
//! that while recording, but it turns down the sound of every other app to do so. Minutes records the
//! microphone as it is and cleans it afterwards instead: the meeting audio was recorded separately, so what
//! the microphone heard of it can be worked out and taken away. Nothing happens to a microphone that did not
//! hear the meeting (headphones).
//!
//! How: 1. find how much later the microphone hears the meeting audio; 2. learn how the room changes the sound
//! with an adaptive filter (a partitioned frequency-domain Kalman filter, which keeps its balance while you
//! talk over the others) and subtract the result; 3. turn down what is left of the echo, per frequency band.
use std::f32::consts::PI;

const RATE: usize = 16000;
/// The filter works in steps of 16 ms.
const BLOCK: usize = 256;
const FFT: usize = BLOCK * 2;
const BINS: usize = BLOCK + 1;
/// How much room sound the filter can follow: 24 steps, 384 ms.
const PARTS: usize = 24;
/// The filter starts this much before the delay that was found, because that is never exact.
const LEAD: i64 = 3 * BLOCK as i64;
/// The delay is looked up for every stretch of this length, because two devices' clocks drift apart.
const CHUNK: usize = 20 * RATE;
/// Delays looked at. A little before zero, because the start times of the tracks are not exact. Not further:
/// your own voice coming back from the meeting arrives in the other direction and must not be removed.
const MIN_LAG: i64 = -(RATE as i64) / 10;
const MAX_LAG: i64 = (RATE as i64) * 7 / 10;
/// How far the delay must stand out from chance before it counts as an echo.
const SURE: f32 = 8.0;
/// Bands for step 3, in bins of 31 Hz.
const BANDS: [usize; 15] = [0, 4, 8, 12, 17, 23, 30, 38, 48, 60, 76, 98, 128, 180, BINS];
const NB: usize = BANDS.len() - 1;

#[derive(Clone, Copy, Default)]
struct C { re: f32, im: f32 }
impl C {
    fn mul(self, o: C) -> C { C { re: self.re * o.re - self.im * o.im, im: self.re * o.im + self.im * o.re } }
    /// The conjugate of self times o.
    fn cmul(self, o: C) -> C { C { re: self.re * o.re + self.im * o.im, im: self.re * o.im - self.im * o.re } }
    fn pow(self) -> f32 { self.re * self.re + self.im * self.im }
}

/// A plain radix-2 Fourier transform for one size (a power of two).
struct Fft { n: usize, tw: Vec<C>, rev: Vec<u32> }
impl Fft {
    fn new(n: usize) -> Fft {
        let bits = n.trailing_zeros();
        Fft {
            n,
            tw: (0..n / 2).map(|k| { let a = -2.0 * std::f64::consts::PI * k as f64 / n as f64; C { re: a.cos() as f32, im: a.sin() as f32 } }).collect(),
            rev: (0..n as u32).map(|i| i.reverse_bits() >> (32 - bits)).collect(),
        }
    }
    fn run(&self, x: &mut [C], inverse: bool) {
        for i in 0..self.n { let j = self.rev[i] as usize; if i < j { x.swap(i, j); } }
        let mut len = 2;
        while len <= self.n {
            let (half, step) = (len / 2, self.n / len);
            for part in x.chunks_exact_mut(len) {
                let (a, b) = part.split_at_mut(half);
                for k in 0..half {
                    let mut w = self.tw[k * step];
                    if inverse { w.im = -w.im; }
                    let t = b[k].mul(w);
                    b[k] = C { re: a[k].re - t.re, im: a[k].im - t.im };
                    a[k] = C { re: a[k].re + t.re, im: a[k].im + t.im };
                }
            }
            len *= 2;
        }
        if inverse { let s = 1.0 / self.n as f32; for v in x.iter_mut() { v.re *= s; v.im *= s; } }
    }
    /// Spectrum (lower half) of a real signal.
    fn forward(&self, x: &[f32], buf: &mut Vec<C>, out: &mut [C]) {
        buf.clear();
        buf.extend(x.iter().map(|&v| C { re: v, im: 0.0 }));
        buf.resize(self.n, C::default());
        self.run(buf, false);
        out.copy_from_slice(&buf[..self.n / 2 + 1]);
    }
    /// Real signal from the lower half of its spectrum; left in `buf`.
    fn back(&self, x: &[C], buf: &mut Vec<C>) {
        buf.clear();
        buf.extend_from_slice(x);
        for k in (1..self.n / 2).rev() { buf.push(C { re: x[k].re, im: -x[k].im }); }
        self.run(buf, true);
    }
}

fn at(x: &[i16], i: i64) -> f32 {
    if i < 0 { 0.0 } else { x.get(i as usize).map(|v| *v as f32 / 32768.0).unwrap_or(0.0) }
}

/// How many samples later the microphone hears the meeting audio during mic[from..to], and how far that
/// stands out from chance. `shift` is where the meeting audio's first sample belongs on the microphone's clock.
fn find_delay(mic: &[i16], sys: &[i16], shift: i64, from: usize, to: usize, fft: &Fft) -> Option<(i64, f32)> {
    let win = RATE;
    let bins = fft.n / 2 + 1;
    let (mut sum, mut buf) = (vec![C::default(); bins], vec![]);
    let (mut a, mut b) = (vec![C::default(); bins], vec![C::default(); bins]);
    let mut used = 0;
    let mut p = from;
    while p + win <= to {
        let hann = |i: usize| 0.5 - 0.5 * (2.0 * PI * i as f32 / win as f32).cos();
        let m: Vec<f32> = (0..win).map(|i| at(mic, (p + i) as i64) * hann(i)).collect();
        let s: Vec<f32> = (0..win).map(|i| at(sys, (p + i) as i64 - shift) * hann(i)).collect();
        p += win / 2;
        if s.iter().map(|v| v * v).sum::<f32>() / (win as f32) < 1e-6 { continue; }   // nobody else is talking
        used += 1;
        fft.forward(&m, &mut buf, &mut a);
        fft.forward(&s, &mut buf, &mut b);
        for ((t, x), y) in sum.iter_mut().zip(&a).zip(&b) {
            // Only the timing counts, not the loudness, so one loud word does not decide everything.
            let c = y.cmul(*x);
            let n = c.pow().sqrt().max(1e-12);
            t.re += c.re / n; t.im += c.im / n;
        }
    }
    if used < 3 { return None; }
    // Speech only: 150 to 6000 Hz.
    let hz = |h: usize| h * fft.n / RATE;
    for (k, v) in sum.iter_mut().enumerate() { if k < hz(150) || k > hz(6000) { *v = C::default(); } }
    fft.back(&sum, &mut buf);
    let r = |lag: i64| buf[lag.rem_euclid(fft.n as i64) as usize].re;
    let noise = ((MIN_LAG..MAX_LAG).map(|l| r(l) * r(l)).sum::<f32>() / (MAX_LAG - MIN_LAG) as f32).sqrt().max(1e-12);
    let best = (MIN_LAG..MAX_LAG).max_by(|x, y| r(*x).abs().total_cmp(&r(*y).abs()))?;
    Some((best, r(best).abs() / noise))
}

/// The filter is checked against a fresh look at every stretch of this length (see `take_away`).
const LOOK: usize = 4 * RATE;

/// The adaptive filter: learns how the meeting audio sounds by the time it reaches the microphone.
#[derive(Clone)]
struct Filter {
    fft: std::rc::Rc<Fft>,
    h: Vec<[C; BINS]>,
    /// How unsure the filter still is, per part and frequency.
    p: Vec<[f32; BINS]>,
    x: Vec<[C; BINS]>,
    head: usize,
    noise: [f32; BINS],
    tidy: usize,
    buf: Vec<C>,
}
impl Filter {
    fn new() -> Filter {
        Filter { fft: std::rc::Rc::new(Fft::new(FFT)), h: vec![[C::default(); BINS]; PARTS], p: vec![[1.0; BINS]; PARTS],
            x: vec![[C::default(); BINS]; PARTS], head: 0, noise: [0.0; BINS], tidy: 0, buf: Vec::with_capacity(FFT) }
    }
    /// One step: `far` is the last 2 blocks of meeting audio, `mic` one block of microphone.
    /// Returns the echo it expects in this block.
    fn step(&mut self, far: &[f32; FFT], mic: &[f32; BLOCK]) -> [f32; BLOCK] {
        self.head = (self.head + PARTS - 1) % PARTS;
        let mut spec = [C::default(); BINS];
        self.fft.forward(far, &mut self.buf, &mut spec);
        self.x[self.head] = spec;
        let mut y = [C::default(); BINS];
        for i in 0..PARTS {
            let (x, h) = (&self.x[(self.head + i) % PARTS], &self.h[i]);
            for k in 0..BINS { let v = x[k].mul(h[k]); y[k].re += v.re; y[k].im += v.im; }
        }
        self.fft.back(&y, &mut self.buf);
        let mut echo = [0f32; BLOCK];
        for i in 0..BLOCK { echo[i] = self.buf[BLOCK + i].re; }
        let mut pad = [0f32; FFT];
        for i in 0..BLOCK { pad[BLOCK + i] = mic[i] - echo[i]; }
        let mut e = [C::default(); BINS];
        self.fft.forward(&pad, &mut self.buf, &mut e);
        // What the filter cannot explain (you, and background noise) makes it learn more slowly.
        let mut total = [0f32; BINS];
        for k in 0..BINS { self.noise[k] = 0.9 * self.noise[k] + 0.1 * e[k].pow(); total[k] = self.noise[k] + 1e-9; }
        for i in 0..PARTS {
            let (x, p) = (&self.x[(self.head + i) % PARTS], &self.p[i]);
            for k in 0..BINS { total[k] += 0.5 * p[k] * x[k].pow(); }
        }
        const KEEP: f32 = 0.9995;
        for i in 0..PARTS {
            let x = &self.x[(self.head + i) % PARTS];
            let (h, p) = (&mut self.h[i], &mut self.p[i]);
            for k in 0..BINS {
                let gain = p[k] / total[k];
                let g = x[k].cmul(e[k]);
                h[k].re += gain * g.re; h[k].im += gain * g.im;
                p[k] = KEEP * KEEP * (1.0 - 0.5 * gain * x[k].pow()).max(0.0) * p[k] + (1.0 - KEEP * KEEP) * h[k].pow();
            }
        }
        // Each part may only describe its own 16 ms. Tidying a few per step is enough and much faster.
        for _ in 0..4 {
            let i = self.tidy;
            self.tidy = (self.tidy + 1) % PARTS;
            self.fft.back(&self.h[i], &mut self.buf);
            let mut t = [0f32; FFT];
            for j in 0..BLOCK { t[j] = self.buf[j].re; }
            self.fft.forward(&t, &mut self.buf, &mut self.h[i]);
        }
        echo
    }
}

/// Delays this close (6 ms) from one stretch to the next are clocks drifting; more is a change of device.
const DRIFT: i64 = 100;

/// A stretch of the recording in which the delay stays the same or drifts evenly.
#[derive(Debug, Clone, PartialEq)]
struct Piece { from: usize, to: usize, /// Delay at `from`, in samples.
    delay: f64, /// How much the delay grows per sample.
    drift: f64 }

/// The straight line that fits the delays best: (value at `from`, growth per sample).
fn line(points: &[(f64, f64)], from: f64) -> (f64, f64) {
    let n = points.len().max(1) as f64;
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f64>() / n, points.iter().map(|p| p.1).sum::<f64>() / n);
    let (sxy, sxx) = points.iter().fold((0.0, 0.0), |s, p| (s.0 + (p.0 - mx) * (p.1 - my), s.1 + (p.0 - mx).powi(2)));
    let slope = if points.len() >= 3 && sxx > 0.0 { sxy / sxx } else { 0.0 };
    // Under a sample or two in total it is only rounding.
    let slope = if (slope * (points[points.len() - 1].0 - points[0].0)).abs() < 2.0 { 0.0 } else { slope };
    (if slope == 0.0 { my.round() } else { my + slope * (from - mx) }, slope)
}

/// Cuts the recording where the delay changes. None when the microphone did not hear the meeting.
fn pieces(mic: &[i16], sys: &[i16], shift: i64) -> Option<Vec<Piece>> {
    let fft = Fft::new(2 * RATE.next_power_of_two() * 2);
    let found: Vec<(usize, usize, Option<(i64, f32)>)> = (0..mic.len().div_ceil(CHUNK)).map(|c| {
        let (a, b) = (c * CHUNK, ((c + 1) * CHUNK).min(mic.len()));
        (a, b, find_delay(mic, sys, shift, a, b, &fft).filter(|d| d.1 >= SURE))
    }).collect();
    let sure: Vec<(usize, i64)> = found.iter().enumerate().filter_map(|(i, f)| f.2.map(|d| (i, d.0))).collect();
    if sure.is_empty() { return None; }
    // (from, to, last delay, places and delays that were measured)
    let mut out: Vec<(usize, usize, i64, Vec<(f64, f64)>)> = vec![];
    for (i, (a, b, d)) in found.iter().enumerate() {
        let measured = d.map(|d| ((a + b) as f64 / 2.0, d.0 as f64));
        // Without an answer of its own, a stretch takes the one closest in time.
        let d = d.map(|d| d.0).unwrap_or_else(|| sure.iter().min_by_key(|(j, _)| j.abs_diff(i)).map(|s| s.1).unwrap_or(0));
        match out.last_mut() {
            Some(l) if (l.2 - d).abs() <= DRIFT => { l.1 = *b; l.2 = d; l.3.extend(measured); }
            _ => out.push((*a, *b, d, measured.into_iter().collect())),
        }
    }
    Some(out.into_iter().map(|(from, to, d, points)| {
        let (delay, drift) = if points.is_empty() { (d as f64, 0.0) } else { line(&points, from as f64) };
        Piece { from, to, delay, drift }
    }).collect())
}

/// The sound between two samples, for a track whose clock runs at a slightly different speed.
fn between(x: &[i16], pos: f64) -> f32 {
    let (i, f) = (pos.floor() as i64, (pos - pos.floor()) as f32);
    if f == 0.0 { return at(x, i); }
    let (a, b, c, d) = (at(x, i - 1), at(x, i), at(x, i + 1), at(x, i + 2));
    b + 0.5 * f * (c - a + f * (2.0 * a - 5.0 * b + 4.0 * c - d + f * (3.0 * (b - c) + d - a)))
}

/// Runs the filter over mic[from..to], a part of `piece`. Returns what is left of the microphone, the expected
/// echo, and the loudness of what is left.
fn run(filter: &mut Filter, mic: &[i16], sys: &[i16], shift: i64, piece: &Piece, from: usize, to: usize) -> (Vec<f32>, Vec<f32>, f32) {
    let (mut left, mut echo, mut sum) = (Vec::with_capacity(to - from + BLOCK), Vec::with_capacity(to - from + BLOCK), 0f32);
    for p in (from..to).step_by(BLOCK) {
        let (mut far, mut near) = ([0f32; FFT], [0f32; BLOCK]);
        for (i, v) in far.iter_mut().enumerate() {
            let t = p as f64 + i as f64 - BLOCK as f64;
            *v = between(sys, t - shift as f64 + LEAD as f64 - piece.delay - piece.drift * (t - piece.from as f64));
        }
        for (i, v) in near.iter_mut().enumerate() { *v = at(mic, (p + i) as i64); }
        let e = filter.step(&far, &near);
        let (had, has): (f32, f32) = near.iter().zip(&e).fold((0.0, 0.0), |s, (n, e)| (s.0 + n * n, s.1 + (n - e) * (n - e)));
        // Never make it worse: if taking the echo away adds sound, leave this block alone.
        let use_it = has <= had * 1.5;
        sum += if use_it { has } else { had };
        left.extend(near.iter().zip(&e).map(|(n, e)| if use_it { n - e } else { *n }));
        echo.extend_from_slice(&e);
    }
    (left, echo, sum)
}

/// Takes the echo out of one piece. Returns what is left of the microphone and the echo that was expected.
fn take_away(mic: &[i16], sys: &[i16], shift: i64, piece: &Piece) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut echo) = (vec![], vec![]);
    let mut filter = Filter::new();
    for from in (piece.from..piece.to).step_by(LOOK) {
        let to = (from + LOOK).min(piece.to);
        // Someone may have changed the volume or moved the Mac, and a settled filter follows that slowly.
        // So a second filter looks at this stretch twice with an open mind, and is used if it is clearly better.
        let mut fresh = filter.clone();
        for p in &mut fresh.p { *p = [1.0; BINS]; }
        let mut first = fresh.clone();
        run(&mut first, mic, sys, shift, piece, from, to);
        fresh.h = first.h;
        fresh.p = first.p;
        let b = run(&mut fresh, mic, sys, shift, piece, from, to);
        let a = run(&mut filter, mic, sys, shift, piece, from, to);
        let best = if b.2 < 0.8 * a.2 { filter = fresh; b } else { a };
        left.extend(best.0);
        echo.extend(best.1);
    }
    (left, echo)
}

fn band_power(s: &[C; BINS]) -> [f32; NB] {
    let mut out = [0f32; NB];
    for b in 0..NB { out[b] = s[BANDS[b]..BANDS[b + 1]].iter().map(|c| c.pow()).sum(); }
    out
}

/// What the clean-up did, for the log.
#[derive(Debug, PartialEq)]
pub struct Report { pub delay_ms: i64, pub pieces: usize, pub removed_db: f32 }

/// Takes the meeting audio out of the microphone track. `shift` is how many samples after the microphone the
/// meeting audio started. Returns None, and changes nothing, when the microphone did not hear the meeting.
pub fn remove(mic: &mut [i16], sys: &[i16], shift: i64) -> Option<Report> {
    let parts = pieces(mic, sys, shift)?;
    let fft = Fft::new(FFT);
    let window: Vec<f32> = (0..FFT).map(|i| (PI * (i as f32 + 0.5) / FFT as f32).sin()).collect();
    let (mut before, mut after) = (0f64, 0f64);
    let mut done: Vec<(usize, Vec<i16>)> = vec![];
    for p in &parts {
        let n = p.to - p.from;
        let (left, echo) = take_away(mic, sys, shift, p);
        // Spectra of what is left and of the expected echo, in half-overlapping windows.
        let (mut buf, mut a, mut b) = (vec![], [C::default(); BINS], [C::default(); BINS]);
        let spectrum = |x: &[f32], w: usize, buf: &mut Vec<C>, out: &mut [C; BINS]| {
            let v: Vec<f32> = (0..FFT).map(|i| if w + i < BLOCK { 0.0 } else { x.get(w + i - BLOCK).copied().unwrap_or(0.0) * window[i] }).collect();
            fft.forward(&v, buf, out);
        };
        let windows = n.div_ceil(BLOCK) + 1;
        // How much of the echo the filter leaves behind in each band: seen best in the moments when only the
        // others talk, which are the ones with the least sound left.
        let mut share: Vec<Vec<f32>> = vec![vec![]; NB];
        let (mut sl, mut se) = ([0f32; NB], [0f32; NB]);
        for w in 0..windows {
            spectrum(&left, w * BLOCK, &mut buf, &mut a);
            spectrum(&echo, w * BLOCK, &mut buf, &mut b);
            let (pl, pe) = (band_power(&a), band_power(&b));
            for k in 0..NB {
                sl[k] = 0.7 * sl[k] + 0.3 * pl[k]; se[k] = 0.7 * se[k] + 0.3 * pe[k];
                if se[k] > 1e-3 { share[k].push(sl[k] / se[k]); }
            }
        }
        let stays: Vec<f32> = share.iter_mut().map(|v| {
            if v.len() < 20 { return 0.0; }
            v.sort_by(|x, y| x.total_cmp(y));
            v[v.len() * 3 / 10].min(0.5)
        }).collect();
        let mut out = vec![0f32; n + 2 * FFT];
        let (mut sl, mut se) = ([0f32; NB], [0f32; NB]);
        for w in 0..windows {
            spectrum(&left, w * BLOCK, &mut buf, &mut a);
            spectrum(&echo, w * BLOCK, &mut buf, &mut b);
            let (pl, pe) = (band_power(&a), band_power(&b));
            let mut gain = [0f32; NB];
            for k in 0..NB {
                sl[k] = 0.5 * sl[k] + 0.5 * pl[k];
                se[k] = (0.5 * se[k] + 0.5 * pe[k]).max(0.8 * se[k]);   // rooms ring on for a moment
                gain[k] = (1.0 - 3.0 * stays[k] * se[k] / sl[k].max(1e-12)).clamp(0.05, 1.0);
            }
            for k in 0..NB { for v in &mut a[BANDS[k]..BANDS[k + 1]] { v.re *= gain[k]; v.im *= gain[k]; } }
            fft.back(&a, &mut buf);
            for i in 0..FFT { out[w * BLOCK + i] += buf[i].re * window[i]; }
        }
        let clean: Vec<i16> = (0..n).map(|i| (out[i + BLOCK] * 32768.0).clamp(-32768.0, 32767.0) as i16).collect();
        before += mic[p.from..p.to].iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
        after += clean.iter().map(|v| (*v as f64).powi(2)).sum::<f64>();
        done.push((p.from, clean));
    }
    for (from, clean) in done { mic[from..from + clean.len()].copy_from_slice(&clean); }
    Some(Report { delay_ms: (parts[0].delay * 1000.0 / RATE as f64) as i64, pieces: parts.len(), removed_db: (10.0 * (before.max(1.0) / after.max(1.0)).log10()) as f32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Repeatable noise.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 23) as f32 - 1.0 }
    }
    /// Something like speech: voiced syllables with a moving pitch, breathy noise and pauses.
    fn voice(secs: usize, seed: u64, pitch: f32) -> Vec<f32> {
        let mut r = Rng(seed);
        let (mut out, mut phase) = (vec![], 0f32);
        while out.len() < secs * RATE {
            let len = (RATE as f32 * (0.12 + 0.1 * r.next().abs())) as usize;
            let (f, tilt, quiet) = (pitch * (1.0 + 0.3 * r.next()), 0.5 + 0.4 * r.next().abs(), r.next() > 0.6);
            for i in 0..len {
                phase += f / RATE as f32;
                let env = (PI * i as f32 / len as f32).sin();
                let tone: f32 = (1..20).map(|h| (2.0 * PI * phase * h as f32).sin() * tilt.powi(h / 2)).sum();
                out.push(if quiet { 0.0 } else { env * (0.06 * tone + 0.03 * r.next()) });
            }
        }
        out.truncate(secs * RATE);
        out
    }
    /// The sound after the speaker (which distorts a little), the room and the delay.
    fn room(x: &[f32], delay: usize, loud: f32) -> Vec<f32> {
        let mut r = Rng(99);
        let ir: Vec<f32> = (0..1600).map(|i| if i == 0 { 1.0 } else { 0.25 * r.next() * (-(i as f32) / 350.0).exp() }).collect();
        let bent: Vec<f32> = x.iter().map(|v| (1.5 * v).tanh() / 1.5).collect();
        (0..x.len()).map(|n| loud * ir.iter().enumerate().filter(|(i, _)| n >= i + delay).map(|(i, h)| h * bent[n - delay - i]).sum::<f32>()).collect()
    }
    fn pcm(x: &[f32]) -> Vec<i16> { x.iter().map(|v| (v * 32768.0).clamp(-32768.0, 32767.0) as i16).collect() }
    fn db(x: &[i16]) -> f32 { 10.0 * (x.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / x.len() as f64).max(1e-3).log10() as f32 }
    fn noise(n: usize) -> Vec<f32> { let mut r = Rng(5); (0..n).map(|_| 0.0006 * r.next()).collect() }
    fn add(a: &[f32], b: &[f32]) -> Vec<f32> { a.iter().zip(b).map(|(x, y)| x + y).collect() }

    #[test]
    fn fourier_round_trip() {
        let f = Fft::new(64);
        let x: Vec<f32> = (0..64).map(|i| (i as f32 * 0.7).sin() + 0.2).collect();
        let (mut buf, mut s) = (vec![], vec![C::default(); 33]);
        f.forward(&x, &mut buf, &mut s);
        f.back(&s, &mut buf);
        assert!(x.iter().zip(&buf).all(|(a, b)| (a - b.re).abs() < 1e-4 && b.im.abs() < 1e-4));
    }

    #[test]
    fn echo_goes_and_your_voice_stays() {
        let far = voice(60, 7, 190.0);
        let mut me = voice(60, 21, 110.0);
        // You talk alone at 20-30 s (the others are quiet) and over them at 45-55 s.
        let mut far = far;
        far[20 * RATE..30 * RATE].fill(0.0);
        for (i, v) in me.iter_mut().enumerate() { let t = i / RATE; if !((20..30).contains(&t) || (45..55).contains(&t)) { *v = 0.0; } }
        let heard = add(&room(&far, 1900, 0.5), &noise(far.len()));
        let mut mic = pcm(&add(&heard, &me));
        let raw = mic.clone();
        let rep = remove(&mut mic, &pcm(&far), 0).expect("the echo is found");
        assert!((rep.delay_ms - 118).abs() <= 2, "{rep:?}");
        let cut = |a: usize, b: usize| db(&raw[a * RATE..b * RATE]) - db(&mic[a * RATE..b * RATE]);
        assert!(cut(1, 19) > 25.0, "echo at the start only {} dB down", cut(1, 19));
        assert!(cut(32, 44) > 25.0, "echo later only {} dB down", cut(32, 44));
        assert!(cut(21, 29).abs() < 1.0, "your voice alone changed by {} dB", cut(21, 29));
        // While both talk, what is left must be mostly you.
        let (a, b) = (45 * RATE, 55 * RATE);
        let wrong: Vec<i16> = (a..b).map(|i| mic[i].saturating_sub((me[i] * 32768.0) as i16)).collect();
        let kept = db(&pcm(&me[a..b])) - db(&wrong);
        assert!(kept > 8.0, "only {kept} dB between you and what is wrong");
    }

    #[test]
    fn the_volume_changes_during_the_call() {
        let far = voice(60, 7, 190.0);
        let mut heard = room(&far, 1900, 0.8);
        for v in &mut heard[15 * RATE..] { *v *= 0.25; }
        for v in &mut heard[40 * RATE..] { *v *= 4.0; }
        let mut mic = pcm(&add(&heard, &noise(far.len())));
        let raw = mic.clone();
        remove(&mut mic, &pcm(&far), 0).expect("found");
        for (a, b) in [(0, 15), (16, 40), (41, 60)] {
            let cut = db(&raw[a * RATE..b * RATE]) - db(&mic[a * RATE..b * RATE]);
            assert!(cut > 20.0, "only {cut} dB from {a} to {b} s");
        }
    }

    #[test]
    fn clocks_that_drift_and_tracks_that_start_apart() {
        let far = voice(120, 3, 170.0);
        let heard = add(&room(&far, 800, 0.4), &noise(far.len()));
        // The microphone's clock is 0.02% fast, and it started 0.5 s before the meeting audio.
        let heard: Vec<f32> = (0..heard.len() - 100).map(|i| { let p = i as f64 * 1.0002; let k = p as usize; let f = (p - k as f64) as f32; heard[k.min(heard.len() - 2)] * (1.0 - f) + heard[(k + 1).min(heard.len() - 1)] * f }).collect();
        let mut mic = vec![0i16; RATE / 2];
        mic.extend(pcm(&heard));
        let raw = mic.clone();
        remove(&mut mic, &pcm(&far), RATE as i64 / 2).expect("found");
        let cut = db(&raw[5 * RATE..115 * RATE]) - db(&mic[5 * RATE..115 * RATE]);
        assert!(cut > 15.0, "only {cut} dB");
    }

    #[test]
    fn headphones_change_nothing() {
        let far = pcm(&voice(60, 7, 190.0));
        let mut mic = pcm(&add(&voice(60, 21, 110.0), &noise(60 * RATE)));
        let raw = mic.clone();
        assert_eq!(remove(&mut mic, &far, 0), None);
        assert_eq!(mic, raw);
    }

    #[test]
    fn your_own_voice_coming_back_from_the_meeting_is_not_removed() {
        let me = voice(60, 21, 110.0);
        let mut mic = pcm(&add(&me, &noise(me.len())));
        let raw = mic.clone();
        // The meeting plays your voice back 300 ms after you said it.
        assert_eq!(remove(&mut mic, &pcm(&room(&me, 4800, 0.3)), 0), None);
        assert_eq!(mic, raw);
    }

    #[test]
    fn short_or_empty_tracks_are_left_alone() {
        for (m, s) in [(0, 0), (100, 0), (0, 100), (RATE, RATE), (3 * RATE, 0)] {
            let mut mic = vec![5i16; m];
            assert_eq!(remove(&mut mic, &vec![0i16; s], 0), None);
            assert_eq!(mic, vec![5i16; m]);
        }
    }
}
