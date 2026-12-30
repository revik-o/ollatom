use os::{LocalInspectionError, LocalInspectionOptions, inspect_local_url, local_inspection_port};
use std::{collections::BTreeSet, env};
use tokio::test as async_test;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    spawn,
};

#[test]
fn inspection_accepts_only_explicit_loopback_http_ports() {
    for local_url in [
        "http://127.0.0.1:5173/",
        "http://localhost:5173/path",
        "http://[::1]:5173/",
    ] {
        assert_eq!(local_inspection_port(local_url).unwrap(), 5173);
    }

    for invalid_url in [
        "https://127.0.0.1:5173/",
        "http://example.invalid:5173/",
        "http://127.0.0.1/",
        "http://127.0.0.2:5173/",
        "http://127.1:5173/",
        "http://localhost:5173@example.invalid/",
        "file:///tmp/index.html",
        "http://localhost:0/",
    ] {
        assert!(local_inspection_port(invalid_url).is_err(), "{invalid_url}");
    }
}

#[async_test]
async fn inspection_requires_a_port_grant_and_returns_local_page_evidence() {
    let local_listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let local_port = local_listener.local_addr().unwrap().port();
    let local_url = format!("http://127.0.0.1:{local_port}/");
    assert!(
        matches!(inspect_local_url(&local_url, &BTreeSet::new(), LocalInspectionOptions::new().wait_milliseconds(0)).await,
        Err(LocalInspectionError::UnauthorizedPort(port)) if port == local_port)
    );

    let local_server = spawn(async move {
        loop {
            let (mut connection, _) = local_listener.accept().await.unwrap();
            let mut request_buffer = [0; 4096];
            let _ = connection.read(&mut request_buffer).await;
            let body = "<html><title>Fixture</title><body><div id=\"root\"></div><script>document.querySelector('#root').innerHTML='<button>Rendered fixture</button>'; document.querySelector('button').onclick=()=>document.querySelector('button').textContent='Clicked fixture';console.error('fixture error');</script></body></html>";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = connection.write_all(response.as_bytes()).await;
        }
    });

    let authorized_ports = BTreeSet::from([local_port]);
    let inspection_result = inspect_local_url(
        &local_url,
        &authorized_ports,
        LocalInspectionOptions::new()
            .wait_milliseconds(50)
            .capture_screenshot(true),
    )
    .await
    .unwrap();
    assert_eq!(inspection_result.inspection.http_status, 200);

    if inspection_result.inspection.mode == "http_fallback" {
        assert!(inspection_result.inspection.body_excerpt.contains("Rendered fixture"));
        assert!(inspection_result.screenshot.is_none());
    } else {
        assert_eq!(
            inspection_result.inspection.visible_text.as_deref(),
            Some("Rendered fixture")
        );
        assert_eq!(inspection_result.inspection.root_is_empty, Some(false));
        assert!(
            inspection_result
                .inspection
                .console_errors
                .iter()
                .any(|message| message.contains("fixture error"))
        );
        assert!(inspection_result.screenshot.is_some());

        let text_inspection = inspect_local_url(
            &local_url,
            &authorized_ports,
            LocalInspectionOptions::new()
                .wait_milliseconds(50)
                .click_text("Rendered fixture"),
        )
        .await
        .unwrap();

        assert_eq!(text_inspection.inspection.mode, "dom_text");
        assert_eq!(
            text_inspection.inspection.before_text.as_deref(),
            Some("Rendered fixture")
        );
        assert_eq!(
            text_inspection.inspection.after_text.as_deref(),
            Some("Clicked fixture")
        );
        assert!(text_inspection.screenshot.is_none());
    }

    if env::var_os("OLLATOM_TEST_BROWSER_REQUIRED").is_some() {
        assert_eq!(
            inspection_result.inspection.mode, "visual",
            "{:?}",
            inspection_result.inspection.browser_fallback_reason
        );
    }

    local_server.abort();
}
