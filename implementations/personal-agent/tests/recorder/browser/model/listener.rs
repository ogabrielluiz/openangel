use std::{collections::BTreeMap, time::Duration};

use serde_json::{Value, json};

use crate::browser::within;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::timeout,
};

pub(super) struct Listener(TcpListener);

impl Listener {
    pub(super) async fn start() -> Self {
        Self(TcpListener::bind("127.0.0.1:0").await.unwrap())
    }

    pub(super) fn endpoint(&self) -> String {
        format!("http://{}/v1/", self.0.local_addr().unwrap())
    }

    pub(super) async fn accept(&self) -> Call {
        within(async { Call::read(self.0.accept().await.unwrap().0).await }).await
    }

    pub(super) async fn no_call(&self) {
        assert!(
            timeout(Duration::from_millis(35), self.0.accept())
                .await
                .is_err()
        );
    }
}

pub(super) struct Call {
    stream: BufReader<TcpStream>,
    pub(super) headers: BTreeMap<String, String>,
    pub(super) body: Value,
}

impl Call {
    async fn read(stream: TcpStream) -> Self {
        let mut stream = BufReader::new(stream);
        let mut line = String::new();
        stream.read_line(&mut line).await.unwrap();
        assert_eq!(line, "POST /v1/chat/completions HTTP/1.1\r\n");
        let mut headers = BTreeMap::new();
        loop {
            line.clear();
            assert_ne!(stream.read_line(&mut line).await.unwrap(), 0);
            if line == "\r\n" {
                break;
            }
            let (name, value) = line.split_once(':').unwrap();
            headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
        }
        let mut raw = vec![0; headers["content-length"].parse().unwrap()];
        stream.read_exact(&mut raw).await.unwrap();
        let body = serde_json::from_slice(&raw).unwrap();
        crate::support::trace::model_call(&body);
        Self {
            stream,
            headers,
            body,
        }
    }

    pub(super) async fn send(
        &mut self,
        status: &str,
        headers: &str,
        body: &str,
    ) -> std::io::Result<()> {
        let response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n{headers}\r\n{body}",
            body.len(),
        );
        self.stream.get_mut().write_all(response.as_bytes()).await
    }

    pub(super) async fn reply(&mut self, sentences: &[&str]) {
        let number = self.body["messages"][1]["content"]
            .as_str()
            .unwrap()
            .lines()
            .filter_map(|line| line.split_once(". ")?.0.parse::<i64>().ok())
            .next()
            .unwrap_or(0);
        let sentences: Vec<_> = sentences
            .iter()
            .map(|text| json!({"text":text,"notes":[number]}))
            .collect();
        let body = completion("stop", &json!({"sentences": sentences}).to_string());
        self.send("200 OK", "", &body).await.unwrap();
    }

    pub(super) async fn closed(&mut self) {
        let size = within(self.stream.read(&mut [0; 1])).await.unwrap();
        assert_eq!(size, 0, "the model connection is still open");
    }
}

pub(super) fn completion(finish: &str, content: &str) -> String {
    json!({"choices": [{
        "finish_reason": finish,
        "message": {"content": content, "reasoning_content": "ignored model reasoning"}
    }]})
    .to_string()
}
