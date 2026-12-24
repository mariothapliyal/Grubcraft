//! Buildings with no model of their own: walls, bridges, ramps, stakes,
//! barricades and traps, put together from the kits or from the boxes the
//! game draws them as.

use glam::Vec3;

use super::{Part, model};

fn block(middle: [f32; 3], size: [f32; 3], color: [u8; 3]) -> Part {
    turned(middle, size, color, 0.0, 0.0)
}

fn turned(middle: [f32; 3], size: [f32; 3], color: [u8; 3], turn: f32, glow: f32) -> Part {
    Part::Block {
        middle: Vec3::from(middle),
        size: Vec3::from(size),
        turn,
        color,
        glow,
    }
}

const WHITE: [f32; 3] = [1.0; 3];

/// A wall of boxes running along x: a body, its coping and `merlons` of
/// them on top.
fn wall(body: [u8; 3], cap: [u8; 3], height: f32, merlons: usize, glow: f32) -> Vec<Part> {
    let mut out = vec![
        turned(
            [0.0, height / 2.0, 0.0],
            [2.2, height, 0.55],
            body,
            0.0,
            glow,
        ),
        turned([0.0, height + 0.07, 0.0], [2.3, 0.14, 0.7], cap, 0.0, glow),
    ];
    for k in 0..merlons {
        let x = -0.9 + 1.8 * k as f32 / (merlons.max(2) - 1) as f32;
        out.push(turned(
            [x, height + 0.3, 0.0],
            [0.3, 0.34, 0.7],
            cap,
            0.0,
            glow,
        ));
    }
    out
}

/// Stakes in a row, leaning out to each side in turn.
fn stakes(color: [u8; 3], tip: [u8; 3], glow: f32) -> Vec<Part> {
    let mut out = vec![block([0.0, 0.16, -0.05], [2.0, 0.08, 0.12], [70, 52, 38])];
    for k in 0..6 {
        let x = -0.85 + 0.34 * k as f32;
        let z = if k % 2 == 0 { 0.16 } else { -0.16 };
        out.push(turned([x, 0.22, z], [0.15, 0.44, 0.15], color, 20.0, glow));
        out.push(turned(
            [x, 0.55, z * 1.5],
            [0.11, 0.28, 0.11],
            color,
            45.0,
            glow,
        ));
        out.push(turned(
            [x, 0.76, z * 1.9],
            [0.06, 0.18, 0.06],
            tip,
            45.0,
            glow,
        ));
    }
    out
}

/// A bank of `earth` with `top` along its crest, held by `pegs`.
fn bank(earth: [u8; 3], top: [u8; 3], pegs: [u8; 3]) -> Vec<Part> {
    let mut out = vec![
        block([0.0, 0.12, 0.0], [2.2, 0.24, 1.5], earth),
        block([0.0, 0.34, 0.0], [2.1, 0.22, 1.0], earth),
        block([0.0, 0.52, 0.0], [2.0, 0.14, 0.55], top),
    ];
    for k in 0..5 {
        let x = -0.88 + 0.44 * k as f32;
        out.push(block([x, 0.32, 0.6], [0.09, 0.64, 0.09], pegs));
    }
    out
}

/// A ditch of water between two banks of `earth`.
fn channel(earth: [u8; 3], lip: [u8; 3], water: [u8; 3], glow: f32) -> Vec<Part> {
    let mut out = vec![turned([0.0, 0.05, 0.0], [2.2, 0.1, 1.0], water, 0.0, glow)];
    for z in [-0.7, 0.7] {
        out.push(block([0.0, 0.14, z], [2.2, 0.28, 0.45], earth));
        out.push(block([0.0, 0.31, z], [2.2, 0.08, 0.3], lip));
    }
    for (x, z) in [(-0.6, -0.15), (0.1, 0.2), (0.65, -0.2)] {
        out.push(turned(
            [x, 0.11, z],
            [0.5, 0.03, 0.05],
            [214, 236, 244],
            0.0,
            0.1,
        ));
    }
    out
}

/// Spikes, or shards, standing out of a dark plate.
fn pit(plate: [u8; 3], spike: [u8; 3], tall: f32, glow: f32) -> Vec<Part> {
    let mut out = vec![block([0.0, 0.05, 0.0], [1.8, 0.1, 1.8], plate)];
    for (k, (x, z)) in [
        (-0.55, -0.5),
        (0.05, -0.55),
        (0.6, -0.4),
        (-0.3, -0.05),
        (0.35, 0.05),
        (-0.6, 0.45),
        (0.0, 0.55),
        (0.55, 0.5),
    ]
    .into_iter()
    .enumerate()
    {
        let h = tall * (0.75 + 0.25 * (k % 3) as f32 / 2.0);
        let turn = 17.0 * k as f32;
        out.push(turned(
            [x, h * 0.3, z],
            [0.18, h * 0.6, 0.18],
            spike,
            turn,
            glow,
        ));
        out.push(turned(
            [x, h * 0.75, z],
            [0.09, h * 0.4, 0.09],
            spike,
            turn,
            glow,
        ));
    }
    out
}

/// A bridge three tiles long of the timber kit, at `level`, washed.
fn bridge(level: u8) -> Vec<Part> {
    let mut out = Vec::new();
    for (k, z) in [-1.0f32, 0.0, 1.0].into_iter().enumerate() {
        let deck = ["Bridge Deck A", "Bridge Deck B", "Bridge Deck C"][k];
        out.push(model(deck, [0.0, 0.0, z], 0.0));
        out.push(model("Bridge Stringer", [0.0, 0.0, z], 0.0));
        for side in [0.0, 180.0] {
            let rail = if level == 1 {
                "Bridge Rail Rope"
            } else {
                "Bridge Rail"
            };
            out.push(model(rail, [0.0, 0.0, z], side));
        }
    }
    for x in [0.0, 180.0] {
        for z in [-1.5f32, -0.5, 0.5, 1.5] {
            out.push(model("Bridge Rail Post", [0.0, 0.0, z], x));
        }
    }
    let pier = format!("Bridge Pier L{level} Mid");
    for z in [-1.0f32, 1.0] {
        out.push(model(&pier, [0.0, 0.0, z], 0.0));
        if level == 3 {
            out.push(model("Bridge Cutwater Mid", [0.0, 0.0, z], 0.0));
        }
    }
    out
}

/// A ramp of `kit`, climbing away from the viewer's right.
fn ramp(kit: &str) -> Vec<Part> {
    let piece = |name: &str, y: f32, z: f32| model(&format!("{kit} {name}"), [0.0, y, z], 0.0);
    let mut out = vec![piece("Foot", -0.2, -1.9)];
    for (k, z) in [-0.5f32, 0.5, 1.5].into_iter().enumerate() {
        let y = 0.95 * k as f32;
        out.push(piece(if k % 2 == 0 { "Deck A" } else { "Deck B" }, y, z));
        out.push(piece("Footing", y, z));
        out.push(piece("Kerb", y, z));
        out.push(model(&format!("{kit} Kerb"), [0.0, y, z], 180.0));
        out.push(piece("Kerb Post", y, z));
    }
    out.push(piece("Head", 2.5, 2.6));
    out
}

/// A length of a kit's wall: posts, two runs and end posts, its front to
/// the viewer.
fn kit_wall(run: [&str; 2], post: &str, end: &str, more: &[&str]) -> Vec<Part> {
    let mut out = vec![
        model(end, [-1.0, 0.0, 0.0], -90.0),
        model(run[0], [-0.5, 0.0, 0.0], -90.0),
        model(post, [0.0, 0.0, 0.0], -90.0),
        model(run[1], [0.5, 0.0, 0.0], -90.0),
        model(end, [1.0, 0.0, 0.0], -90.0),
    ];
    for piece in more {
        for x in [-0.5, 0.5] {
            out.push(model(piece, [x, 0.0, 0.0], -90.0));
        }
    }
    out
}

fn bone_wall(level: &str) -> Vec<Part> {
    let name = |p: &str| format!("Bone Fence Kit {level}{p}");
    kit_wall(
        [&name("Run A"), &name("Run B")],
        &name("Post"),
        &name("End"),
        &[],
    )
}

/// The parts of building `name`, and the wash on them, if it has no model
/// of its own.
pub fn parts(name: &str) -> Option<(Vec<Part>, [f32; 3])> {
    let parts = match name {
        "Stone Wall" => kit_wall(
            ["Palisade Kit Run A", "Palisade Kit Run B"],
            "Palisade Kit Post",
            "Palisade Kit End Post",
            &["Palisade Kit Footing", "Palisade Kit Bands"],
        ),
        "Castle Wall" => wall([168, 164, 156], [78, 68, 76], 1.15, 3, 0.0),
        "Bone Fence" => bone_wall(""),
        "Ossuary Wall" => bone_wall("L2 "),
        "Mausoleum Wall" => bone_wall("L3 "),
        "Light Curtain" => {
            let mut out = vec![turned(
                [0.0, 0.75, 0.0],
                [1.9, 1.3, 0.1],
                [90, 170, 235],
                0.0,
                0.35,
            )];
            for x in [-1.05, 1.05] {
                out.push(block([x, 0.8, 0.0], [0.22, 1.6, 0.3], [214, 224, 236]));
            }
            out
        }
        "Glass Wall" => wall([78, 184, 208], [170, 245, 255], 1.0, 0, 0.05),
        "Singing Wall" => wall([140, 200, 230], [236, 250, 255], 1.15, 4, 0.05),
        "Resin Ridge" => vec![
            turned([0.0, 0.25, 0.0], [2.2, 0.5, 0.9], [196, 126, 40], 0.0, 0.15),
            turned(
                [-0.5, 0.62, 0.05],
                [0.8, 0.34, 0.6],
                [220, 150, 52],
                20.0,
                0.2,
            ),
            turned(
                [0.45, 0.66, -0.05],
                [0.7, 0.42, 0.55],
                [232, 166, 60],
                -25.0,
                0.2,
            ),
        ],
        "Chitin Wall" => wall([104, 72, 90], [150, 112, 120], 0.95, 4, 0.0),
        "Thorn Bulwark" => {
            let mut out = wall([82, 52, 66], [112, 74, 84], 1.0, 0, 0.0);
            for k in 0..6 {
                let x = -0.9 + 0.36 * k as f32;
                out.push(turned(
                    [x, 1.3, 0.1],
                    [0.14, 0.4, 0.14],
                    [198, 168, 130],
                    45.0,
                    0.0,
                ));
                out.push(turned(
                    [x, 1.6, 0.14],
                    [0.07, 0.26, 0.07],
                    [222, 198, 160],
                    45.0,
                    0.0,
                ));
            }
            out
        }
        "Earth Bank" => bank([122, 88, 56], [104, 132, 62], [150, 112, 70]),
        "Grave Bank" => bank([92, 82, 78], [120, 112, 96], [224, 214, 184]),
        "Crystal Levee" => bank([110, 126, 148], [150, 214, 236], [186, 244, 255]),
        "Spoil Bank" => bank([112, 74, 62], [140, 96, 74], [198, 168, 130]),
        "Moat" => channel([122, 88, 56], [104, 132, 62], [64, 128, 168], 0.05),
        "Burial Ditch" => channel([92, 82, 78], [224, 214, 184], [62, 104, 110], 0.05),
        "Mirror Channel" => channel([110, 126, 148], [186, 244, 255], [110, 200, 236], 0.15),
        "Gnawed Ditch" => channel([112, 74, 62], [150, 112, 120], [84, 116, 92], 0.05),
        "Stake Line" => stakes([146, 102, 62], [206, 170, 120], 0.0),
        "Bone Stakes" => stakes([216, 208, 180], [245, 240, 222], 0.0),
        "Shard Stakes" => stakes([96, 206, 232], [220, 250, 255], 0.3),
        "Spine Stakes" => stakes([106, 58, 74], [214, 120, 120], 0.0),
        "Cart Barricade" => {
            let mut out = vec![
                block([0.0, 0.46, 0.0], [1.7, 0.36, 0.55], [138, 96, 56]),
                block([0.0, 0.76, 0.0], [1.9, 0.14, 0.2], [96, 66, 42]),
                block([-0.88, 0.5, 0.05], [0.14, 1.0, 0.14], [96, 66, 42]),
                block([0.88, 0.5, 0.05], [0.14, 1.0, 0.14], [96, 66, 42]),
            ];
            for x in [-0.55, 0.55] {
                for turn in [0.0, 45.0] {
                    let size = if turn == 0.0 { 0.56 } else { 0.5 };
                    out.push(block([x, 0.3, 0.36], [size, 0.1, 0.08], [64, 46, 34]));
                    out.push(block([x, 0.3, 0.36], [0.1, size, 0.08], [64, 46, 34]));
                }
            }
            out
        }
        "Coffin Barricade" => {
            let mut out = Vec::new();
            for (k, x) in [-0.66f32, 0.0, 0.66].into_iter().enumerate() {
                let h = if k == 1 { 1.2 } else { 1.0 };
                out.push(block([x, h / 2.0, 0.0], [0.46, h, 0.3], [112, 76, 52]));
                out.push(block([x, h - 0.18, 0.0], [0.6, 0.26, 0.32], [112, 76, 52]));
                out.push(block(
                    [x, h * 0.6, 0.17],
                    [0.08, 0.5, 0.04],
                    [224, 214, 184],
                ));
                out.push(block(
                    [x, h * 0.72, 0.17],
                    [0.28, 0.08, 0.04],
                    [224, 214, 184],
                ));
            }
            out
        }
        "Glass Barricade" => vec![
            turned([0.0, 0.2, 0.0], [1.9, 0.4, 0.55], [96, 180, 204], 0.0, 0.15),
            turned(
                [-0.6, 0.6, 0.0],
                [0.34, 0.8, 0.3],
                [150, 232, 250],
                30.0,
                0.3,
            ),
            turned(
                [0.05, 0.72, 0.0],
                [0.4, 1.05, 0.32],
                [186, 244, 255],
                55.0,
                0.3,
            ),
            turned(
                [0.66, 0.54, 0.0],
                [0.3, 0.68, 0.3],
                [150, 232, 250],
                20.0,
                0.3,
            ),
        ],
        "Husk Barricade" => vec![
            turned(
                [-0.55, 0.34, 0.0],
                [0.8, 0.68, 0.6],
                [150, 122, 84],
                25.0,
                0.0,
            ),
            turned(
                [0.15, 0.46, -0.05],
                [0.75, 0.92, 0.55],
                [128, 98, 70],
                -15.0,
                0.0,
            ),
            turned(
                [0.7, 0.28, 0.1],
                [0.6, 0.56, 0.55],
                [170, 142, 100],
                40.0,
                0.0,
            ),
            turned(
                [-0.25, 0.3, 0.3],
                [0.5, 0.6, 0.35],
                [104, 74, 60],
                55.0,
                0.0,
            ),
        ],
        "Spike Pit" => pit([54, 42, 32], [188, 150, 100], 0.6, 0.0),
        "Shard Mine" => {
            let mut out = pit([52, 62, 80], [130, 224, 250], 0.35, 0.4);
            out.push(turned(
                [0.0, 0.55, 0.0],
                [0.5, 0.8, 0.5],
                [190, 246, 255],
                45.0,
                0.7,
            ));
            out
        }
        "Burrow Nest" => vec![
            block([0.0, 0.14, 0.0], [1.9, 0.28, 1.6], [112, 78, 62]),
            turned(
                [0.0, 0.42, -0.1],
                [1.35, 0.3, 1.1],
                [132, 92, 70],
                20.0,
                0.0,
            ),
            turned(
                [0.0, 0.66, -0.15],
                [0.8, 0.24, 0.7],
                [150, 108, 80],
                -15.0,
                0.0,
            ),
            block([0.05, 0.4, 0.62], [0.55, 0.45, 0.3], [34, 18, 20]),
            turned(
                [-0.6, 0.55, 0.45],
                [0.2, 0.34, 0.2],
                [214, 196, 160],
                30.0,
                0.0,
            ),
            turned(
                [0.65, 0.5, 0.4],
                [0.2, 0.3, 0.2],
                [214, 196, 160],
                -20.0,
                0.0,
            ),
        ],
        "Grave Hands" => {
            let mut out = vec![block([0.0, 0.08, 0.0], [1.8, 0.16, 1.4], [74, 56, 44])];
            let bone = [220, 212, 184];
            for (x, z, h) in [
                (-0.5f32, 0.1f32, 0.7f32),
                (0.15, -0.3, 0.95),
                (0.55, 0.35, 0.6),
            ] {
                out.push(block([x, h * 0.4, z], [0.14, h * 0.8, 0.12], bone));
                out.push(block([x, h * 0.82, z], [0.3, 0.16, 0.12], bone));
                for f in [-0.11f32, 0.0, 0.11] {
                    out.push(block([x + f, h + 0.02, z], [0.06, 0.26, 0.08], bone));
                }
            }
            out
        }
        "Braced Timber Bridge" => bridge(2),
        "Stone-Footed Bridge" => bridge(3),
        "Bone Causeway" => return Some((bridge(1), [1.6, 1.55, 1.3])),
        "Braced Bone Causeway" => return Some((bridge(2), [1.6, 1.55, 1.3])),
        "Iron-Shod Causeway" => return Some((bridge(3), [1.2, 1.15, 1.2])),
        "Glass Span" => return Some((bridge(1), [0.65, 1.7, 2.4])),
        "Braced Glass Span" => return Some((bridge(2), [0.65, 1.7, 2.4])),
        "Anchored Glass Span" => return Some((bridge(3), [0.65, 1.7, 2.4])),
        "Chitin Span" => return Some((bridge(1), [1.1, 0.6, 0.8])),
        "Ribbed Chitin Span" => return Some((bridge(2), [1.1, 0.6, 0.8])),
        "Rooted Chitin Span" => return Some((bridge(3), [1.1, 0.6, 0.8])),
        "Earth Ramp" => ramp("Earth Ramp"),
        "Bone Ramp" => ramp("Bone Ramp"),
        "Glass Stair" => ramp("Glass Stair"),
        "Resin Ramp" => ramp("Resin Ramp"),
        _ => return None,
    };
    Some((parts, WHITE))
}
