//! The phone link from a phone's side: pairing, a conversation, a swarm and files, over real sockets, with
//! dev/stand-in-betty.py in Betty's place.

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use shannon_lib::{
    hub::Hub,
    link::{Config, Link, new_code},
    store,
};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

struct Phone {
    ws: WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>,
    n: u64,
    /// What was pushed, in order.
    seen: Vec<Value>,
}

impl Phone {
    async fn connect(at: &str, secret: &str) -> Result<Phone, String> {
        let mut r = format!("ws://{at}/live").into_client_request().unwrap();
        r.headers_mut()
            .insert("authorization", format!("Bearer {secret}").parse().unwrap());
        let (ws, _) = connect_async(r).await.map_err(|e| e.to_string())?;
        Ok(Phone {
            ws,
            n: 0,
            seen: Vec::new(),
        })
    }

    async fn next(&mut self) -> Option<Value> {
        loop {
            let m = tokio::time::timeout(Duration::from_secs(20), self.ws.next())
                .await
                .expect("something within 20 seconds")?;
            match m.ok()? {
                Message::Text(t) => return serde_json::from_str(&t).ok(),
                Message::Close(_) => return None,
                _ => {}
            }
        }
    }

    async fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.n += 1;
        let m = json!({"id": self.n, "method": method, "params": params});
        self.ws.send(Message::text(m.to_string())).await.unwrap();
        loop {
            let v = self.next().await.ok_or("closed")?;
            if v["id"] == self.n {
                return match v.get("error") {
                    Some(e) => Err(e.as_str().unwrap().into()),
                    None => Ok(v["ok"].clone()),
                };
            }
            self.seen.push(v);
        }
    }

    /// Wait for a pushed event, looking first at what has come already.
    async fn until(&mut self, what: &str, f: impl Fn(&str, &Value) -> bool) -> Value {
        let mut i = 0;
        loop {
            while i < self.seen.len() {
                let v = &self.seen[i];
                if f(v["event"].as_str().unwrap_or(""), &v["payload"]) {
                    return v["payload"].clone();
                }
                i += 1;
            }
            let v = self
                .next()
                .await
                .unwrap_or_else(|| panic!("closed while waiting for {what}"));
            self.seen.push(v);
        }
    }
}

/// One test, because the settings folders and Betty's name come from the environment, which tests share.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_and_shannon_at_home() {
    let root = std::env::temp_dir().join(format!("shannon-link-{}", std::process::id()));
    let work = root.join("work/parser");
    std::fs::create_dir_all(&work).unwrap();
    let betty = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dev/stand-in-betty.py");
    // Nothing else runs yet, so the environment can be changed.
    unsafe {
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        std::env::set_var("XDG_STATE_HOME", root.join("state"));
        std::env::set_var("SHANNON_BETTY", betty);
        std::env::set_var("STAND_IN_PACE", "0");
    }
    let hub = Hub::new(Arc::new(|_, _| ()));
    let link = Link::new(
        hub.clone(),
        Config {
            bind: "127.0.0.1".into(),
            port: 0,
            ..Default::default()
        },
    );
    let at = link.start().await.unwrap().to_string();
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    // Without a secret there is nothing to see; a web page is turned away before that.
    assert!(Phone::connect(&at, "guess").await.is_err());
    let r = http
        .get(format!("http://{at}/"))
        .header("origin", "http://evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);

    // Pairing: a wrong code doesn't work, the right one works once.
    let pair = async |code: &str| {
        let r = http
            .post(format!("http://{at}/pair"))
            .json(&json!({"code": code, "name": "Pixel 9a"}))
            .send()
            .await
            .unwrap();
        r.json::<Value>().await.unwrap()
    };
    let code = new_code().unwrap();
    assert!(pair("AAAA-AAAA").await.get("error").is_some());
    let paired = pair(&code.to_lowercase()).await;
    let secret = paired["secret"].as_str().unwrap().to_string();
    assert!(pair(&code).await.get("error").is_some());
    // Five wrong tries end a code.
    let code = new_code().unwrap();
    for _ in 0..5 {
        pair("AAAA-AAAA").await;
    }
    assert!(pair(&code).await.get("error").is_some());
    let kept = std::fs::read_to_string(root.join("config/shannon-v2/phone-link.json")).unwrap();
    assert!(kept.contains("Pixel 9a") && !kept.contains(&secret));

    // A conversation.
    let mut phone = Phone::connect(&at, &secret).await.unwrap();
    let state = phone.call("state", json!({})).await.unwrap();
    assert_eq!(state["sessions"], json!([]));
    // On this computer, or over a real login (SHANNON_TEST_SSH=user@computer, with the stand-in as `betty` there).
    let host = std::env::var("SHANNON_TEST_SSH").unwrap_or_default();
    let profiles = phone.call("profiles", json!({"host": host})).await.unwrap();
    assert_eq!(profiles[0]["name"], "gemma");
    let start = json!({"cwd": work, "profile": "gemma", "mode": "default", "host": host});
    let id = phone.call("start_session", start).await.unwrap();
    phone
        .until("the model", |e, p| {
            e == "session" && p["model"] == "Gemma 4 27B"
        })
        .await;
    phone.call("focus", json!({"session": id})).await.unwrap();
    let ask = json!({"session": id, "message": {"type": "request", "text": "Add a rest timer"}});
    phone.call("send", ask).await.unwrap();
    let s = phone
        .until("an approval", |e, p| {
            e == "session" && p["waiting"].is_object()
        })
        .await;
    assert_eq!(s["topic"], "Add a rest timer");
    let call = s["waiting"]["id"].clone();
    let h = phone.call("history", json!({"session": id})).await.unwrap();
    let kinds: Vec<&str> = h["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds[..3], ["ready", "turn_start", "thinking"]);
    assert_eq!(kinds.last(), Some(&"approval_request"));
    let yes = json!({"session": id, "message": {"type": "approval", "id": call, "answer": "once"}});
    phone.call("send", yes).await.unwrap();
    let file = phone.until("the report", |e, _| e == "file").await;
    let done = phone
        .until("the end", |e, p| {
            e == "session"
                && p["busy"] == false
                && p["last"].as_str().is_some_and(|l| !l.is_empty())
        })
        .await;
    assert!(done["last"].as_str().unwrap().contains("14 tests pass"));

    // The file it sent, and one the person asks for.
    assert_eq!(file["name"], "rest-timer-report.md");
    let get = |id: &str, secret: &str| {
        http.get(format!("http://{at}/files/{id}"))
            .bearer_auth(secret)
            .send()
    };
    let fid = file["id"].as_str().unwrap();
    assert_eq!(get(fid, "guess").await.unwrap().status(), 401);
    let got = get(fid, &secret).await.unwrap().text().await.unwrap();
    assert!(got.starts_with("# Rest timer"));
    let f = json!({"session": id, "path": "rest_timer.dart"});
    let f = phone.call("fetch", f).await.unwrap();
    let got = get(f["id"].as_str().unwrap(), &secret).await.unwrap();
    assert!(got.text().await.unwrap().contains("RestTimer"));
    let bad = json!({"session": id, "path": "/etc/passwd"});
    assert!(phone.call("fetch", bad).await.is_err());

    // A swarm: the phone starts the one that was last set up on the computer.
    assert!(phone.call("swarm_start", json!({})).await.is_err());
    let agent = |name: &str, role: &str| json!({"name": name, "role": role, "profile": "qwen", "workdir": root.join("work").join(name)});
    let swarm = json!({"agents": [agent("lead", "coordinator"), agent("builder", "worker"), agent("tester", "worker")]});
    store::save("swarm", &swarm).unwrap();
    phone.call("swarm_start", json!({})).await.unwrap();
    let post = json!({"to": "lead", "text": "Build a unit converter"});
    phone.call("swarm_post", post).await.unwrap();
    phone
        .until("the swarm's report", |e, p| {
            e == "swarm" && p["message"]["to"] == "person" && p["message"]["from"] == "lead"
        })
        .await;
    let zip = phone
        .until("the swarm's file", |e, p| {
            e == "file" && p["name"] == "converter.zip"
        })
        .await;
    assert_eq!(zip["from"], "lead");
    let units = phone.call("swarm_file", json!({"name": "units.py"})).await;
    assert!(units.unwrap().as_str().unwrap().contains("def convert"));
    // The same file whole, as the phone saves it, and only for a phone that is paired.
    let whole = |name: &str, secret: &str| {
        http.get(format!("http://{at}/board/{name}"))
            .bearer_auth(secret)
            .send()
    };
    assert_eq!(whole("units.py", "guess").await.unwrap().status(), 401);
    let got = whole("units.py", &secret).await.unwrap();
    assert!(got.text().await.unwrap().contains("def convert"));
    assert_eq!(whole("none.py", &secret).await.unwrap().status(), 404);
    let h = phone.call("history", json!({"session": "swarm:builder"}));
    assert!(!h.await.unwrap()["events"].as_array().unwrap().is_empty());
    phone.call("swarm_stop", json!({})).await.unwrap();

    // Ended conversations leave the list, and a phone taken off the list is cut off.
    phone
        .call("stop_session", json!({"session": id}))
        .await
        .unwrap();
    let state = phone.call("state", json!({})).await.unwrap();
    assert_eq!(state["sessions"], json!([]));
    assert_eq!(state["swarm"], Value::Null);
    let pid = link.config().phones[0].id.clone();
    link.forget(&pid).unwrap();
    while phone.next().await.is_some() {}
    assert!(Phone::connect(&at, &secret).await.is_err());
    link.stop();
    let _ = std::fs::remove_dir_all(root);
}
