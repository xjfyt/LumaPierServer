//! One in-flight message per socket. Slow downstream media must not block
//! upstream input, termination or the authorization timer.
use super::{hub, protocol, Link, Message, IO_TIMEOUT, MAX_CATALOG, MAX_COMMAND};
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use std::{future::Future, time::Duration};
use tokio::{
    sync::{mpsc, oneshot},
    time::{interval, timeout, MissedTickBehavior},
};

// TCP can deliver several buffered frames in a single poll. Give a
// runnable peer one short window to drain without extending its FIFO.
const DRAIN_WAIT: Duration = Duration::from_millis(2);

pub(super) async fn run<E, F: Future<Output = bool>>(
    link: &Link,
    mut tx: impl Sink<Message> + Unpin,
    mut rx: impl Stream<Item = Result<Message, E>> + Unpin,
    mut outbound: mpsc::Receiver<hub::Packet>,
    recheck: Duration,
    authenticate: impl Fn() -> F,
) {
    let mut verify = interval(recheck);
    verify.set_missed_tick_behavior(MissedTickBehavior::Skip);
    verify.tick().await;

    let send = async {
        while let Some(packet) = outbound.recv().await {
            // Recheck the grant on dequeue. Don't stage more than one message
            // or hold the shared registry across a socket operation.
            let message = hub().take(link, packet);
            let Some(message) = message else { continue };
            if !matches!(timeout(IO_TIMEOUT, tx.send(message)).await, Ok(Ok(()))) {
                return;
            }
        }
    };
    let receive = async {
        while let Some(Ok(message)) = rx.next().await {
            let mut room = None;
            if !dispatch_one(link, message, &mut room) {
                return;
            }
            if let Some(room) = room {
                // Neither the shared lock nor another frame is held here.
                // Send and authorization continue to be polled independently.
                let _ = timeout(DRAIN_WAIT, room).await;
            }
            // Buffered websocket frames can be ready without a socket read.
            tokio::task::consume_budget().await;
        }
    };
    // Poll both directions fairly. Pin the transfer across rechecks: a
    // partially flushed binary message must never be started a second time.
    let transfer = async {
        tokio::select! {
            _ = send => (),
            _ = receive => (),
        }
    };
    tokio::pin!(transfer);
    loop {
        tokio::select! {
            biased;
            _ = verify.tick() => {
                // The authorization barrier still stops BOTH directions until
                // identity and socket generation have been revalidated.
                if !matches!(timeout(IO_TIMEOUT, authenticate()).await, Ok(true))
                    || !hub().tick(link, true)
                {
                    break;
                }
            }
            _ = &mut transfer => break,
        }
    }
}

#[cfg(test)]
fn dispatch(link: &Link, message: Message) -> bool {
    dispatch_one(link, message, &mut None)
}

fn dispatch_one(link: &Link, message: Message, wait: &mut Option<oneshot::Receiver<()>>) -> bool {
    match message {
        Message::Text(text) if text.len() <= MAX_CATALOG => {
            let Some(mut command) = protocol::parse(&text, MAX_COMMAND) else {
                return false;
            };
            if let protocol::Command::CatalogResult { ref rid, ref apps } = command {
                // Check the recipient before decoding icons, outside the lock.
                // Dispatch rechecks the grant.
                if !hub().expects_catalog(link, rid) {
                    return true;
                }
                if !protocol::valid_catalog(apps) {
                    command = protocol::Command::CatalogError { rid: rid.clone() };
                }
            }
            hub().command(link, command)
        }
        Message::Binary(bytes) => hub().enqueue(link, bytes, wait),
        Message::Ping(_) | Message::Pong(_) => true,
        _ => false,
    }
}

#[cfg(test)]
#[path = "transport_io_tests.rs"]
mod tests;
