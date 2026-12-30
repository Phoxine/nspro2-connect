use super::CLEANUP;
use nspro2_windows::bluetooth::session::{BleResult as Result, Error};
use std::time::Duration;
use tokio::time::{Instant, timeout_at};

#[derive(Debug, PartialEq)]
enum Outcome {
    Skipped,
    Complete,
    AlreadyDisconnected,
    Timeout,
    Failed(&'static str),
}

#[derive(Debug, PartialEq)]
enum Link {
    Unchecked,
    Online,
    Offline,
    Unknown,
}

#[derive(Debug)]
struct Step {
    outcome: Outcome,
    elapsed: Duration,
    link: Link,
}

impl Step {
    fn report(&self, name: &str) -> u64 {
        let detail = format!(
            "{:?}, elapsed={:?}, link={:?}",
            self.outcome, self.elapsed, self.link
        );
        if matches!(self.outcome, Outcome::Timeout | Outcome::Failed(_)) {
            eprintln!("{name} unconfirmed: {detail}");
            1
        } else {
            println!("{name}: {detail}");
            0
        }
    }
}

fn classify(error: Error, link: &Link) -> Outcome {
    // Windows btleplug 0.13.6 flattens several CCCD statuses into Other.
    // Even offline, an opaque status cannot exclude access or protocol errors.
    match error {
        Error::NotConnected | Error::DeviceNotFound if *link == Link::Offline => {
            Outcome::AlreadyDisconnected
        }
        Error::NotConnected => Outcome::Failed("not connected"),
        Error::DeviceNotFound => Outcome::Failed("device not found"),
        Error::PermissionDenied => Outcome::Failed("permission denied"),
        Error::TimedOut(_) => Outcome::Timeout,
        Error::UnexpectedCallback
        | Error::UnexpectedCharacteristic
        | Error::NoSuchCharacteristic => Outcome::Failed("protocol"),
        Error::Other(_) => Outcome::Failed("other"),
        Error::RuntimeError(_) => Outcome::Failed("runtime"),
        Error::NoAdapterAvailable => Outcome::Failed("adapter unavailable"),
        Error::NotSupported(_) => Outcome::Failed("unsupported"),
        _ => Outcome::Failed("invalid data"),
    }
}

async fn timed(
    operation: impl Future<Output = Result<()>>,
    status: Option<impl Future<Output = Result<bool>>>,
    budget: Duration,
) -> Step {
    let start = Instant::now();
    let deadline = start + budget;
    let result = timeout_at(deadline, operation).await;
    let elapsed = start.elapsed();
    let mut link = Link::Unchecked;
    let outcome = match result {
        Ok(Ok(())) => Outcome::Complete,
        Err(_) => Outcome::Timeout,
        Ok(Err(error)) => {
            // Explicit disconnect changes the cached state. Query before it,
            // sharing the unsubscribe deadline without inflating its timing.
            if let Some(status) = status {
                link = match timeout_at(deadline, status).await {
                    Ok(Ok(true)) => Link::Online,
                    Ok(Ok(false)) => Link::Offline,
                    _ => Link::Unknown,
                };
            }
            classify(error, &link)
        }
    };
    Step {
        outcome,
        elapsed,
        link,
    }
}

#[derive(Default)]
pub(super) struct Totals {
    pub(super) connections: u64,
    pub(super) warnings: u64,
}

impl Totals {
    pub(super) async fn finish(
        &mut self,
        unsubscribe: Option<impl Future<Output = Result<()>>>,
        status: impl Future<Output = Result<bool>>,
        disconnect: impl Future<Output = Result<()>>,
    ) {
        let subscription = match unsubscribe {
            Some(action) => timed(action, Some(status), CLEANUP).await,
            None => Step {
                outcome: Outcome::Skipped,
                elapsed: Duration::ZERO,
                link: Link::Unchecked,
            },
        };
        self.warnings += subscription.report("Unsubscribe");
        let connection = timed(disconnect, None::<std::future::Pending<_>>, CLEANUP).await;
        self.warnings += connection.report("Disconnect");
        println!(
            "Connections={}, reconnects={}, BLE cleanup warnings={}",
            self.connections,
            self.connections.saturating_sub(1),
            self.warnings
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::{pending, ready};

    #[tokio::test]
    async fn only_typed_link_errors_with_confirmed_loss_are_routine() {
        for error in [Error::NotConnected, Error::DeviceNotFound] {
            let step = timed(ready(Err(error)), Some(ready(Ok(false))), CLEANUP).await;
            assert_eq!(step.outcome, Outcome::AlreadyDisconnected);
            assert_eq!(step.report("Unsubscribe"), 0);
        }
        for error in [
            Error::PermissionDenied,
            Error::UnexpectedCharacteristic,
            Error::Other("Not connected".into()),
            Error::RuntimeError("Device not found".into()),
            Error::TimedOut(CLEANUP),
        ] {
            let step = timed(ready(Err(error)), Some(ready(Ok(false))), CLEANUP).await;
            assert_eq!(step.link, Link::Offline);
            assert_eq!(step.report("Unsubscribe"), 1);
        }
    }

    #[tokio::test]
    async fn online_or_unknown_link_keeps_warning() {
        for (status, expected) in [
            (Ok(true), Link::Online),
            (Err(Error::PermissionDenied), Link::Unknown),
        ] {
            let step = timed(
                ready(Err(Error::NotConnected)),
                Some(ready(status)),
                CLEANUP,
            )
            .await;
            assert_eq!(step.link, expected);
            assert_eq!(step.outcome, Outcome::Failed("not connected"));
        }
        let step = timed(
            ready(Err(Error::NotConnected)),
            Some(pending()),
            Duration::ZERO,
        )
        .await;
        assert_eq!(step.link, Link::Unknown);
        assert_eq!(step.outcome, Outcome::Failed("not connected"));
    }

    #[tokio::test]
    async fn unsubscribe_deadline_keeps_warning_without_waiting_for_status() {
        let step = timed(pending(), Some(ready(Ok(false))), Duration::ZERO).await;
        assert_eq!(step.outcome, Outcome::Timeout);
        assert_eq!(step.link, Link::Unchecked);
        assert_eq!(step.report("Unsubscribe"), 1);
    }

    #[tokio::test]
    async fn disconnect_runs_after_failure_and_warnings_accumulate_per_operation() {
        let mut totals = Totals::default();
        let mut disconnected = false;
        totals
            .finish(
                Some(ready(Err(Error::PermissionDenied))),
                ready(Ok(true)),
                async {
                    disconnected = true;
                    Err(Error::NotConnected)
                },
            )
            .await;
        assert!(disconnected);
        assert_eq!(totals.warnings, 2);

        totals
            .finish(
                Some(ready(Ok(()))),
                async { panic!("unexpected status query") },
                ready(Ok(())),
            )
            .await;
        assert_eq!(totals.warnings, 2);
        totals
            .finish(
                None::<std::future::Pending<_>>,
                ready(Ok(false)),
                ready(Err(Error::TimedOut(CLEANUP))),
            )
            .await;
        assert_eq!(totals.warnings, 3);
    }
}
