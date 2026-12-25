//! What the Grubfolk say: the greeting of someone you stop to talk to,
//! their answers to what you ask, and the words over their heads as they go
//! about the day. Everything they claim is true: it is read from the match
//! (how the hamlet counts you and why, its price, its hires, the creeps on
//! its doorstep), so listening is worth a player's while.

use gc_sim::relations::{Deed, Stance};
use gc_sim::sky::WeatherKind;

use super::people::{Job, Person, Temper};

/// The time of day, as people live it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hour {
    Night,
    Dawn,
    #[default]
    Day,
    Dusk,
}

impl Hour {
    /// From how light it is (0 to 1000) and whether it is the morning half.
    pub fn of(light: u16, rising: bool) -> Hour {
        match light {
            0..200 => Hour::Night,
            200..950 if rising => Hour::Dawn,
            200..950 => Hour::Dusk,
            _ => Hour::Day,
        }
    }
}

/// What Marrow costs here against what it usually does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Price {
    Cheap,
    #[default]
    Usual,
    Dear,
}

/// Something a hamlet would thank you for seeing to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Creep camp number `camp` stands within a kindness of the hamlet.
    Creeps {
        camp: usize,
        what: String,
        way: &'static str,
        tiles: u32,
    },
    /// A Grubfolk caravan is beset, at frontier site `site`.
    Caravan {
        site: usize,
        way: &'static str,
        tiles: u32,
    },
}

/// What someone knows when you talk to them.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    /// The hamlet's name.
    pub place: String,
    pub stance: Stance,
    /// The deeds of yours that weigh most, heaviest first.
    pub reasons: [Option<Deed>; 2],
    pub hour: Hour,
    pub weather: WeatherKind,
    pub price: Price,
    /// Regiments left to hire.
    pub pool: u8,
    /// Something in the shop, by name.
    pub ware: Option<String>,
    pub trouble: Option<Trouble>,
    /// The hamlet lies burnt.
    pub ruined: bool,
    /// The last hamlet you know was sacked, and who did it ("you" for you).
    pub sacked: Option<(String, Option<String>)>,
    /// The name of the kin of the one speaking.
    pub kin: Option<(String, Job)>,
}

/// What you can ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    News,
    Trouble,
    Themselves,
    You,
    Advice,
}

impl Topic {
    pub const ALL: [Topic; 5] = [
        Topic::News,
        Topic::Trouble,
        Topic::Themselves,
        Topic::You,
        Topic::Advice,
    ];

    /// The button's label.
    pub fn label(self) -> &'static str {
        match self {
            Topic::News => "News",
            Topic::Trouble => "Trouble?",
            Topic::Themselves => "Yourself",
            Topic::You => "And us?",
            Topic::Advice => "Advice",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Topic::News => "Ask what is new here: prices, wares, hands for hire, word of raids.",
            Topic::Trouble => {
                "Ask whether they need help. What they ask for is marked on your map, \
                 and the hamlet likes you better for doing it."
            }
            Topic::Themselves => "Ask who they are.",
            Topic::You => "Ask what the hamlet makes of you, and why.",
            Topic::Advice => "Ask for a word of advice.",
        }
    }
}

fn one<'a>(lines: &[&'a str], pick: u32) -> &'a str {
    lines[pick as usize % lines.len()]
}

/// The first thing they say to you. `pick` chooses among a few.
pub fn greeting(p: &Person, f: &Facts, pick: u32) -> String {
    if f.ruined {
        return ruin_line(p, pick).into();
    }
    if p.job == Job::Child {
        return one(child_greeting(f.stance), pick).into();
    }
    let open = match (f.stance, p.temper) {
        (Stance::Friendly, Temper::Warm) => one(
            &[
                "There you are! Come in out of the road.",
                "A friend's face. That does me good.",
            ],
            pick,
        ),
        (Stance::Friendly, Temper::Gruff) => one(
            &[
                "You again. Good.",
                "Hm. You may stand there as long as you like.",
            ],
            pick,
        ),
        (Stance::Friendly, Temper::Anxious) => one(
            &[
                "Oh, it's only you! Thank the bones.",
                "I sleep better when your banners are near.",
            ],
            pick,
        ),
        (Stance::Friendly, Temper::Wry) => one(
            &[
                "My favourite army. Don't tell the others.",
                "Mind the turnips and we'll stay friends.",
            ],
            pick,
        ),
        (Stance::Neutral, Temper::Warm) => one(
            &[
                "Well met, traveller. What can I do for you?",
                "Good to see a banner that isn't on fire.",
            ],
            pick,
        ),
        (Stance::Neutral, Temper::Gruff) => {
            one(&["Say what you want.", "If you're buying, buy."], pick)
        }
        (Stance::Neutral, Temper::Anxious) => one(
            &[
                "You're not staying long, are you?",
                "Is it war? It's always war.",
            ],
            pick,
        ),
        (Stance::Neutral, Temper::Wry) => one(
            &[
                "Another army. And here I'd just swept.",
                "Let me guess. You need Marrow.",
            ],
            pick,
        ),
        (Stance::Wary, Temper::Warm) => "I'd like to think well of you. You don't make it easy.",
        (Stance::Wary, Temper::Gruff) => "That's near enough.",
        (Stance::Wary, Temper::Anxious) => "Please don't come any closer.",
        (Stance::Wary, Temper::Wry) => "I'd offer you a seat, but I'd want it back.",
        (Stance::Hostile, Temper::Gruff) => "Get off our green.",
        (Stance::Hostile, _) => "We have nothing to say to you.",
    };
    // Then the deed that weighs most, or the hour.
    let more = match (f.reasons[0], f.stance) {
        (Some(deed), _) => deed_said(deed, pick),
        (None, Stance::Neutral | Stance::Friendly) => hour_said(f.hour, f.weather),
        _ => "",
    };
    if more.is_empty() {
        open.into()
    } else {
        format!("{open} {more}")
    }
}

fn ruin_line(p: &Person, pick: u32) -> &'static str {
    match p.job {
        Job::Child => "Our house was there.",
        Job::Granny => one(
            &[
                "I was born in that house. Now look at it.",
                "This is the third time they've burned it. We built it back twice.",
            ],
            pick,
        ),
        _ => one(
            &[
                "Look around you. What is there left to say?",
                "We're picking out the nails. Nails are worth keeping.",
            ],
            pick,
        ),
    }
}

fn child_greeting(stance: Stance) -> &'static [&'static str] {
    match stance {
        Stance::Friendly => &[
            "It's you! Can I hold the banner?",
            "Do the marching again! Do the marching!",
        ],
        Stance::Neutral => &["Are those real swords?", "How many of you are there?"],
        Stance::Wary => &["I'm not allowed to talk to you."],
        Stance::Hostile => &["Go away!"],
    }
}

/// A deed of yours as they would bring it up.
fn deed_said(deed: Deed, pick: u32) -> &'static str {
    match deed {
        Deed::Traded => one(
            &[
                "Your coin has been good here.",
                "Your traders deal fairly. We notice.",
            ],
            pick,
        ),
        Deed::Gift => "We haven't forgotten your gift.",
        Deed::Creeps => "It's quiet at night now you've dealt with those creeps.",
        Deed::KinCreeps => "We heard you cleared the creeps off our kin's fields.",
        Deed::Attacked => "Your people drew blades on our guard. We remember who.",
        Deed::KinAttacked => "We heard what you did to our kin.",
        Deed::Raided => "You burned us. You took everything and you burned us.",
        Deed::Rescued => "You brought our caravan home. Some of them were family.",
        Deed::Robbed => "That caravan you robbed was carrying our winter.",
        Deed::PaidUpkeep | Deed::PaidLate | Deed::BrokeContract | Deed::KinBroke => "",
    }
}

fn hour_said(hour: Hour, weather: WeatherKind) -> &'static str {
    match (weather, hour) {
        (WeatherKind::Rain, _) => "Come under the eaves, you're soaked.",
        (WeatherKind::Snow, _) => "Cold enough to crack a yoke today.",
        (WeatherKind::Fog, _) => "I heard you before I saw you in this fog.",
        (_, Hour::Night) => "It's late to be out.",
        (_, Hour::Dawn) => "You're up early.",
        (_, Hour::Dusk) => "The day's nearly done.",
        (_, Hour::Day) => "",
    }
}

/// How far off `tiles` tiles are, as people say it.
fn far(tiles: u32) -> &'static str {
    match tiles {
        0..16 => "just",
        16..40 => "a short walk",
        40..90 => "a good way",
        _ => "a long way",
    }
}

/// Their answer when you ask about `topic`.
pub fn answer(p: &Person, f: &Facts, topic: Topic, pick: u32) -> String {
    if f.stance == Stance::Hostile && topic != Topic::You {
        return "Not a word. Go.".into();
    }
    match topic {
        Topic::News => news(p, f, pick),
        Topic::Trouble => trouble(p, f),
        Topic::Themselves => themselves(p, f),
        Topic::You => of_you(f),
        Topic::Advice => advice(p.job, pick).into(),
    }
}

fn news(p: &Person, f: &Facts, pick: u32) -> String {
    if p.job == Job::Child {
        return "The dog ate a whole cheese. That's the news.".into();
    }
    let mut all: Vec<String> = Vec::new();
    if f.ruined {
        return "We burned. That's the news. We'll build again if we're let alone.".into();
    }
    match f.price {
        Price::Dear => all.push(
            "Marrow is dear just now. Somebody has been buying. Wait a while and it comes down."
                .into(),
        ),
        Price::Cheap => {
            all.push("Marrow is cheap just now. Somebody sold us a cartload.".into());
        }
        Price::Usual => {}
    }
    if let Some((place, by)) = &f.sacked {
        all.push(match by {
            Some(who) => format!("{who} put {place} to the torch. We have kin there."),
            None => format!("You put {place} to the torch. Everyone knows it."),
        });
    }
    if let Some(ware) = &f.ware {
        all.push(format!(
            "There's a {ware} for sale, if you have a hero to carry it."
        ));
    }
    if f.stance != Stance::Wary {
        all.push(match f.pool {
            0 => "No hands left to hire. They're all out fighting somebody's war.".into(),
            1 => "There's one company left here that would fight for pay.".into(),
            n => format!("{n} companies here would fight for pay, if you're hiring."),
        });
    }
    if all.is_empty() {
        return "Nothing I'd tell you.".into();
    }
    all.swap_remove(pick as usize % all.len())
}

fn trouble(p: &Person, f: &Facts) -> String {
    match &f.trouble {
        Some(Trouble::Creeps {
            what, way, tiles, ..
        }) => {
            let what = what.trim_start_matches("The ").to_lowercase();
            if p.job == Job::Child {
                format!("It's the {what}! Off {way}! I saw them! Nobody believes me.")
            } else {
                format!(
                    "It's the {what}, {} {way} of us. Clear them out and all of {} will \
                     think better of you.",
                    far(*tiles),
                    f.place
                )
            }
        }
        Some(Trouble::Caravan { way, tiles, .. }) => format!(
            "A caravan of ours is beset, {} {way}. Kill what's round it and every hamlet will \
             hear who saved it. Hurry, they won't wait long.",
            far(*tiles)
        ),
        None if f.ruined => "You could keep the next army off us while we build.".into(),
        None if f.stance == Stance::Wary => "Only you, so far. A gift would be a start.".into(),
        None => match p.temper {
            Temper::Warm => "Nothing today, bless you. Trade with us, that's help enough.",
            Temper::Gruff => "No.",
            Temper::Anxious => "Not yet. Ask me again tomorrow.",
            Temper::Wry => "Only my back. Can your army do backs?",
        }
        .into(),
    }
}

fn themselves(p: &Person, f: &Facts) -> String {
    let name = p.name();
    let place = &f.place;
    let work = match p.job {
        Job::Reeve => format!(
            "{name}, reeve of {place}. I keep the ledger, and everyone in it. You're in it too."
        ),
        Job::Trader => format!("{name}. I keep a stall. If it's worth having, I've sold it twice."),
        Job::Smith => format!("{name}, smith. Hinges, hoes and spearheads. Mostly spearheads now."),
        Job::Farmer => {
            format!("{name}. I farm by the seep. The Titan's dead, but the turnips don't mind.")
        }
        Job::Porter => format!("{name}. If it's heavy and it's going somewhere, I'm under it."),
        Job::Granny => {
            format!("{name}. I've buried two reeves and outlived four wars. Sit up straight.")
        }
        Job::Child => return format!("I'm {}! I'm going to be a hero, or a goat.", p.given),
        Job::Dog => return String::new(),
    };
    match &f.kin {
        Some((kin, job)) if job.grown() => {
            format!("{work} I share a roof with {kin}, the {}.", job.word())
        }
        _ => work,
    }
}

fn of_you(f: &Facts) -> String {
    let count = match f.stance {
        Stance::Friendly => "We count you a friend.",
        Stance::Neutral => "You're no trouble to us so far.",
        Stance::Wary => "People here keep their doors shut when you pass.",
        Stance::Hostile => "You're an enemy of this place.",
    };
    let mut said = count.to_string();
    for deed in f.reasons.iter().flatten() {
        let why = deed_said(*deed, 0);
        if !why.is_empty() {
            said.push(' ');
            said.push_str(why);
        }
    }
    said
}

/// True things worth knowing, by who would know them.
fn advice(job: Job, pick: u32) -> &'static str {
    match job {
        Job::Reeve => one(
            &[
                "Trade with us often and we'll charge you less. That's all friendship is.",
                "Touch one hamlet and every hamlet hears of it. Remember that.",
                "A gift goes a long way here, but it's soon forgotten. Trade lasts longer.",
            ],
            pick,
        ),
        Job::Trader => one(
            &[
                "Don't buy it all at once. Every lot you take makes the next one dearer.",
                "Marrow costs less at a town than a village, and least at the Bazaar.",
            ],
            pick,
        ),
        Job::Smith => one(
            &[
                "Pay your hired spears on the minute. Miss it twice and they walk.",
                "Never run onto a braced spear. I make them. I know.",
            ],
            pick,
        ),
        Job::Farmer => one(
            &[
                "Creeps doze at night. You can pass twice as close before they stir.",
                "Creeps won't chase you far from where they sleep. Lead them out and they turn back.",
            ],
            pick,
        ),
        Job::Porter => one(
            &[
                "Rob a caravan and you eat for a day. Save one and you eat here for good.",
                "Buy a rumour before you march. It's cheaper than marching blind.",
            ],
            pick,
        ),
        Job::Granny => one(
            &[
                "Burn a hamlet and it's five minutes building back. It's far longer forgiving.",
                "Snow slows an army. Rain blinds one. Wait for the weather, child.",
            ],
            pick,
        ),
        Job::Child => "Don't step in the bit behind the barn.",
        Job::Dog => "",
    }
}

/// What makes someone speak up without being asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    /// Nothing in particular.
    Idle,
    /// Two of them talking.
    Chat,
    /// Your soldiers come by.
    Soldiers(Stance),
    /// Fighting close by.
    Alarm,
    /// You traded with them, or gave them something.
    Traded,
    Gift,
    /// The creeps they feared are gone, by your hand.
    Creeps,
    /// Standing in what is left of their homes.
    Ruin,
    /// Home again, rebuilt.
    Rebuilt,
}

/// A few words over the head of someone of trade `job`.
pub fn bark(job: Job, cue: Cue, hour: Hour, weather: WeatherKind, pick: u32) -> &'static str {
    if job == Job::Dog {
        return match cue {
            Cue::Soldiers(Stance::Friendly) | Cue::Idle | Cue::Chat => "",
            _ => "Woof!",
        };
    }
    let child = job == Job::Child;
    match cue {
        Cue::Alarm if child => one(&["Run!", "Wait for me!"], pick),
        Cue::Alarm => one(&["Inside! Inside!", "Bar the door!", "Not again!"], pick),
        Cue::Soldiers(Stance::Friendly) if child => one(&["They're here!", "Hello! Hello!"], pick),
        Cue::Soldiers(Stance::Friendly) => one(
            &["Good to see you!", "Well met!", "Safe roads, friends!"],
            pick,
        ),
        Cue::Soldiers(Stance::Neutral) if child => "Look, soldiers!",
        Cue::Soldiers(Stance::Neutral) => one(
            &[
                "Whose banner is that?",
                "Mind the crops.",
                "Just passing, I hope.",
            ],
            pick,
        ),
        Cue::Soldiers(Stance::Wary) => {
            one(&["Them again.", "Children, inside.", "Keep walking."], pick)
        }
        Cue::Soldiers(Stance::Hostile) => one(&["It's them! Get in!", "Burners!"], pick),
        Cue::Traded => one(&["Good trade!", "Pleasure doing business."], pick),
        Cue::Gift if child => "Is some of it for me?",
        Cue::Gift => one(&["Bless you!", "For us? Truly?"], pick),
        Cue::Creeps => one(
            &["They're gone! They cleared them!", "We can sleep tonight!"],
            pick,
        ),
        Cue::Ruin if child => "I want to go home.",
        Cue::Ruin => one(
            &[
                "Save the nails.",
                "We'll build it again.",
                "All of it. Gone.",
            ],
            pick,
        ),
        Cue::Rebuilt => one(&["Home again.", "Better than the last one!"], pick),
        Cue::Chat => one(
            &[
                "And then what did they say?",
                "You never!",
                "Forty Grub, for that!",
                "I heard it from the porter.",
                "Not in front of the children.",
                "My knees say rain.",
            ],
            pick,
        ),
        Cue::Idle => match (weather, hour) {
            (WeatherKind::Rain, _) => one(&["Good for the turnips.", "Everything's wet."], pick),
            (WeatherKind::Snow, _) => one(&["Bring the wood in!", "My fingers!"], pick),
            (_, Hour::Dawn) => one(&["Morning!", "Up, up, the day's wasting."], pick),
            (_, Hour::Dusk) => one(&["Supper soon.", "That's me done."], pick),
            _ => match job {
                Job::Trader => one(&["Fresh from the seep!", "Fair prices! Fairly fair!"], pick),
                Job::Smith => one(&["Hot metal, mind!", "Who bent this?"], pick),
                Job::Farmer => one(&["Another row.", "Grow, blast you."], pick),
                Job::Porter => one(&["Coming through!", "What's in this, rocks?"], pick),
                Job::Granny => one(&["Wipe your feet.", "In my day we had two wells."], pick),
                Job::Child => one(&["You can't catch me!", "I'm the Titan! Raaar!"], pick),
                Job::Reeve => one(
                    &["That's three sacks short.", "Who left the gate open?"],
                    pick,
                ),
                Job::Dog => "",
            },
        },
    }
}

/// The way from one place to another in a word: map north is toward
/// smaller `z`.
pub fn way(from: glam::Vec2, to: glam::Vec2) -> &'static str {
    const WAYS: [&str; 8] = [
        "east",
        "south-east",
        "south",
        "south-west",
        "west",
        "north-west",
        "north",
        "north-east",
    ];
    let d = to - from;
    let eighth = (d.y.atan2(d.x) / std::f32::consts::FRAC_PI_4).round() as i32;
    WAYS[eighth.rem_euclid(8) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::folk::people::{Size, roster};

    const STANCES: [Stance; 4] = [
        Stance::Hostile,
        Stance::Wary,
        Stance::Neutral,
        Stance::Friendly,
    ];

    #[test]
    fn everyone_has_something_to_say_and_it_fits_the_panel() {
        let mut facts = Facts {
            place: "Copperfield".into(),
            ware: Some("Gutworm Charm".into()),
            sacked: Some(("Wetherby".into(), Some("The Shard Choir".into()))),
            kin: Some(("Perrin Turnbarrow".into(), Job::Smith)),
            trouble: Some(Trouble::Creeps {
                camp: 0,
                what: "Marrow Golems".into(),
                way: "north-east",
                tiles: 24,
            }),
            ..Facts::default()
        };
        for stance in STANCES {
            for deed in Deed::ALL.map(Some).into_iter().chain([None]) {
                facts.stance = stance;
                facts.reasons = [deed, None];
                for p in roster((40, 40), Size::Bazaar) {
                    if !p.job.talks() {
                        continue;
                    }
                    for pick in 0..6 {
                        let mut said = vec![greeting(&p, &facts, pick)];
                        said.extend(Topic::ALL.map(|t| answer(&p, &facts, t, pick)));
                        for line in said {
                            assert!(!line.trim().is_empty(), "{p:?} {stance:?}");
                            assert!(line.len() < 230, "too long: {line}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn an_enemy_gets_no_help_and_a_burnt_hamlet_says_so() {
        let p = roster((40, 40), Size::Village)[0];
        let mut f = Facts {
            stance: Stance::Hostile,
            pool: 2,
            ..Facts::default()
        };
        assert_eq!(answer(&p, &f, Topic::News, 0), "Not a word. Go.");
        f.stance = Stance::Neutral;
        f.ruined = true;
        assert!(answer(&p, &f, Topic::News, 0).contains("burned"));
    }

    #[test]
    fn north_is_up_the_map() {
        let o = glam::Vec2::new(50.0, 50.0);
        assert_eq!(way(o, glam::Vec2::new(50.0, 10.0)), "north");
        assert_eq!(way(o, glam::Vec2::new(90.0, 90.0)), "south-east");
        assert_eq!(way(o, glam::Vec2::new(10.0, 50.0)), "west");
        assert_eq!(way(o, glam::Vec2::new(10.0, 48.0)), "west");
    }

    #[test]
    fn the_hours_follow_the_light() {
        assert_eq!(Hour::of(0, false), Hour::Night);
        assert_eq!(Hour::of(500, true), Hour::Dawn);
        assert_eq!(Hour::of(500, false), Hour::Dusk);
        assert_eq!(Hour::of(1000, true), Hour::Day);
    }
}
