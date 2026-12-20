use os::{BoundedHttpBodyError, read_bounded_response_bytes};
use tokio::{io::AsyncWriteExt, net::TcpListener};

async fn test_response(http_response: &'static [u8]) -> reqwest::Response {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        use tokio::io::AsyncReadExt;
        let (mut connection, _) = listener.accept().await.unwrap();
        let mut buffer = [0; 1024];
        let _ = connection.read(&mut buffer).await.unwrap();
        connection.write_all(http_response).await.unwrap();
        connection.shutdown().await.unwrap();
    });
    reqwest::Client::builder()
        .no_proxy()
        .build()
        .unwrap()
        .get(format!("http://{address}"))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn declared_body_length_is_checked_before_reading() {
    let response = test_response(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n").await;
    assert!(matches!(
        read_bounded_response_bytes(response, 10).await,
        Err(BoundedHttpBodyError::SizeLimitExceeded)
    ));
}

#[tokio::test]
async fn unknown_body_length_is_bounded_by_received_bytes() {
    let response = test_response(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n0123456789").await;
    assert!(matches!(
        read_bounded_response_bytes(response, 5).await,
        Err(BoundedHttpBodyError::SizeLimitExceeded)
    ));
    let response = test_response(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nhello").await;
    assert_eq!(read_bounded_response_bytes(response, 5).await.unwrap(), b"hello");
}
