//! Independent read-only account checks. Loading Overview never blocks a chat.
use crate::ai::*;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
struct Job {
    rx: mpsc::Receiver<Event>,
    cancel: Arc<AtomicBool>,
    started: Instant,
}
pub struct Refreshes {
    jobs: [Option<Job>; 4],
    pub errors: [String; 4],
}
impl Default for Refreshes {
    fn default() -> Self {
        Self {
            jobs: std::array::from_fn(|_| None),
            errors: std::array::from_fn(|_| String::new()),
        }
    }
}
impl Refreshes {
    pub fn checking(&self, provider: Provider) -> bool {
        self.jobs[provider.index()].is_some()
    }
    fn spawn(
        &mut self,
        provider: Provider,
        ctx: egui::Context,
        operation: impl FnOnce(Sink) + Send + 'static,
    ) {
        if self.checking(provider) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.errors[provider.index()].clear();
        self.jobs[provider.index()] = Some(Job {
            rx,
            cancel: cancel.clone(),
            started: Instant::now(),
        });
        std::thread::Builder::new()
            .name(format!("notch-account-{}", provider.index()))
            .spawn(move || operation(Sink { tx, ctx, cancel }))
            .expect("Couldn't check AI connection");
    }
    pub fn start(&mut self, prefs: Preferences, root: std::path::PathBuf, ctx: egui::Context) {
        self.spawn(prefs.provider, ctx, move |sink| {
            let result = match prefs.provider {
                Provider::Codex | Provider::Claude => crate::ai_cli::account(&prefs, &root, &sink),
                Provider::OpenRouter | Provider::Local => {
                    crate::ai_http::account(&prefs, &root, &sink)
                }
            };
            sink.send(Event::Finished(result));
        });
    }
    pub fn poll(&mut self) -> Vec<(Provider, Event)> {
        let mut events = vec![];
        for provider in Provider::ALL {
            let index = provider.index();
            let mut done = false;
            if let Some(job) = &self.jobs[index] {
                for _ in 0..256 {
                    match job.rx.try_recv() {
                        Ok(Event::Finished(result)) => {
                            self.errors[index] = result.err().unwrap_or_default();
                            done = true;
                            break;
                        }
                        Ok(event) => events.push((provider, event)),
                        Err(mpsc::TryRecvError::Disconnected) => {
                            self.errors[index] = "The account check ended unexpectedly.".into();
                            done = true;
                            break;
                        }
                        Err(mpsc::TryRecvError::Empty) => break,
                    }
                }
                if job.started.elapsed() > Duration::from_secs(90) {
                    job.cancel.store(true, Ordering::Relaxed);
                    self.errors[index] =
                        "Account refresh timed out. The last snapshot is kept.".into();
                    done = true;
                }
            }
            if done {
                self.jobs[index] = None;
            }
        }
        events
    }
}
impl Drop for Refreshes {
    fn drop(&mut self) {
        for job in self.jobs.iter().flatten() {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parallel_read_only_checks_route_snapshots_and_isolate_errors() {
        let mut refresh = Refreshes::default();
        let ctx = egui::Context::default();
        refresh.spawn(Provider::Codex, ctx.clone(), |sink| {
            sink.send(Event::Account(Account {
                ready: Some(true),
                ..Default::default()
            }));
            sink.send(Event::Finished(Ok(())));
        });
        refresh.spawn(Provider::Claude, ctx, |sink| {
            sink.send(Event::Finished(Err("Offline".into())));
        });
        let mut events = vec![];
        for _ in 0..100 {
            events.extend(refresh.poll());
            if !refresh.checking(Provider::Codex) && !refresh.checking(Provider::Claude) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            events.iter().any(|(p, e)| *p == Provider::Codex
                && matches!(e,Event::Account(a)if a.ready==Some(true)))
        );
        assert!(refresh.errors[0].is_empty());
        assert_eq!(refresh.errors[1], "Offline");
    }
}
