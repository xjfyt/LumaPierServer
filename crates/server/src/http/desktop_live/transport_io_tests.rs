use super::{
    super::{
        hub::{Extensions, Identity},
        Registration,
    },
    *,
};
use futures_util::{sink, stream};
use serde_json::{json, Value};
use tokio::sync::oneshot;

fn join(id: &str) -> (Registration, mpsc::Receiver<hub::Packet>) {
    let (link, mut out) = hub()
        .join(
            Identity {
                role: crate::services::desktop_devices::Role::Windows,
                id: id.into(),
                name: "desk".into(),
                owner: 1,
                session: 1,
            },
            false,
            false,
            protocol::VideoMode::Full,
            Extensions::default(),
        )
        .unwrap();
    out.try_recv().unwrap(); // ready
    (Registration(link), out)
}
fn text(value: Value) -> Message {
    Message::Text(value.to_string())
}
fn control(packet: hub::Packet) -> Value {
    let hub::Packet::Control { text, .. } = packet else {
        panic!("expected control")
    };
    serde_json::from_str(&text).unwrap()
}

// Block the actual sending future after it receives a full-sized frame.
// Input and end must reach the opposite device without releasing the sink.
// A frame still in the registry must not arrive after the session ends.
#[tokio::test]
async fn stalled_video_write_does_not_serialize_input_or_hangup() {
    let (viewer, mut out) = join("9900000001");
    let (host, mut events) = join("9900000002");
    assert!(dispatch(
        &viewer.0,
        text(json!({"type":"call","id":host.0.id,"watch":false}))
    ));
    let sid = control(out.try_recv().unwrap())["sid"].clone();
    events.try_recv().unwrap(); // offer
    assert!(dispatch(&host.0, text(json!({"type":"accept","sid":sid}))));
    out.try_recv().unwrap();
    events.try_recv().unwrap();
    let frame = || {
        let mut bytes = sid.as_str().unwrap().as_bytes().to_vec();
        bytes.extend([255, 216]);
        bytes.resize(hub::MAX_FRAME - 2, 0);
        bytes.extend([255, 217]);
        Message::Binary(bytes)
    };
    assert!(dispatch(&host.0, frame()));
    let (resume, blocked) = oneshot::channel::<()>();
    let (delivered, mut received) = mpsc::channel(2);
    let tx = sink::unfold(Some(blocked), move |gate, msg: Message| {
        let delivered = delivered.clone();
        async move {
            delivered.send(msg).await.unwrap();
            if let Some(gate) = gate {
                gate.await.unwrap();
            }
            Ok::<_, ()>(None)
        }
    });
    let (input, mut events_in) = mpsc::channel(2);
    let rx = stream::poll_fn(move |cx| events_in.poll_recv(cx));
    let server = run(
        &viewer.0,
        Box::pin(tx),
        rx,
        out,
        Duration::from_secs(4),
        || async { true },
    );
    let check = async {
        assert!(
            matches!(received.recv().await,Some(Message::Binary(b)) if b.len()==hub::MAX_FRAME)
        );
        assert!(dispatch(&host.0, frame()));
        let key = json!({"type":"input","sid":sid,"event":{"kind":"button","x":11,"y":20,"button":0,"down":false}});
        input.send(Ok::<_, ()>(text(key.clone()))).await.unwrap();
        assert_eq!(control(events.recv().await.unwrap()), key);
        input
            .send(Ok(text(json!({"type":"end","sid":sid}))))
            .await
            .unwrap();
        assert_eq!(control(events.recv().await.unwrap())["type"], "ended");
        resume.send(()).unwrap();
        let Some(Message::Text(ended)) = received.recv().await else {
            panic!("replayed stale frame")
        };
        assert_eq!(
            serde_json::from_str::<Value>(&ended).unwrap()["type"],
            "ended"
        );
    };
    tokio::select! {
        _=server=>panic!("transport exited while session socket still live"),
        result=timeout(Duration::from_secs(2),check)=>result.unwrap(),
    }
}

#[tokio::test]
async fn failed_recheck_interrupts_pending_send() {
    let (peer, rx) = join("9900000003");
    assert!(dispatch(&peer.0, text(json!({"type":"ping"}))));
    let (pending, started) = oneshot::channel();
    let sink = sink::unfold(pending, |pending, msg| async move {
        assert!(matches!(msg, Message::Text(_)));
        pending.send(()).unwrap();
        std::future::pending::<Result<_, ()>>().await
    });
    let server = run(
        &peer.0,
        Box::pin(sink),
        stream::pending::<Result<Message, ()>>(),
        rx,
        Duration::from_millis(35),
        || async { false },
    );
    timeout(Duration::from_secs(1), server).await.unwrap();
    started.await.unwrap();
}

// P-frame sizes from two observed 1080p bursts. No client payload is needed.
mod relay_burst {
    use super::*;
    use tokio::task::JoinSet;

    const SIX: &[usize] = &[27458, 27123, 24873, 23134, 14992, 25262];
    const NINE: &[usize] = &[7603, 17090, 21838, 15960, 17390, 18645, 12054, 14229, 16149];

    fn avc_peer(id: &str) -> (Registration, mpsc::Receiver<hub::Packet>) {
        let (link, mut rx) = hub()
            .join(
                Identity {
                    role: crate::services::desktop_devices::Role::Windows,
                    id: id.into(),
                    name: "relay".into(),
                    owner: 7,
                    session: 7,
                },
                true,
                false,
                protocol::VideoMode::Full,
                Extensions {
                    avc: true,
                    avc_recovery: true,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(control(rx.try_recv().unwrap())["type"], "ready");
        (Registration(link), rx)
    }

    fn packet(sid: &Value, seq: u32, key: bool, size: usize) -> Message {
        let mut b = sid.as_str().unwrap().as_bytes().to_vec();
        b.extend(b"LPH1");
        b.extend(seq.to_be_bytes());
        b.push(key.into());
        for n in [1920u16, 1080, 1920, 1080] {
            b.extend(n.to_be_bytes());
        }
        b.extend([0, 0, 0, 1, if key { 0x65 } else { 0x41 }]);
        b.resize(size, 0);
        Message::Binary(b)
    }

    // One real server run loop per peer, with already-parsed incoming
    // WebSocket messages. The optional gate blocks the first outgoing flush.
    fn serve_peer(
        tasks: &mut JoinSet<()>,
        peer: Registration,
        packets: mpsc::Receiver<hub::Packet>,
        first: Option<oneshot::Receiver<()>>,
    ) -> (
        mpsc::UnboundedSender<Message>,
        mpsc::UnboundedReceiver<Message>,
    ) {
        let (feed, mut messages) = mpsc::unbounded_channel();
        let (emit, seen) = mpsc::unbounded_channel();
        let tx = sink::unfold(first, move |gate, msg: Message| {
            let emit = emit.clone();
            async move {
                emit.send(msg).unwrap();
                if let Some(gate) = gate {
                    gate.await.unwrap();
                }
                Ok::<_, ()>(None)
            }
        });
        let rx = stream::poll_fn(move |cx| messages.poll_recv(cx)).map(Ok::<_, ()>);
        tasks.spawn(async move {
            run(
                &peer.0,
                Box::pin(tx),
                rx,
                packets,
                Duration::from_secs(4),
                || async { true },
            )
            .await;
        });
        (feed, seen)
    }

    #[derive(Clone, Copy, Debug)]
    enum Mode {
        FourAtATime,
        BlockedViewer,
        SingleBatch,
    }

    async fn burst(start: u32, sizes: &[usize], mode: Mode) -> Vec<u32> {
        let (viewer, mut v) = avc_peer("9900000031");
        let (host, mut h) = avc_peer("9900000032");
        assert!(dispatch(
            &viewer.0,
            text(json!({"type":"call","id":host.0.id,"watch":false}))
        ));
        let sid = control(v.try_recv().unwrap())["sid"].clone();
        assert_eq!(control(h.try_recv().unwrap())["sid"], sid);
        assert!(dispatch(&host.0, text(json!({"type":"accept","sid":sid}))));
        for slot in [&mut v, &mut h] {
            assert_eq!(control(slot.try_recv().unwrap())["avc"], true);
        }
        let mut tasks = JoinSet::new();
        let (mut gate, block) = if matches!(mode, Mode::BlockedViewer) {
            let (open, wait) = oneshot::channel();
            (Some(open), Some(wait))
        } else {
            (None, None)
        };
        let (_viewer_input, mut received) = serve_peer(&mut tasks, viewer, v, block);
        let (feed, mut replies) = serve_peer(&mut tasks, host, h, None);
        let key = packet(&sid, start - 1, true, 16384);
        feed.send(key.clone()).unwrap();
        assert_eq!(received.recv().await.unwrap(), key);
        let mut result = vec![];
        let chunk = if matches!(mode, Mode::FourAtATime) {
            4
        } else {
            sizes.len()
        };
        for (i, group) in sizes.chunks(chunk).enumerate() {
            let offset = i * chunk;
            // All items are readable before the host task is next polled.
            for (j, &size) in group.iter().enumerate() {
                feed.send(packet(&sid, start + (offset + j) as u32, false, size))
                    .unwrap();
            }
            // Echo fences the outgoing viewer FIFO. Ping proves the input
            // task already consumed all frames before a blocked sink resumes.
            let echo = json!({"type":"echo","sid":sid,"seq":i+1});
            feed.send(text(echo.clone())).unwrap();
            if let Some(open) = gate.take() {
                feed.send(text(json!({"type":"ping"}))).unwrap();
                let Message::Text(pong) = replies.recv().await.unwrap() else {
                    panic!("pong")
                };
                assert_eq!(
                    serde_json::from_str::<Value>(&pong).unwrap()["type"],
                    "pong"
                );
                assert!(received.is_empty());
                open.send(()).unwrap();
            }
            loop {
                match received.recv().await.unwrap() {
                    Message::Binary(b) => {
                        let seq = u32::from_be_bytes(b[40..44].try_into().unwrap());
                        assert_eq!(
                            Message::Binary(b),
                            packet(&sid, seq, false, sizes[(seq - start) as usize])
                        );
                        result.push(seq);
                    }
                    Message::Text(t) => {
                        assert_eq!(serde_json::from_str::<Value>(&t).unwrap(), echo);
                        break;
                    }
                    _ => panic!("unexpected relay message"),
                }
            }
        }
        tasks.shutdown().await;
        result
    }

    #[tokio::test(flavor = "current_thread")]
    async fn relay_burst_preserves_ready_viewers_and_bounds_slow_ones() {
        let mut gaps = vec![];
        for mode in [Mode::FourAtATime, Mode::BlockedViewer, Mode::SingleBatch] {
            for (start, sizes) in [(461, SIX), (481, NINE)] {
                let seen = timeout(Duration::from_secs(2), burst(start, sizes, mode))
                    .await
                    .unwrap();
                let count = if matches!(mode, Mode::BlockedViewer) {
                    4
                } else {
                    sizes.len() as u32
                };
                let expected = (start..start + count).collect::<Vec<_>>();
                eprintln!(
                    "{mode:?} {} packets {} B -> {seen:?}",
                    sizes.len(),
                    sizes.iter().sum::<usize>()
                );
                if seen != expected {
                    gaps.push((mode, start, expected, seen));
                }
            }
        }
        assert!(
            gaps.is_empty(),
            "unexpected relay sequences (mode, start, expected, seen): {gaps:?}"
        );
    }
}
