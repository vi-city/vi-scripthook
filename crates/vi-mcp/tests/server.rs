use std::{
  io::{BufRead, BufReader, Write},
  process::{Child, ChildStdin, ChildStdout, Command, Stdio},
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
fn the_server_offers_its_six_tools() {
  let mut session = Session::start();
  let tools = session.ask(2, "tools/list", "{}");
  for tool in [
    "search_natives",
    "describe_native",
    "game_status",
    "run_script",
    "reload_scripts",
    "read_log",
  ] {
    assert!(tools.contains(&format!(r#"{{"name":"{tool}""#)), "{tool} in {tools}");
  }
  assert_eq!(tools.matches(r#"{"name":""#).count(), 6, "{tools}");
}

#[test]
fn a_natives_tool_answers_without_the_game() {
  let mut session = Session::start();
  let call = r#"{"name":"describe_native","arguments":{"name":"GET_ENTITY_COORDS"}}"#;
  let described = session.ask(2, "tools/call", call);
  assert!(
    described.contains("natives.getEntityCoords(entity: Entity | null, alive: boolean): Vector3"),
    "{described}"
  );
  assert!(!described.contains(r#""isError":true"#), "{described}");

  let nothing = session.ask(3, "tools/call", r#"{"name":"search_natives","arguments":{}}"#);
  assert!(nothing.contains(r#""isError":true"#), "{nothing}");
}
