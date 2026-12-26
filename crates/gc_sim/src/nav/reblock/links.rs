//! Portals and the links between them, made again where the ground changed.

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use crate::nav::{Grid, Search};

/// Each node's place in its sector's list, from a graph's sector lists.
pub(in crate::nav) fn places(sector_first: &[u32], sector_nodes: &[u32], nodes: usize) -> Vec<u32> {
    let mut place = vec![0; nodes];
    for w in sector_first.windows(2) {
        for (k, &n) in sector_nodes[w[0] as usize..w[1] as usize]
            .iter()
            .enumerate()
        {
            place[n as usize] = k as u32;
        }
    }
    place
}

/// The portals on the sector edges a change may have moved any on, as they
/// are to be (see [`Grid::moving`]).
pub(in crate::nav) struct Moving {
    /// The edges, in order, and each one's stretch of `pairs`.
    edges: Vec<(usize, Range<usize>)>,
    pairs: Vec<(u32, u32)>,
}

impl Moving {
    /// The portals on edge `e`, if it is one of them.
    pub(in crate::nav) fn on(&self, e: usize) -> Option<&[(u32, u32)]> {
        let k = self.edges.binary_search_by_key(&e, |&(e, _)| e).ok()?;
        Some(&self.pairs[self.edges[k].1.clone()])
    }
}

/// The node facing node `u` across its sector's edge: nodes come in pairs.
pub(in crate::nav) fn partner(u: usize) -> u32 {
    u as u32 ^ 1
}

/// The portal graph as it stood before a change.
pub(in crate::nav) struct OldGraph {
    pub(in crate::nav) node_cell: Vec<u32>,
    pub(in crate::nav) pair_first: Vec<u32>,
    sector_first: Vec<u32>,
    sector_nodes: Vec<u32>,
    edge_first: Vec<u32>,
    edge_to: Vec<u32>,
    edge_cost: Vec<u32>,
    /// Each node's place in its sector's list.
    place: Vec<u32>,
}

impl OldGraph {
    /// The grid's portal graph, leaving it empty for placing again.
    fn take(grid: &mut Grid) -> OldGraph {
        let sector_first = core::mem::take(&mut grid.sector_first);
        let sector_nodes = core::mem::take(&mut grid.sector_nodes);
        let node_cell = core::mem::take(&mut grid.node_cell);
        OldGraph {
            place: places(&sector_first, &sector_nodes, node_cell.len()),
            node_cell,
            pair_first: core::mem::take(&mut grid.pair_first),
            sector_first,
            sector_nodes,
            edge_first: core::mem::take(&mut grid.edge_first),
            edge_to: core::mem::take(&mut grid.edge_to),
            edge_cost: core::mem::take(&mut grid.edge_cost),
        }
    }

    /// The grid's portal graph, leaving the grid its nodes but not their
    /// links.
    fn of(grid: &mut Grid) -> OldGraph {
        let old = OldGraph::take(grid);
        grid.sector_first.clone_from(&old.sector_first);
        grid.sector_nodes.clone_from(&old.sector_nodes);
        grid.node_cell.clone_from(&old.node_cell);
        grid.pair_first.clone_from(&old.pair_first);
        old
    }

    /// The nodes of sector `s`, in order.
    fn nodes_in(&self, s: usize) -> &[u32] {
        &self.sector_nodes[self.sector_first[s] as usize..self.sector_first[s + 1] as usize]
    }

    fn cells_of(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        self.nodes_in(s).iter().map(|&n| self.node_cell[n as usize])
    }
}

impl Grid {
    /// Bring the portals and links up to date after the cells of the boxes
    /// `changed` were shut or opened ([`Grid::ground_changed`]), linking the
    /// sectors marked `dirty` again: searching in `search`'s room and
    /// leaving it room for searches over the new graph.
    pub(super) fn link_changed(
        &mut self,
        mut dirty: Vec<bool>,
        changed: &[[i32; 4]],
        search: &mut Search,
    ) {
        if !dirty.contains(&true) {
            return;
        }
        let moving = self.moving(changed);
        // Most changes leave every edge as many portals as it had, if not
        // on the same cells: then every node keeps its number, and only the
        // moved ones' cells are written.
        let alike = (moving.edges.iter()).all(|&(e, ref now)| {
            (self.pair_first[e + 1] - self.pair_first[e]) as usize == now.len()
        });
        let mut old = None;
        if alike {
            for &(e, ref now) in &moving.edges {
                let first = 2 * self.pair_first[e] as usize;
                for (k, &(a, b)) in now.clone().zip(&moving.pairs[now.clone()]) {
                    let n = first + 2 * (k - now.start);
                    if self.node_cell[n..n + 2] != [a, b] {
                        // A sector whose portals moved is linked again too.
                        for c in [a, b] {
                            dirty[self.sector_of(c) as usize] = true;
                        }
                        self.node_cell[n..n + 2].copy_from_slice(&[a, b]);
                    }
                }
            }
        } else {
            let was = OldGraph::take(self);
            self.place_portals(Some((&was, &moving)));
            for (s, d) in dirty.iter_mut().enumerate() {
                if !*d && !was.cells_of(s).eq(self.cells_of(s)) {
                    *d = true;
                }
            }
            old = Some(was);
        }
        let costs: Vec<Vec<u32>> = (dirty.iter().enumerate())
            .map(|(s, &d)| {
                if d {
                    self.sector_costs(search, s)
                } else {
                    Vec::new()
                }
            })
            .collect();
        if old.is_none() && self.price_links(&dirty, &costs) {
            return;
        }
        let old = old.unwrap_or_else(|| OldGraph::of(self));
        self.relink(&old, &dirty, &costs);
        self.node_room = self.node_room();
        search.fit(self);
    }

    /// The portals as they are to be on the sector edges near any of the
    /// boxes `changed` ([`Grid::round`]): portals sit where clearance is greatest, so only
    /// edges near cells whose clearance may have changed can move theirs.
    fn moving(&self, changed: &[[i32; 4]]) -> Moving {
        let mut moving = Moving {
            edges: Vec::new(),
            pairs: Vec::new(),
        };
        if changed.is_empty() {
            return moving;
        }
        let wide: Vec<[i32; 4]> = changed.iter().map(|&c| self.round(c)).collect();
        for s in 0..(self.sectors * self.sectors) as u32 {
            let (x0, y0, x1, y1) = self.sector_bounds(s);
            // The edge to the east neighbour, then the one to the south, as
            // the cells either side of it.
            let sides = [[x1 - 1, y0, x1 + 1, y1], [x0, y1 - 1, x1, y1 + 1]];
            for (k, [ex0, ey0, ex1, ey1]) in sides.into_iter().enumerate() {
                let crosses = |&[bx0, by0, bx1, by1]: &[i32; 4]| {
                    ex0 < bx1 && ex1 > bx0 && ey0 < by1 && ey1 > by0
                };
                if wide.iter().any(crosses) {
                    let first = moving.pairs.len();
                    self.edge_portals(s, k == 0, &mut moving.pairs);
                    let e = 2 * s as usize + k;
                    moving.edges.push((e, first..moving.pairs.len()));
                }
            }
        }
        moving
    }

    /// Write the links of the sectors marked `dirty` over the old ones,
    /// given what [`Grid::sector_costs`] found in each, where every node
    /// kept its number. Returns false, with some perhaps written, if a node
    /// has more or fewer links than it had: then the whole list of them must
    /// be made again.
    fn price_links(&mut self, dirty: &[bool], costs: &[Vec<u32>]) -> bool {
        let (mut to, mut cost) = (Vec::new(), Vec::new());
        for s in (0..dirty.len()).filter(|&s| dirty[s]) {
            for place in 0..self.nodes_in(s).len() {
                let u = self.nodes_in(s)[place] as usize;
                let partner = partner(u);
                to.clear();
                cost.clear();
                self.link_across(u, partner, &mut to, &mut cost);
                self.link_within(u, place as u32, &costs[s], &mut to, &mut cost);
                let links = self.edge_first[u] as usize..self.edge_first[u + 1] as usize;
                if links.len() != to.len() {
                    return false;
                }
                self.edge_to[links.clone()].copy_from_slice(&to);
                self.edge_cost[links].copy_from_slice(&cost);
                // The step across costs the same both ways, and the sector
                // beyond may not be linked again itself.
                let back = self.edge_first[partner as usize] as usize;
                self.edge_cost[back] = cost[0];
            }
        }
        true
    }

    /// The node cells of sector `s`, in order.
    fn cells_of(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        self.nodes_in(s).iter().map(|&n| self.node_cell[n as usize])
    }

    /// [`Grid::link_portals`], given what [`Grid::sector_costs`] found in the
    /// `dirty` sectors and copying the links of every other from `old`.
    fn relink(&mut self, old: &OldGraph, dirty: &[bool], costs: &[Vec<u32>]) {
        let nodes = self.node_cell.len();
        let place = places(&self.sector_first, &self.sector_nodes, nodes);
        let (mut first, mut to, mut cost) = (
            Vec::with_capacity(nodes + 1),
            Vec::with_capacity(old.edge_to.len()),
            Vec::with_capacity(old.edge_to.len()),
        );
        first.push(0);
        // Sectors whose nodes have the numbers they had.
        let kept: Vec<bool> = (0..dirty.len())
            .map(|s| !dirty[s] && self.nodes_in(s) == old.nodes_in(s))
            .collect();
        for (u, &at) in place.iter().enumerate() {
            let p = partner(u);
            let s = self.sector_of(self.node_cell[u]) as usize;
            if dirty[s] {
                self.link_across(u, p, &mut to, &mut cost);
                self.link_within(u, at, &costs[s], &mut to, &mut cost);
                first.push(to.len() as u32);
                continue;
            }
            // The same node, by its place in the sector, in the old graph;
            // its first edge was to its partner.
            let was = old.nodes_in(s)[at as usize] as usize;
            let edges = old.edge_first[was] as usize..old.edge_first[was + 1] as usize;
            let across = self.sector_of(self.node_cell[p as usize]) as usize;
            if kept[s] && kept[across] && old.edge_to[edges.start] == p {
                to.extend_from_slice(&old.edge_to[edges.clone()]);
                cost.extend_from_slice(&old.edge_cost[edges]);
            } else {
                self.link_across(u, p, &mut to, &mut cost);
                let nodes_here = self.nodes_in(s);
                for e in edges.skip(1) {
                    to.push(nodes_here[old.place[old.edge_to[e] as usize] as usize]);
                    cost.push(old.edge_cost[e]);
                }
            }
            first.push(to.len() as u32);
        }
        self.edge_first = first;
        self.edge_to = to;
        self.edge_cost = cost;
    }
}
