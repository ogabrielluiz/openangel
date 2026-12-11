use rusqlite::{Connection, Transaction};

use crate::domain::{Author, Timestamp, valid_request_text};

use super::{history::Event, requests::end_request, rows::request_from_row};

// Draft 3 left SQLite's application ID at zero. Use the database header to
// mark this upgrade without changing the schema or depending on either credential file.
const UPGRADED_APPLICATION_ID: i32 = i32::from_be_bytes(*b"OpAn");

pub(crate) fn upgrade_stored_data(
    connection: &mut Connection,
    at: Timestamp,
) -> rusqlite::Result<()> {
    let tx = connection.transaction()?;
    let application_id: i32 = tx.pragma_query_value(None, "application_id", |row| row.get(0))?;
    if application_id == UPGRADED_APPLICATION_ID {
        return Ok(());
    }

    tx.execute("DELETE FROM sessions", [])?;
    retire_requests_with_refused_text(&tx, at)?;
    tx.pragma_update(None, "application_id", UPGRADED_APPLICATION_ID)?;
    tx.commit()
}

fn retire_requests_with_refused_text(tx: &Transaction<'_>, at: Timestamp) -> rusqlite::Result<()> {
    let mut retired = Vec::new();
    {
        let mut statement = tx.prepare(
            "SELECT r.*, c.name AS client_name FROM open_requests r
             JOIN clients c ON c.id = r.client_id ORDER BY r.id",
        )?;
        for request in statement.query_map([], request_from_row)? {
            let request = request?;
            let details = &request.details;
            if !valid_request_text(
                details.question.as_str(),
                details.purpose.as_str(),
                details.account.as_str(),
            ) {
                retired.push(request);
            }
        }
    }
    for request in retired {
        end_request(
            tx,
            request.subject(None),
            at,
            Event::RequestRetired {
                author: Author::PersonalAgent,
            },
        )?;
    }
    Ok(())
}
