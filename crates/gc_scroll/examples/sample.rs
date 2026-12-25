use gc_scroll::*;
use glam::Vec2;
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let photo = |k: usize| {
        let b = std::fs::read(format!("{dir}/ph/{k}.rgba")).unwrap();
        let n = |k: usize| u32::from_le_bytes(b[k..k + 4].try_into().unwrap()) as usize;
        let (w, h) = (n(0), n(4));
        let mist: Vec<f32> = (0..16 * 9)
            .map(|k| (0.75 - (k / 16) as f32 / 8.0 * 1.4).max(0.0))
            .collect();
        Photo {
            width: w,
            height: h,
            rgba: b[8..].to_vec(),
            mist,
            mist_across: 16,
        }
    };
    let side = 512;
    let mut land = Land {
        side,
        tiles: 256.0,
        ..Default::default()
    };
    for y in 0..side {
        for x in 0..side {
            let (u, v) = (x as f32 / side as f32, y as f32 / side as f32);
            let h = (u * 9.0).sin() * (v * 7.0 + u * 3.0).cos() * 4.0
                + 5.0
                + (u * 31.0).sin() * (v * 27.0).cos();
            land.height.push(h);
            let river = (v - 0.5 - 0.15 * (u * 8.0).sin()).abs();
            land.water.push(if river < 0.018 { 1.0 } else { 0.0 });
            land.wood
                .push(u8::from((u * 13.0).cos() * (v * 11.0).sin() > 0.45));
        }
    }
    let red = [190, 40, 34];
    let blue = [40, 80, 190];
    let words = "The armies of Mario and the Brood met below the ford as the mist lifted. For two minutes neither gave ground; then the left broke, and the slaughter followed it down to the water. One hundred and eighty-four soldiers never left that field, and most of them were the Brood's.";
    let leaf = |n: &str, x, y| Leaf {
        heading: n.into(),
        when: "Seven minutes in, by the banks of the Brackwater".into(),
        words: words.into(),
        at: Vec2::new(x, y),
    };
    let tale = Tale { seed: 7, title: "The War of the Brackwater".into(), subtitle: "Mario of the Ember Clans against the Brood".into(), seal: "Victory".into(), silk: red, weave: match std::env::args().nth(2).as_deref() { Some("1") => Weave::Scales, Some("2") => Weave::Crystals, Some("3") => Weave::Coins, _ => Weave::Waves },
        opening: format!("On an autumn evening, {words}"), land: Some(land),
        towns: vec![Mark { at: Vec2::new(0.15, 0.2), dye: red, name: "Mario".into() }, Mark { at: Vec2::new(0.85, 0.82), dye: blue, name: "The Brood".into() }],
        marches: vec![March { dye: red, way: vec![Vec2::new(0.15, 0.2), Vec2::new(0.3, 0.25), Vec2::new(0.45, 0.5), Vec2::new(0.7, 0.6), Vec2::new(0.8, 0.78)] }, March { dye: blue, way: vec![Vec2::new(0.85, 0.82), Vec2::new(0.6, 0.75), Vec2::new(0.42, 0.55), Vec2::new(0.6, 0.62)] }],
        battles: vec![leaf("The Slaughter at the Ford", 0.44, 0.52), leaf("The Last Stand of the Brood", 0.75, 0.7)],
        chances: vec!["At nine minutes a dam gave way, and the water took the low ground.".into(), "The Brood's hive fell in the eleventh minute.".into()],
        heroes: vec![Hero { name: "The Daimyo".into(), words: "Of Mario. Rose to the fifth level and fell twice, and was standing at the end.".into(), dye: red, portrait: Some(photo(2)), dead: false }, Hero { name: "The Devourer".into(), words: "Of the Brood. Fell once, and did not rise.".into(), dye: blue, portrait: Some(photo(1)), dead: true }],
        honours: vec![("The Deadliest".into(), "Samurai of Mario, who killed ninety-one.".into()), ("The Swiftest of Foot".into(), "Grublings of the Brood, who ran five times and lived.".into())],
        lost: vec![Lost { name: "Mario".into(), dye: red, regiments: 9, words: "Nine regiments: four of Yari Ashigaru, three of Ashigaru Archers, two of Samurai.".into() }, Lost { name: "The Brood".into(), dye: blue, regiments: 31, words: "Thirty-one regiments, and twenty of them Grublings.".into() }],
        ending: words.into(), colophon: "Painted from the field itself · Grubcraft".into(), pictured: true, ..Default::default() };
    let t = std::time::Instant::now();
    let mut s = Scroll::new(&tale);
    eprintln!(
        "sheet {:?} {}x{}",
        t.elapsed(),
        s.canvas.width,
        s.canvas.height
    );
    for k in 0..s.scenes.len() {
        let p = photo(k % 3);
        let t = std::time::Instant::now();
        s.scene(k, &p);
        eprintln!("scene {:?}", t.elapsed());
    }
    let t = std::time::Instant::now();
    let f = s.file().unwrap();
    eprintln!("jpeg {:?} {} KB", t.elapsed(), f.len() / 1024);
    std::fs::write(format!("{dir}/scroll.jpg"), f).unwrap();
}
