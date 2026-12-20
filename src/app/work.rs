//! One active task and one replaceable pending task per worker. Threads
//! exit as soon as there is no work. A slow server can't block file scans.
use std::{
    io,
    sync::{Arc, Mutex},
    thread,
};

type Job = Box<dyn FnOnce() + Send>;
#[derive(Default)]
struct State {
    running: bool,
    pending: Option<Job>,
}

#[derive(Default, Clone)]
pub(super) struct Worker(Arc<Mutex<State>>);

impl Worker {
    pub fn submit(&self, task: impl FnOnce() + Send + 'static) -> io::Result<()> {
        let mut state = self.0.lock().unwrap();
        if state.running {
            state.pending = Some(Box::new(task));
            return Ok(());
        }
        let worker = self.clone();
        thread::Builder::new().spawn(move || {
            task();
            loop {
                let job = {
                    let mut state = worker.0.lock().unwrap();
                    let Some(job) = state.pending.take() else {
                        state.running = false;
                        break;
                    };
                    job
                };
                job();
            }
        })?;
        // The worker must take this same lock before it can become idle.
        state.running = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};
    #[test]
    fn repeated_submissions_keep_only_latest_pending_task() {
        let worker = Worker::default();
        let (release, wait) = mpsc::channel();
        let (tx, rx) = mpsc::channel();
        worker
            .submit(move || wait.recv_timeout(Duration::from_secs(5)).unwrap())
            .unwrap();
        for n in 0..100 {
            let tx = tx.clone();
            worker.submit(move || tx.send(n).unwrap()).unwrap();
        }
        drop(tx);
        release.send(()).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), 99);
        assert!(rx.recv().is_err());
    }
}
