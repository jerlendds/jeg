//! Tee PTY reads before Alacritty consumes private OSCs. Forward bytes unchanged.
use super::Scanner;
use crate::PtyEvent;
use alacritty_terminal::{
    event::{OnResize, WindowSize},
    tty::{ChildEvent, EventedPty, EventedReadWrite, Pty},
};
use futures::channel::mpsc::UnboundedSender;
use polling::{Event, PollMode, Poller};
use std::{
    io::{self, Read},
    sync::Arc,
};

pub(crate) struct Observed(
    pub(crate) Pty,
    pub(crate) Scanner,
    pub(crate) UnboundedSender<PtyEvent>,
);

impl Read for Observed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = self.0.reader().read(buf)?;
        self.1.feed(&buf[..count], |report| {
            let _ = self.2.unbounded_send(PtyEvent::Agent(report));
        });
        Ok(count)
    }
}

impl EventedReadWrite for Observed {
    type Reader = Self;
    type Writer = <Pty as EventedReadWrite>::Writer;
    fn reader(&mut self) -> &mut Self {
        self
    }
    fn writer(&mut self) -> &mut Self::Writer {
        self.0.writer()
    }
    unsafe fn register(&mut self, p: &Arc<Poller>, e: Event, m: PollMode) -> io::Result<()> {
        // SAFETY: The event loop owns the inner PTY throughout registration.
        unsafe { self.0.register(p, e, m) }
    }
    fn reregister(&mut self, p: &Arc<Poller>, e: Event, m: PollMode) -> io::Result<()> {
        self.0.reregister(p, e, m)
    }
    fn deregister(&mut self, p: &Arc<Poller>) -> io::Result<()> {
        self.0.deregister(p)
    }
}
impl EventedPty for Observed {
    fn next_child_event(&mut self) -> Option<ChildEvent> {
        self.0.next_child_event()
    }
}
impl OnResize for Observed {
    fn on_resize(&mut self, size: WindowSize) {
        self.0.on_resize(size);
    }
}
