//! What is heard all the time, louder or quieter. Every one of these can be repeated without a seam.

use crate::{Mix, RATE, random, smoothing, wav};
use std::f32::consts::TAU;

/// Seconds until a background repeats. Long enough that nobody notices.
const LENGTH: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Background {
    Traffic,
    Birds,
    Water,
    Industry,
    /// The wind of a tornado.
    Storm,
}

impl Background {
    pub const ALL: [Background; 5] =
        [Background::Traffic, Background::Birds, Background::Water, Background::Industry, Background::Storm];

    pub fn samples(self) -> Vec<i16> {
        let mut mix = Mix::repeating(LENGTH);
        match self {
            Background::Traffic => {
                // The hum of streets further away, and cars that pass.
                mix.bed((120.0, 900.0), 0.5, 1, |t| 0.8 + 0.2 * (wave(t, 3) * wave(t, 5)));
                for n in 0..13 {
                    let [when, kind, force] = [0, 1, 2].map(|k| random(n * 3 + k, 21) / 2.0 + 0.5);
                    let at = (n as f32 + 0.8 * when) * LENGTH / 13.0;
                    mix.car(at, 1.7 + kind, 78.0 + 50.0 * kind, 0.5 + 0.5 * force, n);
                }
            }
            Background::Birds => {
                // Each bird has its own song, and there are pauses in between.
                for n in 0..11 {
                    let [when, force] = [0, 1].map(|k| random(n * 2 + k, 33) / 2.0 + 0.5);
                    let at = (n as f32 + 0.7 * when) * LENGTH / 11.0;
                    mix.song(at, n % 4, 0.35 + 0.65 * force);
                }
                mix.bed((1500.0, 4500.0), 0.02, 2, |t| 0.6 + 0.4 * wave(t, 2));
            }
            Background::Water => {
                // Small waves that run onto the shore, one after the other, and drops.
                mix.bed((300.0, 1500.0), 0.35, 3, |t| 0.25 + 0.75 * wave(t, 5).max(0.0).powi(2));
                mix.bed((900.0, 3200.0), 0.25, 4, |t| 0.15 + 0.85 * wave(t + 0.7, 5).max(0.0).powi(3));
                for n in 0..46 {
                    let [when, high, force] = [0, 1, 2].map(|k| random(n * 3 + k, 44) / 2.0 + 0.5);
                    mix.drop(when * LENGTH, 420.0 + 700.0 * high, 0.05 + 0.10 * force);
                }
            }
            Background::Industry => {
                // A hall of machines: a hum, a press and steam.
                mix.bed((150.0, 700.0), 0.25, 5, |_| 1.0);
                mix.hum(100.0, 0.10);
                for n in 0..16 {
                    let at = n as f32 * LENGTH / 16.0;
                    mix.tone(at, 130.0, 0.06, 0.55);
                    mix.noise(at, 0.03, 1500.0, 0.35);
                    mix.tone(at + 0.5, 390.0, 0.03, 0.18);
                    mix.noise(at + 0.5, 0.015, 3000.0, 0.15);
                }
                for at in [2.7, 7.7, 13.2] {
                    mix.swell(at, 0.9, 5500.0, 0.35);
                }
            }
            Background::Storm => {
                // A deep roar, and a howl that goes up and down in it.
                mix.bed((90.0, 700.0), 1.0, 6, |t| 0.8 + 0.2 * wave(t, 7));
                mix.howl(1.3);
                mix.bed((1200.0, 5000.0), 0.35, 7, |t| 0.5 + 0.5 * wave(t, 9) * wave(t, 4));
                // Things that hit each other in there.
                for n in 0..60 {
                    let [when, high, force] = [0, 1, 2].map(|k| random(n * 3 + k, 77) / 2.0 + 0.5);
                    mix.tone(when * LENGTH, 220.0 + 900.0 * high, 0.02, 0.25 * force);
                }
            }
        }
        mix.finish(0.6)
    }

    pub fn wav(self) -> Vec<u8> {
        wav(&self.samples())
    }
}

/// A slow wave that fits this many times into the length, so that its end meets its beginning.
fn wave(t: f32, times: u32) -> f32 {
    (t / LENGTH * times as f32 * TAU).sin()
}

impl Mix {
    /// Steady noise between two pitches. `strength` says how it changes.
    fn bed(&mut self, (above, below): (f32, f32), force: f32, seed: u32, strength: impl Fn(f32) -> f32) {
        // It begins before the end has faded, and the two together are as strong as one.
        const FADE: f32 = 1.0;
        let (low, high) = (smoothing(above), smoothing(below));
        let (mut n, mut first, mut second, mut slow) = (0, 0.0, 0.0, 0.0);
        self.add(0.0, LENGTH + FADE, |t| {
            n += 1;
            first += high * (random(n, seed) - first);
            second += high * (first - second);
            slow += low * (second - slow);
            let edge = (t.min(LENGTH + FADE - t) / FADE).clamp(0.0, 1.0);
            force * (second - slow) / high.sqrt() * edge.sqrt() * strength(t)
        });
    }

    /// Whole turns only, so it fits the length.
    fn hum(&mut self, pitch: f32, force: f32) {
        self.add(0.0, LENGTH, |t| {
            let parts = [(1.0, 0.5), (2.0, 1.0), (3.0, 0.5), (4.0, 0.35), (6.0, 0.2)];
            force * parts.iter().map(|(times, share)| share * (pitch * times * t * TAU).sin()).sum::<f32>()
        });
    }

    /// A car comes closer and drives away: tyres on the road, and an engine that drops in pitch.
    fn car(&mut self, at: f32, length: f32, pitch: f32, force: f32, seed: u32) {
        let (low, high) = (smoothing(350.0), smoothing(1500.0));
        let (mut n, mut first, mut slow, mut turns) = (0, 0.0, 0.0, 0.0);
        self.add(at, length, |t| {
            n += 1;
            first += high * (random(n, seed + 100) - first);
            slow += low * (first - slow);
            let place = t / length;
            let near = (place * TAU / 2.0).sin().powi(3);
            turns += pitch * (1.06 - 0.12 * place) / RATE as f32;
            let engine: f32 = [(1.0, 0.5), (2.0, 1.0), (3.0, 0.7), (5.0, 0.3)]
                .map(|(k, s)| s * (turns * k * TAU).sin())
                .iter()
                .sum();
            force * near * (1.6 * (first - slow) + 0.09 * engine)
        });
    }

    /// The song of one of four birds.
    fn song(&mut self, at: f32, bird: u32, force: f32) {
        // Notes: when, how long, and from which pitch to which.
        let notes: &[(f32, f32, f32, f32)] = match bird {
            // A tit: two notes, again and again.
            0 => &[
                (0.0, 0.10, 4300.0, 4200.0),
                (0.16, 0.13, 3300.0, 3200.0),
                (0.40, 0.10, 4300.0, 4200.0),
                (0.56, 0.13, 3300.0, 3200.0),
                (0.80, 0.10, 4300.0, 4200.0),
                (0.96, 0.13, 3300.0, 3200.0),
            ],
            // A sparrow chirps.
            1 => &[(0.0, 0.07, 3000.0, 4400.0), (0.22, 0.07, 3100.0, 4300.0), (0.5, 0.08, 2900.0, 4500.0)],
            // A blackbird whistles slowly.
            2 => &[
                (0.0, 0.20, 1900.0, 2300.0),
                (0.26, 0.16, 2500.0, 2200.0),
                (0.46, 0.24, 1800.0, 2050.0),
                (0.76, 0.12, 2900.0, 3400.0),
            ],
            // A finch falls down the scale.
            _ => &[
                (0.0, 0.06, 5000.0, 4400.0),
                (0.09, 0.06, 4700.0, 4100.0),
                (0.18, 0.06, 4300.0, 3800.0),
                (0.27, 0.07, 3900.0, 3400.0),
                (0.37, 0.18, 3000.0, 3900.0),
            ],
        };
        for &(when, length, from, to) in notes {
            let mut turns = 0.0;
            self.add(at + when, length, |t| {
                let place = t / length;
                turns += (from + (to - from) * place) / RATE as f32;
                force * (turns * TAU).sin() * (place * TAU / 2.0).sin().powf(0.8)
            });
        }
    }

    /// A drop rises in pitch while its bubble closes.
    fn drop(&mut self, at: f32, pitch: f32, force: f32) {
        let mut turns = 0.0;
        self.add(at, 0.09, |t| {
            turns += pitch * (1.0 + 6.0 * t) / RATE as f32;
            force * (turns * TAU).sin() * (-t / 0.02).exp() * (t / 0.002).min(1.0)
        });
    }

    /// Noise through a narrow gap, which is what wind in a gap is.
    fn howl(&mut self, force: f32) {
        const FADE: f32 = 1.0;
        let (mut n, mut low, mut band) = (0, 0.0f32, 0.0f32);
        self.add(0.0, LENGTH + FADE, |t| {
            n += 1;
            let pitch = 480.0 + 190.0 * wave(t, 3) + 110.0 * wave(t, 7);
            let follow = 2.0 * (TAU / 2.0 * pitch / RATE as f32).sin();
            low += follow * band;
            band += follow * (0.12 * random(n, 8) - low - 0.09 * band);
            let edge = (t.min(LENGTH + FADE - t) / FADE).clamp(0.0, 1.0);
            force * band * edge.sqrt()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backgrounds_repeat_without_a_seam() {
        let all = std::thread::scope(|s| {
            Background::ALL.map(|b| s.spawn(move || b.samples())).map(|worker| worker.join().unwrap())
        });
        for (background, samples) in Background::ALL.into_iter().zip(&all) {
            assert_eq!(samples.len(), (LENGTH * RATE as f32) as usize);
            let step = |a: i16, b: i16| (a as f32 - b as f32).abs();
            let most = samples.windows(2).map(|w| step(w[0], w[1])).fold(0.0, f32::max);
            let seam = step(samples[0], *samples.last().unwrap());
            assert!(seam <= most, "{background:?} jumps by {seam}, never by more than {most} elsewhere");
            // No part may be silent or much louder, or the repetition would be heard.
            let strength = |part: &[i16]| {
                (part.iter().map(|s| (*s as f32).powi(2)).sum::<f32>() / part.len() as f32).sqrt()
            };
            let parts: Vec<f32> = samples.chunks(4 * RATE as usize).map(strength).collect();
            let (low, high) = parts.iter().fold((f32::MAX, 0.0f32), |(l, h), p| (l.min(*p), h.max(*p)));
            println!("{background:?}: {parts:.0?}");
            assert!(low > 200.0 && high < 3.0 * low, "{background:?} {parts:?}");
        }
    }
}
