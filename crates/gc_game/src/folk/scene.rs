//! The Grubfolk in the match: how the villagers count the soldiers they
//! see, what someone you talk to knows, the talk page of the parley panel,
//! and the trouble they ask you to see to. All read from what the viewer
//! knows of the match; talking changes nothing in it.

use gc_sim::camps::Mood;
use gc_sim::hamlets::{CREEPS_NEAR_TILES, MEET_TILES};
use gc_sim::relations::Stance;
use gc_sim::sites::SiteKind;
use gc_sim::{GRUBFOLK, PlayerId, TITAN_SPAWN, World};
use gc_ui::alerts::AlertKind;
use gc_ui::hud::{GRID_SLOTS, SlotState};
use gc_ui::icons::Icon;
use gc_ui::news::News;
use gc_ui::parley::{ParleyPanel, Speaker};
use glam::Vec2;

use super::people::{self, Job, Person};
use super::talk::{self, Cue, Facts, Hour, Price, Topic, Trouble};
use crate::ambient::hamlets::Hamlets;
use crate::ambient::villagers::{Doing, Held, Seen};
use crate::hamlet_marks::{self, HamletMark};
use crate::models::{Action, Clips};
use crate::parley::{Answer, Parley};
use crate::{Running, from_fx_vec};

/// The talk page's button back to the market.
const SLOT_MARKET: usize = 8;
/// How near a villager the mouse must be, in tiles.
const REACH: f32 = 1.1;
/// How far off a caravan in trouble is still a hamlet's to worry about.
const CARAVAN_TILES: f32 = 90.0;
/// Words over heads show for hamlets this near the camera, in tiles.
const EARSHOT: f32 = 70.0;

/// The action to show for what a villager is `doing`: the gestures are
/// clips in the fight's slots that only the Grubfolk's own models have, so
/// a model without one stands or does its work instead.
pub fn action(clips: &Clips, model: usize, doing: Doing) -> Action {
    let (gesture, plain) = match doing {
        Doing::Stand => return Action::Idle,
        Doing::Walk => return Action::Walk,
        Doing::Run => return Action::Run,
        Doing::Work => return Action::Cheer,
        Doing::Talk => (Action::Attack, Action::Idle),
        Doing::Wave => (Action::Attack2, Action::Cheer),
        Doing::Cower => (Action::Block, Action::Idle),
        Doing::Hammer => (Action::Hit, Action::Cheer),
        Doing::Point => (Action::Shoot, Action::Idle),
    };
    if clips.has(model, gesture) {
        gesture
    } else {
        plain
    }
}

/// A hamlet in the match and its site in the scenery.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Home {
    pub hamlet: usize,
    pub razed: bool,
}

/// The hamlet of each site, as the viewer last saw it.
pub fn homes(hamlets: &Hamlets, marks: &[HamletMark]) -> Vec<Option<Home>> {
    let mut homes = vec![None; hamlets.len()];
    for (hamlet, m) in marks.iter().enumerate() {
        if let Some(site) = hamlets.site_at(from_fx_vec(m.view.at)) {
            homes[site] = Some(Home {
                hamlet,
                razed: m.view.razed,
            });
        }
    }
    homes
}

/// How the hamlet at `site` counts `owner`'s soldiers; nothing for the
/// Grubfolk's own, nor for creeps, who keep to their camps (a fight with
/// them is alarm enough).
pub fn stance(
    world: &World,
    homes: &[Option<Home>],
    site: usize,
    owner: PlayerId,
) -> Option<Stance> {
    if owner == GRUBFOLK || owner == TITAN_SPAWN {
        return None;
    }
    Some(homes[site].map_or(Stance::Neutral, |h| world.hamlet_stance(h.hamlet, owner)))
}

/// Who the viewer is talking to, for the villagers: they turn to the
/// nearest of `strangers`, or out from the middle of the hamlet.
pub fn held(
    parley: Option<&Parley>,
    homes: &[Option<Home>],
    hamlets: &Hamlets,
    strangers: &[Vec2],
) -> Option<Held> {
    let p = parley?;
    let c = p.chat.as_ref()?;
    let site = (homes.iter()).position(|h| h.is_some_and(|h| h.hamlet == p.hamlet))?;
    let centre = hamlets.centre(site);
    let toward = (strangers.iter().copied())
        .min_by(|a, b| {
            a.distance_squared(centre)
                .total_cmp(&b.distance_squared(centre))
        })
        .unwrap_or(centre + Vec2::Y * 10.0);
    Some(Held {
        site,
        who: c.who,
        toward: c.points_to.unwrap_or(toward),
        point: c.points_to.is_some(),
    })
}

/// A conversation, as the panel's talk page.
#[derive(Clone, Debug, PartialEq)]
pub struct Conversation {
    /// Which of the hamlet's people (`people::roster`).
    pub who: usize,
    /// The last thing they said.
    pub said: String,
    /// The trouble they are pointing the way to.
    pub points_to: Option<Vec2>,
    /// How many things have been said, so they don't repeat themselves.
    turn: u32,
}

/// Somebody who asked you to clear a creep camp.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Ask {
    hamlet: usize,
    who: usize,
    camp: usize,
}

/// What the Grubfolk have asked of the viewer, and the news they pass on.
#[derive(Clone, Debug, Default)]
pub struct Word {
    asks: Vec<Ask>,
    /// The last hamlet the viewer knows was sacked, and by whom (nobody's
    /// name when the viewer did it).
    pub sacked: Option<(usize, Option<String>)>,
}

impl Running {
    /// The hamlet and which of its people is under the mouse, of those in
    /// sight.
    pub fn villager_under_cursor(&self) -> Option<(usize, Seen)> {
        let p = self.ground_under_cursor()?;
        // They stand taller than the point under the mouse: the nearest
        // of those whose body the mouse is on.
        let seen = (self.ambient.villagers.seen().iter())
            .filter(|v| v.job.talks())
            .filter(|v| {
                self.reveal_all
                    || (self.fog).sees_tile((v.pos.x.floor() as i32, v.pos.y.floor() as i32))
            })
            .filter(|v| v.pos.distance(p) < REACH)
            .min_by(|a, b| {
                a.pos
                    .distance_squared(p)
                    .total_cmp(&b.pos.distance_squared(p))
            })?;
        let homes = homes(&self.ambient.hamlets, self.hamlet_memory.marks());
        Some((homes.get(seen.site).copied()??.hamlet, *seen))
    }

    /// The people of hamlet `k`, and its site.
    fn people_of(&self, k: usize) -> Option<(usize, Vec<Person>)> {
        let mark = self.hamlet_memory.marks().get(k)?;
        let site = (self.ambient.hamlets).site_at(from_fx_vec(mark.view.at))?;
        let c = self.ambient.hamlets.centre(site);
        let roster = people::roster((c.x as i32, c.y as i32), self.ambient.hamlets.size(site));
        Some((site, roster))
    }

    /// The tooltip of the villager under the mouse.
    pub fn villager_tip(&self) -> Option<(u64, String, Vec<String>)> {
        let (k, seen) = self.villager_under_cursor()?;
        let (_, roster) = self.people_of(k)?;
        let p = roster.get(seen.who)?;
        let kind = self.world.hamlets().nth(k)?.kind;
        let id = (k as u64) << 8 | seen.who as u64;
        let of = format!(
            "{} of {}",
            capital(p.job.word()),
            hamlet_marks::hamlet_name(k, kind)
        );
        let how = match self.may_talk(k) {
            Ok(()) => "Click to talk",
            Err(_) => "Too far from your regiments to talk",
        };
        Some((id, p.name(), vec![of, how.to_string()]))
    }

    /// Start talking to person `who` of hamlet `k`.
    pub fn talk_to(&mut self, k: usize, who: usize) {
        self.open_parley(k);
        let Some((_, roster)) = self.people_of(k) else {
            return;
        };
        let Some(p) = roster.get(who) else { return };
        let turn = self.world.tick_count() / (20 * gc_sim::TICKS_PER_SECOND);
        let said = match self.may_talk(k) {
            Ok(()) => talk::greeting(p, &self.facts(k, p, &roster), turn),
            Err(why) => why,
        };
        if let Some(parley) = &mut self.parley {
            parley.chat = Some(Conversation {
                who,
                said,
                points_to: None,
                turn,
            });
        }
    }

    /// Whether hamlet `k`'s people can hear you, or why not.
    fn may_talk(&self, k: usize) -> Result<(), String> {
        let near = |m: &HamletMark| {
            let at = from_fx_vec(m.view.at);
            (self.world.regiments.iter())
                .filter(|r| r.owner == self.sandbox.side)
                .any(|r| from_fx_vec(r.position).distance(at) <= MEET_TILES as f32)
        };
        match self.hamlet_memory.marks().get(k) {
            Some(m) if m.met && m.in_sight && near(m) => Ok(()),
            _ => Err(format!(
                "(Too far off to talk. Bring one of your regiments within {MEET_TILES} tiles.)"
            )),
        }
    }

    /// What `p` of hamlet `k` knows, all of it true and all of it the
    /// viewer's to know.
    fn facts(&self, k: usize, p: &Person, roster: &[Person]) -> Facts {
        let side = self.sandbox.side;
        let marks = self.hamlet_memory.marks();
        let Some(mark) = marks.get(k) else {
            return Facts::default();
        };
        let name =
            |k: usize| (marks.get(k)).map_or("", |m| hamlet_marks::hamlet_name(k, m.view.kind));
        let light = self.world.daylight();
        let (pool, stock) = self.world.stall(k).unwrap_or_default();
        let price = crate::fx_to_f32(mark.view.price);
        let usual = crate::fx_to_f32(mark.view.kind.base_price());
        let reasons = (self.world.hamlet_opinion(k, side))
            .map(|o| o.reasons.map(|r| r.map(|(deed, _)| deed)))
            .unwrap_or_default();
        Facts {
            place: name(k).to_string(),
            stance: mark.stance,
            reasons,
            hour: Hour::of(light.light(), light.rising()),
            weather: self.world.weather().kind,
            price: if price > usual * 1.08 {
                Price::Dear
            } else if price < usual * 0.93 {
                Price::Cheap
            } else {
                Price::Usual
            },
            pool,
            ware: (stock.iter().flatten())
                .find_map(|&i| gc_sim::items::ITEMS.get(usize::from(i)))
                .map(|i| i.name.to_string()),
            trouble: self.trouble(from_fx_vec(mark.view.at)),
            ruined: mark.ruined(),
            sacked: (self.folk.sacked.as_ref())
                .filter(|s| s.0 != k)
                .map(|(s, by)| (name(*s).to_string(), by.clone())),
            kin: (p.kin.and_then(|k| roster.get(k))).map(|kin| (kin.name(), kin.job)),
        }
    }

    /// The trouble nearest a hamlet at `at` that the viewer knows of: a
    /// caravan beset first, since it won't wait.
    fn trouble(&self, at: Vec2) -> Option<Trouble> {
        let side = self.sandbox.side;
        let nearest = |all: &mut dyn Iterator<Item = (usize, Vec2)>, reach: f32| {
            all.map(|(i, p)| (i, p, p.distance(at)))
                .filter(|&(_, _, d)| d <= reach)
                .min_by(|a, b| a.2.total_cmp(&b.2))
        };
        let mut caravans = (self.world.sites().iter().enumerate())
            .filter(|(_, s)| {
                s.setup.kind == SiteKind::Caravan
                    && s.seen_by(side)
                    && s.caravan.is_some()
                    && s.taken.is_none()
            })
            .map(|(i, s)| (i, from_fx_vec(s.setup.at)));
        if let Some((site, p, d)) = nearest(&mut caravans, CARAVAN_TILES) {
            return Some(Trouble::Caravan {
                site,
                way: talk::way(at, p),
                tiles: d as u32,
            });
        }
        let camps = self.camp_memory.views();
        let mut wild = (camps.iter().enumerate())
            .filter(|(_, c)| c.mood != Mood::Cleared && c.master.is_none())
            .map(|(i, c)| (i, from_fx_vec(c.at)));
        let (camp, p, d) = nearest(&mut wild, CREEPS_NEAR_TILES as f32)?;
        let creep = camps[camp].creeps.iter().flatten().next()?;
        Some(Trouble::Creeps {
            camp,
            what: self.units.name(*creep).to_string(),
            way: talk::way(at, p),
            tiles: d as u32,
        })
    }

    /// The talk page's buttons.
    pub fn talk_answers(&self, k: usize) -> [Answer; GRID_SLOTS] {
        let mut all: [Answer; GRID_SLOTS] = Default::default();
        let state = match self.may_talk(k) {
            Ok(()) => SlotState::Ready,
            Err(_) => SlotState::Blocked,
        };
        for (slot, topic) in Topic::ALL.into_iter().enumerate() {
            all[slot] = Answer {
                label: topic.label(),
                tip: topic.tip().to_string(),
                state,
                icon: match topic {
                    Topic::News => Icon::Horn,
                    Topic::Trouble => Icon::Alarm,
                    Topic::Themselves => Icon::Info,
                    Topic::You => Icon::Heart,
                    Topic::Advice => Icon::Book,
                },
                ..Answer::default()
            };
        }
        all[SLOT_MARKET] = Answer {
            label: "Market",
            tip: "Trade with the hamlet, give it a gift, hire from it.".to_string(),
            state: SlotState::Ready,
            icon: Icon::Grub,
            ..Answer::default()
        };
        all
    }

    /// The Talk button of the market page, which starts with the reeve.
    pub fn talk_button() -> Answer {
        Answer {
            label: "Talk",
            tip: "Talk to the reeve: news, trouble, and what they make of you. \
                  Click any villager to talk to them."
                .to_string(),
            state: SlotState::Ready,
            icon: Icon::Info,
            ..Answer::default()
        }
    }

    /// A grid key or click on the talk page. Whether the slot was one of
    /// its buttons.
    pub fn talk_press(&mut self, k: usize, slot: usize) -> bool {
        if slot == SLOT_MARKET {
            if let Some(p) = &mut self.parley {
                p.chat = None;
            }
            return true;
        }
        let Some(&topic) = Topic::ALL.get(slot) else {
            return false;
        };
        let (Some(chat), Some((_, roster))) = (
            self.parley.as_ref().and_then(|p| p.chat.clone()),
            self.people_of(k),
        ) else {
            return true;
        };
        let Some(p) = roster.get(chat.who) else {
            return true;
        };
        let (mut said, mut points_to) = (String::new(), None);
        match self.may_talk(k) {
            Err(why) => said = why,
            Ok(()) => {
                let facts = self.facts(k, p, &roster);
                said.push_str(&talk::answer(p, &facts, topic, chat.turn));
                if topic == Topic::Trouble && facts.stance != Stance::Hostile {
                    points_to = self.take_ask(k, chat.who, facts.trouble.as_ref());
                }
            }
        }
        if let Some(p) = &mut self.parley {
            p.chat = Some(Conversation {
                who: chat.who,
                said,
                points_to,
                turn: chat.turn + 1,
            });
        }
        self.ui_sound(crate::sounds::UiSound::Select);
        true
    }

    /// Somebody told of `trouble`: remember who asked and mark the place on
    /// the map. Where it is.
    fn take_ask(&mut self, hamlet: usize, who: usize, trouble: Option<&Trouble>) -> Option<Vec2> {
        let (kind, at) = match trouble? {
            Trouble::Creeps { camp, .. } => {
                let ask = Ask {
                    hamlet,
                    who,
                    camp: *camp,
                };
                (self.folk.asks).retain(|a| (a.hamlet, a.camp) != (hamlet, *camp));
                self.folk.asks.push(ask);
                (AlertKind::Camp, self.camp_memory.views().get(*camp)?.at)
            }
            Trouble::Caravan { site, .. } => {
                (AlertKind::Site, self.world.sites().get(*site)?.setup.at)
            }
        };
        let at = from_fx_vec(at);
        self.hud.note(kind, at, self.world.tick_count());
        Some(at)
    }

    /// The viewer cleared camp `camp` at `at`: the villagers near it are
    /// glad of it, and whoever asked says so.
    pub fn thank_for_camp(&mut self, camp: usize, at: Vec2) -> Vec<News> {
        let near: Vec<usize> = (self.hamlet_memory.marks().iter().enumerate())
            .filter(|(_, m)| {
                m.met
                    && !m.ruined()
                    && from_fx_vec(m.view.at).distance(at) <= CREEPS_NEAR_TILES as f32
            })
            .map(|(k, _)| k)
            .collect();
        for k in near {
            self.hamlet_moment(k, Cue::Creeps);
        }
        let (kept, asks) = (std::mem::take(&mut self.folk.asks).into_iter())
            .partition::<Vec<Ask>, _>(|a| a.camp != camp);
        self.folk.asks = kept;
        asks.iter()
            .filter_map(|a| {
                let (_, roster) = self.people_of(a.hamlet)?;
                let m = self.hamlet_memory.marks().get(a.hamlet)?;
                let line = format!(
                    "{} of {} thanks you: the creeps are gone",
                    roster.get(a.who)?.name(),
                    hamlet_marks::hamlet_name(a.hamlet, m.view.kind)
                );
                Some(News::new(AlertKind::Site, line).at(from_fx_vec(m.view.at)))
            })
            .collect()
    }

    /// Something good happened at hamlet `k`: its people show it.
    pub fn hamlet_moment(&mut self, k: usize, cue: Cue) {
        if let Some((site, _)) = self.people_of(k) {
            self.ambient.villagers.moment(site, cue);
        }
    }

    /// The talk page's panel, over `panel`'s heading.
    pub fn talk_panel(&self, k: usize, chat: &Conversation, panel: &mut ParleyPanel) {
        let Some((_, roster)) = self.people_of(k) else {
            return;
        };
        let Some(p) = roster.get(chat.who) else {
            return;
        };
        let face = |job: Job| gc_ui::portraits::cell(job.model());
        panel.speaker = Some(Speaker {
            name: p.name(),
            job: capital(p.job.word()),
            picture: face(p.job).or_else(|| face(p.job.stand_in())),
            said: chat.said.clone(),
        });
    }

    /// The name of whoever the viewer is talking to.
    fn speaker_name(&self) -> Option<String> {
        let p = self.parley.as_ref()?;
        let (_, roster) = self.people_of(p.hamlet)?;
        Some(roster.get(p.chat.as_ref()?.who)?.name())
    }

    /// The words over villagers' heads, where they show on a screen of
    /// `screen` UI pixels.
    pub fn bubbles(
        &self,
        view_proj: glam::Mat4,
        focus: Vec2,
        screen: (i32, i32),
    ) -> Vec<gc_ui::hud::Bubble> {
        const HEAD: f32 = 1.5;
        let talking = (self.ambient.villagers.held).map(|h| (h.site, h.who));
        (self.ambient.villagers.seen().iter())
            .filter_map(|v| {
                let speaks = talking == Some((v.site, v.who));
                let text = if speaks {
                    self.speaker_name()?.into()
                } else {
                    v.says?.into()
                };
                let tile = (v.pos.x.floor() as i32, v.pos.y.floor() as i32);
                if v.pos.distance(focus) > EARSHOT || !(self.reveal_all || self.fog.sees_tile(tile))
                {
                    return None;
                }
                let foot = self.heightmap.height_at(v.pos.x, v.pos.y);
                let head = glam::Vec3::new(v.pos.x, foot + HEAD, v.pos.y);
                let [x, y] = crate::hud::project_ahead(view_proj, head, screen)?;
                Some(gc_ui::hud::Bubble {
                    at: (x as i32, y as i32),
                    text,
                    name: speaks,
                })
            })
            .collect()
    }
}

/// `word` with a capital.
fn capital(word: &str) -> String {
    let mut c = word.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}
