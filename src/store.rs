use chrono::{Days, NaiveDate};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::{fs, os::unix::fs::OpenOptionsExt, path::Path, time::Duration};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("The desk has changed. Reload and review the stack before trying again.")]
    Stale,
    #[error("SQLite: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("File: {0}")]
    Io(#[from] std::io::Error),
}
pub type Result<T> = std::result::Result<T, Error>;
fn invalid(msg: impl Into<String>) -> Error {
    Error::Invalid(msg.into())
}

pub fn open(path: &Path, create: bool) -> Result<Connection> {
    if create && !path.try_exists()? {
        fs::DirBuilder::new()
            .recursive(true)
            .create(path.parent().unwrap_or(Path::new(".")))?;
        private_file(path)?;
    }
    let mut c = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    c.busy_timeout(Duration::from_secs(3))?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA secure_delete=ON;")?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id: i64 = tx.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    let version: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if create && id == 0 && version == 0 && !exists(&tx, "SELECT 1 FROM sqlite_schema LIMIT 1", [])?
    {
        tx.execute_batch(include_str!("schema.sql"))?;
    } else if (id, version) != (1280262478, 1) {
        return Err(invalid(
            "Expected a Loanleaf v1 database. Check the path or upgrade Loanleaf.",
        ));
    }
    tx.commit()?;
    Ok(c)
}

fn private_file(path: &Path) -> Result<()> {
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(path)?;
    Ok(())
}

pub fn check(c: &Connection) -> Result<()> {
    let status: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if status != "ok" || exists(c, "PRAGMA foreign_key_check", [])? {
        return Err(invalid(
            "Database check failed. Stop the desk and use a verified backup.",
        ));
    }
    revision(c)?;
    Ok(())
}

pub fn backup(c: &Connection, path: &Path) -> Result<()> {
    private_file(path)?;
    let result = (|| {
        c.backup(rusqlite::MAIN_DB, path, rusqlite::backup::NO_PROGRESS)?;
        check(&open(path, false)?)
    })();
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Copy {
    code: String,
    title: String,
    author: String,
    shelf: String,
}
#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Reader {
    card: String,
    name: String,
}

#[derive(Serialize)]
pub struct Loan {
    id: i64,
    code: String,
    card: String,
    issued: String,
    due: String,
    closed: Option<String>,
}
#[derive(Serialize)]
pub struct Snapshot {
    revision: String,
    today: String,
    demo: bool,
    copies: Vec<Copy>,
    readers: Vec<Reader>,
    loans: Vec<Loan>,
}

fn rows<T>(
    c: &Connection,
    sql: &str,
    f: impl FnMut(&rusqlite::Row<'_>) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    Ok(c.prepare(sql)?
        .query_map([], f)?
        .collect::<rusqlite::Result<_>>()?)
}
fn revision(c: &Connection) -> Result<String> {
    Ok(c.query_row("SELECT revision FROM state WHERE id=1", [], |r| r.get(0))?)
}
pub fn snapshot(c: &mut Connection, day: NaiveDate, demo: bool) -> Result<Snapshot> {
    let tx = c.transaction()?;
    let s=Snapshot {
        revision: revision(&tx)?, today:day.to_string(), demo,
        copies:rows(&tx,"SELECT code,title,author,shelf FROM copies ORDER BY title COLLATE NOCASE,code", |r| Ok(Copy{code:r.get(0)?,title:r.get(1)?,author:r.get(2)?,shelf:r.get(3)?}))?,
        readers:rows(&tx,"SELECT card,name FROM readers ORDER BY name COLLATE NOCASE,card", |r|Ok(Reader{card:r.get(0)?,name:r.get(1)?}))?,
        loans:rows(&tx,"SELECT id,code,card,issued,due,closed FROM loans WHERE closed IS NULL
            UNION ALL SELECT * FROM (SELECT id,code,card,issued,due,closed FROM loans
            WHERE closed IS NOT NULL AND code IS NOT NULL AND card IS NOT NULL ORDER BY closed DESC,id DESC LIMIT 50)",
            |r|Ok(Loan{id:r.get(0)?,code:r.get(1)?,card:r.get(2)?,issued:r.get(3)?,due:r.get(4)?,closed:r.get(5)?}))?,
    };
    tx.commit()?;
    Ok(s)
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
    AddCopy {
        copy: Copy,
    },
    EditCopy {
        copy: Copy,
    },
    RemoveCopy {
        code: String,
    },
    AddReader {
        reader: Reader,
    },
    EditReader {
        reader: Reader,
    },
    RemoveReader {
        card: String,
    },
    Import {
        csv: String,
    },
    Checkout {
        card: String,
        codes: Vec<String>,
        due: String,
    },
    Return {
        ids: Vec<i64>,
    },
    Renew {
        id: i64,
        due: String,
    },
}
#[derive(Deserialize)]
pub struct Request {
    revision: String,
    #[serde(flatten)]
    change: Change,
}

fn text(v: &str, limit: usize) -> Result<&str> {
    let v = v.trim();
    if v.is_empty() || v.chars().count() > limit || v.chars().any(char::is_control) {
        return Err(invalid(format!("Use 1–{limit} printable characters.")));
    }
    Ok(v)
}
fn code(v: &str) -> Result<String> {
    let v = text(v, 32)?;
    if !v.starts_with(|ch: char| ch.is_ascii_alphanumeric())
        || !v
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err(invalid(
            "Use letters A–Z, numbers, dots, hyphens or underscores. Start with a letter or number.",
        ));
    }
    Ok(v.to_ascii_uppercase())
}
fn exists(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Result<bool> {
    Ok(c.query_row(sql, p, |_| Ok(())).optional()?.is_some())
}
fn changed(c: &Connection, sql: &str, p: impl rusqlite::Params) -> Result<()> {
    if c.execute(sql, p)? != 1 {
        return Err(Error::Stale);
    }
    Ok(())
}

fn validate_copy(b: &Copy) -> Result<Copy> {
    Ok(Copy {
        code: code(&b.code)?,
        title: text(&b.title, 180)?.into(),
        author: if b.author.trim().is_empty() {
            String::new()
        } else {
            text(&b.author, 120)?.into()
        },
        shelf: text(&b.shelf, 40)?.into(),
    })
}

fn add_copy(c: &Connection, b: &Copy) -> Result<()> {
    let b = validate_copy(b)?;
    if exists(c, "SELECT 1 FROM copies WHERE code=?", [&b.code])? {
        return Err(invalid(format!("Copy {} already exists.", b.code)));
    }
    changed(
        c,
        "INSERT INTO copies VALUES(?,?,?,?)",
        params![b.code, b.title, b.author, b.shelf],
    )
}
pub fn preview(csv: &str) -> Result<Vec<Copy>> {
    let mut input = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_reader(csv.as_bytes());
    let bad = || invalid("Use a UTF-8 CSV with the header code,title,author,shelf.");
    if !input
        .headers()
        .map_err(|_| bad())?
        .iter()
        .eq(["code", "title", "author", "shelf"])
    {
        return Err(bad());
    }
    let mut seen = std::collections::HashSet::new();
    let mut values = vec![];
    for (i, row) in input.deserialize().enumerate() {
        let b = validate_copy(
            &row.map_err(|_| invalid(format!("Check the columns on record {}.", i + 1)))?,
        )
        .map_err(|e| invalid(format!("Record {}: {e}", i + 1)))?;
        if !seen.insert(b.code.clone()) {
            return Err(invalid(format!("Copy {} appears twice.", b.code)));
        }
        values.push(b);
        if values.len() > 1000 {
            return Err(invalid("Import up to 1,000 copies at a time."));
        }
    }
    if values.is_empty() {
        return Err(bad());
    }
    Ok(values)
}
fn date(v: &str, today: NaiveDate) -> Result<NaiveDate> {
    let d = v
        .parse::<NaiveDate>()
        .map_err(|_| invalid("Choose a valid due date."))?;
    if d < today || d > today + Days::new(366) || d.to_string() != v {
        return Err(invalid(
            "Choose a due date from today through the next 366 days.",
        ));
    }
    Ok(d)
}
fn stack(n: usize) -> Result<()> {
    if !(1..=50).contains(&n) {
        return Err(invalid("Choose between 1 and 50 copies."));
    }
    Ok(())
}

pub fn apply(c: &mut Connection, req: Request, today: NaiveDate) -> Result<()> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if req.revision != revision(&tx)? {
        return Err(Error::Stale);
    }
    use Change::*;
    match req.change {
        AddCopy { copy } => add_copy(&tx, &copy)?,
        EditCopy { copy } => {
            let b = validate_copy(&copy)?;
            changed(
                &tx,
                "UPDATE copies SET title=?,author=?,shelf=? WHERE code=?",
                params![b.title, b.author, b.shelf, b.code],
            )?;
        }
        RemoveCopy { code } => {
            if exists(
                &tx,
                "SELECT 1 FROM loans WHERE code=? AND closed IS NULL",
                [&code],
            )? {
                return Err(invalid("Check this copy in before removing it."));
            }
            changed(&tx, "DELETE FROM copies WHERE code=?", [code])?;
        }
        AddReader { reader } => {
            let card = code(&reader.card)?;
            if exists(&tx, "SELECT 1 FROM readers WHERE card=?", [&card])? {
                return Err(invalid("This card already belongs to a reader."));
            }
            changed(
                &tx,
                "INSERT INTO readers VALUES(?,?)",
                params![card, text(&reader.name, 100)?],
            )?;
        }
        EditReader { reader } => changed(
            &tx,
            "UPDATE readers SET name=? WHERE card=?",
            params![text(&reader.name, 100)?, reader.card],
        )?,
        RemoveReader { card } => {
            if exists(
                &tx,
                "SELECT 1 FROM loans WHERE card=? AND closed IS NULL",
                [&card],
            )? {
                return Err(invalid("Check in this reader’s loans first."));
            }
            changed(&tx, "DELETE FROM readers WHERE card=?", [card])?;
        }
        Import { csv } => {
            for b in preview(&csv)? {
                add_copy(&tx, &b)?;
            }
        }
        Checkout { card, codes, due } => {
            stack(codes.len())?;
            date(&due, today)?;
            if !exists(&tx, "SELECT 1 FROM readers WHERE card=?", [&card])? {
                return Err(invalid("Select an existing reader."));
            }
            for code in codes {
                if !exists(
                    &tx,
                    "SELECT 1 FROM copies WHERE code=?1 AND NOT EXISTS(SELECT 1 FROM loans WHERE code=?1 AND closed IS NULL)",
                    [&code],
                )? {
                    return Err(invalid(
                        "A copy is unavailable or repeated. Review the stack.",
                    ));
                }
                changed(
                    &tx,
                    "INSERT INTO loans(code,card,issued,due) VALUES(?,?,?,?)",
                    params![code, card, today.to_string(), due],
                )?;
            }
        }
        Return { ids } => {
            stack(ids.len())?;
            for id in ids {
                changed(
                    &tx,
                    "UPDATE loans SET closed=?1 WHERE id=?2 AND closed IS NULL AND issued<=?1",
                    params![today.to_string(), id],
                )?;
            }
        }
        Renew { id, due } => {
            date(&due, today)?;
            if tx.execute(
                "UPDATE loans SET due=?1 WHERE id=?2 AND closed IS NULL AND due<?1",
                params![due, id],
            )? != 1
            {
                return Err(invalid("Choose a later date for an active loan."));
            }
        }
    }
    changed(
        &tx,
        "UPDATE state SET revision=hex(randomblob(16)) WHERE id=1",
        [],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn demo(day: NaiveDate) -> Result<Connection> {
    let c = Connection::open_in_memory()?;
    c.execute_batch("PRAGMA foreign_keys=ON;")?;
    c.execute_batch(include_str!("schema.sql"))?;
    for b in preview(include_str!("demo.csv"))? {
        add_copy(&c, &b)?;
    }
    for (card, name) in [
        ("R01", "Mina Park"),
        ("R02", "Linh Nguyễn"),
        ("R03", "Jon Bell"),
        ("R04", "Yuki Ito"),
        ("R05", "Ada Clark"),
    ] {
        c.execute("INSERT INTO readers VALUES(?,?)", [card, name])?;
    }
    for (code, card, offset) in [
        ("B101", "R02", -3),
        ("B108", "R03", -1),
        ("B110", "R02", 0),
        ("B104", "R01", 1),
        ("B107", "R05", 2),
        ("B113", "R04", 5),
    ] {
        c.execute(
            "INSERT INTO loans(code,card,issued,due) VALUES(?,?,?,?)",
            params![
                code,
                card,
                (day - Days::new(10)).to_string(),
                (day + chrono::Duration::days(offset)).to_string()
            ],
        )?;
    }
    Ok(c)
}

pub fn labels(codes: Vec<String>) -> Result<Vec<Barcode>> {
    if !(1..=24).contains(&codes.len()) {
        return Err(invalid("Choose up to 24 labels per sheet."));
    }
    codes
        .iter()
        .map(|s| {
            let value = code(s)?;
            let barcode = code128::Code128::encode(value.as_bytes());
            Ok(Barcode {
                width: barcode.len() as u32,
                bars: barcode.bar_coordinates().map(|b| (b.x, b.width)).collect(),
            })
        })
        .collect()
}

#[derive(Serialize)]
pub struct Barcode {
    width: u32,
    bars: Vec<(u32, u8)>,
}
