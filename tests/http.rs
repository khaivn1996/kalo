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

async fn snapshot(
    app: &axum::Router,
    id: u32,
    validator: Option<&str>,
) -> (StatusCode, String, Vec<u8>) {
    let mut request = Request::builder()
        .uri(format!("/api/snapshot/{id}"))
        .header("host", "127.0.0.1:8090");
    if let Some(tag) = validator {
        request = request.header("if-none-match", tag);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let tag = response
        .headers()
        .get("etag")
        .map(|tag| tag.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let body = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (status, tag, body.to_vec())
}

#[tokio::test]
async fn idle_snapshot_is_bodyless_but_mutations_and_selection_invalidate_it() {
    let app = kola::app();
    let (status, tag, body) = snapshot(&app, 2, None).await;
    assert_eq!(status, StatusCode::OK);
    let previous: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(previous["thread"]["id"], 2);

    let (status, _, body) = snapshot(&app, 2, Some(&format!(r#"W/{tag}, "other""#))).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());

    let (status, _, body) = snapshot(&app, 1, Some(&tag)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["thread"]["id"],
        1
    );

    let (status, _) = call(&app, "POST", "/api/threads/2/demo", Some(json!({}))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, new_tag, body) = snapshot(&app, 2, Some(&tag)).await;
    assert_eq!(status, StatusCode::OK);
    assert_ne!(tag, new_tag);
    let latest: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(latest["thread"]["unread"], 2);

    let stale = previous["thread"]["messages"][0]["id"].clone();
    let read_path = "/api/threads/2/read";
    let (status, _) = call(&app, "POST", read_path, Some(json!({"through": stale}))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        snapshot(&app, 2, Some(&new_tag)).await.0,
        StatusCode::NOT_MODIFIED
    );

    let through = latest["thread"]["messages"][1]["id"].clone();
    let (status, _) = call(&app, "POST", read_path, Some(json!({"through": through}))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, read_tag, body) = snapshot(&app, 2, Some(&new_tag)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["thread"]["unread"],
        0
    );

    for uri in [read_path, "/api/threads/2/demo"] {
        assert_eq!(
            call(&app, "POST", uri, Some(json!({}))).await.0,
            StatusCode::NO_CONTENT
        );
    }
    assert_eq!(
        snapshot(&app, 2, Some(&read_tag)).await.0,
        StatusCode::NOT_MODIFIED
    );
    assert_eq!(snapshot(&app, 99, Some("*")).await.0, StatusCode::NOT_FOUND);
}
