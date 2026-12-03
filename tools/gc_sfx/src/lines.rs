//! Unit voice lines: what a regiment says when the player selects it ("yes?")
//! and orders it ("on it"), and the barks of a regiment of the player's that
//! is under attack or breaking. Each faction has its own voice, made from the
//! same recordings as its battle cries (`cries.rs`; sources in
//! `assets-src/MANIFEST.md`), but as one or two voices, not a crowd:
//!
//! - Ember Clans: a lone soldier's short shouts from the male adventurer pack.
//! - Brood: a few clicks and a chirp from the creature recordings, chopped
//!   like mandibles; a scream for an alarm.
//! - Shard Choir: two or three sung notes of the men's chant, with a struck
//!   glass for an answer; a soured chord for an alarm.
//! - Carrion Concord: a zombie's yell or a moan, pitched down, with a knock
//!   of bone.
//!
//! Every line is under [`gc_audio::VOICE_SECONDS`] long, because the game
//! keeps to one line at a time by that clock.

use crate::cries::{
    CHANT_A, CHANT_B, adv, all_of, bell, chime, chord, crea, ghost, hiss, rattle, snab, undead,
};
use crate::synth::{Buf, Rendered, SFX_RATE};
use crate::voices::{Layer, Take, crowd};
use gc_audio::SoundId;

/// How loud each line is made, as a fraction of full scale.
const PEAK: f32 = 0.85;

/// The lines, in [`SoundId`] order: each faction's row of
/// [`SoundId::VOICES`] (its selection takes, order takes, under-attack bark
/// and routing bark).
pub fn all() -> Vec<Rendered> {
    let recipes: [fn(SoundId) -> Layer; 4] = [ember, brood, choir, carrion];
    let mut out = Vec::new();
    for (row, recipe) in SoundId::VOICES.into_iter().zip(recipes) {
        for id in row {
            out.push(Rendered {
                id,
                rate: SFX_RATE,
                looped: false,
                pcm: Buf::from_samples(recipe(id).s, SFX_RATE).finish(PEAK, true),
            });
        }
    }
    out
}

// ------------------------------------------------------------ Ember Clans

fn ember(id: SoundId) -> Layer {
    match id {
        // "Aye?": one man's answer, with a second a breath behind.
        SoundId::EmberSelectA => Layer::new(0.8)
            .lay(&[
                Take::new(adv!("yes0"), 0.0, 0.0, 0.9),
                Take::new(adv!("yes0"), 0.035, -0.4, 0.4),
            ])
            .band(120.0, 9500.0)
            .bloom(0.3)
            .shape(0.008, 0.2)
            .squash(1.4),
        SoundId::EmberSelectB => Layer::new(0.65)
            .lay(&[
                Take::new(adv!("yes1"), 0.0, -1.0, 0.9),
                Take::new(adv!("yes1"), 0.03, 0.4, 0.4),
            ])
            .band(120.0, 9500.0)
            .bloom(0.3)
            .shape(0.008, 0.15)
            .squash(1.4),
        // "Forward!" and "At them!": short shouts of the attack pack.
        SoundId::EmberOrderA => Layer::new(0.8)
            .lay(&[
                Take::new(adv!("attack1"), 0.0, 1.0, 0.9),
                Take::new(adv!("attack1"), 0.03, 1.4, 0.35),
            ])
            .band(120.0, 9500.0)
            .bloom(0.35)
            .shape(0.008, 0.2)
            .squash(1.5),
        SoundId::EmberOrderB => Layer::new(0.95)
            .lay(&[
                Take::new(adv!("attack3"), 0.0, -1.0, 0.9),
                Take::new(adv!("yes1"), 0.45, 2.0, 0.5),
            ])
            .band(120.0, 9500.0)
            .bloom(0.35)
            .shape(0.008, 0.25)
            .squash(1.5),
        // "We're under attack!": a loud alarm and cries of the hurt.
        SoundId::EmberAttacked => Layer::new(0.95)
            .lay(&all_of(vec![
                crowd(
                    Take::new(adv!("attackbig3"), 0.0, 2.0, 0.9),
                    2,
                    0.1,
                    1.0,
                    3100,
                ),
                vec![
                    Take::new(snab!("humanYell4"), 0.3, 3.0, 0.6),
                    Take::new(adv!("hurt3"), 0.55, 2.0, 0.5),
                ],
            ]))
            .band(150.0, 9500.0)
            .bloom(0.45)
            .shape(0.006, 0.25)
            .squash(1.6),
        // "Run!": men crying out as they turn and run.
        SoundId::EmberRouting => Layer::new(0.95)
            .lay(&all_of(vec![
                crowd(
                    Take::new(adv!("hurt2"), 0.0, 2.0, 0.6)
                        .cut(0.0, 0.8)
                        .glide(-1.5),
                    2,
                    0.2,
                    1.5,
                    3101,
                ),
                vec![
                    Take::new(snab!("humanYell4"), 0.15, 4.0, 0.7).glide(-3.0),
                    Take::new(snab!("humanDeath1"), 0.1, 1.0, 0.8).cut(0.0, 0.8),
                ],
                crowd(Take::new(adv!("hurt6"), 0.2, 1.0, 0.5), 2, 0.25, 1.5, 3102),
            ]))
            .band(150.0, 9500.0)
            .bloom(0.4)
            .shape(0.006, 0.25)
            .squash(1.4),
        _ => unreachable!("Ember has no line {id:?}"),
    }
}

// ----------------------------------------------------------------- Brood

fn brood(id: SoundId) -> Layer {
    match id {
        // A few clicks and a chirp, chopped like mandibles.
        SoundId::BroodSelectA => Layer::new(0.6)
            .lay(&[
                Take::new(crea!("bug_03"), 0.0, 2.0, 0.9),
                Take::new(crea!("alien_06"), 0.2, 4.0, 0.9),
            ])
            .chatter(28.0, 0.4)
            .band(500.0, 10_000.0)
            .plus(&hiss(0.6, 0.0, 0.5, 0.06, 3110))
            .shape(0.006, 0.15)
            .squash(1.4),
        SoundId::BroodSelectB => Layer::new(0.7)
            .lay(&[
                Take::new(crea!("bug_04"), 0.0, 1.0, 0.9),
                Take::new(crea!("alien_05"), 0.22, 3.0, 1.0),
            ])
            .chatter(24.0, 0.4)
            .band(500.0, 10_000.0)
            .plus(&hiss(0.7, 0.0, 0.6, 0.06, 3111))
            .shape(0.006, 0.15)
            .squash(1.4),
        // A longer chitter that climbs: told what to do.
        SoundId::BroodOrderA => Layer::new(0.9)
            .lay(&all_of(vec![
                crowd(
                    Take::new(crea!("bug_01"), 0.0, 3.0, 0.9),
                    3,
                    0.15,
                    2.0,
                    3112,
                ),
                vec![
                    Take::new(crea!("alien_01"), 0.3, 2.0, 0.8)
                        .cut(0.0, 0.6)
                        .glide(3.0),
                ],
            ]))
            .chatter(22.0, 0.45)
            .band(500.0, 10_000.0)
            .plus(&hiss(0.9, 0.0, 0.8, 0.06, 3113))
            .shape(0.006, 0.2)
            .squash(1.4),
        SoundId::BroodOrderB => Layer::new(0.9)
            .lay(&all_of(vec![
                crowd(
                    Take::new(crea!("bug_02"), 0.0, 2.0, 0.9),
                    3,
                    0.15,
                    2.0,
                    3114,
                ),
                vec![
                    Take::new(crea!("alien_04"), 0.25, 2.0, 0.7)
                        .cut(0.0, 0.65)
                        .glide(2.0),
                ],
            ]))
            .chatter(26.0, 0.45)
            .band(500.0, 10_000.0)
            .plus(&hiss(0.9, 0.0, 0.8, 0.06, 3115))
            .shape(0.006, 0.2)
            .squash(1.4),
        // A scream: the swarm is hurt.
        SoundId::BroodAttacked => Layer::new(0.95)
            .lay(&all_of(vec![
                vec![Take::new(crea!("scream_01"), 0.0, 5.0, 0.8).cut(0.0, 0.9)],
                vec![Take::new(crea!("alien_03"), 0.05, 3.0, 0.7).cut(0.0, 0.85)],
                crowd(Take::new(crea!("bug_03"), 0.2, 2.0, 0.6), 3, 0.3, 2.0, 3116),
            ]))
            .band(600.0, 10_000.0)
            .plus(&hiss(0.95, 0.0, 0.9, 0.08, 3117))
            .bloom(0.3)
            .shape(0.006, 0.25)
            .squash(1.5),
        // A falling shriek: the swarm scatters.
        SoundId::BroodRouting => Layer::new(0.95)
            .lay(&all_of(vec![
                vec![
                    Take::new(crea!("scream_02"), 0.0, 7.0, 0.7)
                        .cut(0.0, 0.9)
                        .glide(-4.0),
                ],
                crowd(
                    Take::new(crea!("alien_05"), 0.1, 4.0, 0.7),
                    3,
                    0.3,
                    2.0,
                    3118,
                ),
                crowd(
                    Take::new(crea!("bug_03"), 0.2, 2.0, 0.6),
                    3,
                    0.35,
                    2.0,
                    3119,
                ),
            ]))
            .band(700.0, 10_000.0)
            .plus(&hiss(0.95, 0.0, 0.9, 0.08, 3120))
            .bloom(0.3)
            .shape(0.006, 0.25)
            .squash(1.4),
        _ => unreachable!("Brood has no line {id:?}"),
    }
}

// ------------------------------------------------------------ Shard Choir

/// One of the Choir's lines: a sung chord, a glass struck over it, and for
/// the alarms a crack of glass.
struct Sung {
    seconds: f32,
    chant: &'static str,
    notes: &'static [f32],
    bend: f32,
    seed: u32,
    /// The high end of the band, and the shape's attack and release.
    band_hi: f32,
    shape: (f32, f32),
    cracks: bool,
    /// The struck glass: (at, semitones from A4, amp).
    strikes: &'static [(f32, f32, f32)],
}

fn choir(id: SoundId) -> Layer {
    let sung = |line: &Sung| {
        let mut voices = chord(
            line.seconds,
            line.chant,
            0.0,
            line.notes,
            line.bend,
            0.9,
            line.seed,
        )
        .band(250.0, line.band_hi)
        .shape(line.shape.0, line.shape.1);
        if line.cracks {
            let cracks = Layer::new(0.95).lay(&[Take::new(bell!("4"), 0.0, 6.0, 0.6)]);
            voices = voices.plus(&cracks);
        }
        chime(voices, line.strikes)
    };
    let line = match id {
        // Two sung notes, a glass ringing on the first: "yes?".
        SoundId::ChoirSelectA => Sung {
            seconds: 0.8,
            chant: CHANT_B,
            notes: &[12.0, 19.0],
            bend: 0.0,
            seed: 3130,
            band_hi: 10_000.0,
            shape: (0.03, 0.45),
            cracks: false,
            strikes: &[(0.0, 12.0, 0.12)],
        },
        SoundId::ChoirSelectB => Sung {
            seconds: 0.8,
            chant: CHANT_B,
            notes: &[16.0, 19.0],
            bend: 0.0,
            seed: 3140,
            band_hi: 10_000.0,
            shape: (0.03, 0.45),
            cracks: false,
            strikes: &[(0.0, 16.0, 0.12)],
        },
        // A rising pair: "so".
        SoundId::ChoirOrderA => Sung {
            seconds: 0.9,
            chant: CHANT_A,
            notes: &[12.0, 16.0],
            bend: 2.0,
            seed: 3150,
            band_hi: 10_000.0,
            shape: (0.03, 0.45),
            cracks: false,
            strikes: &[(0.05, 12.0, 0.1), (0.3, 19.0, 0.1)],
        },
        SoundId::ChoirOrderB => Sung {
            seconds: 0.9,
            chant: CHANT_A,
            notes: &[14.0, 19.0],
            bend: 3.0,
            seed: 3160,
            band_hi: 10_000.0,
            shape: (0.03, 0.45),
            cracks: false,
            strikes: &[(0.0, 19.0, 0.12)],
        },
        // A chord with a semitone in it, struck hard, glass cracking.
        SoundId::ChoirAttacked => Sung {
            seconds: 0.95,
            chant: CHANT_A,
            notes: &[12.0, 13.0, 18.0],
            bend: 0.0,
            seed: 3170,
            band_hi: 10_000.0,
            shape: (0.01, 0.4),
            cracks: true,
            strikes: &[(0.0, 13.0, 0.14), (0.15, 7.0, 0.1)],
        },
        // The same chord sinking away.
        SoundId::ChoirRouting => Sung {
            seconds: 0.95,
            chant: CHANT_A,
            notes: &[12.0, 13.0, 18.0],
            bend: -6.0,
            seed: 3180,
            band_hi: 9000.0,
            shape: (0.015, 0.4),
            cracks: false,
            strikes: &[(0.0, 13.0, 0.12), (0.12, 7.0, 0.1)],
        },
        _ => unreachable!("Choir has no line {id:?}"),
    };
    sung(&line).bloom(0.4).squash(1.3)
}

// ------------------------------------------------------- Carrion Concord

fn carrion(id: SoundId) -> Layer {
    match id {
        // A moan from the ground: "...yes".
        SoundId::CarrionSelectA => Layer::new(0.9)
            .lay(&[Take::new(undead!("1"), 0.0, -2.0, 1.0).cut(0.0, 0.9)])
            .band(70.0, 6500.0)
            .bloom(0.5)
            .shape(0.04, 0.3)
            .squash(1.4),
        SoundId::CarrionSelectB => Layer::new(0.7)
            .lay(&[
                Take::new(snab!("zombieYell7"), 0.0, -3.0, 2.0),
                Take::new(undead!("2"), 0.0, -4.0, 0.5).cut(0.0, 0.7),
            ])
            .band(70.0, 6500.0)
            .bloom(0.5)
            .shape(0.02, 0.25)
            .squash(1.4),
        // Short zombie shouts: "forward", "kill".
        SoundId::CarrionOrderA => Layer::new(0.8)
            .lay(&[
                Take::new(snab!("zombieYell2"), 0.0, -3.0, 2.0),
                Take::new(snab!("zombieYell6"), 0.35, -5.0, 1.0),
            ])
            .band(70.0, 6500.0)
            .bloom(0.5)
            .shape(0.02, 0.25)
            .squash(1.4),
        SoundId::CarrionOrderB => Layer::new(0.9)
            .lay(&[
                Take::new(snab!("zombieYell3"), 0.0, -3.0, 2.5),
                Take::new(ghost!("qubodup-GhostMoan05"), 0.1, 2.0, 0.4).cut(0.0, 0.8),
            ])
            .band(70.0, 6500.0)
            .bloom(0.5)
            .shape(0.02, 0.3)
            .squash(1.4),
        // A rasping yell and a clatter of bone.
        SoundId::CarrionAttacked => {
            let mut bones = Layer::new(0.95);
            rattle(&mut bones, &[0.1, 0.2, 0.3, 0.45, 0.55, 0.7], 0.45, 5);
            Layer::new(0.95)
                .lay(&all_of(vec![
                    crowd(
                        Take::new(snab!("zombieYell1"), 0.0, -2.0, 2.5),
                        2,
                        0.15,
                        1.5,
                        3190,
                    ),
                    vec![Take::new(snab!("zombieDeath2"), 0.25, -1.0, 1.5).cut(0.0, 0.65)],
                ]))
                .band(70.0, 6500.0)
                .plus(&bones)
                .bloom(0.5)
                .shape(0.01, 0.3)
                .squash(1.4)
        }
        // A dying wail, bones falling.
        SoundId::CarrionRouting => {
            let mut bones = Layer::new(0.95);
            rattle(&mut bones, &[0.15, 0.25, 0.4, 0.5, 0.65, 0.8], 0.45, 6);
            Layer::new(0.95)
                .lay(&[
                    Take::new(snab!("zombieDeath3"), 0.0, -3.0, 2.0).cut(0.0, 0.8),
                    Take::new(snab!("zombieDeath4"), 0.25, -2.0, 1.5).cut(0.0, 0.7),
                    Take::new(undead!("4"), 0.0, -2.0, 1.2)
                        .cut(0.0, 0.95)
                        .glide(-5.0),
                ])
                .band(70.0, 6500.0)
                .plus(&bones)
                .bloom(0.5)
                .shape(0.02, 0.35)
                .squash(1.4)
        }
        _ => unreachable!("Carrion has no line {id:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_audio::VOICE_SECONDS;

    #[test]
    fn every_faction_has_six_short_audible_lines_that_differ() {
        let lines: Vec<&Rendered> = crate::synth::bank()
            .iter()
            .filter(|c| c.id.is_voice_line())
            .collect();
        assert_eq!(lines.len(), 24);
        for (line, id) in lines.iter().zip(SoundId::VOICES.into_iter().flatten()) {
            assert_eq!(line.id, id);
            let seconds = line.pcm.len() as f32 / line.rate as f32;
            assert!(
                (0.5..=VOICE_SECONDS).contains(&seconds),
                "{:?} is {seconds}s",
                line.id
            );
            let rms = (line.pcm.iter().map(|&s| f32::from(s).powi(2)).sum::<f32>()
                / line.pcm.len() as f32)
                .sqrt()
                / 32768.0;
            assert!(rms > 0.06, "{:?} is too thin ({rms})", line.id);
            assert!(!line.looped);
        }
        for (i, a) in lines.iter().enumerate() {
            assert!(
                lines[i + 1..].iter().all(|b| a.pcm != b.pcm),
                "{:?} repeats another line",
                a.id
            );
        }
    }
}
