//! The orders you give: marches, roads, columns, attacks, their marks and
//! previews, and the command grid's actions.

use std::time::Instant;

use gc_audio::VoiceLine;
use gc_match::battle;
use gc_render::BoxInstance;
use gc_sim::arrange::Shape;
use gc_sim::formation::{GroupMember, GroupOrder};
use gc_sim::{Formation, PlayerCommand, RegimentHandle, StructureHandle};
use glam::Vec2;

use crate::convert::{
    angle_vec, drawn_position, from_fx_vec, fx_to_f32, fx_vec, push_dots, push_line_dots, to_fx,
};
use crate::{
    MIN_LINE_TILES, ORDER_HUNT_COLOR, ORDER_MARK, ORDER_QUEUED_LIFT, ORDER_ROUTED_TILES, OrderMark,
    PLATE_HEIGHT, ROUTE_END, Running, army_shape, color_of, column, formation_hint, hud, road,
    sounds,
};

impl Running {
    /// Send the selection to carry out `order`.
    pub(crate) fn issue_group_order(&mut self, order: GroupOrder) {
        self.issue_march(order, false, false);
    }

    /// Send the selection to march as `order` says. `hunt` makes it an
    /// attack-move (stop and fight enemies met on the way); `queue` (Shift)
    /// puts it after what each regiment is already doing instead of
    /// replacing it. The order's mark shows at once, before the simulation
    /// has heard of it.
    pub fn issue_march(&mut self, mut order: GroupOrder, hunt: bool, queue: bool) {
        if self.all_routing() {
            return;
        }
        // Nothing queues while the armies deploy: an order places.
        let queue = queue && !self.world.deploying();
        // Two or more sent together march as a brigade
        // (docs/42-armies-that-march.md), each order a new one.
        // Each player's numbers are its own, so two players ordering
        // one owner's regiments (an army handed over) never share one.
        if self.selected.regiments().len() > 1 {
            order.brigade = self.next_brigade();
        }
        self.plan_order(order);
        self.keep_army_places();
        self.send_planned(hunt, queue, false);
    }

    /// After planning a group order about to be sent: an army ordered as
    /// a whole keeps the places it was given; regiments ordered any other
    /// way leave theirs.
    fn keep_army_places(&mut self) {
        if let Some((n, army)) = self.army_plan.take() {
            self.armies[n] = Some(army);
            return;
        }
        for army in self.armies.iter_mut().flatten() {
            for h in &mut army.held {
                if h.is_some_and(|h| self.selected.regiments().contains(&h)) {
                    *h = None;
                }
            }
        }
    }

    /// Whether a road is being drawn: a right-drag begun with Ctrl (Cmd).
    pub(crate) fn drawing_road(&self) -> bool {
        self.input.right_down.is_some() && self.road_on
    }

    /// Whether the road being drawn is long enough to be one.
    pub(crate) fn road_drawn(&self) -> bool {
        self.drawing_road() && road::length(&self.road) >= road::MIN_ROAD
    }

    /// Add the ground under the cursor to the road being drawn, once it is
    /// a step from the last point.
    pub(crate) fn record_road(&mut self) {
        let start = self.input.right_down.map(|(_, at)| at);
        if self.road.is_empty()
            && let Some(start) = start
        {
            self.road.push(start);
        }
        if let Some(p) = self.ground_under_cursor()
            && self.road.len() < road::MAX_POINTS
            && self.road.last().is_none_or(|l| l.distance(p) >= road::STEP)
        {
            self.road.push(p);
        }
    }

    /// The waypoints of the road drawn and the legs of group orders that
    /// send the selection along them (see [`road`]), in the selection's
    /// arrangement: a standing army's own shape (its places kept in
    /// `army_plan` until sent), else the army shape chosen with `O`. With
    /// `numbered`, each leg of two or more regiments is a new brigade.
    fn plan_road(
        &mut self,
        numbered: bool,
        queue: bool,
        in_column: bool,
    ) -> (Vec<Vec2>, Vec<Vec<gc_sim::Command>>) {
        self.fill_group();
        self.army_plan = None;
        if self.group.is_empty() {
            return Default::default();
        }
        // Legs past the first are queued, and a regiment holds only so many
        // orders ahead (with Shift, after what it has queued already).
        let queued = (self.group.iter())
            .map(|m| self.world.regiments.queued(m.handle).map_or(0, |q| q.len()))
            .max()
            .unwrap_or(0);
        let most = if queue {
            gc_sim::orders::QUEUE_LEN.saturating_sub(queued)
        } else {
            1 + gc_sim::orders::QUEUE_LEN
        };
        let from = from_fx_vec(gc_sim::formation::centre_of(&self.group));
        let way = road::waypoints(from, &self.road, most);
        let brigades: Vec<u16> = if numbered && self.group.len() > 1 {
            way.iter().map(|_| self.next_brigade()).collect()
        } else {
            Vec::new()
        };
        let fx: Vec<gc_fixed::FxVec2> = way.iter().map(|&p| fx_vec(p)).collect();
        let mut members = self.group.clone();
        let legs = if in_column {
            let (world, side) = (&self.world, self.sandbox.side);
            road::legs(&mut members, &fx, &brigades, |m, order, out| {
                column::plan(world, side, m, order, out);
            })
        } else if let Some(n) = self.army_selected()
            && let Some(mut army) = self.armies[n].clone()
        {
            let legs = road::legs(&mut members, &fx, &brigades, |m, order, out| {
                army.order(m, order, out);
            });
            self.army_plan = Some((n, army));
            legs
        } else {
            let how = self.army_shapes.arrangement();
            road::legs(&mut members, &fx, &brigades, |m, order, out| {
                gc_sim::arrange::arranged_move(m, order, how, out);
            })
        };
        (way, legs)
    }

    /// Send the selection along the road drawn: the first leg as an order
    /// (after the current ones with `queue`), the rest queued after it.
    /// While the armies deploy an order places, so the road's end alone is
    /// ordered.
    pub(crate) fn issue_road(&mut self, queue: bool) {
        let Some(&end) = self.road.last() else {
            return;
        };
        if self.world.deploying() {
            self.issue_march(hud::move_order(end), false, false);
            return;
        }
        // Each regiment given orders ahead takes one of its side's few
        // plans for them (see `gc_sim::orders`); a road too big for those
        // left is sent straight to its end.
        let side = self.sandbox.side;
        let selected = self.selected.regiments();
        let others = (self.world.regiments.iter())
            .filter(|r| r.owner == side && !selected.contains(&r.handle))
            .filter(|r| {
                r.hunting
                    || self
                        .world
                        .regiments
                        .queued(r.handle)
                        .is_some_and(|q| !q.is_empty())
            })
            .count();
        let room = gc_sim::orders::PLANS_EACH.saturating_sub(others);
        if selected.len() > room {
            self.refuse(format!(
                "A drawn road can take {room} regiments now (others have orders queued): sent straight to its end."
            ));
            self.issue_march(hud::move_order(end), false, queue);
            return;
        }
        // Alt: in column of march (not after other orders: the column
        // forms now).
        let in_column = self.input.alt && !queue;
        let (way, mut legs) = self.plan_road(true, queue, in_column);
        if in_column {
            let at = |k: usize| way.get(k).map(|&p| fx_vec(p));
            let (Some(end), before) = (at(way.len().wrapping_sub(1)), way.len().checked_sub(2))
            else {
                return;
            };
            let from = match before.and_then(at) {
                Some(p) => p,
                None => gc_sim::formation::centre_of(&self.group),
            };
            self.send_column(&mut legs, end, from);
            return;
        }
        self.keep_army_places();
        for (k, leg) in legs.into_iter().enumerate() {
            self.group_commands = leg;
            self.send_planned(false, queue || k > 0, k > 0);
        }
    }

    /// Alt+right-click: the selection marches to `order`'s target in
    /// column of march, and deploys there, or on meeting an enemy, in its
    /// shape (see [`column`]).
    pub(crate) fn issue_column(&mut self, mut order: GroupOrder) {
        if self.all_routing() {
            return;
        }
        self.fill_group();
        if self.group.is_empty() {
            return;
        }
        if self.group.len() > 1 {
            order.brigade = self.next_brigade();
        }
        let mut members = self.group.clone();
        let mut leg = Vec::new();
        column::plan(
            &self.world,
            self.sandbox.side,
            &mut members,
            order,
            &mut leg,
        );
        let from = gc_sim::formation::centre_of(&self.group);
        self.send_column(&mut [leg], order.target, from);
    }

    /// Send the selection (in `self.group`) along `legs` planned by
    /// [`column::arrange`] (the first as an order, the rest queued),
    /// into column first, and watch it until it deploys at `end`, facing
    /// on the way from `from`.
    fn send_column(
        &mut self,
        legs: &mut [Vec<gc_sim::Command>],
        end: gc_fixed::FxVec2,
        from: gc_fixed::FxVec2,
    ) {
        let selected = self.selected.regiments().to_vec();
        for march in &mut self.columns {
            march.leave(&selected);
        }
        self.columns.retain(|m| !m.is_empty());
        let army = self.army_selected();
        let form = match army {
            Some(n) => column::Form::Army(n),
            None => column::Form::of(self.army_shapes.arrangement()),
        };
        let facing = if end == from {
            self.group.first().map(|m| m.facing).unwrap_or_default()
        } else {
            gc_fixed::Angle::of_vec(end - from)
        };
        let side = self.sandbox.side;
        let (changes, march) = column::begin(&self.world, side, legs, end, facing, form);
        // An army marching in column is still that army; any other
        // regiments sent leave the places they held in theirs.
        self.army_plan = None;
        if army.is_none() {
            self.keep_army_places();
        }
        self.human_orders
            .extend(changes.into_iter().map(|command| PlayerCommand {
                player: side,
                command,
            }));
        let first = self.order_marks.len();
        for (k, leg) in legs.iter().enumerate() {
            self.group_commands.clone_from(leg);
            self.send_planned(false, k > 0, k > 0);
        }
        // Their marks as they will stand in column, not as they stand now.
        for mark in &mut self.order_marks[first..] {
            if let Some(r) = self.world.regiments.get(mark.regiment) {
                let stats = &self.units.stats[r.unit as usize];
                let files = gc_sim::Formation::Column.files(r.frontage, r.models);
                let (w, d) = stats.block_size_in(gc_sim::Formation::Column, files, r.models);
                mark.size = [fx_to_f32(w), fx_to_f32(d)];
            }
        }
        self.columns.push(march);
        self.tell(
            "In column of march: it deploys at the end, or facing an enemy that comes near".into(),
        );
    }

    /// Take out of the columns of march the regiments the orders about to
    /// be sent send elsewhere.
    pub(crate) fn columns_heed_orders(&mut self) {
        if self.columns.is_empty() || self.human_orders.is_empty() {
            return;
        }
        let mut out = Vec::new();
        let mut theirs = Vec::new();
        for march in &mut self.columns {
            let player = march.side;
            let orders = (self.human_orders.iter())
                .filter(|c| c.player == player)
                .map(|c| c.command);
            march.heed(orders, &mut theirs);
            out.extend(
                theirs
                    .drain(..)
                    .map(|command| PlayerCommand { player, command }),
            );
        }
        self.columns.retain(|m| !m.is_empty());
        self.human_orders.extend(out);
    }

    /// Look at each column of march sent: form up those come to their
    /// places, and deploy any come to its end or near an enemy.
    pub(crate) fn watch_columns(&mut self) {
        let side = self.sandbox.side;
        let mut columns = std::mem::take(&mut self.columns);
        let mut out = Vec::new();
        let mut enemy = false;
        for march in &mut columns {
            // Another side's (sandbox, before Tab): watched when it is
            // commanded again, since its orders go out as the side now
            // commanded.
            if march.side != side {
                continue;
            }
            let Some(why) = column::watch(&self.world, march, &mut out) else {
                continue;
            };
            enemy |= matches!(why, column::Why::Enemy(_));
            let brigade = self.next_brigade();
            let (armies, roles) = (&mut self.armies, &self.units.roles);
            let arrange = |form: &column::Form,
                           m: &mut [GroupMember],
                           o: GroupOrder,
                           out: &mut Vec<gc_sim::Command>| {
                use gc_sim::arrange::{Arrangement, Preset, arranged_move};
                match form {
                    column::Form::Preset(p) => arranged_move(m, o, Arrangement::Preset(*p), out),
                    column::Form::Saved(s) => arranged_move(m, o, Arrangement::Saved(s), out),
                    column::Form::Army(n) => match armies.get_mut(*n).and_then(Option::as_mut) {
                        Some(a) => a.order(m, o, out),
                        None => arranged_move(m, o, Arrangement::Preset(Preset::Line), out),
                    },
                }
            };
            out.extend(column::deploy(
                &self.world,
                march,
                why,
                brigade,
                roles,
                arrange,
            ));
        }
        columns.retain(|m| !m.is_empty());
        self.columns = columns;
        if out.is_empty() {
            return;
        }
        if enemy {
            self.tell("Enemy near: the column deploys to face it".into());
        }
        self.group_commands = out;
        self.send_planned(false, false, true);
    }

    /// The road being drawn, dotted, with a plate at each waypoint, and
    /// ghost plates where the army will stand at its end.
    pub(crate) fn push_road_preview(&mut self) {
        let (shift, alt) = (self.input.shift, self.input.alt);
        let fresh = matches!(&self.road_preview,
            Some((n, q, a, ..)) if *n == self.road.len() && *q == shift && *a == alt);
        if !fresh {
            let (way, mut legs) = self.plan_road(false, shift, alt && !shift);
            let last = legs.pop().unwrap_or_default();
            self.road_preview = Some((self.road.len(), shift, alt, way, last));
        }
        let Some((_, _, _, way, last)) = &self.road_preview else {
            return;
        };
        let [cr, cg, cb] = color_of(&self.parties, self.sandbox.side);
        let color = [cr, cg, cb, 200];
        push_line_dots(&mut self.instances, &self.road, color);
        for p in way {
            self.instances.push(BoxInstance {
                pos: p.to_array(),
                facing: [0.0, 1.0],
                size: ROUTE_END,
                color,
                lift: 0.0,
            });
        }
        self.group_commands.clone_from(last);
        self.push_order_preview();
    }

    /// A new brigade number of the side you command for a group order.
    pub(crate) fn next_brigade(&mut self) -> u16 {
        const EACH: u16 = gc_sim::brigades::PLAYER_NUMBERS / gc_sim::MAX_PARTIES as u16;
        self.last_brigade = self.last_brigade % EACH + 1;
        let side = u16::from(self.sandbox.side) % gc_sim::MAX_PARTIES as u16;
        side * EACH + self.last_brigade
    }

    /// Send `self.group_commands` (a planned group order), each shown at
    /// once by its mark; `hunt` and `queue` as [`Self::issue_march`].
    pub(crate) fn send_planned(&mut self, hunt: bool, queue: bool, quiet: bool) {
        if !quiet && !self.group_commands.is_empty() {
            self.ui_sound(sounds::UiSound::Move);
            self.voice_line(VoiceLine::Order);
        }
        let now = Instant::now();
        for i in 0..self.group_commands.len() {
            let command = self.group_commands[i];
            let gc_sim::Command::MoveTo {
                regiment,
                target,
                facing,
                files,
                pace,
                brigade,
            } = command
            else {
                self.human_orders.push(PlayerCommand {
                    player: self.sandbox.side,
                    command,
                });
                continue;
            };
            self.mark_order(regiment, target, facing, files, hunt, queue, now);
            let step = gc_sim::orders::Step::Move {
                target,
                facing,
                files,
                pace,
                hunt,
                brigade,
            };
            let command = gc_sim::Command::of_step(regiment, step, queue);
            self.human_orders.push(PlayerCommand {
                player: self.sandbox.side,
                command,
            });
        }
    }

    /// Remember where a regiment was just ordered to, to draw it at once.
    #[allow(clippy::too_many_arguments)]
    fn mark_order(
        &mut self,
        regiment: RegimentHandle,
        target: gc_fixed::FxVec2,
        facing: Option<gc_fixed::Angle>,
        files: u16,
        hunt: bool,
        queued: bool,
        at: Instant,
    ) {
        let Some(r) = self.world.regiments.get(regiment) else {
            return;
        };
        let size = self.plate_size(&r, files);
        let [cr, cg, cb] = color_of(&self.parties, self.sandbox.side);
        let mut color = if hunt {
            ORDER_HUNT_COLOR
        } else {
            [cr / 2, cg / 2, cb / 2]
        };
        if queued {
            color = color.map(|c| c.saturating_add(ORDER_QUEUED_LIFT));
        }
        self.order_marks.push(OrderMark {
            regiment,
            at,
            target: from_fx_vec(target),
            facing: angle_vec(facing.unwrap_or(r.facing)),
            size,
            color,
            queued,
        });
    }

    /// The ground regiment `r` covers drawn up `files` wide (its frontage
    /// now, for 0): width and depth in tiles.
    fn plate_size(&self, r: &gc_sim::RegimentView, files: u16) -> [f32; 2] {
        let stats = &self.units.stats[r.unit as usize];
        let files = if files == 0 { r.frontage } else { files };
        let (width, depth) = stats.block_size_in(r.formation, files, r.models);
        [fx_to_f32(width), fx_to_f32(depth)]
    }

    /// Send the selection to attack `target` (after what they are doing,
    /// if `queue`).
    pub(crate) fn issue_attack(&mut self, target: RegimentHandle, queue: bool) {
        if self.all_routing() {
            return;
        }
        let queue = queue && !self.world.deploying();
        if !self.selected.regiments().is_empty() {
            self.attack_mark = Some((target, Instant::now()));
            self.ui_sound(sounds::UiSound::Attack);
            self.voice_line(VoiceLine::Order);
        }
        self.human_orders.extend(
            self.selected
                .regiments()
                .iter()
                .map(|&regiment| PlayerCommand {
                    player: self.sandbox.side,
                    command: gc_sim::Command::of_step(
                        regiment,
                        gc_sim::orders::Step::Attack { target },
                        queue,
                    ),
                }),
        );
    }

    /// Send the selection to attack the building `structure`.
    pub(crate) fn issue_siege(&mut self, structure: StructureHandle) {
        if self.all_routing() {
            return;
        }
        if !self.selected.regiments().is_empty() {
            self.ui_sound(sounds::UiSound::Attack);
            self.voice_line(VoiceLine::Order);
        }
        self.human_orders.extend(
            self.selected
                .regiments()
                .iter()
                .map(|&regiment| PlayerCommand {
                    player: self.sandbox.side,
                    command: gc_sim::Command::AttackStructure {
                        regiment,
                        structure,
                    },
                }),
        );
    }

    /// Fill `self.group` with the selection as group orders see it, each
    /// regiment with its place in an arranged army.
    pub(crate) fn fill_group(&mut self) {
        let regiments = &self.world.regiments;
        self.selected.retain(|&h| regiments.get(h).is_some());
        let selected = std::mem::take(&mut self.selected);
        self.fill_group_with(selected.regiments());
        self.selected = selected;
    }

    /// Fill `self.group` with the living of `regiments`, as
    /// [`Self::fill_group`] does with the selection.
    pub(crate) fn fill_group_with(&mut self, regiments: &[RegimentHandle]) {
        self.group.clear();
        for &h in regiments {
            let Some(r) = self.world.regiments.get(h) else {
                continue;
            };
            let mut m = GroupMember::of(&r, &self.world.units()[r.unit as usize]);
            if let Some(&role) = self.units.roles.get(r.unit as usize) {
                m.role = role;
            }
            self.group.push(m);
        }
    }

    /// Expand a group order for the current selection into
    /// `self.group_commands` (one move per regiment), arranged in the
    /// chosen army shape.
    pub(crate) fn plan_order(&mut self, mut order: GroupOrder) {
        self.fill_group();
        self.group_commands.clear();
        self.army_plan = None;
        // Alt on a dragged line draws it deep: the drag is the front, every
        // regiment keeps its frontage and those that don't fit stand behind
        // (one regiment alone just goes there, as it stands).
        let deep = self.input.alt && order.width.is_some();
        if deep && self.group.len() < 2 {
            order.width = None;
        }
        // An army keeps its own shape, unless drawn deep.
        let army = (!deep).then(|| self.army_selected()).flatten();
        if let Some(n) = army
            && let Some(mut a) = self.armies[n].clone()
        {
            a.order(&mut self.group, order, &mut self.group_commands);
            self.army_plan = Some((n, a));
        } else {
            let how = if deep {
                gc_sim::arrange::Arrangement::Preset(gc_sim::arrange::Preset::Deep)
            } else {
                self.army_shapes.arrangement()
            };
            gc_sim::arrange::arranged_move(&mut self.group, order, how, &mut self.group_commands);
        }
        battle::shift_into_zone(&self.world, self.sandbox.side, &mut self.group_commands);
    }

    /// The plates of orders given in the last moments, fading out, and for
    /// any whose regiment has no route yet (the order is still on its way
    /// through the lockstep) a dotted line straight to it.
    pub(crate) fn push_order_marks(&mut self) {
        self.order_marks.retain(|m| m.at.elapsed() < ORDER_MARK);
        let mut dots = 0;
        for i in 0..self.order_marks.len() {
            let m = &self.order_marks[i];
            let fade = 1.0 - m.at.elapsed().as_secs_f32() / ORDER_MARK.as_secs_f32();
            let [r, g, b] = m.color;
            let color = [r, g, b, (160.0 * fade) as u8];
            // The route that ends at the mark is the sim's answer; until
            // then a straight line stands in for it.
            let routed = (self.world.brigade(m.regiment).is_some()
                || !self.world.route(m.regiment).is_empty())
                && (self.world.goal(m.regiment))
                    .is_some_and(|p| from_fx_vec(p).distance(m.target) < ORDER_ROUTED_TILES);
            let line = (!m.queued && !routed)
                .then(|| self.world.regiments.get(m.regiment))
                .flatten()
                .map(|r| drawn_position(&self.prev_positions, self.alpha, &r));
            let (target, facing, size) = (m.target, m.facing, m.size);
            self.instances.push(BoxInstance {
                pos: target.to_array(),
                facing: facing.to_array(),
                size: [size[0], PLATE_HEIGHT, size[1]],
                color,
                lift: 0.0,
            });
            if let Some(from) = line
                && !push_dots(&mut self.instances, from, target, color, &mut dots)
            {
                return;
            }
        }
    }

    /// Ghost plates where each regiment of a planned order will stand.
    pub(crate) fn push_order_preview(&mut self) {
        let [cr, cg, cb] = color_of(&self.parties, self.sandbox.side);
        for c in &self.group_commands {
            let gc_sim::Command::MoveTo {
                regiment,
                target,
                facing,
                files,
                ..
            } = *c
            else {
                continue;
            };
            let Some(r) = self.world.regiments.get(regiment) else {
                continue;
            };
            let [width, depth] = self.plate_size(&r, files);
            self.instances.push(BoxInstance {
                pos: from_fx_vec(target).to_array(),
                facing: angle_vec(facing.unwrap_or(r.facing)).to_array(),
                size: [width, PLATE_HEIGHT, depth],
                color: [cr / 2, cg / 2, cb / 2, 160],
                lift: 0.0,
            });
        }
    }

    /// The line order a right-drag in progress describes, once it is long
    /// enough to be a drag rather than a click.
    pub(crate) fn drag_order(&self) -> Option<GroupOrder> {
        if self.road_drawn() {
            return None;
        }
        let (_, start) = self.input.right_down?;
        let end = self.ground_under_cursor()?;
        let line = end - start;
        if line.length() < MIN_LINE_TILES {
            return None;
        }
        // Face away from the camera's side: dragging left to right faces up the screen.
        let facing = Vec2::new(line.y, -line.x);
        Some(GroupOrder {
            target: fx_vec((start + end) * 0.5),
            facing: Some(gc_fixed::Angle::of_vec(fx_vec(facing))),
            width: Some(to_fx(line.length())),
            brigade: 0,
        })
    }

    /// Whether everything selected is routing, and so takes no order: says
    /// so if it is.
    fn all_routing(&mut self) -> bool {
        let mut selected = (self.selected.regiments().iter())
            .filter_map(|&h| self.world.regiments.get(h))
            .peekable();
        let all = selected.peek().is_some() && selected.all(|r| r.morale.broken());
        if all {
            self.refuse("Routing: they take no orders until they rally".into());
        }
        all
    }

    /// R (or F): the selection's next formation, Line, Tight, Loose, then Shield
    /// wall when any of them carry shields. Regiments without shields form
    /// Tight instead of a shield wall.
    pub(crate) fn cycle_formation(&mut self) {
        let focused = self.focused();
        let regiments = &self.world.regiments;
        let units = self.world.units();
        let tick = self.world.tick_count();
        // Regiments locked in melee or running can't re-form.
        let ready = || {
            self.selected
                .regiments()
                .iter()
                .filter_map(|&h| regiments.get(h))
                .filter(|r| !r.engaged && !r.morale.broken())
        };
        let Some(first) = ready().next() else {
            if !self.selected.regiments().is_empty() {
                self.refuse("Locked in melee or routing: no new formation".into());
            }
            return;
        };
        let shielded = |r: &gc_sim::RegimentView| units[r.unit as usize].shield;
        // Cycle on from what F just ordered for this selection (its orders
        // may not have landed yet), else from where it stands now: a shield
        // regiment's formation, since the rest stand in Tight for its wall;
        // of the type in focus, as the grid shows.
        let current = match &self.formation_pick {
            Some((selection, f, at))
                if **selection == *self.selected.regiments() && tick < at + 40 =>
            {
                *f
            }
            _ => {
                let shown = || ready().filter(|r| focused.contains(&r.handle));
                (shown().find(shielded).or_else(|| shown().next()))
                    .unwrap_or(first)
                    .formation
            }
        };
        let wedges = |r: &gc_sim::RegimentView| units[r.unit as usize].can_wedge();
        let next = match current {
            Formation::Line => Formation::Tight,
            Formation::Tight => Formation::Loose,
            Formation::Loose if ready().any(|r| shielded(&r)) => Formation::ShieldWall,
            Formation::Loose | Formation::ShieldWall => Formation::Column,
            Formation::Column if ready().any(|r| wedges(&r)) => Formation::Wedge,
            Formation::Column | Formation::Wedge => Formation::Line,
        };
        let mut closed_up = false;
        for r in ready() {
            // Regiments without shields close up instead, and those that
            // can't form a wedge stay in column.
            let formation = if units[r.unit as usize].can_form(next) {
                next
            } else if next == Formation::Wedge {
                Formation::Column
            } else {
                closed_up = true;
                Formation::Tight
            };
            self.human_orders.push(PlayerCommand {
                player: self.sandbox.side,
                command: gc_sim::Command::SetFormation {
                    regiment: r.handle,
                    formation,
                },
            });
        }
        self.formation_pick = Some((self.selected.regiments().to_vec(), next, tick));
        self.ui_sound(sounds::UiSound::Move);
        let note = if closed_up {
            " (Tight for those without shields)"
        } else {
            ""
        };
        self.tell(format!("{}{note}: {}", next.name(), formation_hint(next)));
    }

    /// Keep the army shapes and the choice in the player's folder;
    /// `durable` for a newly saved shape.
    fn keep_army_shapes(&self, durable: bool) {
        if let Some(path) = army_shape::shapes_path() {
            self.army_shapes.store(&path, durable);
        }
    }

    /// Say which army shape group orders take now.
    fn say_army_shape(&mut self) {
        let choice = self.army_shapes.choice;
        self.ui_sound(sounds::UiSound::Select);
        self.tell(format!("Army shape: {}. {}", choice.label(), choice.tip()));
    }

    /// O: the next army shape, the presets and then your own.
    pub(crate) fn cycle_army_shape(&mut self) {
        self.army_shapes.choice = self.army_shapes.next();
        self.keep_army_shapes(false);
        self.say_army_shape();
    }

    /// A chip of the selection panel: take the army shape it names.
    pub(crate) fn pick_army_shape(&mut self, chip: usize) {
        if let Some(&choice) = self.army_shapes.chips().get(chip) {
            self.army_shapes.choice = choice;
            self.keep_army_shapes(false);
            self.say_army_shape();
        }
    }

    /// Shift+O: keep the shape the selected regiments stand in, as one of
    /// your own, and use it from now on.
    pub(crate) fn save_army_shape(&mut self) {
        // A replay's regiments stand where their player put them, not you.
        if self.watching.is_some() {
            self.refuse("That is off while you watch a replay.".into());
            return;
        }
        self.fill_group();
        let Some(shape) = Shape::capture(&self.group) else {
            self.refuse("Select two or more regiments to save their shape.".into());
            return;
        };
        let full = self.army_shapes.saved.iter().all(Option::is_some);
        self.army_shapes.save(shape);
        self.keep_army_shapes(true);
        self.ui_sound(sounds::UiSound::Select);
        let name = self.army_shapes.choice.label();
        self.tell(if full {
            format!("Saved as {name}, in place of the old one.")
        } else {
            format!("Saved as {name}.")
        });
    }

    /// Z: set the selection's spears and pikes (those of the type in focus,
    /// if one is) against a charge, or, if they all stand braced already,
    /// lift them. Only regiments with long weapons out of the fight can
    /// brace. Those that shoot skirmish instead (see
    /// [`Self::toggle_skirmish`]).
    pub(crate) fn toggle_brace(&mut self) {
        let units = self.world.units();
        let spears: Vec<_> = self
            .focused()
            .iter()
            .filter_map(|&h| self.world.regiments.get(h))
            .filter(|r| units[r.unit as usize].reach && !r.morale.broken())
            .collect();
        let skirmished = self.toggle_skirmish();
        if spears.is_empty() {
            if !skirmished {
                self.refuse(
                    "Only spears and pikes can brace, and only regiments that shoot skirmish"
                        .into(),
                );
            }
            return;
        }
        // Set any that can be set; once none can, lift those that are.
        let settable = |r: &&gc_sim::RegimentView| !r.braced && !r.engaged && !r.falling_back;
        let on = spears.iter().any(|r| settable(&r));
        let ready: Vec<_> = spears
            .iter()
            .filter(|r| if on { settable(r) } else { r.braced })
            .map(|r| r.handle)
            .collect();
        if ready.is_empty() {
            self.refuse("Locked in melee: no time to set spears".into());
            return;
        }
        for regiment in ready {
            self.human_orders.push(PlayerCommand {
                player: self.sandbox.side,
                command: gc_sim::Command::Brace { regiment, on },
            });
        }
        self.ui_sound(sounds::UiSound::Move);
        // Z gives the bows in the selection their own order too: say so.
        let bows = if skirmished {
            "; the bows' skirmish changed too"
        } else {
            ""
        };
        self.tell(if on {
            format!("Braced: a charge into their front runs onto the points; they stand until ordered{bows}")
        } else {
            format!("Spears lifted{bows}")
        });
    }

    /// Z for the regiments that shoot, as [`Self::toggle_brace`]: keep away
    /// from melee (they step back and shoot again), or, if they all do
    /// already, stop.
    /// Returns whether there were any.
    pub(crate) fn toggle_skirmish(&mut self) -> bool {
        let units = self.world.units();
        let bows: Vec<_> = self
            .focused()
            .iter()
            .filter_map(|&h| self.world.regiments.get(h))
            .filter(|r| units[r.unit as usize].can_skirmish() && !r.morale.broken())
            .collect();
        if bows.is_empty() {
            return false;
        }
        let on = bows.iter().any(|r| !r.skirmish);
        for r in bows.iter().filter(|r| r.skirmish != on) {
            self.human_orders.push(PlayerCommand {
                player: self.sandbox.side,
                command: gc_sim::Command::Skirmish {
                    regiment: r.handle,
                    on,
                },
            });
        }
        self.ui_sound(sounds::UiSound::Move);
        self.tell(if on {
            "Skirmishing: they step back from melee that comes near, then turn and shoot again"
                .into()
        } else {
            "Skirmish off: they stand their ground".into()
        });
        true
    }

    /// S: the selection stands fast, or, if it all does already, stands
    /// down.
    pub(crate) fn toggle_hold(&mut self) {
        let mine: Vec<_> = self
            .selected
            .regiments()
            .iter()
            .filter_map(|&h| self.world.regiments.get(h))
            .filter(|r| !r.morale.broken() && !r.falling_back)
            .collect();
        if mine.is_empty() {
            if !self.selected.regiments().is_empty() {
                self.refuse("Routing or falling back: they won't stand".into());
            }
            return;
        }
        let on = mine.iter().any(|r| !r.hold);
        for r in mine.iter().filter(|r| r.hold != on) {
            self.human_orders.push(PlayerCommand {
                player: self.sandbox.side,
                command: gc_sim::Command::Hold {
                    regiment: r.handle,
                    on,
                },
            });
        }
        self.ui_sound(sounds::UiSound::Move);
        self.tell(if on {
            "Standing fast: they fight only what reaches them and give ground grudgingly; any order lifts it".into()
        } else {
            "Standing down".into()
        });
    }

    /// D (or a double right-click): the selection runs where it is going.
    pub(crate) fn run(&mut self) {
        if self.world.deploying() {
            self.refuse("No running until the battle begins".into());
            return;
        }
        if self.all_routing() {
            return;
        }
        let ready: Vec<_> = self
            .selected
            .regiments()
            .iter()
            .filter_map(|&h| self.world.regiments.get(h))
            .filter(|r| {
                !r.morale.broken()
                    && !r.engaged
                    && !r.running
                    && !r.winded
                    && !matches!(r.formation, Formation::ShieldWall | Formation::Column)
            })
            .map(|r| r.handle)
            .collect();
        if ready.is_empty() {
            self.refuse("Winded, fighting, in a shield wall or a column: no running".into());
            return;
        }
        for regiment in ready {
            self.human_orders.push(PlayerCommand {
                player: self.sandbox.side,
                command: gc_sim::Command::Run { regiment },
            });
        }
        self.ui_sound(sounds::UiSound::Move);
        self.tell("At the run: half again as fast for up to 8 s, then winded for 10 s".into());
    }

    /// E: set the woods beside each selected regiment alight (the sim
    /// refuses those with none in reach; docs/32-changing-land.md).
    pub(crate) fn burn_woods(&mut self) {
        if self.world.deploying() {
            self.refuse("Fire can't be set until the battle begins".into());
            return;
        }
        if !self.world.weather_lets_fire() {
            self.refuse("Too wet to burn: the ground must dry first".into());
            return;
        }
        let before = self.human_orders.len();
        for &regiment in self.selected.regiments() {
            if self.world.regiments.owner(regiment).is_some() {
                self.human_orders.push(PlayerCommand {
                    player: self.sandbox.side,
                    command: gc_sim::Command::Burn { regiment },
                });
            }
        }
        if self.human_orders.len() == before {
            return;
        }
        self.ui_sound(sounds::UiSound::Move);
        self.tell(
            "Burning the woods, or a jam against a bridge, beside them, where there are any: fire spreads with the wind".into(),
        );
    }

    /// X: light the selection's torches, or, if they all burn already, put
    /// them out. They burn only in the dark (docs/32-changing-land.md).
    pub(crate) fn toggle_torches(&mut self) {
        let mine: Vec<_> = self
            .selected
            .regiments()
            .iter()
            .filter_map(|&h| self.world.regiments.get(h))
            .collect();
        if mine.is_empty() {
            return;
        }
        let lit = mine.iter().any(|r| !r.torches);
        for r in mine.iter().filter(|r| r.torches != lit) {
            self.human_orders.push(PlayerCommand {
                player: self.sandbox.side,
                command: gc_sim::Command::Torches {
                    regiment: r.handle,
                    lit,
                },
            });
        }
        self.ui_sound(sounds::UiSound::Move);
        let dark = self.world.air().dark;
        self.tell(match (lit, dark) {
            (true, true) => "Torches lit: they see further and can't be ambushed, but are seen and shot from afar".into(),
            (true, false) => "Torches ready: they burn once it is dark".into(),
            (false, _) => "Torches out: hidden in the dark again".into(),
        });
    }

    /// The selected regiments (those of the type in focus, if one is) that
    /// may plant stakes now, each with the stakes of its faction's to plant.
    pub(crate) fn plantable(&self) -> Vec<(RegimentHandle, gc_sim::BuildingId)> {
        self.focused()
            .iter()
            .filter_map(|&h| {
                let unit = self.world.regiments.get(h)?.unit;
                let faction = self.data.conquest_units.get(usize::from(unit))?.faction();
                let stakes = self.buildings.stakes_of(faction)?;
                self.world.plant_check(h, stakes).ok().map(|()| (h, stakes))
            })
            .collect()
    }

    /// C in Conquest: the selection's spearmen and archers halt, and after
    /// ten seconds a free line of stakes goes up a tile in front of them.
    pub(crate) fn plant_stakes(&mut self) {
        if !self.conquest_match() {
            return;
        }
        let ready = self.plantable();
        if ready.is_empty() {
            self.refuse("Only spearmen and archers out of the fight can plant stakes".into());
            return;
        }
        for (regiment, building) in ready {
            self.human_orders.push(PlayerCommand {
                player: self.sandbox.side,
                command: gc_sim::Command::PlantStakes { regiment, building },
            });
        }
        self.ui_sound(sounds::UiSound::Move);
        self.tell(
            "Planting stakes: they stand for ten seconds, then a free line goes up in front. Moving or fighting calls it off"
                .into(),
        );
    }

    /// V: the selection pulls back out of its fights in good order.
    pub(crate) fn fall_back(&mut self) {
        let ready: Vec<_> = self
            .selected
            .regiments()
            .iter()
            .filter_map(|&h| self.world.regiments.get(h))
            .filter(|r| !r.morale.broken() && !r.falling_back)
            .map(|r| r.handle)
            .collect();
        if ready.is_empty() {
            if !self.selected.regiments().is_empty() {
                self.refuse("Routing or already falling back".into());
            }
            return;
        }
        for regiment in ready {
            self.human_orders.push(PlayerCommand {
                player: self.sandbox.side,
                command: gc_sim::Command::FallBack { regiment },
            });
        }
        self.ui_sound(sounds::UiSound::Move);
        self.tell(
            "Falling back: they back away facing the enemy, who gets one parting blow".into(),
        );
    }
}
