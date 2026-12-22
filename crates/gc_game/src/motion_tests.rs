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
        key,
        pose: pose(row),
        run: None,
        upper: None,
        fade: FADE,
    }
}

const FRAME: f32 = 1.0 / 60.0;

#[test]
fn a_change_of_move_fades_the_old_pose_out() {
    let mut m = Motion::new(0.0);
    assert_eq!(m.show(0.0, show(1, 10), true, true)[0].weight, 0);
    let mut last = 256;
    let mut t = 0.0;
    loop {
        t += FRAME;
        let l = m.show(t, show(2, 20), true, true)[0];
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
    m.show(0.0, show(1, 10), true, true);
    assert_eq!(m.show(1.0, show(2, 20), true, true)[0].weight, 0);
}

#[test]
fn the_coarsest_level_gets_no_layers() {
    let mut m = Motion::new(0.0);
    m.show(0.0, show(1, 10), true, false);
    let layers = m.show(FRAME, show(2, 20), true, false);
    assert!(layers.iter().all(|l| l.weight == 0));
}

#[test]
fn a_blow_on_the_move_leaves_the_legs_walking() {
    let mut m = Motion::new(0.0);
    m.show(0.0, show(2, 10), true, true);
    let swinging = Show {
        upper: Some((64, pose(30), 1.0)),
        ..show(2, 11)
    };
    let layers = m.show(FRAME, swinging, true, true);
    assert_eq!(layers[0].mask, Mask::Upper as u8);
    assert_eq!(layers[0].frames, [30, 30]);
    // Only the upper body fades from what it was.
    assert_eq!(layers[1].mask, Mask::Upper as u8);
    assert_eq!(layers[1].frames, [10, 10]);
    assert_eq!(layers[2].weight, 0);

    let mut rows = Motion::new(0.0);
    rows.show(0.0, show(2, 10), false, true);
    let layers = rows.show(FRAME, swinging, false, true);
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
        stance: (Stance::None, 0.0),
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
    let does = |s: &Soldier, shot| doing(s, &b, false, shot);
    let idle = Doing {
        moving: false,
        action: None,
    };
    assert_eq!(does(&man(0.0), false), idle);
    // Barely stirring, he doesn't tread; already walking, he walks on.
    assert_eq!(does(&man(0.2), false), idle);
    assert!(doing(&man(0.2), &b, true, false).moving);
    assert_eq!(does(&man(0.0), true).action, Some(Action::Shoot));
    let walking = does(&man(1.0), true);
    assert!(walking.moving && walking.action == Some(Action::Shoot));
    let striker = Soldier {
        striking: true,
        ..man(1.0)
    };
    assert_eq!(does(&striker, false).action, Some(Action::Attack));
    let shouter = Soldier {
        shouting: Some(0.1),
        ..man(0.0)
    };
    assert_eq!(does(&shouter, false).action, Some(Action::Cheer));
    let routing = Block { routing: true, ..b };
    assert_eq!(doing(&striker, &routing, false, false).action, None);
}

#[test]
fn a_march_is_a_quick_step_and_a_run_a_run() {
    let models = crate::models::load().expect("the model pack");
    let clips = Clips::new(&models);
    let yari = models.by_name("Yari Ashigaru").expect("the model");
    let told = Told {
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
                let layers = m.show(t, now, true, fade);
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
