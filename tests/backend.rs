//! Exercise the installed interface: the CLI, its private launch link and the loopback API.
use jiff::{ToSpan, civil::Date};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    os::unix::fs::{DirBuilderExt, PermissionsExt, symlink},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(15);
const CSV: &str = "code,title,author,shelf\n";
const DESK: &str = "/api/desk";
const PREVIEW: &str = "/api/preview";

struct Library(PathBuf);

impl Library {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("loanleaf-test-{}-{id}", std::process::id()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_loanleaf"));
        cmd.current_dir(&self.0)
            .env("HOME", &self.0)
            .env("XDG_DATA_HOME", &self.0);
        cmd
    }

    fn cli(&self, args: &[&str], success: bool) {
        let output = self.command().args(args).output().unwrap();
        assert_eq!(
            output.status.success(),
            success,
            "loanleaf {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn serve(&self, args: &[&str]) -> Desk {
        let process = self
            .command()
            .args(["--port", "0"])
            .args(args)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut desk = Desk {
            process,
            host: String::new(),
            auth: String::new(),
        };
        let stdout = desk.process.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(link) = line.strip_prefix("http://") {
                    let _ = tx.send(link.to_owned());
                    break;
                }
            }
        });
        let link = rx
            .recv_timeout(TIMEOUT)
            .expect("desk did not print its private link");
        let (host, token) = link
            .split_once("/#")
            .expect("expected token in URL fragment");
        assert!(host.starts_with("127.0.0.1:") && !token.is_empty());
        desk.host = host.to_owned();
        desk.auth = format!("Bearer {token}");
        desk
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Desk {
    process: Child,
    host: String,
    auth: String,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

struct Reply {
    status: u16,
    headers: String,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        assert_eq!(self.status, 200, "{}", self.body);
        serde_json::from_str(&self.body).unwrap()
    }
}

impl Desk {
    fn request(&self, path: &str, data: Option<&str>, host: &str, headers: &str) -> Reply {
        let mut socket = TcpStream::connect_timeout(&self.host.parse().unwrap(), TIMEOUT).unwrap();
        socket.set_read_timeout(Some(TIMEOUT)).unwrap();
        socket.set_write_timeout(Some(TIMEOUT)).unwrap();
        let method = if data.is_some() { "POST" } else { "GET" };
        let mime = if path == PREVIEW {
            "text/plain"
        } else {
            "application/json"
        };
        let body = data.unwrap_or_default();
        // HTTP/1.0 gives each response a single body delimited by connection close.
        write!(socket,"{method} {path} HTTP/1.0\r\nHost: {host}\r\n{headers}Content-Type: {mime}\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap();
        let mut raw = String::new();
        socket.read_to_string(&mut raw).unwrap();
        let (head, body) = raw.split_once("\r\n\r\n").expect("missing HTTP response");
        Reply {
            status: head.split_whitespace().nth(1).unwrap().parse().unwrap(),
            headers: head.to_ascii_lowercase(),
            body: body.into(),
        }
    }

    fn api(&self, path: &str, body: Option<&str>) -> Reply {
        let headers = format!(
            "Origin: http://{}\r\nAuthorization: {}\r\n",
            self.host, self.auth
        );
        self.request(path, body, &self.host, &headers)
    }

    fn snapshot(&self) -> Value {
        self.api(DESK, None).json()
    }

    fn post(&self, state: &Value, mut change: Value) -> Reply {
        change["revision"] = state["revision"].clone();
        self.api(DESK, Some(&change.to_string()))
    }

    fn apply(&self, change: Value) {
        let reply = self.post(&self.snapshot(), change);
        assert_eq!(reply.status, 204, "{}", reply.body);
        assert!(reply.body.is_empty());
    }

    fn rejects(&self, status: u16, change: Value) {
        let before = self.snapshot();
        let reply = self.post(&before, change);
        assert_eq!(reply.status, status, "{}", reply.body);
        assert_eq!(
            self.snapshot(),
            before,
            "a rejected request changed the desk"
        );
    }

    fn seed(&self, count: usize) {
        self.apply(json!({"action":"import","csv":catalog(0,count)}));
        for card in ["R1", "R2"] {
            self.apply(json!({"action":"add_reader","reader":{"card":card,"name":format!("Reader {card}")}}));
        }
    }
}

fn catalog(start: usize, count: usize) -> String {
    use std::fmt::Write;
    let mut csv = CSV.to_owned();
    for n in start..start + count {
        writeln!(csv, "B{n},Book {n},Author {},Shelf {}", n % 100, n % 20).unwrap();
    }
    csv
}

fn checkout(card: &str, codes: &[&str], due: &str) -> Value {
    json!({"action":"checkout","card":card,"codes":codes,"due":due})
}

fn loan(state: &Value, code: &str) -> i64 {
    state["loans"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["code"] == code && l["closed"].is_null())
        .unwrap()["id"]
        .as_i64()
        .unwrap()
}

#[test]
fn private_link_is_scoped_to_one_server_and_origin() {
    let lib = Library::new();
    let desk = lib.serve(&["demo"]);
    let page = desk.request("/", None, &desk.host, "");
    assert_eq!(page.status, 200);
    for directive in [
        "cache-control: no-store",
        "referrer-policy: no-referrer",
        "frame-ancestors 'none'",
        "x-content-type-options: nosniff",
    ] {
        assert!(page.headers.contains(directive));
    }
    assert!(
        !page
            .body
            .contains(desk.auth.strip_prefix("Bearer ").unwrap())
    );
    let allowed = format!("Authorization: {}\r\n", desk.auth);
    for (host, headers) in [
        (desk.host.as_str(), String::new()),
        ("example.invalid", allowed.clone()),
        (
            &desk.host,
            format!("{allowed}Origin: https://example.invalid\r\n"),
        ),
    ] {
        assert_eq!(desk.request(DESK, None, host, &headers).status, 403);
        assert_eq!(
            desk.request(PREVIEW, Some(&catalog(0, 1)), host, &headers)
                .status,
            403
        );
    }
    assert_eq!(desk.snapshot()["demo"], true);
    desk.apply(json!({"action":"import","csv":catalog(0,1)}));
    drop(desk);
    let second = lib.serve(&["demo"]);
    assert_eq!(
        second.request(DESK, None, &second.host, &allowed).status,
        403
    );
    assert!(
        second.snapshot()["copies"]
            .as_array()
            .unwrap()
            .iter()
            .all(|b| b["code"] != "B0")
    );
    assert!(!lib.0.join("loanleaf/desk.sqlite3").exists());
}

#[test]
fn two_processes_cannot_commit_the_same_revision() {
    let lib = Library::new();
    let first = lib.serve(&[]);
    first.seed(2);
    let second = lib.serve(&[]);
    let before = first.snapshot();
    let due = before["today"].as_str().unwrap();
    let gate = Barrier::new(2);
    let submit = |desk: &Desk, card, code| {
        gate.wait();
        desk.post(&before, checkout(card, &[code], due)).status
    };
    let mut outcomes = thread::scope(|s| {
        let other = s.spawn(|| submit(&second, "R2", "B1"));
        [submit(&first, "R1", "B0"), other.join().unwrap()]
    });
    outcomes.sort();
    assert_eq!(outcomes, [204, 409]);
    let result = second.snapshot();
    assert_ne!(result["revision"], before["revision"]);
    assert_eq!(result["loans"].as_array().unwrap().len(), 1);
    assert_eq!(
        first
            .post(&before, json!({"action":"remove_reader","card":"R1"}))
            .status,
        409
    );
    assert_eq!(first.snapshot(), result);
}

#[test]
fn return_is_atomic_across_readers_and_never_closes_a_reissued_copy() {
    let lib = Library::new();
    let desk = lib.serve(&[]);
    desk.seed(3);
    let today = desk.snapshot()["today"].as_str().unwrap().to_owned();
    desk.apply(checkout("R1", &["B0", "B1"], &today));
    desk.rejects(422, checkout("R2", &["B2", "B0"], &today));
    desk.rejects(422, json!({"action":"remove_copy","code":"B0"}));
    desk.rejects(422, json!({"action":"remove_reader","card":"R1"}));
    desk.apply(checkout("R2", &["B2"], &today));
    let open = desk.snapshot();
    let (a, b, c) = (loan(&open, "B0"), loan(&open, "B1"), loan(&open, "B2"));
    desk.rejects(409, json!({"action":"return","ids":[a,a]}));
    desk.rejects(409, json!({"action":"return","ids":[a,-1]}));
    desk.apply(json!({"action":"return","ids":[a,c]}));
    let returned = desk.snapshot();
    assert_eq!(loan(&returned, "B1"), b);
    assert_eq!(
        returned["loans"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|l| l["closed"] == today)
            .count(),
        2
    );
    desk.apply(checkout("R2", &["B0"], &today));
    assert_ne!(loan(&desk.snapshot(), "B0"), a);
    desk.rejects(409, json!({"action":"return","ids":[b,a]}));
    desk.apply(json!({"action":"remove_copy","code":"B2"}));
    assert!(
        desk.snapshot()["loans"]
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["id"] != c)
    );
}

#[test]
fn dates_are_canonical_and_only_open_loans_can_be_extended() {
    let lib = Library::new();
    let desk = lib.serve(&[]);
    desk.seed(2);
    let today = desk.snapshot()["today"]
        .as_str()
        .unwrap()
        .parse::<Date>()
        .unwrap();
    let last = (today + 366.days()).to_string();
    for due in [
        (today - 1.days()).to_string(),
        (today + 367.days()).to_string(),
        "2030-02-30".to_owned(),
        format!("{today}T00:00:00"),
    ] {
        desk.rejects(422, checkout("R1", &["B0"], &due));
    }
    desk.apply(checkout("R1", &["B0", "B1"], &today.to_string()));
    let id = loan(&desk.snapshot(), "B0");
    desk.rejects(
        422,
        json!({"action":"renew","id":id,"due":today.to_string()}),
    );
    desk.apply(json!({"action":"renew","id":id,"due":last}));
    let state = desk.snapshot();
    assert!(
        state["loans"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["id"] == id && l["due"] == last)
    );
    let other = loan(&state, "B1");
    desk.apply(json!({"action":"return","ids":[other]}));
    desk.rejects(422, json!({"action":"renew","id":other,"due":last}));
}

#[test]
fn fifty_copies_fit_a_stack_and_open_loans_survive_the_history_limit() {
    let lib = Library::new();
    let desk = lib.serve(&[]);
    desk.seed(51);
    let due = desk.snapshot()["today"].as_str().unwrap().to_owned();
    let codes: Vec<_> = (0..51).map(|n| format!("B{n}")).collect();
    let all: Vec<_> = codes.iter().map(String::as_str).collect();
    for invalid in [&all[..0], &all[..], &["B0", "B0"]] {
        desk.rejects(422, checkout("R1", invalid, &due));
    }
    desk.apply(checkout("R1", &all[..50], &due));
    desk.apply(checkout("R2", &all[50..], &due));
    let state = desk.snapshot();
    let ids: Vec<_> = all.iter().map(|code| loan(&state, code)).collect();
    desk.rejects(422, json!({"action":"return","ids":[]}));
    desk.rejects(422, json!({"action":"return","ids":ids}));
    desk.apply(json!({"action":"return","ids":ids[..50]}));
    desk.apply(json!({"action":"return","ids":ids[50..]}));
    desk.apply(checkout("R1", &["B0"], &due));
    let latest = desk.snapshot();
    let loans = latest["loans"].as_array().unwrap();
    assert_eq!(loans.len(), 51);
    assert!(loans.iter().all(|l| l["id"] != ids[0]));
    assert_ne!(loan(&latest, "B0"), ids[0]);
}

#[test]
fn preview_handles_quoted_unicode_and_rejects_bad_batches_without_writing() {
    let lib = Library::new();
    let desk = lib.serve(&[]);
    let before = desk.snapshot();
    let valid = format!("\u{feff}{CSV} b-2 ,\"A, B\",Nguyễn Du,Kệ 2\r\n");
    let rows = desk.api(PREVIEW, Some(&valid)).json();
    assert_eq!(
        rows,
        json!([{"code":"B-2","title":"A, B","author":"Nguyễn Du","shelf":"Kệ 2"}])
    );
    let large = catalog(0, 1000);
    assert_eq!(
        desk.api(PREVIEW, Some(&large))
            .json()
            .as_array()
            .unwrap()
            .len(),
        1000
    );
    for invalid in [
        CSV.to_owned(),
        "title,code,author,shelf\nTitle,C3,,A\n".to_owned(),
        format!("{CSV}C1,Missing column,A\n"),
        format!("{CSV}C1,A,,K1\nc1,B,,K2\n"),
        format!("{CSV}C2,Control\u{0007}character,,K1\n"),
        catalog(0, 1001),
    ] {
        assert_eq!(desk.api(PREVIEW, Some(&invalid)).status, 422);
        desk.rejects(422, json!({"action":"import","csv":invalid}));
    }
    assert_eq!(desk.snapshot(), before);
    desk.apply(json!({"action":"import","csv":valid}));
    assert_eq!(desk.snapshot()["copies"], rows);
    // The second row collides with an existing copy after the first insert.
    let conflict = format!("{CSV}B-1,New title,,A\nB-2,Already here,,A\n");
    desk.rejects(422, json!({"action":"import","csv":conflict}));
}

#[test]
fn field_limits_count_characters_and_reject_unexpected_fields() {
    let lib = Library::new();
    let desk = lib.serve(&[]);
    let mut copy = json!({
        "code":"x".repeat(32),
        "title":"界".repeat(180),
        "author":"Đ".repeat(120),
        "shelf":"Đ".repeat(40)
    });
    desk.apply(json!({"action":"add_copy","copy":copy}));
    copy["code"] = json!("X".repeat(32));
    assert_eq!(desk.snapshot()["copies"][0], copy);
    for field in ["code", "title", "author", "shelf"] {
        let mut too_long = copy.clone();
        too_long["code"] = json!("UNUSED");
        too_long[field] = json!(format!("{}X", copy[field].as_str().unwrap()));
        desk.rejects(422, json!({"action":"add_copy","copy":too_long}));
    }
    for code in ["", ".ABC", "ABC 123", "Đ1", "ABC/1"] {
        copy["code"] = json!(code);
        desk.rejects(422, json!({"action":"add_copy","copy":copy}));
    }
    desk.apply(json!({"action":"add_reader","reader":{"card":" r1 ","name":"é".repeat(100)}}));
    assert_eq!(desk.snapshot()["readers"][0]["card"], "R1");
    desk.rejects(
        422,
        json!({"action":"add_reader","reader":{"card":"R2","name":"é".repeat(101)}}),
    );
    desk.rejects(
        422,
        json!({"action":"remove_reader","card":"R1","extra":true}),
    );
    assert_eq!(desk.api(DESK, Some("{")).status, 400);
}

#[test]
fn updating_a_reader_or_shelf_preserves_the_active_loan() {
    let lib = Library::new();
    let desk = lib.serve(&[]);
    desk.seed(1);
    let day = desk.snapshot()["today"].as_str().unwrap().to_owned();
    desk.apply(checkout("R1", &["B0"], &day));
    let before = desk.snapshot();
    let mut copy = before["copies"][0].clone();
    copy["shelf"] = json!("North 8");
    let reader = json!({"card":"R1","name":"Updated Name"});
    desk.apply(json!({"action":"edit_copy","copy":copy}));
    desk.apply(json!({"action":"edit_reader","reader":reader}));
    let after = desk.snapshot();
    assert_eq!(after["copies"][0], copy);
    assert!(after["readers"].as_array().unwrap().contains(&reader));
    assert_eq!(after["loans"], before["loans"]);
    desk.apply(json!({"action":"return","ids":[loan(&after,"B0")]}));
    desk.apply(json!({"action":"remove_reader","card":"R1"}));
    // Reusing a card must never link a new reader to a deleted reader's loans.
    desk.apply(json!({"action":"add_reader","reader":{"card":"R1","name":"New Reader"}}));
    assert_eq!(desk.snapshot()["loans"], json!([]));
}

#[test]
fn backup_is_private_and_restores_the_committed_point_in_time() {
    let lib = Library::new();
    let desk = lib.serve(&[]);
    desk.seed(2);
    let today = desk.snapshot()["today"].as_str().unwrap().to_owned();
    desk.apply(checkout("R1", &["B0"], &today));
    let saved = desk.snapshot();
    lib.cli(&["backup", "saved.sqlite3"], true);
    for path in ["loanleaf/desk.sqlite3", "saved.sqlite3"] {
        let mode = fs::metadata(lib.0.join(path)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    desk.apply(checkout("R2", &["B1"], &today));
    lib.cli(&["backup", "saved.sqlite3"], false);
    lib.cli(&["--db", "saved.sqlite3", "check"], true);
    let restored = lib.serve(&["--db", "saved.sqlite3"]);
    assert_eq!(restored.snapshot(), saved);
    assert_eq!(desk.snapshot()["loans"].as_array().unwrap().len(), 2);
    drop(desk);
    lib.cli(&["check"], true);
    assert_eq!(
        lib.serve(&[]).snapshot()["loans"].as_array().unwrap().len(),
        2
    );
}

#[test]
fn cli_never_creates_missing_inputs_or_overwrites_a_backup_target() {
    let lib = Library::new();
    lib.cli(&["check"], false);
    lib.cli(&["backup", "out"], false);
    lib.cli(&["--db", "other", "demo"], false);
    for file in ["other", "loanleaf/desk.sqlite3", "out"] {
        assert!(!lib.0.join(file).exists());
    }
    let sentinel = lib.0.join("notes");
    fs::write(&sentinel, b"unrelated file").unwrap();
    lib.cli(&["--db", "notes", "check"], false);
    let _desk = lib.serve(&[]);
    symlink("notes", lib.0.join("alias")).unwrap();
    symlink("loanleaf/desk.sqlite3", lib.0.join("linked-db")).unwrap();
    lib.cli(&["--db", "linked-db", "check"], false);
    for file in ["notes", "alias", "loanleaf/desk.sqlite3", "missing/backup"] {
        lib.cli(&["backup", file], false);
    }
    assert_eq!(fs::read(sentinel).unwrap(), b"unrelated file");
    lib.cli(&["check"], true);
}

/// End-to-end latency on local disk. No timing threshold in the regular suite.
#[test]
#[ignore = "cargo test --release --locked --test backend measure_catalog -- --ignored --nocapture"]
fn measure_catalog() {
    let csv = catalog(0, 1000);
    let mut imports = Vec::new();
    let mut reads = Vec::new();
    for _ in 0..11 {
        let lib = Library::new();
        let desk = lib.serve(&[]);
        let body =
            json!({"action":"import","csv":csv,"revision":desk.snapshot()["revision"]}).to_string();
        let start = Instant::now();
        let response = desk.api(DESK, Some(&body));
        imports.push(start.elapsed());
        assert_eq!(response.status, 204);
        let start = Instant::now();
        let state = desk.api(DESK, None);
        reads.push(start.elapsed());
        assert_eq!(state.json()["copies"].as_array().unwrap().len(), 1000);
    }
    imports.sort();
    reads.sort();
    eprintln!(
        "Median of 11 fresh databases, 1,000 copies over loopback. Import {:?}, first snapshot {:?}.",
        imports[5], reads[5]
    );
}
