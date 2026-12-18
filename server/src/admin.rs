use crate::{Shared, accounts, db, run};
use anyhow::{Result, ensure};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/admin",get(||async{(
            [("content-security-policy","default-src 'none'; script-src 'self'; style-src 'self'; base-uri 'none'; connect-src 'self'; frame-ancestors 'none'; form-action 'none'"),
             ("referrer-policy","no-referrer"),("cache-control","no-store")],
            Html(include_str!("admin.html"))) }))
        .route("/admin.css",get(||async{([("content-type","text/css; charset=utf-8")],include_str!("admin.css"))}))
        .route("/admin.js",get(||async{([("content-type","text/javascript; charset=utf-8")],include_str!("admin.js"))}))
        .route("/admin/api",post(api))
        .layer(DefaultBodyLimit::max(8192))
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    List,
    CreateAccount {
        name: String,
        email: String,
        password: String,
    },
    ResetAccount {
        name: String,
        email: String,
        password: String,
    },
    DeleteAccount {
        name: String,
    },
    CreateRoom {
        name: String,
        leader: String,
    },
    RotateInvite {
        name: String,
    },
    DeleteRoom {
        name: String,
    },
    Transfer {
        name: String,
        leader: String,
    },
}

async fn api(
    State(hub): State<Shared>,
    headers: HeaderMap,
    Json(req): Json<Request>,
) -> impl IntoResponse {
    let key = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .unwrap_or_default()
        .to_owned();
    let result = if !key.starts_with("admin_")
        || !run(&hub, move |h| db::admin(&h.db, &key))
            .await
            .unwrap_or(false)
    {
        (
            StatusCode::UNAUTHORIZED,
            json!({"error":"Clé d’administration invalide"}),
        )
    } else {
        match execute(&hub, req).await {
            Ok(data) => (StatusCode::OK, data),
            Err(err) => {
                let text = if err.downcast_ref::<rusqlite::Error>().is_some() {
                    "Opération impossible. Vérifiez le nom et le chef de l’espace.".into()
                } else {
                    err.to_string()
                };
                (StatusCode::BAD_REQUEST, json!({"error":text}))
            }
        }
    };
    (result.0, [("cache-control", "no-store")], Json(result.1))
}

async fn execute(hub: &Shared, req: Request) -> Result<Value> {
    use Request::*;
    let reset = matches!(req, ResetAccount { .. });
    if let CreateAccount {
        name,
        email,
        password,
    }
    | ResetAccount {
        name,
        email,
        password,
    } = req
    {
        accounts::create(hub, name, email, password, reset).await?;
        return Ok(json!({}));
    }
    run(hub,move|h|{
        let db=&h.db;
        let mut reply=json!({});
        match req {
            List=>{
                let mut users=db.prepare("SELECT a.name,p.email FROM accounts a LEFT JOIN players p USING(name) ORDER BY a.name")?;
                let accounts=users.query_map([],|r|Ok(json!({"name":r.get::<_,String>(0)?,"email":r.get::<_,Option<String>>(1)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
                let mut groups=db.prepare("SELECT name,leader FROM rooms ORDER BY name")?;
                let rooms=groups.query_map([],|r|{
                    let name:String=r.get(0)?;
                    let online=h.rooms.get(&name).map_or(0,|r|r.state.members.len());
                    Ok(json!({"name":name,"leader":r.get::<_,String>(1)?,"online":online}))
                })?.collect::<rusqlite::Result<Vec<_>>>()?;
                reply=json!({"accounts":accounts,"rooms":rooms,"version":mira_protocol::VERSION});
            }
            DeleteAccount{name}=>{
                ensure!(db.query_row("SELECT COUNT(*) FROM rooms WHERE leader=? COLLATE NOCASE",[&name],|r|r.get::<_,i64>(0))?==0,"Transférez d’abord les espaces de ce chef.");
                ensure!(db.execute("DELETE FROM accounts WHERE name=?",[name])?==1,"Compte absent");
            }
            CreateRoom{name,leader}=>reply["invite"]=db::room(db,&name,&leader)?.into(),
            RotateInvite{name}=>reply["invite"]=db::rotate_room(db,&name)?.into(),
            DeleteRoom{name}=>{
                ensure!(db.execute("DELETE FROM rooms WHERE name=?",[&name])?==1,"Espace absent");
                h.rooms.retain(|n,_|!n.eq_ignore_ascii_case(&name));
            }
            Transfer{name,leader}=>{
                let (room,leader):(String,String)=db.query_row("UPDATE rooms SET leader=(SELECT name FROM accounts WHERE name=?1) WHERE name=?2 RETURNING name,leader",[leader,name],|r|Ok((r.get(0)?,r.get(1)?)))?;
                if let Some(active)=h.rooms.get_mut(&room){
                    active.state.leader=leader;
                    active.publish();
                }
            }
            _=>unreachable!(),
        }
        Ok(reply)
    }).await
}
