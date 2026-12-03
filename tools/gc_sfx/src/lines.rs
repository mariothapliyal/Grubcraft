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
use gc_audio::{SoundId, VoiceLine};

/// The lines, in [`SoundId`] order: for each faction its two selection
/// takes, two order takes, its under-attack bark and its routing bark.
pub fn all() -> Vec<Rendered> {
    let mut out = Vec::new();
    for (faction, voice) in [ember, brood, choir, carrion].into_iter().enumerate() {
        for (slot, (line, variant)) in [
            (VoiceLine::Select, 0),
            (VoiceLine::Select, 1),
            (VoiceLine::Order, 0),
            (VoiceLine::Order, 1),
            (VoiceLine::UnderAttack, 0),
            (VoiceLine::Routing, 0),
        ]
        .into_iter()
        .enumerate()
        {
            let (layer, peak) = voice(slot);
            out.push(Rendered {
                id: SoundId::voice(faction as u8, line, variant),
                rate: SFX_RATE,
                looped: false,
                pcm: Buf::from_samples(layer.s, SFX_RATE).finish(peak, true),
            });
        }
    }
    out
}

// ------------------------------------------------------------ Ember Clans

fn ember(slot: usize) -> (Layer, f32) {
    let layer = match slot {
        // "Aye?": one man's answer, with a second a breath behind.
        0 => Layer::new(0.8)
            .lay(&[
                Take::new(adv!("yes0"), 0.0, 0.0, 0.9),
                Take::new(adv!("yes0"), 0.035, -0.4, 0.4),
            ])
            .band(120.0, 9500.0)
            .bloom(0.3)
            .shape(0.008, 0.2)
            .squash(1.4),
        1 => Layer::new(0.65)
            .lay(&[
                Take::new(adv!("yes1"), 0.0, -1.0, 0.9),
                Take::new(adv!("yes1"), 0.03, 0.4, 0.4),
            ])
            .band(120.0, 9500.0)
            .bloom(0.3)
            .shape(0.008, 0.15)
            .squash(1.4),
        // "Forward!" and "At them!": short shouts of the attack pack.
        2 => Layer::new(0.8)
            .lay(&[
                Take::new(adv!("attack1"), 0.0, 1.0, 0.9),
                Take::new(adv!("attack1"), 0.03, 1.4, 0.35),
            ])
            .band(120.0, 9500.0)
            .bloom(0.35)
            .shape(0.008, 0.2)
            .squash(1.5),
        3 => Layer::new(0.95)
            .lay(&[
                Take::new(adv!("attack3"), 0.0, -1.0, 0.9),
                Take::new(adv!("yes1"), 0.45, 2.0, 0.5),
            ])
            .band(120.0, 9500.0)
            .bloom(0.35)
            .shape(0.008, 0.25)
            .squash(1.5),
        // "We're under attack!": a loud alarm and cries of the hurt.
        4 => Layer::new(0.95)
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
        _ => Layer::new(0.95)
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
    };
    (layer, 0.85)
}

// ----------------------------------------------------------------- Brood

fn brood(slot: usize) -> (Layer, f32) {
    let layer = match slot {
        // A few clicks and a chirp, chopped like mandibles.
        0 => Layer::new(0.6)
            .lay(&[
                Take::new(crea!("bug_03"), 0.0, 2.0, 0.9),
                Take::new(crea!("alien_06"), 0.2, 4.0, 0.9),
            ])
            .chatter(28.0, 0.4)
            .band(500.0, 10_000.0)
            .plus(&hiss(0.6, 0.0, 0.5, 0.06, 3110))
            .shape(0.006, 0.15)
            .squash(1.4),
        1 => Layer::new(0.7)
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
        2 => Layer::new(0.9)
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
        3 => Layer::new(0.9)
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
        4 => Layer::new(0.95)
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
        _ => Layer::new(0.95)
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
    };
    (layer, 0.85)
}

// ------------------------------------------------------------ Shard Choir

fn choir(slot: usize) -> (Layer, f32) {
    let layer = match slot {
        // Two sung notes, a glass ringing on the first: "yes?".
        0 => chime(
            chord(0.8, CHANT_B, 0.0, &[12.0, 19.0], 0.0, 0.9, 3130)
                .band(250.0, 10_000.0)
                .shape(0.03, 0.45),
            &[(0.0, 12.0, 0.12)],
        )
        .bloom(0.4)
        .squash(1.3),
        1 => chime(
            chord(0.8, CHANT_B, 0.0, &[16.0, 19.0], 0.0, 0.9, 3140)
                .band(250.0, 10_000.0)
                .shape(0.03, 0.45),
            &[(0.0, 16.0, 0.12)],
        )
        .bloom(0.4)
        .squash(1.3),
        // A rising pair: "so".
        2 => chime(
            chord(0.9, CHANT_A, 0.0, &[12.0, 16.0], 2.0, 0.9, 3150)
                .band(250.0, 10_000.0)
                .shape(0.03, 0.45),
            &[(0.05, 12.0, 0.1), (0.3, 19.0, 0.1)],
        )
        .bloom(0.4)
        .squash(1.3),
        3 => chime(
            chord(0.9, CHANT_A, 0.0, &[14.0, 19.0], 3.0, 0.9, 3160)
                .band(250.0, 10_000.0)
                .shape(0.03, 0.45),
            &[(0.0, 19.0, 0.12)],
        )
        .bloom(0.4)
        .squash(1.3),
        // A chord with a semitone in it, struck hard, glass cracking.
        4 => {
            let cracks = Layer::new(0.95).lay(&[Take::new(bell!("4"), 0.0, 6.0, 0.6)]);
            chime(
                chord(0.95, CHANT_A, 0.0, &[12.0, 13.0, 18.0], 0.0, 0.9, 3170)
                    .band(250.0, 10_000.0)
                    .shape(0.01, 0.4)
                    .plus(&cracks),
                &[(0.0, 13.0, 0.14), (0.15, 7.0, 0.1)],
            )
            .bloom(0.4)
            .squash(1.3)
        }
        // The same chord sinking away.
        _ => chime(
            chord(0.95, CHANT_A, 0.0, &[12.0, 13.0, 18.0], -6.0, 0.9, 3180)
                .band(250.0, 9000.0)
                .shape(0.015, 0.4),
            &[(0.0, 13.0, 0.12), (0.12, 7.0, 0.1)],
        )
        .bloom(0.4)
        .squash(1.3),
    };
    (layer, 0.85)
}

// ------------------------------------------------------- Carrion Concord

fn carrion(slot: usize) -> (Layer, f32) {
    let layer = match slot {
        // A moan from the ground: "...yes".
        0 => Layer::new(0.9)
            .lay(&[Take::new(undead!("1"), 0.0, -2.0, 1.0).cut(0.0, 0.9)])
            .band(70.0, 6500.0)
            .bloom(0.5)
            .shape(0.04, 0.3)
            .squash(1.4),
        1 => Layer::new(0.7)
            .lay(&[
                Take::new(snab!("zombieYell7"), 0.0, -3.0, 2.0),
                Take::new(undead!("2"), 0.0, -4.0, 0.5).cut(0.0, 0.7),
            ])
            .band(70.0, 6500.0)
            .bloom(0.5)
            .shape(0.02, 0.25)
            .squash(1.4),
        // Short zombie shouts: "forward", "kill".
        2 => Layer::new(0.8)
            .lay(&[
                Take::new(snab!("zombieYell2"), 0.0, -3.0, 2.0),
                Take::new(snab!("zombieYell6"), 0.35, -5.0, 1.0),
            ])
            .band(70.0, 6500.0)
            .bloom(0.5)
            .shape(0.02, 0.25)
            .squash(1.4),
        3 => Layer::new(0.9)
            .lay(&[
                Take::new(snab!("zombieYell3"), 0.0, -3.0, 2.5),
                Take::new(ghost!("qubodup-GhostMoan05"), 0.1, 2.0, 0.4).cut(0.0, 0.8),
            ])
            .band(70.0, 6500.0)
            .bloom(0.5)
            .shape(0.02, 0.3)
            .squash(1.4),
        // A rasping yell and a clatter of bone.
        4 => {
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
        _ => {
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
    };
    (layer, 0.85)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_audio::VOICE_SECONDS;

    #[test]
    fn every_faction_has_six_short_audible_lines_that_differ() {
        let lines = all();
        assert_eq!(lines.len(), 24);
        for (line, id) in lines
            .iter()
            .zip(SoundId::ALL.iter().skip(SoundId::EmberSelectA as usize))
        {
            assert_eq!(line.id, *id);
            assert!(id.is_voice_line());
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
