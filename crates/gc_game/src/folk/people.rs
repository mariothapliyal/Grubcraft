//! Who lives in a hamlet: each of the Grubfolk by name, with a trade, a
//! home, a temper and their kin. Worked out from the hamlet's own site, so
//! every player meets the same people there, every time, and nothing is
//! stored in the simulation or sent.

use crate::ambient::hamlets::Rng;

/// How big a hamlet is, for who lives there.
pub use crate::ambient::hamlets::Size;

/// What someone does all day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    /// Speaks for the hamlet.
    Reeve,
    /// Keeps a stall.
    Trader,
    Smith,
    Farmer,
    Porter,
    /// Too old to work, never too old to say so.
    Granny,
    Child,
    Dog,
}

impl Job {
    pub const ALL: [Job; 8] = [
        Job::Reeve,
        Job::Trader,
        Job::Smith,
        Job::Farmer,
        Job::Porter,
        Job::Granny,
        Job::Child,
        Job::Dog,
    ];

    /// The model's name in the pack.
    pub fn model(self) -> &'static str {
        match self {
            Job::Reeve => "FolkReeve",
            Job::Trader => "FolkTrader",
            Job::Smith => "FolkSmith",
            Job::Farmer => "FolkFarmer",
            Job::Porter => "FolkPorter",
            Job::Granny => "FolkGranny",
            Job::Child => "FolkChild",
            Job::Dog => "Dog",
        }
    }

    /// Whom to draw where the pack lacks the job's own model.
    pub fn stand_in(self) -> Job {
        match self {
            Job::Reeve | Job::Smith | Job::Granny => Job::Farmer,
            Job::Trader => Job::Porter,
            other => other,
        }
    }

    /// Where the job is in [`Job::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// The job as it follows a name: "Odda Mudge, smith".
    pub fn word(self) -> &'static str {
        match self {
            Job::Reeve => "reeve",
            Job::Trader => "trader",
            Job::Smith => "smith",
            Job::Farmer => "farmer",
            Job::Porter => "porter",
            Job::Granny => "elder",
            Job::Child => "child",
            Job::Dog => "dog",
        }
    }

    /// Whether they can hold a conversation.
    pub fn talks(self) -> bool {
        self != Job::Dog
    }

    pub fn grown(self) -> bool {
        !matches!(self, Job::Child | Job::Dog)
    }

    /// Whether they are first indoors when there is something to fear.
    pub fn shy(self) -> bool {
        matches!(self, Job::Child | Job::Granny)
    }

    /// Tiles a second, walking and running (these match the clips' strides).
    pub fn pace(self) -> (f32, f32) {
        match self {
            Job::Granny => (0.6, 1.4),
            Job::Child => (0.65, 1.5),
            Job::Dog => (1.1, 3.0),
            _ => (0.9, 2.1),
        }
    }
}

/// How someone takes the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Temper {
    Warm,
    Gruff,
    Anxious,
    Wry,
}

impl Temper {
    pub const ALL: [Temper; 4] = [Temper::Warm, Temper::Gruff, Temper::Anxious, Temper::Wry];
}

/// One of the Grubfolk (or their dog).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Person {
    pub given: &'static str,
    /// The family name; a dog has none.
    pub family: &'static str,
    pub job: Job,
    pub temper: Temper,
    /// Which of the hamlet's doors is theirs (taken round by the count of
    /// doors, which depends on the ground).
    pub home: usize,
    /// The one they share a home with, by number in the roster: a child's
    /// or a dog's grown-up, a grown-up's partner.
    pub kin: Option<usize>,
}

impl Person {
    /// "Odda Mudge", or a dog's one name.
    pub fn name(&self) -> String {
        if self.family.is_empty() {
            self.given.to_string()
        } else {
            format!("{} {}", self.given, self.family)
        }
    }
}

const GIVEN: [&str; 48] = [
    "Odda", "Bram", "Tansy", "Hesk", "Wren", "Marl", "Sorrel", "Tam", "Linnet", "Hob", "Nettle",
    "Fen", "Clover", "Burr", "Sedge", "Rowan", "Dock", "Teasel", "Ash", "Perrin", "Bracken",
    "Moss", "Yarrow", "Wick", "Heather", "Garl", "Briar", "Tibb", "Maple", "Corm", "Fern", "Holt",
    "Juniper", "Nib", "Oat", "Quill", "Rush", "Skep", "Thrift", "Umber", "Vetch", "Weld", "Hazel",
    "Barley", "Pim", "Sallow", "Tarn", "Larch",
];

const FAMILIES: [&str; 20] = [
    "Mudge",
    "Turnbarrow",
    "Stubb",
    "Greel",
    "Hayward",
    "Cobb",
    "Furrow",
    "Wellby",
    "Thackett",
    "Potch",
    "Ribwright",
    "Dibble",
    "Loam",
    "Crake",
    "Hopsack",
    "Pennywell",
    "Slope",
    "Tuffet",
    "Marrowby",
    "Underhill",
];

const DOGS: [&str; 8] = [
    "Gravy", "Bristle", "Scrap", "Turnip", "Bones", "Button", "Sooty", "Crumb",
];

/// The jobs in a hamlet of `size`: the reeve always first.
pub fn jobs(size: Size) -> &'static [Job] {
    use Job::*;
    match size {
        Size::Village => &[Reeve, Farmer, Farmer, Granny, Porter, Child, Dog],
        Size::Town => &[
            Reeve, Trader, Smith, Farmer, Farmer, Porter, Porter, Granny, Child, Child, Dog,
        ],
        Size::Bazaar => &[
            Reeve, Trader, Trader, Trader, Smith, Farmer, Porter, Porter, Porter, Granny, Child,
            Child, Child, Dog,
        ],
    }
}

/// The seed of the hamlet whose middle is on tile `site`.
pub fn seed_of(site: (i32, i32)) -> u32 {
    (site.0 as u32).wrapping_mul(7919) ^ (site.1 as u32).wrapping_mul(104_729)
}

/// Everyone in the hamlet of `size` on tile `site`.
pub fn roster(site: (i32, i32), size: Size) -> Vec<Person> {
    let jobs = jobs(size);
    let mut rng = Rng::seeded(seed_of(site));
    let mut pick = |n: usize| ((rng.unit() * n as f32) as usize).min(n - 1);
    // Names go round from a random start by a step with no factor in
    // common with the list, so no two people of a hamlet share one.
    let (given, family, dog) = (pick(GIVEN.len()), pick(FAMILIES.len()), pick(DOGS.len()));
    let grown: Vec<usize> = (0..jobs.len()).filter(|&k| jobs[k].grown()).collect();
    let mut people: Vec<Person> = Vec::with_capacity(jobs.len());
    for (k, &job) in jobs.iter().enumerate() {
        let temper = Temper::ALL[pick(Temper::ALL.len())];
        // Grown-ups share homes in twos; children and dogs go with one.
        let kin = if job.grown() {
            let nth = grown.iter().position(|&g| g == k).unwrap_or(0);
            grown.get(nth ^ 1).copied()
        } else {
            Some(grown[pick(grown.len())])
        };
        let (family, home) = if job.grown() {
            let nth = grown.iter().position(|&g| g == k).unwrap_or(0) / 2;
            (FAMILIES[(family + nth * 7) % FAMILIES.len()], nth)
        } else {
            let k = kin.unwrap_or(0);
            (people[k].family, people[k].home)
        };
        let dog_or = |name| if job == Job::Dog { DOGS[dog] } else { name };
        people.push(Person {
            given: dog_or(GIVEN[(given + k * 11) % GIVEN.len()]),
            family: if job == Job::Dog { "" } else { family },
            job,
            temper,
            home,
            kin,
        });
    }
    people
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hamlet_has_the_same_people_every_time_and_no_two_of_one_name() {
        for size in [Size::Village, Size::Town, Size::Bazaar] {
            for x in 0..40 {
                let site = (x * 13 + 5, 300 - x * 7);
                let all = roster(site, size);
                assert_eq!(all, roster(site, size));
                assert_eq!(all[0].job, Job::Reeve);
                assert_eq!(all.len(), jobs(size).len());
                let mut names: Vec<&str> = all.iter().map(|p| p.given).collect();
                names.sort_unstable();
                names.dedup();
                assert_eq!(names.len(), all.len(), "{site:?} {size:?}");
            }
        }
        assert_ne!(
            roster((5, 5), Size::Village),
            roster((90, 12), Size::Village)
        );
    }

    #[test]
    fn kin_share_a_home_and_a_name() {
        for size in [Size::Village, Size::Town, Size::Bazaar] {
            let all = roster((44, 71), size);
            for (k, p) in all.iter().enumerate() {
                let Some(kin) = p.kin else { continue };
                assert_ne!(kin, k);
                assert_eq!(all[kin].home, p.home, "{p:?}");
                assert!(all[kin].job.grown());
                if p.job != Job::Dog {
                    assert_eq!(all[kin].family, p.family);
                }
            }
        }
    }
}
