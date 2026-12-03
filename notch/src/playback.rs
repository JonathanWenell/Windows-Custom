use std::{
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
#[derive(Clone, Debug)]
pub struct Request {
    pub id: u64,
    pub source: String,
    pub action: &'static str,
    pub position: f64,
}
pub type Operation = Box<dyn FnMut(bool) -> Option<bool>>;
pub trait Backend {
    fn dispatch(&mut self, request: &Request) -> Option<Operation>;
}
impl Backend for crate::platform::Player {
    fn dispatch(&mut self, r: &Request) -> Option<Operation> {
        self.dispatch(&r.source, r.action, r.position)
    }
}
pub fn run(
    mut backend: impl Backend,
    rx: Receiver<Request>,
    mut result: impl FnMut(Request, bool),
) {
    let mut pending: Vec<(Request, Operation, Instant)> = Vec::new();
    loop {
        match rx.recv_timeout(if pending.is_empty() {
            Duration::from_millis(250)
        } else {
            Duration::from_millis(8)
        }) {
            Ok(r) => {
                if r.action == "stop-worker" {
                    break;
                }
                if pending.len() >= 32 {
                    result(r, false);
                } else if let Some(op) = backend.dispatch(&r) {
                    pending.push((r, op, Instant::now()));
                } else {
                    result(r, false);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => {}
        }
        let mut i = 0;
        while i < pending.len() {
            let cancel = pending[i].2.elapsed() > Duration::from_secs(2);
            if let Some(ok) = (pending[i].1)(cancel) {
                let (r, _, _) = pending.remove(i);
                result(r, ok);
            } else {
                i += 1;
            }
        }
    }
    for (_, mut op, _) in pending {
        op(true);
    }
}
#[derive(Default)]
pub struct Feedback {
    sequence: u64,
    pending: Option<(u64, String, bool, Instant)>,
    confirmed: bool,
    acknowledged: bool,
}
impl Feedback {
    pub fn begin(
        &mut self,
        source: &str,
        current: bool,
        action: &'static str,
        now: Instant,
    ) -> (u64, &'static str) {
        self.sequence += 1;
        let native = if action == "play" {
            self.acknowledged = false;
            self.confirmed = if self.pending.is_some() {
                self.confirmed
            } else {
                current
            };
            let target = !current;
            self.pending = Some((
                self.sequence,
                source.into(),
                target,
                now + Duration::from_secs(2),
            ));
            if target { "resume" } else { "pause" }
        } else {
            action
        };
        (self.sequence, native)
    }
    pub fn reconcile(&mut self, media: &mut crate::model::Media, now: Instant) {
        self.confirmed = media.playing;
        if let Some((_, source, target, until)) = &self.pending {
            if source != &media.source_id
                || (self.acknowledged && media.playing == *target)
                || now >= *until
            {
                self.pending = None;
            } else {
                media.playing = *target;
            }
        }
    }
    pub fn finish(&mut self, id: u64, ok: bool, media: &mut crate::model::Media) -> bool {
        if self.pending.as_ref().is_some_and(|p| p.0 == id) {
            self.acknowledged = ok;
            if !ok {
                self.pending = None;
                media.playing = self.confirmed;
            }
        }
        id == self.sequence
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    struct Fake(Arc<Mutex<Vec<&'static str>>>);
    impl Backend for Fake {
        fn dispatch(&mut self, r: &Request) -> Option<Operation> {
            self.0.lock().unwrap().push(r.action);
            let start = Instant::now();
            Some(Box::new(move |cancel| {
                if cancel {
                    Some(false)
                } else if start.elapsed() > Duration::from_millis(70) {
                    Some(true)
                } else {
                    None
                }
            }))
        }
    }
    #[test]
    fn rapid_commands_are_dispatched_before_the_previous_async_request_completes() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (tx, rx) = mpsc::channel();
        let (done, events) = mpsc::channel();
        let copy = seen.clone();
        let join = std::thread::spawn(move || {
            run(Fake(copy), rx, |r, ok| {
                done.send((r.id, ok)).unwrap();
            })
        });
        for (id, action) in [(1, "next"), (2, "next"), (3, "pause")] {
            tx.send(Request {
                id,
                source: "fixture".into(),
                action,
                position: 0.,
            })
            .unwrap();
        }
        let first = events.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(first.1);
        assert_eq!(*seen.lock().unwrap(), vec!["next", "next", "pause"]);
        drop(tx);
        join.join().unwrap();
    }
    #[test]
    fn stale_failures_cannot_reverse_a_newer_toggle_and_rejected_commands_restore_real_state() {
        let mut f = Feedback::default();
        let now = Instant::now();
        let (a, action) = f.begin("app", false, "play", now);
        assert_eq!(action, "resume");
        let (b, action) = f.begin("app", true, "play", now);
        assert_eq!(action, "pause");
        let mut m = crate::model::Media::default();
        m.source_id = "app".into();
        f.finish(a, false, &mut m);
        assert!(f.pending.is_some());
        m.playing = true;
        f.finish(b, false, &mut m);
        assert!(!m.playing);
    }
}
