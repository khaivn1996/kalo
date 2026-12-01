use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, Uri, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};

async fn local_only(request: axum::extract::Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<axum::http::uri::Authority>().ok());
    if !host
        .as_ref()
        .is_some_and(|value| matches!(value.host(), "127.0.0.1" | "localhost"))
        || request
            .uri()
            .authority()
            .is_some_and(|authority| Some(authority) != host.as_ref())
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(origin) = request.headers().get(header::ORIGIN) {
        let acceptable = origin
            .to_str()
            .ok()
            .and_then(|value| value.parse::<Uri>().ok())
            .is_some_and(|uri| {
                uri.scheme_str() == Some("http") && uri.authority() == host.as_ref()
            });
        if !acceptable {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::CACHE_CONTROL, "no-store"),
    ] {
        headers.insert(name, header::HeaderValue::from_static(value));
    }
    response
}

const MAX_TEXT: usize = 2_000;
const THREAD_LIMIT: usize = 100;

#[derive(Clone, Serialize)]
pub struct Message {
    id: u64,
    mine: bool,
    text: String,
}

#[derive(Clone, Serialize)]
pub struct Thread {
    id: u32,
    name: &'static str,
    initials: &'static str,
    tone: &'static str,
    unread: usize,
    messages: Vec<Message>,
}

#[derive(Serialize)]
struct Summary {
    id: u32,
    name: &'static str,
    initials: &'static str,
    tone: &'static str,
    unread: usize,
    preview: String,
}

#[derive(Deserialize)]
struct SendMessage {
    text: String,
}

#[derive(Debug, PartialEq)]
enum ChatError {
    Missing,
    InvalidText,
    InvalidRequest,
    Outdated,
}

impl IntoResponse for ChatError {
    fn into_response(self) -> axum::response::Response {
        let (status, message) = match self {
            Self::Missing => (StatusCode::NOT_FOUND, "Không tìm thấy cuộc trò chuyện."),
            Self::InvalidText => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Tin nhắn cần từ 1 đến 2.000 ký tự.",
            ),
            Self::InvalidRequest => (StatusCode::BAD_REQUEST, "Yêu cầu không hợp lệ."),
            Self::Outdated => (StatusCode::CONFLICT, "Có tin mới. Hộp thư sẽ tải lại."),
        };
        #[derive(Serialize)]
        struct ErrorBody {
            error: &'static str,
        }
        (status, Json(ErrorBody { error: message })).into_response()
    }
}

struct Inbox {
    threads: Vec<Thread>,
    next_id: u64,
    received: HashSet<(u32, u64)>,
    revision: u64,
    epoch: u128,
}

impl Inbox {
    fn demo() -> Self {
        let mut inbox = Self {
            threads: [
                (1, "Minh Anh", "MA", "plum"),
                (2, "Nhóm thiết kế", "TK", "teal"),
                (3, "Hải Nguyễn", "HN", "blue"),
                (4, "Linh Trần", "LT", "gold"),
            ]
            .map(|(id, name, initials, tone)| Thread {
                id,
                name,
                initials,
                tone,
                unread: 0,
                messages: Vec::new(),
            })
            .into(),
            next_id: 1,
            received: HashSet::new(),
            revision: 0,
            epoch: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
        };
        for (thread, mine, text) in [
            (4, false, "Cuối tuần cà phê nhé?"),
            (3, false, "Mình gửi lại bản ghi chú sau nhé."),
            (2, false, "Mọi người xem lại bố cục mới giúp mình."),
            (1, false, "Chào bạn! Bản thử nghiệm trông ổn rồi."),
            (1, true, "Cảm ơn! Mình đang thử luồng gửi và nhận tin."),
            (1, false, "Ổn đó. Thử bấm nút Nhận tin mẫu xem sao nhé."),
        ] {
            inbox.append(thread, mine, text).expect("valid demo seed");
        }
        inbox
    }

    fn summaries(&self) -> Vec<Summary> {
        let mut threads: Vec<_> = self.threads.iter().collect();
        threads.sort_by_key(|thread| std::cmp::Reverse(thread.messages.last().map(|m| m.id)));
        threads
            .into_iter()
            .map(|thread| Summary {
                id: thread.id,
                name: thread.name,
                initials: thread.initials,
                tone: thread.tone,
                unread: thread.unread,
                preview: thread
                    .messages
                    .last()
                    .map_or_else(String::new, |m| m.text.clone()),
            })
            .collect()
    }

    fn thread(&mut self, id: u32) -> Result<&mut Thread, ChatError> {
        self.threads
            .iter_mut()
            .find(|thread| thread.id == id)
            .ok_or(ChatError::Missing)
    }

    fn append(&mut self, id: u32, mine: bool, text: &str) -> Result<Message, ChatError> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > MAX_TEXT {
            return Err(ChatError::InvalidText);
        }
        let message = Message {
            id: self.next_id,
            mine,
            text: text.into(),
        };
        let thread = self.thread(id)?;
        if !mine {
            thread.unread = (thread.unread + 1).min(THREAD_LIMIT);
        }
        if thread.messages.len() >= THREAD_LIMIT {
            thread.messages.remove(0);
        }
        thread.messages.push(message.clone());
        self.next_id += 1;
        self.revision += 1;
        Ok(message)
    }

    fn receive(&mut self, id: u32, event_id: u64, text: &str) -> Result<(), ChatError> {
        self.thread(id)?;
        if self.received.contains(&(id, event_id)) {
            return Ok(());
        }
        self.append(id, false, text)?;
        self.received.insert((id, event_id));
        Ok(())
    }
}

type Shared = Arc<Mutex<Inbox>>;

pub fn app() -> Router {
    Router::new()
        .route(
            "/",
            get(|| async { Html(include_str!("../web/index.html")) }),
        )
        .route(
            "/app.css",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
                    include_str!("../web/app.css"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("../web/app.js"),
                )
            }),
        )
        .route("/api/snapshot/{id}", get(snapshot))
        .route("/api/threads", get(list))
        .route("/api/threads/{id}", get(open))
        .route("/api/threads/{id}/read", post(mark_read))
        .route("/api/threads/{id}/messages", post(send))
        .route("/api/threads/{id}/demo", post(sample))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(middleware::from_fn(local_only))
        .with_state(Arc::new(Mutex::new(Inbox::demo())))
}

async fn list(State(inbox): State<Shared>) -> impl IntoResponse {
    Json(inbox.lock().unwrap().summaries())
}

async fn open(State(inbox): State<Shared>, Path(id): Path<u32>) -> Result<Json<Thread>, ChatError> {
    Ok(Json(inbox.lock().unwrap().thread(id)?.clone()))
}

// The current selection is part of the representation. Zero requests the default thread.
async fn snapshot(
    State(inbox): State<Shared>,
    Path(id): Path<u32>,
    headers: HeaderMap,
) -> Result<Response, ChatError> {
    #[derive(Serialize)]
    struct Snapshot {
        threads: Vec<Summary>,
        thread: Thread,
    }
    let mut inbox = inbox.lock().unwrap();
    let tag = format!(r#""{}-{}-{id}""#, inbox.epoch, inbox.revision);
    let unchanged = headers.get_all(header::IF_NONE_MATCH).iter().any(|value| {
        value.to_str().is_ok_and(|value| {
            value.split(',').any(|candidate| {
                let candidate = candidate.trim();
                candidate == "*" || candidate.strip_prefix("W/").unwrap_or(candidate) == tag
            })
        })
    });
    if id != 0 {
        inbox.thread(id)?;
    }
    let validator = [(header::ETAG, tag)];
    if unchanged {
        return Ok((StatusCode::NOT_MODIFIED, validator).into_response());
    }
    let threads = inbox.summaries();
    let id = if id == 0 {
        threads.first().ok_or(ChatError::Missing)?.id
    } else {
        id
    };
    let thread = inbox.thread(id)?.clone();
    drop(inbox);
    Ok((validator, Json(Snapshot { threads, thread })).into_response())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MarkRead {
    through: Option<u64>,
}

async fn mark_read(
    State(inbox): State<Shared>,
    Path(id): Path<u32>,
    body: Result<Json<MarkRead>, JsonRejection>,
) -> Result<StatusCode, ChatError> {
    let Json(body) = body.map_err(reject_json)?;
    let mut inbox = inbox.lock().unwrap();
    let thread = inbox.thread(id)?;
    if let Some(through) = body.through
        && thread
            .messages
            .last()
            .is_some_and(|message| message.id != through)
    {
        return Err(ChatError::Outdated);
    }
    if thread.unread != 0 {
        thread.unread = 0;
        inbox.revision += 1;
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn send(
    State(inbox): State<Shared>,
    Path(id): Path<u32>,
    body: Result<Json<SendMessage>, JsonRejection>,
) -> Result<impl IntoResponse, ChatError> {
    let Json(payload) = body.map_err(reject_json)?;
    let message = inbox.lock().unwrap().append(id, true, &payload.text)?;
    Ok((StatusCode::CREATED, Json(message)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

fn reject_json(_: JsonRejection) -> ChatError {
    ChatError::InvalidRequest
}

async fn sample(
    State(inbox): State<Shared>,
    Path(id): Path<u32>,
    body: Result<Json<Empty>, JsonRejection>,
) -> Result<StatusCode, ChatError> {
    let _ = body.map_err(reject_json)?;
    let mut inbox = inbox.lock().unwrap();
    // The canned event ID is fixed per thread to simulate retries safely.
    inbox.receive(
        id,
        1,
        "Đây là tin nhắn đến mô phỏng. Bạn đã thử thành công!",
    )?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_event_is_idempotent_per_thread() {
        let mut inbox = Inbox::demo();
        let before = inbox.thread(1).unwrap().messages.len();
        inbox.receive(1, 10, "Thử").unwrap();
        inbox.receive(1, 10, "Thử").unwrap();
        inbox.receive(2, 10, "Thử").unwrap();
        assert_eq!(inbox.thread(1).unwrap().messages.len(), before + 1);
        assert_eq!(inbox.thread(2).unwrap().unread, 2);
    }

    #[test]
    fn trims_whitespace_and_rejects_invalid_lengths() {
        let mut inbox = Inbox::demo();
        assert_eq!(
            inbox.append(1, true, " \n").err(),
            Some(ChatError::InvalidText)
        );
        assert_eq!(
            inbox.append(1, true, &"á".repeat(MAX_TEXT + 1)).err(),
            Some(ChatError::InvalidText)
        );
        assert_eq!(inbox.append(1, true, "  Chào!  ").unwrap().text, "Chào!");
        assert!(inbox.append(1, true, &"á".repeat(MAX_TEXT)).is_ok());
    }

    #[test]
    fn bounds_history_and_sorts_threads_by_activity() {
        let mut inbox = Inbox::demo();
        for _ in 0..THREAD_LIMIT + 1 {
            inbox.append(4, true, "Kiểm thử").unwrap();
        }
        assert_eq!(inbox.thread(4).unwrap().messages.len(), THREAD_LIMIT);
        assert_eq!(inbox.summaries()[0].id, 4);
    }

    #[test]
    fn unknown_thread_does_not_consume_event() {
        let mut inbox = Inbox::demo();
        assert_eq!(inbox.receive(99, 1, "Thử"), Err(ChatError::Missing));
        assert!(inbox.received.is_empty());
    }
}
