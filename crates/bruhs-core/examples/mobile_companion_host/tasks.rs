//! Isolated durable-task host for the companion's owner and guest flows.
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use bruhs_models::{coordination::CoordinationCommand, Uuid};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

type Shared = Arc<Mutex<Tasks>>;
struct Tasks {
    owner: String,
    guest: String,
    rows: Vec<Value>,
    interrupt_once: bool,
}
fn row(id: &str, title: &str, model: &str, path: &str) -> Value {
    json!({"id":id,"parent_id":null,"title":title,"project_path":path,"working_path":path,"model":model,
        "permission_mode":"default","state":"completed","messages":[],"live_output":"","error":null,"approvals":[]})
}
impl Tasks {
    fn role(&self, headers: &HeaderMap) -> Result<bool, StatusCode> {
        let bearer = headers
            .get("authorization")
            .and_then(|h| h.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "));
        match bearer {
            Some(value) if value == self.owner => Ok(true),
            Some(value) if value == self.guest => Ok(false),
            _ => Err(StatusCode::UNAUTHORIZED),
        }
    }
    fn snapshot(&self, owner: bool) -> Value {
        let mut rows = self.rows.clone();
        if !owner {
            for row in &mut rows {
                row["project_path"] = json!("");
                row["working_path"] = json!("");
                row["approvals"] = json!([]);
            }
        }
        json!({"revision":1,"can_control":owner,"tasks":rows,"specs":[],"guest_proposals":[]})
    }
    fn task(&mut self, id: &str) -> Result<&mut Value, StatusCode> {
        self.rows
            .iter_mut()
            .find(|t| t["id"] == id)
            .ok_or(StatusCode::NOT_FOUND)
    }
    fn command(&mut self, cmd: CoordinationCommand) -> Result<(), StatusCode> {
        match cmd {
            CoordinationCommand::Create { task, parent_id } => {
                let mut new = row(
                    &Uuid::new_v4().to_string(),
                    &task.title,
                    &task.model,
                    &task.project_path,
                );
                new["parent_id"] = json!(parent_id);
                new["permission_mode"] = json!(task.permission_mode);
                new["isolation"] = json!(task.isolation);
                new["messages"] = json!([{"role":"user","text":task.prompt,"at":0}]);
                self.rows.push(new);
            }
            CoordinationCommand::Send { id, prompt } => {
                self.task(id.as_str())?["messages"]
                    .as_array_mut()
                    .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?
                    .push(json!({"role":"user","text":prompt,"at":0}));
            }
            CoordinationCommand::Approval { id, request_id, .. } => {
                let approvals = self.task(id.as_str())?["approvals"]
                    .as_array_mut()
                    .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
                let count = approvals.len();
                approvals.retain(|a| a["id"] != request_id);
                if approvals.len() == count {
                    return Err(StatusCode::CONFLICT);
                }
            }
            CoordinationCommand::Fork {
                id,
                title,
                model,
                prompt,
                ..
            } => {
                let path = self.task(id.as_str())?["project_path"]
                    .as_str()
                    .unwrap_or_default();
                let mut new = row(&Uuid::new_v4().to_string(), &title, &model, path);
                new["parent_id"] = json!(id);
                new["messages"] = json!([{"role":"user","text":prompt,"at":0}]);
                self.rows.push(new);
            }
            CoordinationCommand::Cancel { id } => {
                self.task(id.as_str())?["state"] = json!("cancelled")
            }
            CoordinationCommand::ScheduleReset { id } => {
                self.task(id.as_str())?["resume_at"] = json!(1)
            }
            _ => return Err(StatusCode::UNPROCESSABLE_ENTITY),
        }
        Ok(())
    }
}

async fn snapshot(
    State(state): State<Shared>,
    headers: HeaderMap,
) -> Result<Json<Value>, StatusCode> {
    let tasks = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(tasks.snapshot(tasks.role(&headers)?)))
}
async fn command(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(cmd): Json<CoordinationCommand>,
) -> Result<Json<Value>, StatusCode> {
    let mut tasks = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if !tasks.role(&headers)? {
        return Err(StatusCode::FORBIDDEN);
    }
    tasks.command(cmd)?;
    if std::mem::take(&mut tasks.interrupt_once) {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(Json(tasks.snapshot(true)))
}
async fn propose(
    State(state): State<Shared>,
    headers: HeaderMap,
    Json(input): Json<Value>,
) -> Result<Json<Value>, StatusCode> {
    let tasks = state
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if tasks.role(&headers)? {
        return Err(StatusCode::FORBIDDEN);
    }
    let task_id = tasks.rows[0]["id"].clone();
    drop(tasks);
    let text = input["text"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(StatusCode::BAD_REQUEST)?;
    Ok(Json(
        json!({"id":Uuid::new_v4(),"task_id":task_id,"text":text,"at":0}),
    ))
}

pub async fn start(interrupt_once: bool) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let mut initial = row("fixture-task", "Review task", "fixture/default", "/fixture");
    initial["approvals"] = json!([{"id":"first","tool":"Edit","input":{"file":"one.txt"}},{"id":"second","tool":"Edit","input":{"file":"two.txt"}}]);
    let tasks = Tasks {
        owner: Uuid::new_v4().to_string(),
        guest: Uuid::new_v4().to_string(),
        rows: vec![initial],
        interrupt_once,
    };
    println!(
        "Task host http://{}\nFixture owner {}\nFixture guest {}",
        listener.local_addr()?,
        tasks.owner,
        tasks.guest
    );
    let app = Router::new()
        .route("/api/tasks", get(snapshot))
        .route("/api/commands", post(command))
        .route("/api/proposals", post(propose))
        .with_state(Arc::new(Mutex::new(tasks)));
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            eprintln!("Task fixture stopped: {e}")
        }
    });
    Ok(())
}
