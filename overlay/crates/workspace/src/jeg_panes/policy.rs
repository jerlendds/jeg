//! Where directions and drops lead. Plain geometry, without the workspace.
use crate::{Member, Pane, PaneAxis, SplitDirection};
use gpui::{Along as _, Axis, Bounds, Entity, Pixels, Point, px};
use std::cmp::Reverse;

/// Edges this close count as the same edge.
const EPSILON: f32 = 1.;

#[derive(Clone, Debug)]
pub(super) struct Region<T> {
    pub id: T,
    pub bounds: Bounds<Pixels>,
}

/// The region to reach from `from`: of those along the nearest edge, the most
/// recent one, then the one sharing most of the edge, then the first in order.
/// `recency` is lower for a more recent region.
pub(super) fn neighbor<'a, T>(
    from: Bounds<Pixels>,
    regions: &'a [Region<T>],
    direction: SplitDirection,
    recency: impl Fn(&T) -> Option<usize>,
) -> Option<&'a T> {
    let across = direction.axis().invert();
    let edge = direction.edge(from);
    let reachable: Vec<_> = regions
        .iter()
        .filter_map(|region| {
            let near = direction.opposite().edge(region.bounds);
            let distance = if direction.increasing() {
                near - edge
            } else {
                edge - near
            };
            let end = |bounds: &Bounds<Pixels>| bounds.bottom_right().along(across);
            let overlap = end(&from).min(end(&region.bounds))
                - from
                    .origin
                    .along(across)
                    .max(region.bounds.origin.along(across));
            (distance >= px(-EPSILON) && overlap > px(EPSILON))
                .then_some((region, distance, overlap))
        })
        .collect();
    let nearest = reachable
        .iter()
        .map(|(_, distance, _)| *distance)
        .reduce(Pixels::min)?;
    reachable
        .into_iter()
        .filter(|(_, distance, _)| *distance <= nearest + px(EPSILON))
        .min_by_key(|(region, _, overlap)| {
            (
                recency(&region.id).unwrap_or(usize::MAX),
                Reverse(*overlap),
                region.bounds.origin.y,
                region.bounds.origin.x,
            )
        })
        .map(|(region, ..)| &region.id)
}

/// What dropping a pane at a point of another pane does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Zone {
    Swap,
    Beside(SplitDirection),
}

/// `edge` is the share of the shorter side that counts as an edge.
pub(super) fn zone(bounds: Bounds<Pixels>, pointer: Point<Pixels>, edge: f32) -> Zone {
    let depth = bounds.size.width.min(bounds.size.height) * edge;
    SplitDirection::all()
        .into_iter()
        .map(|side| {
            let pointer = pointer.along(side.axis());
            ((side.edge(bounds) - pointer).abs(), side)
        })
        .filter(|(distance, _)| *distance < depth)
        .min_by_key(|(distance, _)| *distance)
        .map_or(Zone::Swap, |(_, side)| Zone::Beside(side))
}

/// Last laid-out bounds of each pane. Empty for a group with a single pane.
pub(super) fn collect_bounds(member: &Member, regions: &mut Vec<Region<Entity<Pane>>>) {
    let Member::Axis(axis) = member else { return };
    let bounds = axis.bounding_boxes.lock().clone();
    // Out of date between a split and the next frame.
    if bounds.len() != axis.members.len() {
        return;
    }
    for (member, bounds) in axis.members.iter().zip(bounds) {
        match (member, bounds) {
            (Member::Pane(pane), Some(bounds)) => regions.push(Region {
                id: pane.clone(),
                bounds,
            }),
            (member, _) => collect_bounds(member, regions),
        }
    }
}

/// Whether the nearest border along `axis` comes after the pane. A pane at the
/// end of its row or column only has one before it.
pub(super) fn has_border_after(member: &Member, pane: &Entity<Pane>, axis: Axis) -> Option<bool> {
    let Member::Axis(PaneAxis {
        axis: along,
        members,
        ..
    }) = member
    else {
        return None;
    };
    let index = members
        .iter()
        .position(|member| member.contains_pane(pane))?;
    has_border_after(&members[index], pane, axis)
        .or_else(|| (*along == axis).then_some(index + 1 < members.len()))
}
