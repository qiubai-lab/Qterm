use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio::{
    net::{TcpListener, TcpStream},
    time::{Duration, timeout},
};
use tokio_tungstenite::{WebSocketStream, tungstenite::protocol::Role};

async fn pair() -> (Channel, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let channel = Channel {
        socket: Socket::raw(client).await,
        session_id: None,
        unacked: 0,
        restored: false,
        palette_supported: false,
        pending: 0,
        deadline: None,
        permit: None,
    };
    let (server, _) = listener.accept().await.unwrap();
    (channel, server)
}

#[tokio::test]
async fn only_negotiated_restored_channels_send_palette_updates() {
    let (mut channel, server) = pair().await;
    let mut ws = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
    let colors = [[1, 2, 3]; 19];
    channel.set_palette(colors).await.unwrap();
    channel.palette_supported = true;
    assert_eq!(
        channel.set_palette(colors).await,
        Err(Error::InvalidRequest)
    );
    channel.restored = true;
    let updated = [[4, 5, 6]; 19];
    channel.set_palette(updated).await.unwrap();
    let first = timeout(Duration::from_secs(2), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let frame: Value = serde_json::from_str(first.to_text().unwrap()).unwrap();
    assert_eq!(frame, json!({"type":"palette", "palette":updated}));
}

#[tokio::test]
async fn snapshot_over_credit_window_can_drain_before_restored() {
    timeout(Duration::from_secs(8),async{
        let (mut channel, server) = pair().await;
        let task=tokio::spawn(async move{
            let mut ws=WebSocketStream::from_raw_socket(server,Role::Server,None).await;
            ws.send(Message::Text(json!({"type":"ready","sessionId":"s","status":"connected","columns":120,"rows":48}).to_string().into())).await.unwrap();
            for group in 0..2{
                for i in 0..16{
                    ws.send(Message::Binary(vec![group*16+i;16384].into())).await.unwrap();
                }
                let mut sum = 0;
                while sum < 256*1024 {
                    let frame=ws.next().await.unwrap().unwrap();
                    let ack:Value=serde_json::from_str(frame.to_text().unwrap()).unwrap();
                    assert_eq!(ack["type"],"ack");
                    let bytes = ack["bytes"].as_u64().unwrap();
                    assert!((1..=65536).contains(&bytes));
                    sum += bytes;
                }
                assert_eq!(sum,256*1024);
            }
            for event in [json!({"type":"restored"}),json!({"type":"geometry","columns":90,"rows":30}),json!({"type":"resync"})]{
                ws.send(Message::Text(event.to_string().into())).await.unwrap();
            }
        });
        assert!(matches!(channel.receive().await.unwrap(),Packet::Ready{..}));
        for n in 0..32 {
            let Packet::Data{bytes,snapshot:true}=channel.receive().await.unwrap() else{panic!()};
            assert_eq!(bytes,vec![n;16384]);
            assert_eq!(channel.input(b"old input").await,Err(Error::InvalidRequest));
            assert!(channel.receive().await.is_err());
            channel.consumed().await.unwrap();
            assert!(channel.consumed().await.is_err());
        }
        assert!(matches!(channel.receive().await.unwrap(),Packet::Restored));
        assert!(matches!(channel.receive().await.unwrap(),Packet::Geometry{columns:90,rows:30}));
        assert!(matches!(channel.receive().await.unwrap(),Packet::Resync));
        task.await.unwrap();
    }).await.expect("no deadlock waiting for restored");
}

#[tokio::test]
async fn idle_credit_is_flushed_before_more_data_arrives() {
    let (mut channel, server) = pair().await;
    channel.session_id = Some("session".into());
    let mut ws = WebSocketStream::from_raw_socket(server, Role::Server, None).await;
    ws.send(Message::Binary(vec![1; 17].into())).await.unwrap();
    assert!(matches!(
        channel.receive().await.unwrap(),
        Packet::Data { .. }
    ));
    channel.consumed().await.unwrap();
    assert_eq!(channel.pending, 17);
    let wait_for_credit = async {
        let ack = ws.next().await.unwrap().unwrap();
        let value: Value = serde_json::from_str(ack.to_text().unwrap()).unwrap();
        assert_eq!(value, json!({"type":"ack","bytes":17}));
        ws.send(Message::Text(json!({"type":"restored"}).to_string().into()))
            .await
            .unwrap();
    };
    let (packet, ()) = timeout(Duration::from_secs(3), async {
        tokio::join!(channel.receive(), wait_for_credit)
    })
    .await
    .unwrap();
    assert!(matches!(packet.unwrap(), Packet::Restored));
    assert_eq!(channel.pending, 0);
}
