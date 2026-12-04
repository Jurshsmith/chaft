use std::{
    future::Future,
    sync::{Condvar, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use chaft_runtime::RuntimeError;

use crate::envelope::{FfiError, ffi_error};

pub(crate) const MAX_CONCURRENT_FFI_WORKERS: usize = 32;
const WORKER_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(30);

struct WorkerGate {
    active: Mutex<usize>,
    available: Condvar,
}

impl WorkerGate {
    fn new() -> Self {
        Self {
            active: Mutex::new(0),
            available: Condvar::new(),
        }
    }

    fn acquire(&self) -> Result<WorkerPermit<'_>, FfiError> {
        let mut active = self
            .active
            .lock()
            .map_err(|_| ffi_error("runtime_network_worker_failed", "worker gate poisoned"))?;
        let deadline = Instant::now() + WORKER_ACQUIRE_TIMEOUT;
        while *active >= MAX_CONCURRENT_FFI_WORKERS {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(ffi_error(
                    "runtime_network_worker_saturated",
                    "FFI network worker pool is saturated",
                ));
            }
            let (guard, timeout_result) = self
                .available
                .wait_timeout(active, remaining)
                .map_err(|_| ffi_error("runtime_network_worker_failed", "worker gate poisoned"))?;
            active = guard;
            if timeout_result.timed_out() && *active >= MAX_CONCURRENT_FFI_WORKERS {
                return Err(ffi_error(
                    "runtime_network_worker_saturated",
                    "FFI network worker pool is saturated",
                ));
            }
        }
        *active = active.saturating_add(1);
        Ok(WorkerPermit { gate: self })
    }
}

struct WorkerPermit<'a> {
    gate: &'a WorkerGate,
}

impl Drop for WorkerPermit<'_> {
    fn drop(&mut self) {
        if let Ok(mut active) = self.gate.active.lock() {
            *active = active.saturating_sub(1);
            self.gate.available.notify_one();
        }
    }
}

fn worker_gate() -> &'static WorkerGate {
    static GATE: OnceLock<WorkerGate> = OnceLock::new();
    GATE.get_or_init(WorkerGate::new)
}

pub(crate) fn run_on_worker_thread<T, F>(operation: F) -> Result<T, FfiError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, FfiError> + Send + 'static,
{
    let _permit = worker_gate().acquire()?;
    let handle = thread::Builder::new()
        .name("chaft-ffi-worker".to_owned())
        .spawn(operation)
        .map_err(|error| {
            ffi_error(
                "runtime_network_worker_spawn_failed",
                format!("failed to spawn network worker thread: {error}"),
            )
        })?;
    handle
        .join()
        .map_err(|_| ffi_error("runtime_network_worker_panicked", "network worker panicked"))?
}

pub(crate) fn run_runtime_future<T, F>(future: F, failure_code: &'static str) -> Result<T, FfiError>
where
    F: Future<Output = Result<T, RuntimeError>>,
{
    run_network_future(future)?.map_err(|error| {
        let message = runtime_error_message(&error);
        ffi_error(runtime_error_code(&error, failure_code), message)
    })
}

pub(crate) fn run_network_future<F>(future: F) -> Result<F::Output, FfiError>
where
    F: Future,
{
    static NETWORK_RUNTIME: OnceLock<Result<tokio::runtime::Runtime, String>> = OnceLock::new();

    let runtime = NETWORK_RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("chaft-network")
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
    });
    match runtime {
        Ok(runtime) => Ok(runtime.block_on(future)),
        Err(error) => Err(ffi_error("tokio_runtime_failed", error.clone())),
    }
}

fn runtime_error_code(error: &RuntimeError, fallback_code: &'static str) -> &'static str {
    if error.is_peer_protocol_error() {
        "runtime_peer_protocol_failed"
    } else {
        fallback_code
    }
}

fn runtime_error_message(error: &RuntimeError) -> String {
    error
        .peer_protocol_error_message()
        .unwrap_or_else(|| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use super::*;

    #[test]
    fn shared_network_runtime_supports_concurrent_blocking_callers() {
        let callers = (0..8)
            .map(|value| {
                thread::spawn(move || {
                    run_network_future(async move {
                        tokio::task::yield_now().await;
                        value * 2
                    })
                    .expect("run network future")
                })
            })
            .collect::<Vec<_>>();
        let mut values = callers
            .into_iter()
            .map(|caller| caller.join().expect("join network caller"))
            .collect::<Vec<_>>();
        values.sort_unstable();

        assert_eq!(values, vec![0, 2, 4, 6, 8, 10, 12, 14]);
    }

    #[test]
    fn worker_concurrency_gate_caps_burst_threads_at_max_concurrent_ffi_workers() {
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let burst = MAX_CONCURRENT_FFI_WORKERS * 2;
        let callers = (0..burst)
            .map(|index| {
                let active = Arc::clone(&active);
                let peak = Arc::clone(&peak);
                thread::spawn(move || {
                    run_on_worker_thread(move || {
                        let current = active.fetch_add(1, Ordering::SeqCst) + 1;
                        peak.fetch_max(current, Ordering::SeqCst);
                        thread::sleep(Duration::from_millis(15));
                        active.fetch_sub(1, Ordering::SeqCst);
                        Ok(index)
                    })
                    .expect("worker result")
                })
            })
            .collect::<Vec<_>>();

        let results: Vec<usize> = callers
            .into_iter()
            .map(|caller| caller.join().expect("join burst caller"))
            .collect();
        assert_eq!(results.len(), burst);
        assert!(peak.load(Ordering::SeqCst) <= MAX_CONCURRENT_FFI_WORKERS);
    }
}
