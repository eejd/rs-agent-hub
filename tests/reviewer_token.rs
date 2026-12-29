//! A reviewer's token: the human's for the questions of its projects, and
//! nothing for anything else.

use agent_hub::app::AppState;
use agent_hub::config::Config;
use agent_hub::http::router;
use agent_hub::mcp::http_router;
use agent_hub::store::{identity, inbox, projects};
use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::{Value, json};
use tower::ServiceExt;

mod common;

use common::http::text_body;
use common::state::{ADMIN_TOKEN, TestState};
use common::stdio::PROTOCOL_VERSION;

async fn rest(
    state: &AppState,
    token: &str,
    method: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = router(state.clone())
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header(header::HOST, "127.0.0.1")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .expect("request"),
        )
        .await
        .expect("response");
    let status = response.status();
    let text = text_body(response).await;
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

async fn mcp(
    app: &Router,
    bearer: &str,
    session: Option<&str>,
    body: Value,
) -> (StatusCode, Option<String>, String) {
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
    (response.status(), id, text_body(response).await)
}

fn initialize() -> Value {
    json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{
        "protocolVersion":PROTOCOL_VERSION,"capabilities":{},"clientInfo":{"name":"claude-code","version":"0"}}})
}

struct World {
    state: TestState,
    person: String,
    agent: String,
}

/// A hub where `person` reviews project `mine` and `box` works in `mine` and
/// `other`, neither of which is confidential.
async fn world(tag: &str) -> World {
    let state = common::state::open_with(tag, |config| {
        config.human_answers_only = true;
        config.reviewers = vec!["person".to_string()];
    })
    .await;
    for project in ["mine", "other"] {
        projects::create(&state.db, project, project)
            .await
            .expect("project");
    }
    let mut tokens = Vec::new();
    for member in ["person", "box"] {
        identity::create_member(&state.db, member, member)
            .await
            .expect("member");
        tokens.push(
            identity::issue_member_token(&state.db, member)
                .await
                .expect("token")
                .0
                .token,
        );
    }
    identity::add_grant(&state.db, "person", "mine")
        .await
        .expect("grant");
    let agent = tokens.pop().expect("box");
    let person = tokens.pop().expect("person");
    World {
        state,
        person,
        agent,
    }
}

impl World {
    /// The agent posts an event that waits on the human. Returns its id.
    async fn ask(&self, tool: &str, arguments: Value) -> String {
        let project = arguments["project_id"]
            .as_str()
            .expect("project")
            .to_string();
        let app = http_router(self.state.clone());
        let (_, session, _) = mcp(&app, &self.agent, None, initialize()).await;
        let session = session.expect("session");
        mcp(
            &app,
            &self.agent,
            Some(&session),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        )
        .await;
        let (_, _, posted) = mcp(
            &app,
            &self.agent,
            Some(&session),
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool,"arguments":arguments}}),
        )
        .await;
        let id = inbox::list(&self.state.db, None, Some(&project), 1)
            .await
            .expect("list")
            .first()
            .unwrap_or_else(|| panic!("nothing waits after {posted}"))
            .event_id
            .clone();
        assert!(posted.contains(&id), "{posted}");
        id
    }

    async fn question(&self, project: &str, subject: &str) -> String {
        self.ask(
            "question_post",
            json!({"project_id":project,"subject":subject}),
        )
        .await
    }

    async fn as_person(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        rest(&self.state, &self.person, method, path, body).await
    }
}

#[tokio::test]
async fn a_reviewer_reads_and_answers_as_the_human() {
    let w = world("reviewer-answers").await;
    let id = w.question("mine", "Which region?").await;

    let (status, scope) = w.as_person("GET", "/api/v1/me/review", Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(scope, json!({"reviewer":"person","projects":["mine"]}));
    let (_, scope) = rest(
        &w.state,
        ADMIN_TOKEN,
        "GET",
        "/api/v1/me/review",
        Value::Null,
    )
    .await;
    assert_eq!(scope, json!({"reviewer":null,"projects":null}));

    let (status, _) = w
        .as_person(
            "POST",
            &format!("/api/v1/inbox/{id}/nudge"),
            json!({"ask":"context","note":"For what?"}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = w
        .as_person(
            "POST",
            &format!("/api/v1/questions/{id}/answer"),
            json!({"body":"North"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = w
        .as_person(
            "POST",
            &format!("/api/v1/inbox/{id}/follow-up"),
            json!({"body":"South, sorry"}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (_, item) = w
        .as_person("GET", &format!("/api/v1/inbox/{id}"), Value::Null)
        .await;
    assert_eq!(item["answer"]["body"], "North");
    assert_eq!(item["answer"]["author"], json!({"kind":"human"}));
    let (_, thread) = w
        .as_person("GET", &format!("/api/v1/inbox/{id}/thread"), Value::Null)
        .await;
    let written: Vec<_> = thread["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter(|entry| entry["role"] != "ask")
        .map(|entry| entry["author"]["kind"].as_str().expect("kind"))
        .collect();
    assert_eq!(written, ["human", "human", "human"]);
}

#[tokio::test]
async fn a_reviewer_sees_no_other_project_and_no_approval() {
    let w = world("reviewer-scope").await;
    let mine = w.question("mine", "Mine?").await;
    let other = w.question("other", "Other?").await;
    let approval = w
        .ask(
            "signal_append",
            json!({"project_id":"mine","kind":"approval","summary":"Deploy?"}),
        )
        .await;

    let (_, listed) = w
        .as_person("GET", "/api/v1/inbox?limit=1", Value::Null)
        .await;
    let ids: Vec<_> = listed["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| item["event_id"].as_str().expect("id"))
        .collect();
    // The newer approval takes no place on the page.
    assert_eq!(ids, [mine.as_str()]);
    let (_, listed) = w
        .as_person("GET", "/api/v1/inbox?project=other", Value::Null)
        .await;
    assert_eq!(listed["items"], json!([]));

    let mut refusals = Vec::new();
    for id in [
        other.as_str(),
        approval.as_str(),
        "01ZZZZZZZZZZZZZZZZZZZZZZZZ",
    ] {
        for (method, path, body) in [
            ("GET", format!("/api/v1/inbox/{id}"), Value::Null),
            ("GET", format!("/api/v1/inbox/{id}/thread"), Value::Null),
            (
                "POST",
                format!("/api/v1/questions/{id}/answer"),
                json!({"body":"x"}),
            ),
            (
                "POST",
                format!("/api/v1/inbox/{id}/nudge"),
                json!({"ask":"context"}),
            ),
            (
                "POST",
                format!("/api/v1/inbox/{id}/follow-up"),
                json!({"body":"x"}),
            ),
        ] {
            let (status, problem) = w.as_person(method, &path, body).await;
            refusals.push((status, problem["detail"].clone()));
        }
    }
    refusals.dedup();
    assert_eq!(
        refusals,
        [(StatusCode::FORBIDDEN, json!("not found or not permitted"))]
    );
    for id in [&other, &approval] {
        let item = inbox::get(&w.state.db, id)
            .await
            .expect("read")
            .expect("item");
        assert_eq!(item.status, "action");
        assert!(item.nudge.is_none());
    }

    identity::remove_grant(&w.state.db, "person", "mine")
        .await
        .expect("ungrant");
    let (status, _) = w
        .as_person(
            "POST",
            &format!("/api/v1/questions/{mine}/answer"),
            json!({"body":"x"}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Every route the hub serves refuses the token, but for those that review and
/// those that ask for no credential.
#[tokio::test]
async fn a_reviewers_token_opens_nothing_else() {
    const REVIEW: [(&str, &str); 8] = [
        // Tells any token its own state.
        ("GET", "/api/v1/enrol/status"),
        ("GET", "/api/v1/me/review"),
        ("GET", "/api/v1/inbox"),
        ("GET", "/api/v1/inbox/{event_id}"),
        ("GET", "/api/v1/inbox/{event_id}/thread"),
        ("POST", "/api/v1/inbox/{event_id}/nudge"),
        ("POST", "/api/v1/inbox/{event_id}/follow-up"),
        ("POST", "/api/v1/questions/{id}/answer"),
    ];
    let w = world("reviewer-closed").await;
    let mut reached = Vec::new();
    for path in agent_hub::http::route_paths() {
        if !path.starts_with("/api/") {
            continue;
        }
        let concrete = path
            .split('/')
            .map(|part| if part.starts_with('{') { "mine" } else { part })
            .collect::<Vec<_>>()
            .join("/");
        for method in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
            if REVIEW.contains(&(method, path)) {
                continue;
            }
            let (with, _) = w.as_person(method, &concrete, json!({})).await;
            let (without, _) = rest(&w.state, "not-a-token", method, &concrete, json!({})).await;
            // A route that answers a stranger the same way asks for no
            // credential.
            if with != without && with != StatusCode::FORBIDDEN && with != StatusCode::UNAUTHORIZED
            {
                reached.push(format!("{method} {path}: {with}"));
            }
            assert!(
                !with.is_success() || without.is_success(),
                "{method} {path} let the reviewer in"
            );
        }
    }
    assert_eq!(reached, Vec::<String>::new());

    let (status, session, body) =
        mcp(&http_router(w.state.clone()), &w.person, None, initialize()).await;
    assert!(
        status.is_client_error() && session.is_none(),
        "{status} {body}"
    );
}

#[tokio::test]
async fn a_revoked_token_an_agents_and_an_unlisted_members_are_refused() {
    let w = world("reviewer-revoked").await;
    let (status, _) = rest(&w.state, &w.agent, "GET", "/api/v1/inbox", Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = rest(
        &w.state,
        ADMIN_TOKEN,
        "DELETE",
        "/api/v1/members/person/token",
        Value::Null,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, problem) = w.as_person("GET", "/api/v1/inbox", Value::Null).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(problem["details"]["reason"], "token_revoked");
}

#[tokio::test]
async fn nobody_enrols_under_a_reviewers_name() {
    let state = common::state::open_with("reviewer-enrol", |config| {
        config.reviewers = vec!["person".to_string()];
    })
    .await;
    let enrol = |body: Value| rest_unsigned(&state, body);
    let (status, _) = enrol(json!({"member":"person","display_name":"Box","why":"work"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = enrol(json!({"display_name":"Person","why":"work"})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = enrol(json!({"member":"box","display_name":"Box","why":"work"})).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let (status, _) = rest(
        &state,
        ADMIN_TOKEN,
        "POST",
        "/api/v1/enrol/box/approve",
        json!({"member":"person"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

async fn rest_unsigned(state: &AppState, body: Value) -> (StatusCode, Value) {
    rest(state, "none", "POST", "/api/v1/enrol", body).await
}

#[test]
fn the_setting_lists_members() {
    let resolve = |reviewers: Option<&str>| {
        let home = common::temp::TempDir::new("reviewer-config");
        Config::resolve(&|key: &str| match key {
            "HOME" => Some(home.display().to_string()),
            "AGENT_HUB_SYSTEM_CONFIG" => Some(home.join("none").display().to_string()),
            "HUB_REVIEWERS" => reviewers.map(str::to_string),
            _ => None,
        })
        .map(|config| config.reviewers)
    };
    assert_eq!(resolve(None).expect("default"), Vec::<String>::new());
    assert_eq!(resolve(Some("ann, bo")).expect("two"), ["ann", "bo"]);
    for bad in ["human", "local", "Ann Lee"] {
        assert!(resolve(Some(bad)).is_err(), "{bad}");
    }
}
