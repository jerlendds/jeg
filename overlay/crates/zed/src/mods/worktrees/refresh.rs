//! Record the last native scan at interval boundaries, never per redraw.
#[derive(Default)]
pub(crate) struct Quiet<T> {
    last: Option<T>,
}

impl<T: PartialEq> Quiet<T> {
    pub fn tick(&mut self, scan: T) -> bool {
        self.last.replace(scan).as_ref() == self.last.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_bursts_suppress_the_fallback_until_quiet() {
        let mut state = Quiet::default();
        assert!(!state.tick(vec![(1, 9)]));
        assert!(!state.tick(vec![(1, 33)]));
        assert!(state.tick(vec![(1, 33)]));
        assert!(!state.tick(vec![(2, 33)]));
        assert!(state.tick(vec![(2, 33)]));
        // A remounted panel receives fresh GPUI keyed state.
        assert!(!Quiet::default().tick(vec![(2, 33)]));
    }
}
