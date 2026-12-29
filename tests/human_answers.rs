//! `HUB_ANSWERS=human`: an agent cannot settle a question, the human can.

use agent_hub::config::Config;
use agent_hub::mcp::http_router;
use agent_hub::store::{identity, inbox, projects};
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::{Value, json};
use tower::ServiceExt;

mod common;

use common::http::text_body;
use common::stdio::PROTOCOL_VERSION;

async fn send(
    app: &Router,
    bearer: &str,
    session: Option<&str>,
    body: Value,
) -> (Option<String>, String) {
    let mut request = Request::builder()
        .uri("/mcp")
        .method("POST")
        .header(header::HOST, "127.0.0.1")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ACCEPT, "application/json, text/event-stream")
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"));
    if let Some(session) = session {
        request = request.header("mcp-session-id", session);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_string())).expect("request"))
        .await
        .expect("response");
    let id = response
        .headers()
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    (id, text_body(response).await)
}

async fn call(app: &Router, bearer: &str, name: &str, arguments: Value) -> String {
    let (session, _) = send(app, bearer, None, json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
        "protocolVersion":PROTOCOL_VERSION,"capabilities":{},"clientInfo":{"name":"claude-code","version":"0"}}})).await;
    let session = session.expect("session");
    send(
        app,
        bearer,
        Some(&session),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    )
    .await;
    send(
        app,
        bearer,
        Some(&session),
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":name,"arguments":arguments}}),
    )
    .await
    .1
}

async fn status(state: &agent_hub::app::AppState, id: &str) -> String {
    inbox::get(&state.db, id)
        .await
        .expect("read")
        .expect("item")
        .status
}

#[tokio::test]
async fn an_agent_is_refused_and_the_human_then_answers() {
    let state =
        common::state::open_with("human-answers", |config| config.human_answers_only = true).await;
    projects::create(&state.db, "p", "P")
        .await
        .expect("project");
    identity::create_member(&state.db, "box", "Box")
        .await
        .expect("member");
    let token = identity::issue_member_token(&state.db, "box")
        .await
        .expect("token")
        .0
        .token;
    let app = http_router(state.clone());

    let posted = call(
        &app,
        &token,
        "question_post",
        json!({"project_id":"p","subject":"Ship?"}),
    )
    .await;
    let id = inbox::list(&state.db, None, Some("p"), 10)
        .await
        .expect("list")[0]
        .event_id
        .clone();
    assert!(posted.contains(&id), "the agent still asks: {posted}");

    let refused = call(
        &app,
        &token,
        "answer_post",
        json!({"question_id":id,"body":"yes"}),
    )
    .await;
    assert!(refused.contains("human only"), "{refused}");
    assert_eq!(status(&state, &id).await, "action");

    identity::create_member(&state.db, "other", "Other")
        .await
        .expect("member");
    let other = identity::issue_member_token(&state.db, "other")
        .await
        .expect("token")
        .0
        .token;
    let refused = call(
        &app,
        &other,
        "ask_respond",
        json!({"ask_id":id,"response":"withdraw","body":"no longer needed"}),
    )
    .await;
    assert!(refused.contains("only the member who asked"), "{refused}");
    assert_eq!(status(&state, &id).await, "action");

    call(
        &app,
        &token,
        "question_post",
        json!({"project_id":"p","subject":"Rebase first?"}),
    )
    .await;
    let own = inbox::list(&state.db, None, Some("p"), 10)
        .await
        .expect("list")
        .into_iter()
        .find(|item| item.event_id != id)
        .expect("the second question")
        .event_id;
    call(
        &app,
        &token,
        "ask_respond",
        json!({"ask_id":own,"response":"withdraw","body":"no longer needed"}),
    )
    .await;
    assert_eq!(status(&state, &own).await, "resolved");

    // A row from before members existed carries a label, here one that reads
    // like a member's id.
    state
        .db
        .connect()
        .expect("connect")
        .execute(
            "UPDATE events SET author_kind = 'legacy', member_id = NULL, agent = NULL, session_id = NULL WHERE id = ?1",
            [id.clone()],
        )
        .await
        .expect("make the ask a legacy row");
    let refused = call(
        &app,
        &token,
        "ask_respond",
        json!({"ask_id":id,"response":"withdraw","body":"no longer needed"}),
    )
    .await;
    assert!(refused.contains("only the member who asked"), "{refused}");
    assert_eq!(status(&state, &id).await, "action");

    let denied = agent_hub::http::router(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/questions/{id}/answer"))
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"body":"yes"}"#))
                .expect("request"),
        )
        .await
        .expect("response");
    assert!(denied.status().is_client_error(), "{}", denied.status());
    assert_eq!(status(&state, &id).await, "action");

    let answered = agent_hub::http::router(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/v1/questions/{id}/answer"))
                .header(header::AUTHORIZATION, "Bearer token")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"body":"yes"}"#))
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(answered.status(), StatusCode::OK);
    assert_eq!(status(&state, &id).await, "resolved");
}

#[test]
fn the_setting_refuses_a_value_it_does_not_know() {
    let home = common::temp::TempDir::new("human-answers-config");
    let resolve = |answers: Option<&str>| {
        Config::resolve(&|key: &str| match key {
            "HOME" => Some(home.display().to_string()),
            "AGENT_HUB_SYSTEM_CONFIG" => Some(home.join("none").display().to_string()),
            "HUB_ANSWERS" => answers.map(str::to_string),
            _ => None,
        })
        .map(|config| config.human_answers_only)
    };
    assert!(!resolve(None).expect("default"));
    assert!(!resolve(Some("any")).expect("any"));
    assert!(resolve(Some("human")).expect("human"));
    assert!(resolve(Some("humans")).is_err());
    assert!(resolve(Some(" ")).is_err());
}

#[test]
fn a_config_file_sets_the_rule_and_a_blank_there_is_refused() {
    let home = common::temp::TempDir::new("human-answers-file");
    let file = home.join("config.toml");
    let resolve = |answers: &str| {
        std::fs::write(&file, format!("[hub]\nanswers = \"{answers}\"\n")).expect("write");
        Config::resolve(&|key: &str| match key {
            "HOME" => Some(home.display().to_string()),
            "HUB_CONFIG" => Some(file.display().to_string()),
            _ => None,
        })
        .map(|config| config.human_answers_only)
    };
    assert!(resolve("human").expect("human"));
    assert!(!resolve("any").expect("any"));
    assert!(resolve(" ").is_err());
    assert!(resolve("").is_err());
}
