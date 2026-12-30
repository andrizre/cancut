//! Server AI tiruan berbentuk OpenAI. Mencatat permintaan; tidak menyentuh internet.
#![allow(dead_code)]
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Ai {
    pub url: String,
    pub lihat: Arc<Mutex<Vec<Value>>>,
    pub balas: Arc<Mutex<Vec<String>>>,
}
impl Ai {
    /// Balasan dipakai berurutan; setelah habis, AI menyatakan selesai.
    pub fn baru(balas: Vec<Value>) -> Ai {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let ai = Ai { url: format!("http://{}/v1", l.local_addr().unwrap()), lihat: Default::default(), balas: Arc::new(Mutex::new(balas.iter().map(|v| v.to_string()).collect())) };
        let me = ai.clone();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let mut s = s.unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    if let Some(v) = line.to_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    if line.trim().is_empty() {
                        break;
                    }
                }
                let mut b = vec![0; len];
                r.read_exact(&mut b).unwrap();
                me.lihat.lock().unwrap().push(serde_json::from_slice(&b).unwrap_or_default());
                let mut v = me.balas.lock().unwrap();
                let teks = if v.is_empty() { json!({"say": "Selesai.", "commands": [], "done": true}).to_string() } else { v.remove(0) };
                drop(v);
                let b = json!({"choices": [{"message": {"role": "assistant", "content": teks}}], "usage": {"prompt_tokens": 100, "completion_tokens": 20}}).to_string();
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len());
            }
        });
        ai
    }
    pub fn tambah(&self, v: Value) {
        self.balas.lock().unwrap().push(v.to_string());
    }
    /// Pesan pengguna terakhir pada permintaan ke-`i`.
    pub fn pesan(&self, i: usize) -> String {
        self.lihat.lock().unwrap()[i]["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string()
    }
    pub fn jumlah(&self) -> usize {
        self.lihat.lock().unwrap().len()
    }
}
