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
