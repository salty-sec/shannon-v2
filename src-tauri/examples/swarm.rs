//! Run a swarm without the window, for testing: `cargo run --example swarm -- CONFIG.json "the task"`.
//!
//! CONFIG.json is a swarm as Shannon keeps it (~/.config/shannon/swarm.json). The task goes to the coordinator; the
//! board's messages, its tasks, the agents' status changes and their steps are printed as they happen, and the run ends
//! when every task is done and the coordinator has reported to the person (or after `SWARM_MINUTES`, 30 by default).
use serde_json::Value;
use shannon_lib::{
    board::Emit,
    swarm::{Swarm, SwarmConfig},
};
use std::sync::{Arc, Mutex};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(path), Some(task)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: swarm CONFIG.json \"the task\"");
        std::process::exit(2);
    };
    let config: SwarmConfig =
        serde_json::from_str(&std::fs::read_to_string(path).expect("read the config"))
            .expect("parse the config");
    let minutes: f64 = std::env::var("SWARM_MINUTES")
        .ok()
        .and_then(|m| m.parse().ok())
        .unwrap_or(30.0);
    let t0 = std::time::Instant::now();
    let done = Arc::new(Mutex::new(false));
    let last_status = Arc::new(Mutex::new(
        std::collections::HashMap::<String, String>::new(),
    ));
    let d = done.clone();
    let emit: Emit = Arc::new(move |name: &str, e: Value| {
        let at = format!("{:>6.1}s", t0.elapsed().as_secs_f64());
        if name != "swarm" {
            return;
        }
        match e["type"].as_str() {
            Some("message") => {
                let m = &e["message"];
                println!(
                    "{at} MSG #{} {} -> {} [{}]\n        {}",
                    m["id"],
                    m["from"].as_str().unwrap_or(""),
                    m["to"].as_str().unwrap_or(""),
                    m["kind"].as_str().unwrap_or(""),
                    m["text"].as_str().unwrap_or("").replace('\n', "\n        ")
                );
                if m["to"] == "person" && m["from"] != "board" && m["kind"] != "question" {
                    *d.lock().unwrap() = true;
                }
            }
            Some("agent") => {
                let a = &e["agent"];
                let name = a["name"].as_str().unwrap_or("").to_string();
                let status = format!(
                    "{} ctx {}/{}",
                    a["status"].as_str().unwrap_or(""),
                    a["context_used"],
                    a["context_max"]
                );
                let mut g = last_status.lock().unwrap();
                let st = a["status"].as_str().unwrap_or("").to_string();
                if g.get(&name)
                    .map(|s| s.split(' ').next() != Some(st.as_str()))
                    .unwrap_or(true)
                {
                    println!(
                        "{at} AGENT {name}: {status} ({})",
                        a["detail"].as_str().unwrap_or("")
                    );
                }
                g.insert(name, status);
            }
            Some("task") => {
                let t = &e["task"];
                // What was said before this isn't the report on it.
                *d.lock().unwrap() = false;
                println!(
                    "{at} TASK {} [{}] {} ({})",
                    t["id"],
                    t["status"].as_str().unwrap_or(""),
                    t["title"].as_str().unwrap_or(""),
                    match t["owner"].as_str().unwrap_or("") {
                        "" => "open",
                        owner => owner,
                    }
                );
            }
            Some("file") => println!(
                "{at} FILE {} by {} ({} chars)",
                e["file"]["name"].as_str().unwrap_or(""),
                e["file"]["by"].as_str().unwrap_or(""),
                e["file"]["size"]
            ),
            Some("activity") => {
                let what = e["what"].as_str().unwrap_or("");
                if what != "board" {
                    let text: String = e["text"].as_str().unwrap_or("").chars().take(150).collect();
                    println!(
                        "{at}   {} {what}: {}",
                        e["agent"].as_str().unwrap_or(""),
                        text.replace('\n', " ")
                    );
                }
            }
            _ => {}
        }
    });
    tauri::async_runtime::block_on(async move {
        let swarm = Swarm::start(emit, config, None)
            .await
            .expect("start the swarm");
        let coordinator = swarm.board.snapshot()["agents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["role"] == "coordinator")
            .unwrap()["name"]
            .as_str()
            .unwrap()
            .to_string();
        // Wait for the coordinator to be ready, then give it the task.
        for _ in 0..600 {
            let s = swarm
                .board
                .agent(&coordinator)
                .map(|a| a.status)
                .unwrap_or_default();
            if s != "starting" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        swarm.post(&coordinator, task).expect("give it the task");
        let is_done = || *done.lock().unwrap() && swarm.board.unfinished().is_empty();
        while !is_done() && t0.elapsed().as_secs_f64() < minutes * 60.0 {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
        println!(
            "{:>6.1}s done: {}",
            t0.elapsed().as_secs_f64(),
            if is_done() {
                "the coordinator reported"
            } else {
                "time ran out"
            }
        );
        swarm.stop().await;
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    });
}
