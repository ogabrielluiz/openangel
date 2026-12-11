use std::{fs::OpenOptions, io::Write, path::Path};

use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};

pub fn record(kind: &str, value: &Value) {
    let Some(directory) = std::env::var_os("OA_RECORDER_TRACE") else {
        return;
    };
    let thread = std::thread::current();
    let Some(test) = thread.name().filter(|name| name.starts_with("browser::")) else {
        return;
    };
    let path = Path::new(&directory).join(format!("{test}.{kind}.jsonl"));
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(file, "{value}").unwrap();
}

pub fn company_read(status: u16, body: &Value) {
    let mut answer = body["answer"].clone();
    // Subprocess tests use the wall clock. Their expiry timestamps vary by run.
    if std::thread::current()
        .name()
        .is_some_and(|name| name.starts_with("browser::model::process::"))
        && let Some(fields) = answer.as_object_mut()
    {
        fields.remove("useBy");
    }
    record("company", &json!([status, body["status"], answer]));
}

pub fn history(directory: &Path) {
    if std::env::var_os("OA_RECORDER_TRACE").is_none()
        || std::thread::panicking()
        || !std::thread::current()
            .name()
            .is_some_and(|name| name.starts_with("browser::"))
    {
        return;
    }
    let path = directory.join("openangel.sqlite");
    if !path.is_file() {
        return;
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let mut query = conn
        .prepare("SELECT event FROM history ORDER BY row_number")
        .unwrap();
    let rows: Vec<_> = query
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .map(|row| {
            let event: Value = serde_json::from_str(&row.unwrap()).unwrap();
            json!([event["kind"], event["author"], event["version"]])
        })
        .collect();
    record("history", &json!(rows));
}

pub fn model_call(body: &Value) {
    let kind = &body["response_format"]["json_schema"]["name"];
    let notes: Vec<_> = body["messages"][1]["content"]
        .as_str()
        .and_then(|content| content.split_once("The person's notes:\n"))
        .into_iter()
        .flat_map(|(_, notes)| notes.lines())
        .filter_map(|line| line.split_once(". ")?.0.parse::<i64>().ok())
        .collect();
    record("model", &json!([kind, notes]));
}
