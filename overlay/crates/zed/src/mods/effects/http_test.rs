use super::*;
use std::io::{Read, Write};

#[gpui::test]
fn local_response(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        gpui_tokio::init(cx);
        gpui_tokio::Tokio::handle(cx).block_on(mock_response());
    });
}

async fn mock_response() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/panel", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buffer = [0; 1024];
        assert!(stream.read(&mut buffer).unwrap() > 0);
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
            .unwrap();
    });
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap();
    assert_eq!(
        get(client, url.parse().unwrap()).await.unwrap(),
        json!({"kind":"get","status":200,"body":"ok"})
    );
    server.join().unwrap();
}
