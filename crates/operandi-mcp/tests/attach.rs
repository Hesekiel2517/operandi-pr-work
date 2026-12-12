//! The in-app transport: a socket server whose requests a host answers on its
//! own thread, and `operandi-mcp --attach` forwarding stdio to it.
#![cfg(any(unix, windows))]
use operandi_mcp::server::{Server, UnixListener, UnixStream};
use operandi_mcp::{Bridge, protocol};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

fn socket(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("op-mcp-{}-{name}.sock", std::process::id()))
}

/// Answer requests like the app does, until `stop`.
fn host(server: Server, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<Bridge> {
    std::thread::spawn(move || {
        let mut bridge = Bridge::new();
        while !stop.load(Ordering::SeqCst) {
            for r in server.take_requests() {
                let response = protocol::handle_line(&mut bridge, &r.line);
                r.respond(response);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(server);
        bridge
    })
}

#[cfg(unix)]
fn assert_owner_only(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

/// The socket file's access list is exactly "this user, full control",
/// protected from the folder's entries. Read back with `icacls /save`,
/// which writes it as SDDL (UTF-16) whatever the system language.
#[cfg(windows)]
fn assert_owner_only(path: &Path) {
    use operandi_mcp::socket_access::{current_user_sid, owner_only_sddl};
    let saved = path.with_extension("acl");
    let status = std::process::Command::new("icacls")
        .arg(path)
        .arg("/save")
        .arg(&saved)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let bytes = std::fs::read(&saved).unwrap();
    let _ = std::fs::remove_file(&saved);
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let text = String::from_utf16_lossy(&units);
    let sddl = text.lines().nth(1).unwrap_or_default().trim();
    let wanted = owner_only_sddl(&current_user_sid().unwrap());
    // icacls adds `AI` (auto-inherit) to the flags; the entries must match.
    assert_eq!(sddl.replace("D:PAI", "D:P"), wanted, "{text}");
}

fn rpc(
    out: &mut impl Write,
    input: &mut impl BufRead,
    id: u64,
    method: &str,
    params: Value,
) -> Value {
    let msg = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    writeln!(out, "{msg}").unwrap();
    out.flush().unwrap();
    let mut line = String::new();
    input.read_line(&mut line).unwrap();
    serde_json::from_str(&line).unwrap()
}

#[test]
fn socket_clients_drive_the_host_editor() {
    let path = socket("drive");
    let (woke, wakes) = mpsc::channel();
    let server = Server::start(&path, move || {
        let _ = woke.send(());
    })
    .unwrap();
    // Owner-only, and a second server can't take the path over.
    assert_owner_only(&path);
    assert!(
        Server::start(&path, || {})
            .err()
            .unwrap()
            .contains("already serving")
    );
    let stop = Arc::new(AtomicBool::new(false));
    let hosted = host(server, stop.clone());

    let stream = UnixStream::connect(&path).unwrap();
    let mut out = stream.try_clone().unwrap();
    let mut input = BufReader::new(stream);
    let init = rpc(&mut out, &mut input, 1, "initialize", json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], "operandi-mcp");
    assert!(
        wakes.recv_timeout(Duration::from_secs(5)).is_ok(),
        "host was woken"
    );
    // A notification gets no reply, so the next answer is for the next call.
    writeln!(
        out,
        r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
    )
    .unwrap();
    let r = rpc(
        &mut out,
        &mut input,
        2,
        "tools/call",
        json!({"name": "tool_run", "arguments": {"tool": "prim.cube"}}),
    );
    assert_eq!(r["id"], 2);
    assert_eq!(r["result"]["structuredContent"]["active"]["faces"], 6);

    stop.store(true, Ordering::SeqCst);
    let bridge = hosted.join().unwrap();
    assert_eq!(bridge.editor.scene.active().unwrap().mesh.faces.len(), 6);
    // Switching off ends the connection and removes the socket file.
    let mut line = String::new();
    assert_eq!(input.read_line(&mut line).unwrap_or(0), 0);
    assert!(!path.exists());
}

#[test]
fn a_stale_socket_file_is_replaced() {
    let path = socket("stale");
    // A crash leaves the socket file behind with nobody listening.
    drop(UnixListener::bind(&path).unwrap());
    assert!(path.exists());
    let server = Server::start(&path, || {}).unwrap();
    assert!(UnixStream::connect(&path).is_ok());
    drop(server);
    assert!(!path.exists());
    // Switching off releases the path for the next start.
    let again = Server::start(&path, || {}).unwrap();
    drop(again);
}

#[test]
fn attach_forwards_stdio_to_the_running_host() {
    let path = socket("attach");
    let server = Server::start(&path, || {}).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let hosted = host(server, stop.clone());

    let mut child = Command::new(env!("CARGO_BIN_EXE_operandi-mcp"))
        .arg("--attach")
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let r = rpc(
        &mut stdin,
        &mut stdout,
        1,
        "tools/call",
        json!({"name": "tool_run", "arguments": {"tool": "prim.sphere"}}),
    );
    assert_eq!(r["result"]["isError"], false, "{r}");
    let info = rpc(
        &mut stdin,
        &mut stdout,
        2,
        "tools/call",
        json!({"name": "scene_info", "arguments": {}}),
    );
    assert_eq!(info["id"], 2);
    drop(stdin); // client hangs up
    assert!(child.wait().unwrap().success());

    stop.store(true, Ordering::SeqCst);
    let bridge = hosted.join().unwrap();
    assert!(!bridge.editor.scene.active().unwrap().mesh.faces.is_empty());
}

#[test]
fn attach_without_a_running_app_explains() {
    let out = Command::new(env!("CARGO_BIN_EXE_operandi-mcp"))
        .args(["--attach", "/nonexistent/operandi.sock"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("MCP Bridge"));
}

/// A second copy of the app gets the next free address instead of no
/// bridge, `running` lists both, and a freed address is reused first
/// (Jason, 2026-12-04).
#[test]
fn a_second_server_takes_the_next_free_address() {
    use operandi_mcp::server::{numbered_socket_path, running};
    let base = socket("next");
    let first = Server::start_next_free(&base, || {}).unwrap();
    let second = Server::start_next_free(&base, || {}).unwrap();
    assert_eq!((first.number(), first.path()), (1, base.as_path()));
    assert_eq!(second.number(), 2);
    assert_eq!(second.path(), numbered_socket_path(&base, 2));
    assert!(second.path().to_string_lossy().ends_with("-next-2.sock"));
    let listed = running(&base);
    assert_eq!(
        listed.iter().map(|r| r.number).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(listed[1].pid, Some(std::process::id()));
    assert!(UnixStream::connect(second.path()).is_ok());

    drop(first);
    assert_eq!(running(&base).len(), 1, "a stopped server isn't listed");
    let third = Server::start_next_free(&base, || {}).unwrap();
    assert_eq!(third.number(), 1, "the freed default address is reused");
}
