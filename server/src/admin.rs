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
    Status,
    Setup {
        key: String,
        email: String,
        password: String,
    },
    Login {
        email: String,
        password: String,
    },
    Logout,
    List,
    Configure {
        opened: bool,
        lobby: Option<String>,
    },
    CreateAccount {
        name: String,
        room: Option<String>,
    },
    Assign {
        name: String,
        room: String,
        enabled: bool,
    },
    RotateKey {
        name: String,
    },
    DeleteAccount {
        name: String,
    },
    CreateRoom {
        name: String,
        leader: String,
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
    let result = match execute(&hub, req, key).await {
        Ok(data) => (StatusCode::OK, data),
        Err(err) => {
            let text = if err.downcast_ref::<rusqlite::Error>().is_some() {
                "Opération impossible. Vérifiez le nom et les affectations.".to_owned()
            } else {
                err.to_string()
            };
            let status = if text == "Session invalide ou expirée" {
                StatusCode::UNAUTHORIZED
            } else {
                StatusCode::BAD_REQUEST
            };
            (status, json!({"error":text}))
        }
    };
    (result.0, [("cache-control", "no-store")], Json(result.1))
}

async fn execute(hub: &Shared, req: Request, key: String) -> Result<Value> {
    use Request::*;
    let bootstrap = match &req {
        Setup { key, .. } => Some(key.clone()),
        _ => None,
    };
    if let Setup {
        email, password, ..
    }
    | Login { email, password } = req
    {
        return Ok(json!({"session":accounts::authenticate(hub,bootstrap,email,password).await?}));
    }
    run(hub,move|h|{
        let db=&mut h.db;
        if matches!(req,Status){
            return Ok(json!({"setup":db.query_row("SELECT NOT EXISTS(SELECT 1 FROM administrator)",[],|r|r.get::<_,bool>(0))?}));
        }
        let digest=db::digest(&key);
        ensure!(db.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE hash=? AND expires>unixepoch())",[&digest],|r|r.get::<_,bool>(0))?,"Session invalide ou expirée");
        let mut reply=json!({});
        match req {
            Logout=>{db.execute("DELETE FROM sessions WHERE hash=?",[digest])?;}
            Configure{opened,lobby}=>{db.execute("UPDATE policy SET opened=?, lobby=?",rusqlite::params![opened,lobby])?;}
            CreateAccount{name,room}=>{
                let tx=db.transaction()?;
                reply["key"]=db::account(&tx,&name,false)?.into();
                if let Some(room)=room {db::assign(&tx,&name,&room,true)?;}
                tx.commit()?;
            }
            RotateKey{name}=>reply["key"]=db::account(db,&name,true)?.into(),
            Assign{name,room,enabled}=>db::assign(db,&name,&room,enabled)?,
            List=>{
                let mut users=db.prepare("SELECT a.name,p.email FROM accounts a LEFT JOIN players p USING(name) ORDER BY a.name")?;
                let accounts=users.query_map([],|r|Ok(json!({"name":r.get::<_,String>(0)?,"email":r.get::<_,Option<String>>(1)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
                let mut groups=db.prepare("SELECT name,leader FROM rooms ORDER BY name")?;
                let rooms=groups.query_map([],|r|{
                    let name:String=r.get(0)?;
                    let online=h.rooms.get(&name).map_or(0,|r|r.state.members.len());
                    Ok(json!({"name":name,"leader":r.get::<_,String>(1)?,"online":online}))
                })?.collect::<rusqlite::Result<Vec<_>>>()?;
                let (opened,lobby):(bool,Option<String>)=db.query_row("SELECT opened,lobby FROM policy",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
                let mut q=db.prepare("SELECT player,room FROM memberships")?;
                let members=q.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
                reply=json!({"accounts":accounts,"rooms":rooms,"version":mira_protocol::VERSION,"opened":opened,"lobby":lobby,"members":members});
            }
            DeleteAccount{name}=>{
                ensure!(db.query_row("SELECT COUNT(*) FROM rooms WHERE leader=? COLLATE NOCASE",[&name],|r|r.get::<_,i64>(0))?==0,"Transférez d’abord les espaces de ce chef.");
                ensure!(db.execute("DELETE FROM accounts WHERE name=?",[name])?==1,"Compte absent");
            }
            CreateRoom{name,leader}=>{db::room(db,&name,&leader)?;}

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
