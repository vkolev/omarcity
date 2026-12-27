//! Every sound of the game, calculated when it starts. Knows nothing about the city or about playing them.

mod background;

pub use background::Background;
use std::f32::consts::TAU;

/// Samples per second.
pub const RATE: u32 = 44_100;
/// No sound is louder than this, so that several at once do not crackle.
const LOUDEST: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    /// A button or a row in a window.
    Click,
    Road,
    Zone,
    Build,
    Bulldoze,
    Land,
    Trees,
    /// Something that cannot be done.
    Refused,
    /// A goal reached or a landmark earned.
    Goal,
    /// A fire broke out.
    Fire,
    /// A disaster is on its way.
    Warning,
    /// It has begun.
    Disaster,
}

impl Sound {
    pub const ALL: [Sound; 12] = [
        Sound::Click,
        Sound::Road,
        Sound::Zone,
        Sound::Build,
        Sound::Bulldoze,
        Sound::Land,
        Sound::Trees,
        Sound::Refused,
        Sound::Goal,
        Sound::Fire,
        Sound::Warning,
        Sound::Disaster,
    ];

    /// The sound as samples, one channel.
    pub fn samples(self) -> Vec<i16> {
        let mut mix = Mix::default();
        // How loud it is next to the others, at its loudest moment.
        let loudness = match self {
            Sound::Click => {
                mix.tone(0.0, 1150.0, 0.016, 1.0);
                mix.noise(0.0, 0.005, 5000.0, 0.5);
                0.4
            }
            Sound::Road => {
                // A load of gravel, and the roller.
                mix.grains(0.0, 0.5, 130, (900.0, 2600.0), 1.0, 1);
                mix.swell(0.1, 0.55, 900.0, 1.2);
                mix.tone(0.02, 160.0, 0.08, 0.7);
                0.55
            }
            Sound::Zone => {
                // Two pegs in the ground.
                for (at, pitch) in [(0.0, 520.0), (0.11, 660.0)] {
                    mix.tone(at, pitch, 0.045, 1.0);
                    mix.noise(at, 0.008, 3000.0, 0.4);
                }
                0.5
            }
            Sound::Build => {
                // Three knocks on wood and a heavier one.
                for (at, pitch, force) in
                    [(0.0, 330.0, 0.7), (0.15, 360.0, 0.8), (0.30, 330.0, 0.8), (0.5, 190.0, 1.0)]
                {
                    mix.tone(at, pitch, 0.05, force);
                    mix.tone(at, pitch * 2.76, 0.014, force * 0.4);
                    mix.noise(at, 0.012, 2200.0, force * 0.7);
                }
                0.55
            }
            Sound::Bulldoze => {
                // Walls come down, then small stones.
                mix.noise(0.0, 0.14, 700.0, 1.4);
                mix.tone(0.0, 110.0, 0.10, 0.8);
                mix.grains(0.03, 0.75, 120, (500.0, 1900.0), 1.0, 2);
                0.6
            }
            Sound::Land => {
                // A shovel goes in, and the earth falls.
                mix.swell(0.0, 0.26, 1800.0, 0.9);
                mix.grains(0.2, 0.4, 70, (350.0, 1100.0), 1.0, 3);
                0.55
            }
            Sound::Trees => {
                mix.swell(0.0, 0.2, 5200.0, 0.5);
                mix.swell(0.13, 0.3, 4200.0, 0.6);
                mix.grains(0.02, 0.4, 45, (2500.0, 5000.0), 0.5, 4);
                0.45
            }
            Sound::Refused => {
                for (at, pitch) in [(0.0, 208.0), (0.11, 165.0)] {
                    mix.tone(at, pitch, 0.045, 1.0);
                    mix.tone(at, pitch * 2.0, 0.025, 0.3);
                }
                0.4
            }
            Sound::Goal => {
                // A major chord, one note after the other.
                for (n, pitch) in [523.25, 659.25, 783.99, 1046.5].into_iter().enumerate() {
                    mix.bell(n as f32 * 0.09, pitch, 0.38, 1.0);
                }
                0.45
            }
            Sound::Fire => {
                // The bell of a fire engine.
                for n in 0..6 {
                    let pitch = if n % 2 == 0 { 988.0 } else { 784.0 };
                    mix.bell(n as f32 * 0.13, pitch, 0.13, 1.0);
                }
                0.4
            }
            Sound::Warning => {
                mix.siren(2.8);
                0.4
            }
            Sound::Disaster => {
                // Thunder: it cracks, then rolls away. Not too deep, or small speakers stay silent.
                for (at, force) in [(0.0, 1.0), (0.09, 0.7), (0.17, 0.9)] {
                    mix.noise(at, 0.07, 3500.0, force);
                }
                for (at, fade, force) in [(0.0, 0.5, 2.0), (0.4, 0.5, 1.6), (0.95, 0.6, 1.3), (1.7, 0.7, 0.9)]
                {
                    mix.noise(at, fade, 420.0, force);
                }
                0.6
            }
        };
        mix.finish(loudness)
    }

    /// The sound as a WAV file.
    pub fn wav(self) -> Vec<u8> {
        wav(&self.samples())
    }
}

fn wav(samples: &[i16]) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut file = Vec::with_capacity(size as usize + 44);
    file.extend(b"RIFF");
    file.extend((size + 36).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    // Plain samples, one channel.
    file.extend(1u16.to_le_bytes());
    file.extend(1u16.to_le_bytes());
    file.extend(RATE.to_le_bytes());
    file.extend((RATE * 2).to_le_bytes());
    file.extend(2u16.to_le_bytes());
    file.extend(16u16.to_le_bytes());
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    file
}

/// Sounds laid over each other. Times are in seconds, pitches in hertz.
#[derive(Default)]
struct Mix {
    samples: Vec<f32>,
    /// What goes beyond the end continues at the beginning, instead of making it longer.
    repeats: bool,
}

/// The same number from -1 to 1 for the same input, every time.
fn random(n: u32, seed: u32) -> f32 {
    let mut h = n.wrapping_mul(0x9E37_79B9) ^ seed.wrapping_mul(0x85EB_CA6B) ^ 0x2C1B_3C6D;
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// How much of a new value a filter takes over with every sample, to let only pitches below this one through.
fn smoothing(below: f32) -> f32 {
    1.0 - (-TAU * below / RATE as f32).exp()
}

impl Mix {
    fn repeating(length: f32) -> Self {
        Self { samples: vec![0.0; (length * RATE as f32) as usize], repeats: true }
    }

    /// Adds something from a time on. `wave` gets the seconds since then.
    fn add(&mut self, at: f32, length: f32, mut wave: impl FnMut(f32) -> f32) {
        let start = (at * RATE as f32) as usize;
        let count = (length * RATE as f32) as usize;
        if self.samples.len() < start + count && !self.repeats {
            self.samples.resize(start + count, 0.0);
        }
        let whole = self.samples.len();
        for i in 0..count {
            self.samples[(start + i) % whole] += wave(i as f32 / RATE as f32);
        }
    }

    /// A struck note. It loses two thirds of its force in every `fade` seconds.
    fn tone(&mut self, at: f32, pitch: f32, fade: f32, force: f32) {
        self.add(at, fade * 7.0, |t| {
            // Struck things start a little higher than they end.
            let turns = pitch * (t + 0.15 * fade * (1.0 - (-t / (0.3 * fade)).exp()));
            force * (turns * TAU).sin() * (-t / fade).exp() * (t / 0.001).min(1.0)
        });
    }

    fn bell(&mut self, at: f32, pitch: f32, fade: f32, force: f32) {
        // High parts fade first.
        for (times, share) in [(1.0, 1.0), (2.0, 0.35), (3.01, 0.18), (4.2, 0.08)] {
            let fade = fade / f32::sqrt(times);
            self.add(at, fade * 7.0, |t| {
                force * share * (pitch * times * t * TAU).sin() * (-t / fade).exp() * (t / 0.002).min(1.0)
            });
        }
    }

    /// A burst of noise, duller the lower `below` is.
    fn noise(&mut self, at: f32, fade: f32, below: f32, force: f32) {
        let (follow, seed) = (smoothing(below), (at * 1000.0) as u32 + below as u32);
        let (mut n, mut first, mut second) = (0, 0.0, 0.0);
        self.add(at, fade * 7.0, |t| {
            n += 1;
            first += follow * (random(n, seed) - first);
            second += follow * (first - second);
            // Dull noise is weak, so it is made as strong as bright noise.
            force * second / follow.sqrt() * (-t / fade).exp() * (t / 0.002).min(1.0)
        });
    }

    /// Noise that comes and goes softly.
    fn swell(&mut self, at: f32, length: f32, below: f32, force: f32) {
        let (follow, seed) = (smoothing(below), (at * 1000.0) as u32 + below as u32);
        let (mut n, mut low) = (0, 0.0);
        self.add(at, length, |t| {
            n += 1;
            low += follow * (random(n, seed) - low);
            force * low * (t / length * TAU / 2.0).sin().powi(2)
        });
    }

    /// Many small knocks, fewer and weaker towards the end, like falling stones.
    fn grains(&mut self, at: f32, length: f32, count: u32, pitches: (f32, f32), force: f32, seed: u32) {
        for n in 0..count {
            let [when, high, strong] = [0, 1, 2].map(|k| random(n * 3 + k, seed) / 2.0 + 0.5);
            let when = when * when;
            let pitch = pitches.0 + (pitches.1 - pitches.0) * high;
            let force = force * (0.2 + 0.8 * strong) * (1.0 - 0.8 * when) * 0.5;
            self.tone(at + when * length, pitch, 0.004 + 0.004 * strong, force);
        }
    }

    /// Rises, stays and falls, like the sirens on roofs.
    fn siren(&mut self, length: f32) {
        let mut turns = 0.0;
        self.add(0.0, length, |t| {
            let near_edge = (t.min(length - t) / 0.9).min(1.0);
            let smooth = near_edge * near_edge * (3.0 - 2.0 * near_edge);
            turns += (230.0 + 230.0 * smooth) / RATE as f32;
            let parts = [(1.0, 1.0), (2.0, 0.4), (3.0, 0.22), (4.0, 0.1)];
            let sum: f32 = parts.iter().map(|(times, share)| share * (turns * times * TAU).sin()).sum();
            sum * smooth.max(0.05) * (t.min(length - t) / 0.05).min(1.0)
        });
    }

    /// Brings the loudest moment to `loudness`, and the end to silence unless it repeats.
    fn finish(mut self, loudness: f32) -> Vec<i16> {
        let peak = self.samples.iter().fold(0.0f32, |most, s| most.max(s.abs())).max(0.001);
        let count = self.samples.len();
        for (i, sample) in self.samples.iter_mut().enumerate() {
            let to_end = (count - 1 - i) as f32 / (0.005 * RATE as f32);
            let fade = if self.repeats { 1.0 } else { to_end.min(1.0) };
            *sample *= loudness.min(LOUDEST) / peak * fade;
        }
        self.samples.into_iter().map(|s| (s * i16::MAX as f32) as i16).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_short_clean_and_different() {
        let all: Vec<Vec<i16>> = Sound::ALL.iter().map(|s| s.samples()).collect();
        for (i, (sound, samples)) in Sound::ALL.iter().zip(&all).enumerate() {
            let seconds = samples.len() as f32 / RATE as f32;
            let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap() as f32 / i16::MAX as f32;
            let middle = samples.iter().map(|s| *s as f32).sum::<f32>() / samples.len() as f32;
            println!("{sound:?}: {seconds:.2} s, peak {peak:.2}");
            assert!((0.03..8.0).contains(&seconds), "{sound:?} {seconds}");
            assert!((0.2..=LOUDEST).contains(&peak), "{sound:?} {peak}");
            // Anything else clicks at the start or the end.
            assert!(samples[0].abs() < 200 && samples.last().unwrap().abs() < 200, "{sound:?}");
            assert!(middle.abs() < 300.0, "{sound:?} is not centred: {middle}");
            assert!(all[..i].iter().all(|other| other != samples));
            assert_eq!(*samples, sound.samples(), "the same every time");
        }
    }

    #[test]
    fn files_say_how_long_they_are() {
        let file = Sound::Click.wav();
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
        assert_eq!(&file[..4], b"RIFF");
        assert_eq!(number(4) as usize, file.len() - 8);
        assert_eq!(number(40) as usize, file.len() - 44);
        assert_eq!(number(24), RATE);
    }
}
