//! Waiting for `WinRT` operations with a deadline.

use std::{sync::mpsc, time::Duration};

use anyhow::{Context as _, Result};
use windows::{
    Win32::{
        Foundation::S_FALSE,
        System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
    },
    core::RuntimeType,
};
use windows_future::{IAsyncOperation, IAsyncOperationWithProgress};

/// Blocks until `operation` finishes. A media app that stops responding would
/// otherwise hang the thread that asked it a question.
pub fn wait<T: RuntimeType + 'static>(
    operation: &IAsyncOperation<T>,
    timeout: Duration,
) -> Result<T> {
    let (sender, receiver) = mpsc::sync_channel(1);
    // Results may be tied to this thread, so only the news crosses over.
    operation.when(move |_| {
        // Nobody listens any more after a timeout.
        let _ = sender.send(());
    })?;
    receiver.recv_timeout(timeout).context("timed out")?;
    Ok(operation.GetResults()?)
}

/// [`wait`] for operations that also report progress.
pub fn wait_with_progress<T, P>(
    operation: &IAsyncOperationWithProgress<T, P>,
    timeout: Duration,
) -> Result<T>
where
    T: RuntimeType + 'static,
    P: RuntimeType + 'static,
{
    let (sender, receiver) = mpsc::sync_channel(1);
    // Results may be tied to this thread, so only the news crosses over.
    operation.when(move |_| {
        // Nobody listens any more after a timeout.
        let _ = sender.send(());
    })?;
    receiver.recv_timeout(timeout).context("timed out")?;
    Ok(operation.GetResults()?)
}

/// Joins the calling thread to the multithreaded apartment for its lifetime.
#[allow(unsafe_code, reason = "RoInitialize is an FFI call")]
pub fn join_apartment() -> Result<()> {
    // SAFETY: takes no pointers. The apartment is left when the thread exits.
    let result = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    match result {
        Err(error) if error.code() != S_FALSE => Err(error.into()),
        _ => Ok(()),
    }
}
