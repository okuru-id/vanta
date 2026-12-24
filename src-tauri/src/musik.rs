//! Musik latar video: memainkan lembar musik dari `ui/src/lib/video/musik.js` dengan suara buatan
//! sendiri (tanpa sampel, jadi bebas hak cipta). Di Rust karena JIT WebView dimatikan di Linux,
//! sehingga menghitung jutaan sampel di halaman akan membekukan aplikasi.
use serde::Deserialize;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

const SR: f32 = 44100.0;
/// Kekerasan bagian ramai; narasi diratakan ke 0,1 oleh `level` di audio.ts.
const LOUD: f32 = 0.045;
/// Sisa musik saat narasi berbicara.
const DUCK: f32 = 0.5;

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Musik {
    tempo: f32,
    dasar: String,
    tangga: String,
    akor: String,
    melodi_a: String,
    melodi_b: String,
    suara: String,
    alas: String,
    bas: String,
    perkusi: String,
    kick: String,
    snare: String,
    hat: String,
    energi: String,
}

/// Derau tetap: lembar yang sama selalu menghasilkan suara yang sama.
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

fn hz(midi: i32) -> f32 {
    440.0 * 2f32.powf((midi - 69) as f32 / 12.0)
}

fn scale(name: &str) -> [i32; 7] {
    match name {
        "minor" => [0, 2, 3, 5, 7, 8, 10],
        "harmonik" => [0, 2, 3, 5, 7, 8, 11],
        "dorian" => [0, 2, 3, 5, 7, 9, 10],
        "lidia" => [0, 2, 4, 6, 7, 9, 11],
        "miksolidia" => [0, 2, 4, 5, 7, 9, 10],
        "frigia" | "pelog" => [0, 1, 3, 5, 7, 8, 10],
        _ => [0, 2, 4, 5, 7, 9, 11],
    }
}

/// Satu nada tunggal, puncaknya sekitar 1. `len` = lama ditahan (detik); ekornya ditambahkan sendiri.
fn tone(kind: &str, midi: i32, len: f32) -> Vec<f32> {
    let f = hz(midi);
    let tail = match kind { "lonceng" | "gamelan" => 1.6, "piano" | "petik" => 0.5, _ => 0.25 };
    let n = ((len + tail) * SR) as usize;
    let mut noise = Noise(midi as u32 * 7919 + 1);
    let mut out = vec![0.0; n];
    // Jumlah parsial dengan peluruhan sendiri-sendiri: (kelipatan, kuat, laju luruh).
    let mut partials = |list: &[(f32, f32, f32)]| {
        for &(ratio, gain, decay) in list.iter().filter(|p| f * p.0 < 15000.0) {
            let step = TAU * f * ratio / SR;
            for (i, v) in out.iter_mut().enumerate() {
                *v += (step * i as f32).sin() * gain * (-decay * i as f32 / SR).exp();
            }
        }
    };
    match kind {
        "piano" => partials(&[(1.0, 0.6, 2.2), (2.001, 0.28, 3.2), (3.004, 0.14, 4.5), (4.01, 0.08, 6.0), (5.02, 0.05, 8.0), (7.05, 0.02, 11.0)]),
        "lonceng" => partials(&[(1.0, 0.6, 2.4), (2.0, 0.16, 3.0), (3.01, 0.2, 5.0), (5.43, 0.1, 8.0), (8.2, 0.05, 14.0)]),
        // Dua bilah yang sedikit berbeda laras memberi "ombak" khas gamelan.
        "gamelan" => partials(&[(1.0, 0.4, 1.8), (1.006, 0.35, 1.8), (2.76, 0.2, 5.0), (5.4, 0.1, 10.0), (8.9, 0.04, 18.0)]),
        "petik" => {
            let size = (SR / f).round().max(2.0) as usize;
            let mut line: Vec<f32> = (0..size).map(|_| noise.next()).collect();
            for k in 1..size { line[k] = 0.5 * line[k] + 0.5 * line[k - 1]; }
            for (i, v) in out.iter_mut().enumerate() {
                let k = i % size;
                *v = line[k] * 1.3;
                line[k] = 0.4985 * (line[k] + line[(k + 1) % size]);
            }
        }
        _ => {
            let (mut phase, mut low) = (0.0f32, 0.0f32);
            for (i, v) in out.iter_mut().enumerate() {
                let t = i as f32 / SR;
                let vibrato = 1.0 + 0.005 * (TAU * 5.2 * t).sin() * (t * 2.5).min(1.0);
                phase = (phase + f * vibrato / SR).fract();
                *v = match kind {
                    "suling" => {
                        low += 0.15 * (noise.next() - low);
                        (TAU * phase).sin() * 0.75 + (2.0 * TAU * phase).sin() * 0.14 + (3.0 * TAU * phase).sin() * 0.05 + low * 0.14
                    }
                    _ => {
                        // Gergaji yang dilunakkan; synth terbuka lalu menutup, senar tetap.
                        let cut = if kind == "synth" { 0.06 + 0.22 * (-6.0 * t).exp() } else { 0.1 };
                        let other = (phase * 1.5 + t * 0.7).fract();
                        low += cut * ((phase * 2.0 - 1.0) * 0.8 + (if kind == "synth" { 0.0 } else { (other * 2.0 - 1.0) * 0.1 }) - low);
                        low * 1.3
                    }
                };
            }
        }
    }
    let attack = match kind { "senar" => 0.12, "suling" => 0.05, "synth" => 0.012, _ => 0.003 };
    let (hold, release) = (len * SR, tail * SR);
    for (i, v) in out.iter_mut().enumerate() {
        let i = i as f32;
        *v *= (i / (attack * SR)).min(1.0) * if i > hold { (1.0 - (i - hold) / release).max(0.0).powi(2) } else { 1.0 };
    }
    out
}

/// Alas akor: satu nada panjang dengan muncul dan hilang yang pelan.
fn pad(kind: &str, midi: i32, len: f32) -> Vec<f32> {
    let f = hz(midi);
    let (rise, fall) = (0.35f32.min(len * 0.4), 0.5);
    let n = ((len + fall) * SR) as usize;
    let (mut a, mut b, mut low, mut low2) = (0.0f32, 0.3f32, 0.0f32, 0.0f32);
    (0..n).map(|i| {
        let t = i as f32 / SR;
        a = (a + f * 0.998 / SR).fract();
        b = (b + f * 1.0025 / SR).fract();
        let saw = a + b - 1.0;
        let v = match kind {
            "hangat" => ((TAU * a).sin() + (TAU * b).sin()) * 0.4 + ((2.0 * TAU * a).sin()) * 0.08,
            // Penyaring bertingkat memberi warna vokal "u"; getarnya meniru banyak penyanyi.
            "paduan" => { low += 0.09 * (saw - low); low2 += 0.09 * (low - low2); (low2 * 1.6 + (TAU * a).sin() * 0.3) * (1.0 + 0.12 * (TAU * 4.6 * t + midi as f32).sin()) }
            "gelap" => { low += 0.03 * (saw - low); (low * 1.8 + (TAU * a * 0.5).sin().abs() * 0.1) * (0.75 + 0.25 * (TAU * 0.4 * t + midi as f32).sin()) }
            _ => { low += 0.12 * (saw - low); low * 0.9 }
        };
        let k = (t / rise).min(1.0) * ((len + fall - t) / fall).clamp(0.0, 1.0);
        v * k * k * (3.0 - 2.0 * k)
    }).collect()
}

fn bass(midi: i32, len: f32) -> Vec<f32> {
    let step = TAU * hz(midi) / SR;
    (0..((len + 0.08) * SR) as usize).map(|i| {
        let (p, t) = (step * i as f32, i as f32 / SR);
        // Oktaf di atasnya membuat bas tetap terdengar di speaker HP.
        (p.sin() * 0.7 + (2.0 * p).sin() * 0.3 + (3.0 * p).sin() * 0.1) * (t / 0.01).min(1.0) * (-1.2 * t).exp() * ((len + 0.08 - t) / 0.08).clamp(0.0, 1.0)
    }).collect()
}

fn drum(kit: &str, part: usize) -> Vec<f32> {
    // (frekuensi awal, akhir, laju luruh, porsi derau, kecerahan derau, kuat)
    let (from, to, decay, hiss, bright, gain) = match (kit, part) {
        ("elektronik", 0) => (150.0, 45.0, 7.0, 0.0, 0.0, 1.0),
        ("elektronik", 1) => (190.0, 170.0, 16.0, 0.75, 0.7, 0.55),
        ("elektronik", _) => (0.0, 0.0, 55.0, 1.0, 0.95, 0.22),
        ("kendang", 0) => (125.0, 82.0, 9.0, 0.04, 0.1, 0.95),
        ("kendang", 1) => (420.0, 330.0, 24.0, 0.25, 0.4, 0.55),
        ("kendang", _) => (760.0, 700.0, 48.0, 0.3, 0.7, 0.2),
        ("orkestra", 0) => (95.0, 48.0, 4.0, 0.08, 0.05, 1.2),
        ("orkestra", 1) => (160.0, 120.0, 11.0, 0.45, 0.35, 0.65),
        ("orkestra", _) => (0.0, 0.0, 30.0, 1.0, 0.85, 0.14),
        (_, 0) => (105.0, 55.0, 11.0, 0.0, 0.0, 0.65),
        (_, 1) => (0.0, 0.0, 14.0, 1.0, 0.5, 0.2),
        (_, _) => (0.0, 0.0, 40.0, 1.0, 0.9, 0.13),
    };
    let (mut noise, mut phase, mut low) = (Noise(part as u32 * 131 + 17), 0.0f32, 0.0f32);
    (0..(6.0 / decay * SR) as usize).map(|i| {
        let t = i as f32 / SR;
        phase += TAU * (to + (from - to) * (-28.0 * t).exp()) / SR;
        let raw = noise.next();
        low += 0.3 * (raw - low);
        let hissing = raw * bright + low * (1.0 - bright) - low * bright;
        (phase.sin() * (1.0 - hiss) + hissing * hiss) * gain * (-decay * t).exp() * (t / 0.002).min(1.0)
    }).collect()
}

/// Gema ruangan sederhana (empat sisir dan dua all-pass).
fn reverb(dry: &[f32]) -> Vec<f32> {
    let mut wet = vec![0.0; dry.len()];
    for (size, keep) in [(1557usize, 0.80), (1617, 0.79), (1491, 0.81), (1422, 0.82)] {
        let (mut line, mut low) = (vec![0.0f32; size], 0.0f32);
        for (i, v) in dry.iter().enumerate() {
            let old = line[i % size];
            low = old * 0.7 + low * 0.3;
            line[i % size] = v + low * keep;
            wet[i] += old * 0.25;
        }
    }
    for size in [225usize, 556] {
        let mut line = vec![0.0f32; size];
        for (i, v) in wet.iter_mut().enumerate() {
            let old = line[i % size];
            line[i % size] = *v + old * 0.5;
            *v = old - *v * 0.5;
        }
    }
    wet
}

fn add(out: &mut [f32], sound: &[f32], at: f32, gain: f32) {
    let start = (at.max(0.0) * SR) as usize;
    if start < out.len() {
        for (o, v) in out[start..].iter_mut().zip(sound) { *o += v * gain; }
    }
}

struct Note { step: usize, len: usize, degree: i32 }

/// `5 - 3 .` menjadi nada dengan awal dan panjang; derajat 0 = nada dasar.
fn melody(text: &str) -> Vec<Note> {
    let mut notes: Vec<Note> = Vec::new();
    let mut held = false;
    for (step, token) in text.split_whitespace().take(16).enumerate() {
        match token.chars().next().and_then(|c| c.to_digit(10)).filter(|d| (1..=7).contains(d)) {
            Some(d) => {
                let octave = if token.ends_with('\'') { 7 } else if token.ends_with(',') { -7 } else { 0 };
                notes.push(Note { step, len: 1, degree: d as i32 - 1 + octave });
                held = true;
            }
            None if token == "-" && held => if let Some(note) = notes.last_mut() { note.len += 1; },
            None => held = false,
        }
    }
    notes
}

/// `scenes` = awal tiap adegan, `speech` = selang narasi (detik). Hasil PCM 16-bit mono 44,1 kHz.
pub fn play(m: &Musik, total: f32, scenes: &[f32], speech: &[(f32, f32)]) -> Vec<u8> {
    let total = total.clamp(1.0, 180.0);
    // Tempo digeser sedikit supaya lagu berakhir tepat di akhir birama.
    let bars = (total * m.tempo.clamp(40.0, 180.0) / 240.0).round().max(2.0) as usize;
    let bar = total / bars as f32;
    let (eighth, sixteenth) = (bar / 8.0, bar / 16.0);
    let (steps, root) = (scale(&m.tangga), 48 + ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"].iter().position(|n| *n == m.dasar).unwrap_or(0) as i32);
    let pitch = |degree: i32| root + 12 * degree.div_euclid(7) + steps[degree.rem_euclid(7) as usize];
    // Tangga gamelan hanya lima nada: tanpa terts pada akor, dan melodinya memakai kelima nada itu.
    let five: Option<[i32; 5]> = match m.tangga.as_str() { "pelog" => Some([0, 1, 2, 4, 5]), "slendro" => Some([0, 1, 3, 4, 5]), _ => None };
    let digits = |s: &str| s.split_whitespace().filter_map(|x| x.parse::<i32>().ok()).collect::<Vec<_>>();
    let mut chords: Vec<i32> = digits(&m.akor).into_iter().map(|d| (d - 1).clamp(0, 6)).collect();
    if chords.is_empty() { chords.push(0); }
    let energy = digits(&m.energi);
    let level = |b: usize| {
        let middle = (b as f32 + 0.5) * bar;
        let scene = scenes.iter().rposition(|s| *s <= middle).unwrap_or(0);
        energy.get(scene).copied().unwrap_or(3).clamp(1, 5)
    };
    let motifs = [melody(&m.melodi_a), melody(&m.melodi_b)];
    let kit = [0, 1, 2].map(|part| drum(&m.perkusi, part));
    let patterns = [&m.kick, &m.snare, &m.hat].map(|p| p.chars().map(|c| c == 'x').collect::<Vec<_>>());

    let n = (total * SR).round() as usize;
    let (mut wet, mut dry) = (vec![0.0f32; n], vec![0.0f32; n]);
    let mut cache: HashMap<(u8, i32, usize), Vec<f32>> = HashMap::new();
    for b in 0..bars {
        let (at, last, e) = (b as f32 * bar, b + 1 == bars, level(b));
        let chord = if last { 0 } else { chords[b % chords.len()] };
        let tones: Vec<i32> = if five.is_some() { vec![chord, chord + 4] } else { vec![chord, chord + 2, chord + 4] };
        for (i, tone) in tones.iter().enumerate() {
            // Dilipat ke satu wilayah nada supaya pergantian akor halus, bukan melompat.
            let midi = 52 + (pitch(*tone) - 52).rem_euclid(12);
            let sound = cache.entry((0, midi, 0)).or_insert_with(|| pad(&m.alas, midi, bar));
            add(&mut wet, sound, at, 0.17);
            if i == 0 && e >= 4 {
                let sound = cache.entry((0, midi + 12, 0)).or_insert_with(|| pad(&m.alas, midi + 12, bar));
                add(&mut wet, sound, at, 0.08);
            }
        }
        if m.bas != "tanpa" && (e >= 3 || last) {
            let low = 33 + (pitch(chord) - 33).rem_euclid(12);
            let hits: &[(usize, usize, i32)] = match m.bas.as_str() {
                _ if last => &[(0, 8, 0)],
                "denyut" => &[(0, 1, 0), (1, 1, 0), (2, 1, 0), (3, 1, 0), (4, 1, 0), (5, 1, 0), (6, 1, 0), (7, 1, 0)],
                "lompat" => &[(0, 2, 0), (3, 1, 0), (4, 2, 7), (6, 2, 0)],
                _ => &[(0, 8, 0)],
            };
            for &(step, len, up) in hits {
                // Kuint yang tepat di tangga nada ini, bukan selalu tujuh semiton.
                let midi = if up > 0 { low + (pitch(chord + 4) - pitch(chord)) } else { low };
                let sound = cache.entry((1, midi, len)).or_insert_with(|| bass(midi, len as f32 * eighth * 0.92));
                add(&mut dry, sound, at + step as f32 * eighth, if step % 4 == 0 { 0.34 } else { 0.25 });
            }
        }
        if last {
            let sound = tone(&m.suara, root + 12, bar * 0.8);
            add(&mut wet, &sound, at, 0.3);
        } else if e >= 2 {
            // A A B A, masing-masing dua birama.
            let motif = &motifs[usize::from(b / 2 % 4 == 2)];
            for note in motif.iter().filter(|x| x.step / 8 == b % 2) {
                let mut degree = note.degree;
                if let Some(set) = five { degree = degree.div_euclid(7) * 7 + set.into_iter().min_by_key(|s| (s - degree.rem_euclid(7)).abs()).unwrap_or(0); }
                // Nada di ketukan kuat ditarik ke nada akor terdekat supaya tidak sumbang.
                if note.step % 4 == 0 {
                    degree = (degree - 3..=degree + 3).filter(|d| tones.iter().any(|t| (t - d).rem_euclid(7) == 0)).min_by_key(|d| (d - degree).abs()).unwrap_or(degree);
                }
                let (midi, start) = (pitch(degree) + 12, at + (note.step % 8) as f32 * eighth);
                let gain = if note.step % 4 == 0 { 0.32 } else { 0.25 };
                let sound = cache.entry((2, midi, note.len)).or_insert_with(|| tone(&m.suara, midi, note.len as f32 * eighth * 0.95));
                add(&mut wet, sound, start, gain);
                if e == 5 {
                    let sound = cache.entry((2, midi + 12, note.len)).or_insert_with(|| tone(&m.suara, midi + 12, note.len as f32 * eighth * 0.95));
                    add(&mut wet, sound, start, gain * 0.4);
                }
            }
        }
        if m.perkusi != "tanpa" && !last {
            for (part, pattern) in patterns.iter().enumerate() {
                if e < if part == 2 { 3 } else { 4 } { continue; }
                for step in (0..16).filter(|s| pattern.get(*s) == Some(&true)) {
                    add(&mut dry, &kit[part], at + step as f32 * sixteenth, if step % 4 == 0 { 0.42 } else { 0.3 });
                }
            }
        }
    }
    let room = reverb(&wet);
    let mut out: Vec<f32> = (0..n).map(|i| dry[i] + wet[i] + room[i] * 0.45).collect();

    // Semua susunan disamakan kerasnya menurut bagian ramainya, bukan rata-ratanya.
    let mut windows: Vec<f32> = out.chunks(SR as usize / 2).map(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt()).collect();
    windows.sort_by(f32::total_cmp);
    let gain = LOUD / windows[(windows.len() - 1) * 9 / 10].max(1e-4);
    let (mut duck, glide) = (1.0f32, 1.0 - (-1.0 / (0.16 * SR)).exp());
    let mut next = 0;
    for (i, v) in out.iter_mut().enumerate() {
        let t = i as f32 / SR;
        while next < speech.len() && speech[next].1 + 0.1 < t { next += 1; }
        let talking = next < speech.len() && t > speech[next].0 - 0.2;
        duck += glide * (if talking { DUCK } else { 1.0 } - duck);
        // Memudar masuk dan keluar; `tanh` menahan puncak perkusi.
        let edge = (t / 0.4).min((total - t) / 1.6).clamp(0.0, 1.0);
        *v = (*v * gain * 4.0).tanh() / 4.0 * duck * (edge * PI / 2.0).sin();
    }
    out.iter().flat_map(|v| ((v * 32767.0) as i16).to_le_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet() -> Musik {
        serde_json::from_value(serde_json::json!({ "suasana": "Tegang", "tempo": 100, "dasar": "D", "tangga": "minor", "akor": "1 6 3 7",
            "melodiA": "5 - 3 . 2 - 1 . 3 - 5 6 5 - - .", "melodiB": "1' - 7, . 5 - 3 - 4 - 3 2 1 - - .", "suara": "piano", "alas": "senar", "bas": "lompat",
            "perkusi": "kendang", "kick": "x.....x.x.......", "snare": "....x.......x...", "hat": "x.x.x.x.x.x.x.x.", "energi": "1 2 3 4 5 3 4 2" })).unwrap()
    }
    fn samples(m: &Musik, speech: &[(f32, f32)]) -> Vec<f32> {
        play(m, 24.0, &[0.0, 3.0, 6.0, 9.0, 12.0, 15.0, 18.0, 21.0], speech).chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect()
    }
    fn rms(a: &[f32]) -> f32 {
        (a.iter().map(|v| v * v).sum::<f32>() / a.len() as f32).sqrt()
    }

    #[test]
    fn notes_are_read_with_length_and_octave() {
        let notes: Vec<_> = melody("1' - - . 7, - 3 .").iter().map(|n| (n.step, n.len, n.degree)).collect();
        assert_eq!(notes, [(0, 3, 7), (4, 2, -1), (6, 1, 2)]);
    }

    #[test]
    fn every_sound_is_audible_and_never_clips() {
        let set = |change: &dyn Fn(&mut Musik)| { let mut m = sheet(); change(&mut m); m };
        let mut sheets = Vec::new();
        for x in ["piano", "lonceng", "petik", "suling", "gamelan", "synth", "senar"] { sheets.push(set(&|m| m.suara = x.into())); }
        for x in ["hangat", "paduan", "gelap"] { sheets.push(set(&|m| m.alas = x.into())); }
        for x in ["tanpa", "lembut", "elektronik", "orkestra"] { sheets.push(set(&|m| { m.perkusi = x.into(); m.bas = "denyut".into(); })); }
        for x in ["pelog", "slendro", "lidia"] { sheets.push(set(&|m| m.tangga = x.into())); }
        // Lembar yang rusak tetap menghasilkan musik, bukan panic.
        sheets.push(set(&|m| { m.akor = "x".into(); m.melodi_a = "- - 9".into(); m.kick = "x".into(); m.energi = String::new(); m.tempo = 0.0; }));
        std::thread::scope(|s| for m in &sheets {
            s.spawn(move || {
                let a = samples(m, &[]);
                assert_eq!(a.len(), 24 * 44100);
                assert!(a.iter().all(|v| v.abs() < 0.26), "{} {} {}", m.suara, m.alas, m.perkusi);
                assert!((0.01..0.065).contains(&rms(&a)), "{} {} {}: {}", m.suara, m.alas, m.perkusi, rms(&a));
                assert!(a[a.len() - 200..].iter().all(|v| v.abs() < 0.002));
            });
        });
    }

    #[test]
    fn music_follows_the_story_and_steps_back_for_the_voice() {
        let at = |a: &[f32], from: usize, to: usize| rms(&a[from * 44100..to * 44100]);
        let free = samples(&sheet(), &[]);
        assert!(at(&free, 12, 15) > at(&free, 1, 3) * 1.4, "puncak {} pembuka {}", at(&free, 12, 15), at(&free, 1, 3));
        let spoken = samples(&sheet(), &[(12.0, 15.0)]);
        let ratio = at(&spoken, 13, 15) / at(&free, 13, 15);
        assert!((ratio - DUCK).abs() < 0.05, "{ratio}");
        assert!((at(&spoken, 7, 11) / at(&free, 7, 11) - 1.0).abs() < 0.01);
    }
}
