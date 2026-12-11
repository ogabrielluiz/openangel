use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::support::Exchange;

#[derive(Default)]
pub struct Recording(Vec<Value>);

impl Recording {
    pub fn wire(
        &mut self,
        slug: &str,
        title: &str,
        actor: &str,
        note: &str,
        exchange: Exchange,
    ) -> Value {
        self.0.push(json!({
            "id": slug, "title": title, "actor": actor, "note": note,
            "request": exchange.request, "response": exchange.response,
        }));
        exchange.body
    }

    pub fn note(&mut self, note: &str) {
        self.0.push(json!(note));
    }

    pub fn verify(self) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lunch-paragraph");
        self.verify_steps(&root.join("wire"));
        let readme = self.walkthrough();
        if std::env::var("UPDATE_EXAMPLES").as_deref() == Ok("1") {
            fs::write(root.join("README.md"), &readme).unwrap();
        }
        assert_eq!(fs::read_to_string(root.join("README.md")).unwrap(), readme);
    }

    fn verify_steps(&self, steps: &Path) {
        let update = std::env::var("UPDATE_EXAMPLES").as_deref() == Ok("1");
        let mut expected = BTreeMap::new();
        for step in self.0.iter().filter(|step| step.is_object()) {
            expected.insert(
                format!("{}.json", step["id"].as_str().unwrap()),
                pretty(step) + "\n",
            );
        }
        if update {
            fs::create_dir_all(steps).unwrap();
            for entry in fs::read_dir(steps).unwrap() {
                let entry = entry.unwrap();
                let name = entry.file_name();
                if entry.path().extension().is_some_and(|ext| ext == "json")
                    && !expected.contains_key(name.to_str().unwrap())
                {
                    fs::remove_file(entry.path()).unwrap();
                }
            }
            for (name, contents) in &expected {
                fs::write(steps.join(name), contents).unwrap();
            }
        }
        let recorded = fs::read_dir(steps)
            .expect("run make examples to record the steps")
            .map(|entry| {
                let entry = entry.unwrap();
                (
                    entry.file_name().into_string().unwrap(),
                    fs::read_to_string(entry.path()).unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        assert_eq!(
            recorded.keys().collect::<Vec<_>>(),
            expected.keys().collect::<Vec<_>>()
        );
        for (name, contents) in expected {
            assert_eq!(
                recorded[&name], contents,
                "{name} differs. Run make examples."
            );
        }
    }

    fn walkthrough(&self) -> String {
        let mut out = String::from(
            "# Lunch paragraph over OpenAngel 0.2\n\nBento asks about lunch and Tiffin asks about dinner. The exchanges use fixture credentials and a fixed clock.\n",
        );
        let mut index = 0;
        for step in &self.0 {
            if let Some(note) = step.as_str() {
                writeln!(out, "\n{note}").unwrap();
                continue;
            }
            index += 1;
            let title = step["title"].as_str().unwrap();
            let note = step["note"].as_str().unwrap();
            writeln!(out, "\n## {index}. {title}\n\n{note}").unwrap();
            let request = &step["request"];
            let response = &step["response"];
            let status = StatusCode::from_u16(response["status"].as_u64().unwrap() as u16).unwrap();
            writeln!(
                out,
                "\n```http\n{} {} HTTP/1.1",
                request["method"].as_str().unwrap(),
                request["path"].as_str().unwrap()
            )
            .unwrap();
            message(&mut out, request);
            writeln!(out, "```\n\n```http\nHTTP/1.1 {status}").unwrap();
            message(&mut out, response);
            writeln!(out, "```").unwrap();
        }
        out
    }
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap()
}

fn message(out: &mut String, document: &Value) {
    for (header, value) in document["headers"].as_object().unwrap() {
        writeln!(out, "{header}: {}", value.as_str().unwrap()).unwrap();
    }
    match &document["body"] {
        Value::Null => {}
        Value::String(raw) => writeln!(out, "\n{raw}").unwrap(),
        body => writeln!(out, "\n{}", pretty(body)).unwrap(),
    }
}
