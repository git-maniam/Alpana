//! Code tab analysis off the UI thread (spec "Code to canvas": debounce, parse on a worker,
//! discard stale generations).
//!
//! The UI submits the buffer text when the debounce fires, and the worker parses it. A later
//! frame takes the result and passes it to `Editor::set_source_analyzed`, so only the UI thread
//! ever changes the model. Each job carries a generation number: a newer submission, a flush or a
//! cancel makes an older result unusable.

use alp_sync::pipeline::Analysis;
use alp_sync::{Generation, KindResolver, SourceChange, Worker, WorkerResult};
use std::sync::Arc;

/// The text sent to the worker and what it made of it.
type Job = String;
type Done = (String, Analysis);

/// A finished analysis for the job that is still current.
pub struct Ready {
    /// The text that was analysed.
    pub text: String,
    /// Its analysis.
    pub analysis: Analysis,
    /// Engine revision the job was submitted at. A different revision now means the canvas
    /// changed the document in between.
    pub revision: u64,
    /// How the edit reached the buffer.
    pub change: SourceChange,
}

/// What a poll found.
pub enum Polled {
    /// Nothing new (no job, still running, or the result was stale and dropped).
    Nothing,
    /// The current job finished.
    Ready(Ready),
    /// The worker panicked on the current job.
    Failed(String),
}

struct Inflight {
    generation: Generation,
    revision: u64,
    change: SourceChange,
}

/// One analysis thread with at most one job in flight.
pub struct AnalysisWorker {
    worker: Worker<Job, Done>,
    generation: Generation,
    inflight: Option<Inflight>,
}

impl AnalysisWorker {
    /// Start the thread. `on_ready` runs on it when a current result is waiting; the UI passes
    /// `ctx.request_repaint`.
    ///
    /// # Errors
    /// The OS error if the thread cannot be spawned.
    pub fn new(
        resolver: Arc<dyn KindResolver>,
        on_ready: Box<dyn Fn() + Send + Sync>,
    ) -> std::io::Result<Self> {
        let worker = Worker::with_on_ready(
            move |text: Job| {
                let analysis = resolver.analyze(&text);
                (text, analysis)
            },
            on_ready,
        )?;
        Ok(Self {
            worker,
            generation: Generation::ZERO,
            inflight: None,
        })
    }

    /// Queue `text`; any earlier job becomes stale.
    pub fn submit(&mut self, text: String, revision: u64, change: SourceChange) {
        self.generation = self.generation.next();
        self.inflight = Some(Inflight {
            generation: self.generation,
            revision,
            change,
        });
        self.worker.submit(self.generation, text);
    }

    /// Whether a job has been submitted and not yet taken or cancelled.
    pub fn pending(&self) -> bool {
        self.inflight.is_some()
    }

    /// Forget the job in flight (the text was applied synchronously, or replaced): its result
    /// will be ignored.
    pub fn cancel(&mut self) {
        self.inflight = None;
    }

    /// Take the result of the current job, if it is done.
    pub fn poll(&mut self) -> Polled {
        let Some((generation, result)) = self.worker.poll() else {
            return Polled::Nothing;
        };
        let Some(job) = self.inflight.take_if(|j| j.generation == generation) else {
            return Polled::Nothing;
        };
        match result {
            WorkerResult::Done((text, analysis)) => Polled::Ready(Ready {
                text,
                analysis,
                revision: job.revision,
                change: job.change,
            }),
            WorkerResult::Panicked(msg) => Polled::Failed(msg),
        }
    }

    /// Block until the worker is idle. For tests.
    #[cfg(test)]
    pub fn wait_idle(&self) -> bool {
        self.worker.wait_idle(std::time::Duration::from_secs(10))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_sync::RegistryResolver;

    fn worker() -> AnalysisWorker {
        AnalysisWorker::new(Arc::new(RegistryResolver), Box::new(|| {})).expect("spawn")
    }

    fn wait_ready(w: &mut AnalysisWorker) -> Polled {
        assert!(w.wait_idle());
        w.poll()
    }

    #[test]
    fn analyses_off_thread_and_returns_the_current_job() {
        let mut w = worker();
        assert!(!w.pending());
        w.submit("flowchart TD\n    A --> B\n".into(), 7, SourceChange::Paste);
        assert!(w.pending());
        let Polled::Ready(r) = wait_ready(&mut w) else {
            panic!("expected a result");
        };
        assert_eq!(r.text, "flowchart TD\n    A --> B\n");
        assert_eq!(r.revision, 7);
        assert_eq!(r.change, SourceChange::Paste);
        assert!(!r.analysis.has_errors());
        assert!(!w.pending());
    }

    #[test]
    fn a_newer_submission_makes_the_older_result_stale() {
        let mut w = worker();
        w.submit("flowchart TD\n    A --> B\n".into(), 1, SourceChange::Paste);
        w.submit("flowchart TD\n    A --> C\n".into(), 2, SourceChange::Paste);
        let Polled::Ready(r) = wait_ready(&mut w) else {
            panic!("expected a result");
        };
        assert_eq!(r.revision, 2);
        assert!(r.text.contains("A --> C"));
        assert!(matches!(w.poll(), Polled::Nothing));
    }

    #[test]
    fn a_cancelled_job_is_ignored() {
        let mut w = worker();
        w.submit("flowchart TD\n    A --> B\n".into(), 1, SourceChange::Paste);
        w.cancel();
        assert!(!w.pending());
        assert!(w.wait_idle());
        assert!(matches!(w.poll(), Polled::Nothing));
    }
}
