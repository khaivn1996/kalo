use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn call(
    app: &axum::Router,
    method: &str,
    url: &str,
    body: Option<Value>,
) -> (StatusCode, Vec<u8>) {
    let mut request = Request::builder()
        .method(method)
        .uri(url)
        .header("host", "127.0.0.1:8090");
    let body = if let Some(body) = body {
        request = request.header("content-type", "application/json");
        Body::from(body.to_string())
    } else {
        Body::empty()
    };
    let result = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = result.status();
    let bytes = to_bytes(result.into_body(), 1 << 20).await.unwrap();
    (status, bytes.to_vec())
}

#[tokio::test]
async fn same_inbox_supports_two_browser_sessions() {
    let app = kola::app();
    let path = "/api/threads/2";
    let (status, body) = call(&app, "GET", path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["unread"], 1);

    let (status, _) = call(&app, "POST", &format!("{path}/read"), Some(json!({}))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = call(
        &app,
        "POST",
        &format!("{path}/messages"),
        Some(json!({"text": "Tin nhắn thử"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let sent: Value = serde_json::from_slice(&body).unwrap();

    for _ in 0..2 {
        let (status, _) = call(&app, "POST", &format!("{path}/demo"), Some(json!({}))).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let (_, body) = call(&app, "GET", path, None).await;
    let current: Value = serde_json::from_slice(&body).unwrap();
    let messages = current["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 3);
    assert_eq!(messages[1], sent);
    assert_eq!(messages[2]["mine"], false);
    assert_eq!(current["unread"], 1);
}

#[tokio::test]
async fn rejects_bad_requests_and_missing_threads() {
    let app = kola::app();
    let (status, _) = call(&app, "GET", "/api/threads/99", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let uri = "/api/threads/1/messages";
    let (status, _) = call(&app, "POST", uri, Some(json!({"text": " "}))).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = call(&app, "POST", uri, Some(json!({"text": 1}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(&app, "POST", "/api/threads/1/demo", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn serves_the_ui_and_embedded_assets() {
    let app = kola::app();
    for (path, marker) in [
        ("/", "Kola · Tin nhắn"),
        ("/app.js", "function renderThreads"),
        ("/app.css", ".chat-header"),
    ] {
        let (status, body) = call(&app, "GET", path, None).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert!(String::from_utf8(body).unwrap().contains(marker), "{path}");
    }
}

#[tokio::test]
async fn rejects_foreign_hosts_and_origins() {
    let app = kola::app();
    for (host, origin) in [
        ("example.test", None),
        ("127.0.0.1:8090", Some("https://example.test")),
    ] {
        let mut request = Request::builder().uri("/api/threads").header("host", host);
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        let response = app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
}
