use super::*;
use futures_util::{SinkExt, StreamExt};
use tokio::{
    net::{TcpListener, TcpStream},
    time::{Duration, timeout},
};
use tokio_tungstenite::{WebSocketStream, tungstenite::protocol::Role};

#[tokio::test]
async fn snapshot_over_credit_window_can_drain_before_restored() {
    timeout(Duration::from_secs(8),async{
        let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client=TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        let mut channel=Channel{socket:Socket::raw(client).await,session_id:None,unacked:0,restored:false};
        let (server,_)=listener.accept().await.unwrap();
        let task=tokio::spawn(async move{
            let mut ws=WebSocketStream::from_raw_socket(server,Role::Server,None).await;
            ws.send(Message::Text(json!({"type":"ready","sessionId":"s","status":"connected","columns":120,"rows":48}).to_string().into())).await.unwrap();
            for group in 0..2{
                for i in 0..16{
                    ws.send(Message::Binary(vec![group*16+i;16384].into())).await.unwrap();
                }
                for _ in 0..16{
                    let frame=ws.next().await.unwrap().unwrap();
                    let ack:Value=serde_json::from_str(frame.to_text().unwrap()).unwrap();
                    assert_eq!(ack,json!({"type":"ack","bytes":16384}));
                }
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
