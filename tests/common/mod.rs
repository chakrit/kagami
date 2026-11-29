//! Shared test helpers: a sandboxed environment per test, a recording fake registry,
//! and a minimal HTTP client, so no test depends on the machine it runs on.

#![allow(dead_code)]

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

pub const KAGAMI: &str = env!("CARGO_BIN_EXE_kagami");

/// One sandbox per test: a home, XDG directories and a work directory, all inside a
/// temp dir removed on drop.
pub struct TestEnv {
    _dir: tempfile::TempDir,
    pub root: PathBuf,
}

impl TestEnv {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().canonicalize().expect("canonical temp dir");
        for sub in ["home", "config", "cache", "runtime", "work", "bin"] {
            std::fs::create_dir_all(root.join(sub)).expect("sandbox dir");
        }

        Self { _dir: dir, root }
    }

    pub fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    pub fn run_dir(&self) -> PathBuf {
        self.root.join("runtime").join("kagami")
    }

    pub fn cargo_home(&self) -> PathBuf {
        self.root.join("home").join(".cargo")
    }

    pub fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.root.join(relative);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("parent dir");
        std::fs::write(&path, text).expect("write file");
        path
    }

    /// A `kagami` command with a cleared environment pointed into the sandbox.
    pub fn kagami(&self) -> Command {
        let mut command = Command::new(KAGAMI);
        command
            .env_clear()
            .current_dir(self.work())
            .env("HOME", self.root.join("home"))
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("XDG_CACHE_HOME", self.root.join("cache"))
            .env("XDG_RUNTIME_DIR", self.root.join("runtime"))
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.root.join("bin").display()),
            );
        command
    }

    /// Starts `kagami serve` on an OS-picked loopback port and waits for its run file.
    pub fn serve(&self) -> Server {
        let child = self
            .kagami()
            .args(["serve", "--listen", "127.0.0.1:0"])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn kagami serve");
        let run_file = wait_for(|| first_run_file(&self.run_dir()));
        let text = std::fs::read_to_string(&run_file).expect("run file");
        let json: serde_json::Value = serde_json::from_str(&text).expect("run file json");
        let addr = json["address"]
            .as_str()
            .expect("address")
            .parse()
            .expect("socket addr");

        Server {
            child,
            addr,
            run_file,
        }
    }
}

/// Stops the background server a test's `kagami run` or `kagami start` left for the
/// sandbox's config, before the sandbox is removed. A test that started none gets a
/// harmless "not running".
impl Drop for TestEnv {
    fn drop(&mut self) {
        self.kagami()
            .arg("stop")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("run kagami stop");
    }
}

pub struct Server {
    pub child: Child,
    pub addr: SocketAddr,
    pub run_file: PathBuf,
}

impl Server {
    pub fn get(&self, path: &str) -> Response {
        http_get(self.addr, path, &[])
    }

    /// Stops the server the way `kagami stop` does and waits for it to exit.
    pub fn terminate(mut self) -> std::process::ExitStatus {
        let pid = nix::unistd::Pid::from_raw(self.child.id() as i32);
        nix::sys::signal::kill(pid, nix::sys::signal::Signal::SIGTERM).expect("signal");
        self.child.wait().expect("wait")
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Already exited when `terminate` ran; otherwise the test failed midway.
        if self.child.try_wait().ok().flatten().is_none() {
            self.child.kill().expect("kill server");
            self.child.wait().expect("reap server");
        }
    }
}

pub fn first_run_file(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .find(|path| path.extension().is_some_and(|ext| ext == "json"))
}

/// Polls `check` until it yields, failing the test after two seconds: every condition
/// waited on here is a local process reaching a state within milliseconds.
pub fn wait_for<T>(mut check: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(value) = check() {
            return value;
        }
        assert!(Instant::now() < deadline, "condition not met within 2s");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn sha256(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

// -- HTTP --

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// One HTTP/1.1 GET on its own connection.
pub fn http_get(addr: SocketAddr, path: &str, headers: &[(&str, &str)]) -> Response {
    let mut stream = TcpStream::connect(addr).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    let extra: String = headers
        .iter()
        .map(|(k, v)| format!("{k}: {v}\r\n"))
        .collect();
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\n{extra}Connection: close\r\n\r\n"
    )
    .expect("send");

    let mut reader = BufReader::new(stream);
    let mut status_line = String::new();
    reader.read_line(&mut status_line).expect("status line");
    let status = status_line
        .split(' ')
        .nth(1)
        .expect("status code")
        .parse()
        .expect("numeric status");
    let headers = read_headers(&mut reader);
    let mut body = Vec::new();
    reader.read_to_end(&mut body).expect("body");

    Response {
        status,
        headers,
        body,
    }
}

fn read_headers(reader: &mut impl BufRead) -> HashMap<String, String> {
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).expect("header line");
        let line = line.trim_end();
        if line.is_empty() {
            return headers;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
}

// -- fake registry --

/// A cargo sparse registry on loopback that serves preset files and records every path
/// requested, in order.
pub struct FakeRegistry {
    pub addr: SocketAddr,
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    requests: Arc<Mutex<Vec<String>>>,
}

impl FakeRegistry {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind fake registry");
        let addr = listener.local_addr().expect("fake addr");
        let files: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::default();
        let requests: Arc<Mutex<Vec<String>>> = Arc::default();

        let config = format!("{{\"dl\":\"http://{addr}/dl\"}}");
        files
            .lock()
            .expect("files")
            .insert("/index/config.json".to_string(), config.into_bytes());
        let (served, seen) = (files.clone(), requests.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &served, &seen);
            }
        });

        Self {
            addr,
            files,
            requests,
        }
    }

    /// The index URL a kagami mirror entry points at.
    pub fn index_url(&self) -> String {
        format!("http://{}/index/", self.addr)
    }

    /// Publishes one version of a crate: its index line and its `.crate` bytes. Returns
    /// the checksum.
    pub fn publish(&self, name: &str, version: &str, data: &[u8]) -> String {
        let sum = sha256(data);
        let line = format!(
            "{{\"name\":\"{name}\",\"vers\":\"{version}\",\"deps\":[],\"cksum\":\"{sum}\",\"features\":{{}},\"yanked\":false}}\n"
        );
        let mut files = self.files.lock().expect("files");
        let index = format!("/index/{}", dep_path(name));
        files
            .entry(index)
            .or_default()
            .extend_from_slice(line.as_bytes());
        files.insert(format!("/dl/{name}/{version}/download"), data.to_vec());
        sum
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().expect("requests").clone()
    }

    pub fn count(&self, path: &str) -> usize {
        self.requests().iter().filter(|p| *p == path).count()
    }
}

fn answer(
    stream: TcpStream,
    files: &Mutex<HashMap<String, Vec<u8>>>,
    requests: &Mutex<Vec<String>>,
) {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).is_err() {
        return;
    }
    read_headers(&mut reader);
    let path = request_line.split(' ').nth(1).unwrap_or("").to_string();
    requests.lock().expect("requests").push(path.clone());

    let body = files.lock().expect("files").get(&path).cloned();
    let (status, body) = match body {
        Some(body) => ("200 OK", body),
        None => ("404 Not Found", b"not found".to_vec()),
    };
    let mut stream = reader.into_inner();
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .and_then(|()| stream.write_all(&body))
        .expect("fake reply");
}

pub fn dep_path(name: &str) -> String {
    match name.len() {
        1 => format!("1/{name}"),
        2 => format!("2/{name}"),
        3 => format!("3/{}/{name}", &name[..1]),
        _ => format!("{}/{}/{name}", &name[..2], &name[2..4]),
    }
}

/// A kagami.toml with one local layer at `cache` and the fake registry as the only
/// cargo upstream, plus `extra` appended to the disk layer's cache table.
pub fn config_with_fake(registry: &FakeRegistry, cache: &str) -> String {
    format!(
        "layers = [\"disk\", \"source\"]\n\n[layer.disk]\nkind = \"local\"\npath = \"cache\"\n\n[layer.disk.cache]\n{cache}\n\n[layer.source]\nkind = \"source\"\n\n[sources.cargo]\nmirrors = [\"fake\"]\n\n[mirrors.fake]\nkind = \"cargo\"\nurls = [\"{}\"]\n",
        registry.index_url()
    )
}
