use std::{
  io::{BufRead, BufReader, Read, Write},
  net::{Ipv4Addr, TcpListener, TcpStream},
  process::{Child, ChildStdin, ChildStdout, Command, Stdio},
  thread,
  time::{Duration, Instant},
};

/// The built server, with the MCP handshake done.
struct Session {
  server: Child,
  to_server: ChildStdin,
  from_server: BufReader<ChildStdout>,
}

impl Session {
  fn start() -> Self {
    let mut server = Command::new(env!("CARGO_BIN_EXE_vi-mcp"))
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::null())
      .spawn()
      .expect("the server starts");
    let to_server = server.stdin.take().expect("stdin is piped");
    let from_server = BufReader::new(server.stdout.take().expect("stdout is piped"));
    let mut session = Self {
      server,
      to_server,
      from_server,
    };
    let client = r#"{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}"#;
    let hello = session.ask(1, "initialize", client);
    assert!(hello.contains(r#""serverInfo":{"name":"vi-mcp""#), "{hello}");
    assert!(hello.contains("ask the person before anything that moves"), "{hello}");
    session.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    session
  }

  fn send(&mut self, line: &str) {
    writeln!(self.to_server, "{line}").expect("the server reads its stdin");
  }

  /// The server's answer to one request, a line of JSON.
  fn ask(&mut self, id: u32, method: &str, params: &str) -> String {
    self.send(&format!(
      r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{params}}}"#
    ));
    let mut answer = String::new();
    self
      .from_server
      .read_line(&mut answer)
      .expect("the server writes its stdout");
    assert!(answer.contains(&format!(r#""id":{id},"#)), "{answer}");
    answer
  }
}

impl Drop for Session {
  fn drop(&mut self) {
    // The test is over either way: a server that is gone already is as good as one killed here.
    let _ = self.server.kill();
  }
}

#[test]
fn the_server_offers_its_fourteen_tools() {
  let mut session = Session::start();
  let tools = session.ask(2, "tools/list", "{}");
  let names = [
    "search_natives",
    "describe_native",
    "game_status",
    "run_script",
    "reload_scripts",
    "list_scripts",
    "turn_script",
    "reload_script",
    "list_snippets",
    "read_snippet",
    "write_snippet",
    "run_snippet",
    "stop_snippet",
    "read_log",
  ];
  for tool in names {
    assert!(tools.contains(&format!(r#"{{"name":"{tool}""#)), "{tool} in {tools}");
  }
  assert_eq!(tools.matches(r#"{"name":""#).count(), names.len(), "{tools}");
}

#[test]
fn a_natives_tool_answers_without_the_game() {
  let mut session = Session::start();
  let call = r#"{"name":"describe_native","arguments":{"name":"GET_ENTITY_COORDS"}}"#;
  let described = session.ask(2, "tools/call", call);
  assert!(
    described.contains("natives.getEntityCoords(entity: Entity | null, reservedFlag: boolean): Vector3"),
    "{described}"
  );
  assert!(!described.contains(r#""isError":true"#), "{described}");

  let nothing = session.ask(3, "tools/call", r#"{"name":"search_natives","arguments":{}}"#);
  assert!(nothing.contains(r#""isError":true"#), "{nothing}");
}

const HELLO: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#;

/// The built server on a port of the test's own, as the scripthook starts it.
struct OverHttp {
  server: Child,
  port: u16,
}

impl OverHttp {
  fn start() -> Self {
    let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port is free");
    let port = free.local_addr().expect("it has an address").port();
    drop(free);
    let server = Command::new(env!("CARGO_BIN_EXE_vi-mcp"))
      .args(["--http", &port.to_string()])
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null())
      .spawn()
      .expect("the server starts");
    Self { server, port }
  }

  fn connect(&self) -> TcpStream {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
      match TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)) {
        Ok(stream) => return stream,
        Err(error) => assert!(Instant::now() < deadline, "the server does not listen: {error}"),
      }
      thread::sleep(Duration::from_millis(50));
    }
  }

  /// What the server answers to the MCP handshake posted with `headers` added: the status line and all that
  /// follows, up to the JSON-RPC answer if one comes.
  fn hello(&self, headers: &str) -> String {
    let mut stream = self.connect();
    stream
      .set_read_timeout(Some(Duration::from_secs(10)))
      .expect("a timeout can be set");
    let request = format!(
      "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAccept: application/json, text/event-stream\r\n\
       Content-Type: application/json\r\nContent-Length: {}\r\n{headers}\r\n{HELLO}",
      self.port,
      HELLO.len()
    );
    stream.write_all(request.as_bytes()).expect("the server reads");
    let mut answer = String::new();
    let mut chunk = [0; 4096];
    // The answer may come as a stream the server keeps open: read until it is there, or until a refusal's headers.
    loop {
      let read = stream.read(&mut chunk).expect("the server answers");
      answer.push_str(&String::from_utf8_lossy(&chunk[..read]));
      let refused = !answer.starts_with("HTTP/1.1 200") && answer.contains("\r\n\r\n");
      if read == 0 || refused || answer.contains(r#""jsonrpc""#) {
        return answer;
      }
    }
  }
}

impl Drop for OverHttp {
  fn drop(&mut self) {
    // The test is over either way: a server that is gone already is as good as one killed here.
    let _ = self.server.kill();
  }
}

#[test]
fn over_http_the_server_answers_this_machine() {
  let answer = OverHttp::start().hello("");
  assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
  assert!(answer.contains(r#""serverInfo":{"name":"vi-mcp""#), "{answer}");
}

#[test]
fn over_http_a_request_from_a_web_page_is_refused() {
  let answer = OverHttp::start().hello("Origin: http://example.com\r\n");
  assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
}

#[test]
fn over_http_a_request_under_another_host_name_is_refused() {
  let server = OverHttp::start();
  let mut stream = server.connect();
  let request = format!(
    "POST /mcp HTTP/1.1\r\nHost: attacker.example\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{HELLO}",
    HELLO.len()
  );
  stream.write_all(request.as_bytes()).expect("the server reads");
  let mut answer = [0; 12];
  stream.read_exact(&mut answer).expect("the server answers");
  assert_eq!(&answer, b"HTTP/1.1 403");
}

#[test]
fn arguments_the_server_does_not_know_end_it_with_its_usage() {
  let run = Command::new(env!("CARGO_BIN_EXE_vi-mcp"))
    .arg("--port")
    .stdin(Stdio::null())
    .output()
    .expect("the server starts");
  assert!(!run.status.success());
  assert!(String::from_utf8_lossy(&run.stderr).contains("--http <port>"));
}
