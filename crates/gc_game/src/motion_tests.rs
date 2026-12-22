use gc_assets::model::{Models, f16_value};
use glam::{Quat, Vec2};

use super::*;
use crate::puppets::Fighter;

fn pose(row: u16) -> Pose {
    Pose {
        rows: [row, row],
        blend: 0.0,
    }
}

fn show(key: u8, row: u16) -> Show {
    Show {
        pose: pose(row),
        ..Show::of(key)
    }
}

const FRAME: f32 = 1.0 / 60.0;

#[test]
fn a_change_of_move_fades_the_old_pose_out() {
    let mut m = Motion::new(0.0);
    assert_eq!(m.show(0.0, &show(1, 10), true, true)[0].weight, 0);
    let mut last = 256;
    let mut t = 0.0;
    loop {
        t += FRAME;
        let l = m.show(t, &show(2, 20), true, true)[0];
        assert!(u32::from(l.weight) < last, "the layer decays");
        if l.weight == 0 {
            break;
        }
        assert_eq!(l.frames, [10, 10], "the old pose, held still");
        assert_eq!(l.mask, Mask::All as u8);
        last = u32::from(l.weight);
    }
    assert!((t - FADE).abs() < 2.0 * FRAME, "gone after {t}");
}

#[test]
fn a_man_not_drawn_for_a_while_snaps() {
    let mut m = Motion::new(0.0);
    m.show(0.0, &show(1, 10), true, true);
    assert_eq!(m.show(1.0, &show(2, 20), true, true)[0].weight, 0);
}

#[test]
fn the_coarsest_level_gets_no_layers() {
    let mut m = Motion::new(0.0);
    m.show(0.0, &show(1, 10), true, false);
    let layers = m.show(FRAME, &show(2, 20), true, false);
    assert!(layers.iter().all(|l| l.weight == 0));
}

#[test]
fn a_blow_on_the_move_leaves_the_legs_walking() {
    let mut m = Motion::new(0.0);
    m.show(0.0, &show(2, 10), true, true);
    let swinging = Show {
        upper: Some((64, pose(30), 1.0)),
        ..show(2, 11)
    };
    // The blow comes in over the walk, on the upper body alone.
    let mut last = 0;
    for frame in 1..15 {
        let layers = m.show(frame as f32 * FRAME, &swinging, true, true);
        if frame > 1 {
            assert_eq!(layers[0].mask, Mask::Upper as u8);
            assert_eq!(layers[0].frames, [30, 30]);
        }
        assert!(layers[0].weight >= last);
        last = layers[0].weight;
        assert_eq!(layers[1].weight, 0);
    }
    assert_eq!(last, 255);
    // The next blow gives way to it from the first frame, his arms never
    // dropping between the two.
    let next = Show {
        upper: Some((65, pose(40), 1.0)),
        ..swinging
    };
    let layers = m.show(15.0 * FRAME, &next, true, true);
    let shows = |l: PoseLayer| (l.frames[0], l.weight, l.mask);
    let upper = Mask::Upper as u8;
    assert_eq!(shows(layers[0]), (40, 255, upper));
    assert_eq!(shows(layers[1]), (30, 255, upper));

    let mut rows = Motion::new(0.0);
    rows.show(0.0, &show(2, 10), false, true);
    let layers = rows.show(FRAME, &swinging, false, true);
    assert!(
        layers.iter().all(|l| l.weight == 0),
        "bone rows can't split"
    );
}

#[test]
fn a_stride_advances_by_the_ground_covered() {
    let mut m = Motion::new(0.3);
    let (stride, speed) = (1.44, 1.7);
    let (mut phase, mut cycles) = (0.3, 0.0);
    for _ in 0..600 {
        let next = m.stride(speed * FRAME, stride, 1.0);
        cycles += (next - phase).rem_euclid(1.0);
        phase = next;
    }
    assert!((cycles * stride - speed * 10.0).abs() < 0.01, "{cycles}");
    // No faster than the cap, and backwards when he backs.
    let at = m.stride(5.0, 1.0, 0.1);
    assert!(((at - phase).rem_euclid(1.0) - 0.1).abs() < 1e-5);
    let back = m.stride(-0.05, 1.0, 0.1);
    assert!(((at - back).rem_euclid(1.0) - 0.05).abs() < 1e-5);
}

#[test]
fn a_stride_goes_round_its_clip_as_a_loop_does() {
    let models = crate::models::load().expect("the model pack");
    let clips = Clips::new(&models);
    let yari = models.by_name("Yari Ashigaru").expect("the model");
    let walk = clips.clip(yari, Action::Walk).expect("a walk");
    let frame = |p: Pose| f32::from(p.rows[0]) - walk.first_row as f32 + p.blend;
    for k in 0..64 {
        let phase = (k as f32 + 0.5) / 64.0;
        let (a, b) = (walk.round(phase), walk.looping(phase * walk.seconds()));
        assert!((frame(a) - frame(b)).abs() < 1e-3, "{phase}: {a:?} {b:?}");
    }
    // Rounded up to the very end, he is back at the first frame.
    let end = walk.round(1.0);
    assert_eq!((end.rows[1], end.blend), (walk.first_row as u16, 1.0));
}

#[test]
fn a_walk_gives_way_to_a_run_with_speed() {
    assert_eq!(run_share(0.8, 1.6), 0.0);
    assert_eq!(run_share(3.0, 1.6), 1.0);
    let half = run_share(1.8, 1.6);
    assert!((0.4..0.6).contains(&half), "{half}");
    // A small man runs sooner.
    assert!(run_share(1.8, 1.0) > half);
}

fn man(speed: f32) -> Soldier {
    Soldier {
        pos: Vec2::ZERO,
        facing: Vec2::X,
        speed,
        backing: false,
        striking: false,
        shouting: None,
        fight: None,
        phase: 0.2,
        look: 0,
        general: false,
        stoop: 0.0,
        lift: 0.0,
        head: None,
        stance: Stance::None,
    }
}

fn block() -> Block {
    Block {
        handle: gc_sim::RegimentHandle {
            index: 0,
            generation: 0,
        },
        unit: 0,
        centre: Vec2::ZERO,
        facing: Vec2::X,
        files: 4,
        models: 16,
        file_spacing: 1.0,
        rank_spacing: 1.0,
        speed: 3.0,
        engaged: false,
        routing: false,
        running: false,
        disorder: 0.0,
        wooded: 0.0,
        charge: 0,
        ploughed: 0.0,
        ploughed_by: None,
        general: None,
        fighter: Fighter::default(),
        stance: Stance::None,
    }
}

#[test]
fn a_mans_doing_follows_his_state() {
    let b = block();
    assert_eq!(doing(&man(0.0), &b, false), None);
    assert_eq!(doing(&man(0.0), &b, true), Some(Action::Shoot));
    let striker = Soldier {
        striking: true,
        ..man(1.0)
    };
    assert_eq!(doing(&striker, &b, false), Some(Action::Attack));
    let waiting = Soldier {
        phase: 0.7,
        ..striker
    };
    assert_eq!(doing(&waiting, &b, true), None);
    let shouter = Soldier {
        shouting: Some(0.1),
        ..man(0.0)
    };
    assert_eq!(doing(&shouter, &b, false), Some(Action::Cheer));
    let routing = Block { routing: true, ..b };
    assert_eq!(doing(&striker, &routing, false), None);
}

/// A man of `model` drawn frame after frame.
struct Drill<'a> {
    clips: &'a Clips,
    model: usize,
    now: f32,
    motion: Motion,
}

impl<'a> Drill<'a> {
    fn new(clips: &'a Clips, model: usize) -> Drill<'a> {
        Drill {
            clips,
            model,
            now: 0.0,
            motion: Motion::new(0.0),
        }
    }

    fn told(&self, dt: f32) -> Told {
        Told {
            now: self.now,
            dt,
            loops: self.now,
            ..Told::default()
        }
    }

    /// The next frame's show, before any fade.
    fn next(&mut self, s: &Soldier, b: &Block) -> Show {
        self.now += FRAME;
        let told = self.told(FRAME);
        let motion = &mut self.motion;
        let (show, _) = compose(self.clips, self.model, s, b, &told, motion).expect("a pose");
        motion.show(told.now, &show, true, true);
        show
    }

    /// The next frame as drawn.
    fn draw(&mut self, s: &Soldier, b: &Block, dt: f32) -> (Pose, [PoseLayer; POSE_LAYERS]) {
        self.now += dt;
        let told = self.told(dt);
        let motion = &mut self.motion;
        let (pose, layers, _) =
            pose_of(self.clips, self.model, s, b, &told, motion).expect("a pose");
        (pose, layers)
    }
}

#[test]
fn a_man_walks_when_he_moves_and_stands_when_he_does_not() {
    let models = crate::models::load().expect("the model pack");
    let clips = Clips::new(&models);
    let yari = models.by_name("Yari Ashigaru").expect("the model");
    let b = block();
    let key_at = |d: &mut Drill, speed| d.next(&man(speed), &b).key;
    let d = &mut Drill::new(&clips, yari);
    assert_eq!(key_at(d, 0.0), key::IDLE);
    // Barely stirring, he doesn't tread; already walking, he walks on.
    assert_eq!(key_at(d, 0.2), key::IDLE);
    assert_eq!(key_at(d, 1.0), key::GAIT);
    assert_eq!(key_at(d, 0.2), key::GAIT);
    assert_eq!(key_at(d, 0.1), key::IDLE);
    // Fleeing, he runs, but not on the spot.
    let fleeing = Block { routing: true, ..b };
    assert_eq!(d.next(&man(3.0), &fleeing).key, key::GAIT);
    assert_eq!(d.next(&man(0.0), &fleeing).key, key::IDLE);
}

#[test]
fn a_stance_eases_in_and_out_and_never_jumps() {
    let models = crate::models::load().expect("the model pack");
    let clips = Clips::new(&models);
    let yari = models.by_name("Yari Ashigaru").expect("the model");
    let at = |d: &mut Drill, stance| {
        let s = Soldier { stance, ..man(0.0) };
        d.next(&s, &block())
            .upper
            .map_or((0, 0.0), |(k, _, w)| (k, w))
    };
    let d = &mut Drill::new(&clips, yari);
    // First seen in it, he is in it.
    assert_eq!(at(d, Stance::Guarded), (key::GUARD_UP, 1.0));
    // Out of it, back to it before he is out, and over to another.
    use Stance::*;
    let orders = [
        (None, 6),
        (Guarded, 3),
        (None, 9),
        (Braced, 30),
        (Charging, 4),
        (None, 5),
        (Charging, 30),
        (None, 30),
    ];
    let mut last = 1.0;
    for (stance, frames) in orders {
        for _ in 0..frames {
            let (_, weight) = at(d, stance);
            assert!(
                (weight - last).abs() <= FRAME / STANCE_EASE + 1e-4,
                "{stance:?}: {last} to {weight}"
            );
            last = weight;
        }
    }
    assert_eq!(last, 0.0, "he has let go of it");
}

#[test]
fn a_shield_wall_keeps_its_shields_up_between_blows() {
    let models = crate::models::load().expect("the model pack");
    let clips = Clips::new(&models);
    let warden = models.by_name("Gravewardens").expect("the model");
    let d = &mut Drill::new(&clips, warden);
    let on_guard = Soldier {
        striking: true,
        fight: Some(Move::Guard),
        stance: Stance::Guarded,
        ..man(0.0)
    };
    let show = d.next(&on_guard, &block());
    assert_eq!(show.key, key::IDLE);
    assert_eq!(show.upper.map(|(k, ..)| k), Some(key::GUARD_UP));
    let blow = Move::Swing {
        at: 0.1,
        blow: Some(3),
    };
    let swinging = Soldier {
        fight: Some(blow),
        ..on_guard
    };
    let show = d.next(&swinging, &block());
    assert_eq!((show.key, show.upper.is_none()), (key::SWING | 3, true));
}

#[test]
fn a_model_without_a_guard_stands_as_ever() {
    let models = crate::models::load().expect("the model pack");
    let clips = Clips::new(&models);
    let shardling = models.by_name("Shardlings").expect("the model");
    let blocks = clips.clip(shardling, Action::Block).map(|c| c.act);
    assert_eq!(blocks, Some(Act::Idle), "no block of its own");
    for stance in [Stance::Guarded, Stance::Braced] {
        let d = &mut Drill::new(&clips, shardling);
        let s = Soldier { stance, ..man(0.0) };
        assert!(d.next(&s, &block()).upper.is_none());
    }
}

#[test]
fn a_man_stepping_into_a_gap_fades_from_what_he_played() {
    // His idle runs by his slot: in another it is elsewhere in its loop.
    let mut m = Motion::new(0.0);
    m.show(0.0, &show(key::IDLE, 10), true, true);
    let mut stayed = m;
    let layers = stayed.show(FRAME, &show(key::IDLE, 11), true, true);
    assert_eq!(layers[0].weight, 0);
    let mut moved = m.moved();
    let layers = moved.show(FRAME, &show(key::IDLE, 50), true, true);
    assert_eq!((layers[0].frames, layers[0].weight), ([10, 10], 255));
    // His stride goes with him: nothing to fade.
    let mut m = Motion::new(0.0);
    m.show(0.0, &show(key::GAIT, 10), true, true);
    let layers = m.moved().show(FRAME, &show(key::GAIT, 11), true, true);
    assert_eq!(layers[0].weight, 0);
}

#[test]
fn a_march_is_a_quick_step_and_a_run_a_run() {
    let models = crate::models::load().expect("the model pack");
    let clips = Clips::new(&models);
    let yari = models.by_name("Yari Ashigaru").expect("the model");
    let told = Told {
        now: FRAME,
        dt: FRAME,
        ..Told::default()
    };
    let share = |speed: f32, block: &Block| {
        let mut m = Motion::new(0.0);
        let (show, _) = compose(&clips, yari, &man(speed), block, &told, &mut m).expect("a pose");
        assert_eq!(show.key, key::GAIT);
        let run = clips.clip(yari, Action::Run).unwrap();
        let ran =
            |p: Pose| (run.first_row..run.first_row + run.frames).contains(&u32::from(p.rows[0]));
        match show.run {
            None => f32::from(ran(show.pose)),
            Some((over, w)) => {
                if ran(over) {
                    w
                } else {
                    1.0 - w
                }
            }
        }
    };
    let marching = block();
    assert_eq!(share(3.0, &marching), QUICK_STEP);
    assert_eq!(share(0.8, &marching), 0.0);
    // Ordered to run, at the charge, fleeing, or left behind by his rank.
    let running = Block {
        running: true,
        ..marching
    };
    let charging = Block {
        stance: Stance::Charging,
        ..marching
    };
    let fleeing = Block {
        routing: true,
        ..marching
    };
    for hurried in [&running, &charging, &fleeing] {
        assert_eq!(share(4.0, hurried), 1.0);
    }
    assert_eq!(share(4.5, &marching), 1.0);
}

#[test]
fn a_draw_ends_on_the_next_launch() {
    let h = block().handle;
    let mut v = Volleys::default();
    assert_eq!(v.shot(h, 100.0, true), None);
    v.loosed(h, 100, 80);
    assert_eq!(v.shot(h, 100.0, true), Some(0.0));
    assert_eq!(v.shot(h, 110.0, false), Some(0.5));
    // Drawing for the launch at 180, a second ahead.
    assert_eq!(v.shot(h, 160.0, true), Some(-1.0));
    assert_eq!(v.shot(h, 160.0, false), None);
    // A little late: held drawn; much later: given up.
    assert_eq!(v.shot(h, 183.0, true), Some(0.0));
    assert_eq!(v.shot(h, 200.0, true), None);
    // Inspired, it keeps a quicker pace.
    v.loosed(h, 164, 80);
    assert_eq!(v.shot(h, 208.0, true), Some(-1.0));

    // The release falls on the launch.
    assert_eq!(shot_frame(0.0, 0.0, 0.7, 2.0), Some(0.7));
    assert!((shot_frame(-1.0, 0.0, 0.7, 2.0).unwrap() - 0.2).abs() < 1e-5);
    assert_eq!(shot_frame(-2.0, 0.0, 0.7, 2.0), None);
}

/// Each joint's rotation as `cs_pose` blends it (see world.wgsl).
fn joints_of(models: &Models<'_>, model: usize, base: Pose, layers: &[PoseLayer]) -> Vec<Quat> {
    let anim = &models.anim;
    let skeleton = anim.fit(model).expect("a fitted model").skeleton as usize;
    let s = &anim.skeletons[skeleton];
    let joint = |row: u16, j: usize| {
        let p = anim.frames[(s.first_pose + u32::from(row) * s.joints) as usize + j];
        Quat::from_xyzw(
            f16_value(p[0] as u16),
            f16_value((p[0] >> 16) as u16),
            f16_value(p[1] as u16),
            f16_value((p[1] >> 16) as u16),
        )
        .normalize()
    };
    let nlerp = |a: Quat, b: Quat, t: f32| {
        let b = if a.dot(b) < 0.0 { -b } else { b };
        (a * (1.0 - t) + b * t).normalize()
    };
    (anim.joints_of(skeleton).iter().enumerate())
        .map(|(j, record)| {
            let at =
                |rows: [u16; 2], blend: f32| nlerp(joint(rows[0], j), joint(rows[1], j), blend);
            let mut q = at(base.rows, base.blend);
            for l in layers {
                if l.weight == 0 || record.masks & (1 << l.mask) == 0 {
                    continue;
                }
                let o = at(l.frames, f32::from(l.blend) / 255.0);
                q = nlerp(q, o, f32::from(l.weight) / 255.0);
            }
            q
        })
        .collect()
}

/// The most a joint turns between two poses, in radians.
fn furthest(a: &[Quat], b: &[Quat]) -> f32 {
    let turns = a.iter().zip(b).map(|(a, b)| a.angle_between(*b));
    turns.fold(0.0, f32::max)
}

/// Whatever a man marching at a quick step turns to, and back again, no
/// joint of his jumps: drawn at 240 frames a second, each frame follows
/// closely on the last.
#[test]
fn no_joint_jumps_whatever_a_man_turns_to() {
    let models = crate::models::load().expect("the model pack");
    let clips = Clips::new(&models);
    const QUICK: f32 = 1.0 / 240.0;
    let b = block();
    let marching = man(3.0);
    let fights = |fight| Soldier {
        fight: Some(fight),
        ..marching
    };
    let swing = |at| Move::Swing { at, blow: Some(1) };
    // Each with how far he is through it after `t` seconds.
    type Turn<'a> = (&'a str, Box<dyn Fn(f32) -> (Soldier, Block) + 'a>);
    let turns: Vec<Turn> = vec![
        ("marches on", Box::new(|_| (marching, b))),
        ("halts", Box::new(|_| (man(0.0), b))),
        (
            "swings on the march",
            Box::new(|t| (fights(swing(t / SWING_SECONDS)), b)),
        ),
        (
            "stops to swing",
            Box::new(|t| {
                let s = Soldier {
                    speed: 0.0,
                    ..fights(swing(t / SWING_SECONDS))
                };
                (s, b)
            }),
        ),
        (
            "staggers",
            Box::new(|t| (fights(Move::Stagger(t / 0.6)), b)),
        ),
        (
            "goes into a shield wall",
            Box::new(|_| {
                let s = Soldier {
                    stance: Stance::Guarded,
                    ..marching
                };
                (s, b)
            }),
        ),
        (
            "charges",
            Box::new(|_| {
                let stance = Stance::Charging;
                (Soldier { stance, ..marching }, Block { stance, ..b })
            }),
        ),
        (
            "flees",
            Box::new(|_| (man(4.0), Block { routing: true, ..b })),
        ),
        ("falls behind", Box::new(|_| (man(4.5), b))),
    ];
    for name in ["Yari Ashigaru", "Yumi Ashigaru", "Mounted Samurai"] {
        let model = models.by_name(name).expect("the model");
        for (what, turn) in &turns {
            let mut d = Drill::new(&clips, model);
            let mut last: Option<Vec<Quat>> = None;
            let mut worst = 0.0f32;
            for frame in 0..240 {
                // Half a second of marching, half of the other, then back.
                let (s, b) = match frame {
                    80..160 => turn((frame - 80) as f32 * QUICK),
                    _ => (marching, b),
                };
                let (pose, layers) = d.draw(&s, &b, QUICK);
                let joints = joints_of(&models, model, pose, &layers);
                if let Some(last) = &last {
                    // Poses nearly half a turn apart may blend either way
                    // round, and swap in the middle of a fade: left out.
                    let own = |p| joints_of(&models, model, p, &[]);
                    let plain = own(pose);
                    let others: Vec<_> = (layers.iter())
                        .filter(|l| l.weight > 0)
                        .map(|l| {
                            own(Pose {
                                rows: l.frames,
                                blend: f32::from(l.blend) / 255.0,
                            })
                        })
                        .collect();
                    for (j, (a, b)) in last.iter().zip(&joints).enumerate() {
                        if others.iter().all(|o| o[j].angle_between(plain[j]) < 2.8) {
                            worst = worst.max(a.angle_between(*b));
                        }
                    }
                }
                last = Some(joints);
            }
            assert!(worst < 0.2, "{name} {what}: a joint turns {worst} rad");
        }
        // Shot dead on the march, he falls from the stride he was in.
        let mut d = Drill::new(&clips, model);
        let mut drawn = d.draw(&marching, &b, QUICK);
        for _ in 0..80 {
            drawn = d.draw(&marching, &b, QUICK);
        }
        let (fall, _) = clips.death(model, 0.0, None, 0).expect("a death");
        let from = d.motion.last(d.now).over(1.0);
        let jump = furthest(
            &joints_of(&models, model, drawn.0, &drawn.1),
            &joints_of(&models, model, fall, &from),
        );
        assert!(jump < 0.05, "{name}: a joint turns {jump} rad as he falls");
    }
}

#[test]
fn no_joint_jumps_as_a_walk_gives_way_to_a_blow() {
    let models = crate::models::load().expect("the model pack");
    let clips = Clips::new(&models);
    let katana = models.by_name("Katana Samurai").expect("the model");
    // The most a joint turns in one frame, in radians, walking into a swing
    // at its wildest point of the stride, with and without the fade.
    let worst = |fade: bool| {
        let mut worst = 0.0f32;
        for start in 0..16 {
            let mut m = Motion::new(0.0);
            let mut before: Option<Vec<Quat>> = None;
            for frame in 0..40 {
                let t = frame as f32 * FRAME;
                let now = if frame < 20 {
                    let at = start as f32 / 12.0 + t;
                    let p = clips.pose(katana, Action::Walk, at).unwrap();
                    Show {
                        pose: p,
                        ..show(key::GAIT, 0)
                    }
                } else {
                    let at = (frame - 20) as f32 * FRAME / 0.7;
                    let p = clips.at(katana, Action::Attack, at).unwrap();
                    Show {
                        pose: p,
                        ..show(key::SWING, 0)
                    }
                };
                let layers = m.show(t, &now, true, fade);
                let joints = joints_of(&models, katana, now.pose, &layers);
                if let Some(before) = &before
                    && (20..30).contains(&frame)
                {
                    for (a, b) in before.iter().zip(&joints) {
                        worst = worst.max(a.angle_between(*b));
                    }
                }
                before = Some(joints);
            }
        }
        worst
    };
    let (faded, snapped) = (worst(true), worst(false));
    println!("faded {faded} snapped {snapped}");
    assert!(faded < 0.5, "{faded}");
    assert!(faded < snapped * 0.5, "{faded} against {snapped}");
}
