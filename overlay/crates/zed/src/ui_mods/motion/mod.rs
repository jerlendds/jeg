//! Motion lives on the cached element tree. GPUI samples it during layout,
//! before computing hitboxes, and owns the wakeups for mounted elements.
use anyhow::{Result, ensure};
use gpui::{
    Animation, AnimationExt, AnyElement, IntoElement, ParentElement, SharedString, Styled, px,
};
use serde::Deserialize;
use std::{sync::Arc, time::Duration};

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Property {
    Opacity,
    W,
    H,
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    property: Property,
    from: f32,
    to: f32,
    ms: u64,
}

impl Range {
    fn apply<E: Styled>(self, element: E, phase: f32) -> E {
        let value = self.from + (self.to - self.from) * phase;
        match self.property {
            Property::Opacity => element.opacity(value),
            Property::W => element.w(px(value)),
            Property::H => element.h(px(value)),
            Property::Left => element.left(px(value)),
            Property::Right => element.right(px(value)),
            Property::Top => element.top(px(value)),
            Property::Bottom => element.bottom(px(value)),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Motion {
    Frames { frames: Arc<Vec<String>>, ms: u64 },
    Spin { seconds: u64 },
    Loop(Range),
    Transition(Range),
}

impl Motion {
    pub fn validate(&self, icon: bool) -> Result<()> {
        match self {
            Self::Frames { frames, ms } => ensure!(
                (2..=128).contains(&frames.len())
                    && frames.iter().all(|s| s.len() <= 4096)
                    && (16..=60000).contains(ms),
                "Invalid text frames or frame interval"
            ),
            Self::Spin { seconds } => ensure!(
                icon && (1..=60).contains(seconds),
                "Spin needs an icon and a period of 1–60 seconds"
            ),
            Self::Loop(range) | Self::Transition(range) => {
                let bounds = match range.property {
                    Property::Opacity => 0.0..=1.0,
                    Property::W | Property::H => 0.0..=10000.0,
                    _ => -10000.0..=10000.0,
                };
                ensure!(
                    bounds.contains(&range.from)
                        && bounds.contains(&range.to)
                        && (16..=60000).contains(&range.ms),
                    "Invalid motion range or duration"
                );
            }
        }
        Ok(())
    }
}

pub struct Playback<'a> {
    pub motion: Option<&'a Motion>,
    pub active: bool,
    pub generation: u64,
    pub index: usize,
    pub key: &'a str,
}

impl Playback<'_> {
    pub fn spin(&self) -> Option<u64> {
        match self.motion {
            Some(Motion::Spin { seconds }) if self.active => Some(*seconds),
            _ => None,
        }
    }

    pub fn wrap<E: Styled + ParentElement + IntoElement + 'static>(
        &self,
        element: E,
    ) -> AnyElement {
        let id = || format!("motion/{}/{}/{}", self.generation, self.index, self.key);
        match self.motion {
            Some(Motion::Frames { frames, ms }) => {
                if !self.active {
                    return element
                        .child(SharedString::from(frames[0].clone()))
                        .into_any_element();
                }
                let frames = frames.clone();
                let count = frames.len();
                let animation = Animation::new(Duration::from_millis(ms * count as u64))
                    .repeat()
                    .with_steps(count);
                element
                    .with_animation(
                        SharedString::from(id()),
                        animation,
                        move |element, phase| {
                            let index = ((phase * count as f32).round() as usize).min(count - 1);
                            element.child(SharedString::from(frames[index].clone()))
                        },
                    )
                    .into_any_element()
            }
            Some(motion @ (Motion::Loop(range) | Motion::Transition(range))) => {
                let range = *range;
                let repeat = matches!(motion, Motion::Loop(_));
                if !self.active {
                    return range
                        .apply(element, if repeat { 0. } else { 1. })
                        .into_any_element();
                }
                let mut animation = Animation::new(Duration::from_millis(range.ms));
                if repeat {
                    animation = animation.repeat().with_easing(gpui::bounce(gpui::linear));
                }
                let id = SharedString::from(format!("{}/{repeat}/{range:?}", id()));
                element
                    .with_animation(id, animation, move |element, phase| {
                        range.apply(element, phase)
                    })
                    .into_any_element()
            }
            _ => element.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests;
