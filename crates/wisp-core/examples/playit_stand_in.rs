//! Runs the stand-in for playit.gg's API on this computer, to try the whole app against a full
//! account or a lost link: start a development build of Wisp with
//! `WISP_PLAYIT_API=http://127.0.0.1:4610`, and change what playit says from another terminal:
//!
//!   curl -s 127.0.0.1:4611 -d '{"key":"test","allowed":1,"add":["Old one"],"remove":["Old one"],"forgotten":false,"down":false}'
//!
//!   cargo run -p wisp-core --features playit --example playit_stand_in

#[path = "../src/playit/stand_in.rs"]
#[allow(dead_code)]
mod stand_in;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

fn main() {
    let api = TcpListener::bind("127.0.0.1:4610").expect("port 4610");
    std::thread::spawn(move || stand_in::serve(api));
    println!("playit's stand-in answers on 127.0.0.1:4610; change it on 127.0.0.1:4611");
    for mut stream in TcpListener::bind("127.0.0.1:4611").expect("port 4611").incoming().flatten() {
        let mut reader = BufReader::new(stream.try_clone().expect("the connection"));
        let mut length = 0;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0; length];
        let _ = reader.read_exact(&mut body);
        let change: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
        let said = {
            let mut stands = stand_in::stands();
            let mut stand = stands.remove(change["key"].as_str().unwrap_or("test")).unwrap_or_default();
            if let Some(allowed) = change["allowed"].as_u64() {
                stand.allowed = allowed as usize;
            }
            for (name, flag) in [("forgotten", &mut stand.forgotten), ("down", &mut stand.down), ("tooOld", &mut stand.too_old), ("keepsOthers", &mut stand.keeps_others)] {
                *flag = change[name].as_bool().unwrap_or(*flag);
            }
            let names = |field: &str| change[field].as_array().into_iter().flatten().filter_map(|name| name.as_str().map(str::to_string)).collect::<Vec<_>>();
            for name in names("add") {
                stand = stand.with(&name, 1, "00000000-0000-4000-9000-000000000001");
            }
            let gone = names("remove");
            stand.tunnels.retain(|tunnel| !gone.contains(&tunnel.name));
            let said = format!("{stand:#?}\n");
            stand.asked.clear();
            stands.insert(change["key"].as_str().unwrap_or("test").into(), stand);
            said
        };
        let _ = write!(stream, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{said}", said.len());
    }
}
