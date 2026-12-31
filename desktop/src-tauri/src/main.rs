#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{Manager, RunEvent};

const ENGINE_PORT: u16 = 4317;

struct EngineProcess(Mutex<Option<Child>>);

fn server_ready() -> bool {
    let addr = format!("127.0.0.1:{ENGINE_PORT}");
    TcpStream::connect_timeout(
        &addr.parse().expect("valid local address"),
        Duration::from_millis(150),
    )
    .is_ok()
}

fn wait_for_server(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if server_ready() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    server_ready()
}

fn find_engine(app: &tauri::App) -> Option<PathBuf> {
    let mut candidates = vec![];
    if let Ok(resource_dir) = app.path().resource_dir() {
        candidates.push(resource_dir.join("binaries").join("smarttoken-engine.exe"));
        candidates.push(resource_dir.join("smarttoken-engine.exe"));
        candidates.push(
            resource_dir
                .join("resources")
                .join("binaries")
                .join("smarttoken-engine.exe"),
        );
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("smarttoken-engine.exe"));
            candidates.push(dir.join("binaries").join("smarttoken-engine.exe"));
        }
    }
    // Dev fallback when running from the workspace without bundled resources.
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(workspace) = manifest_dir.parent().and_then(|p| p.parent()) {
        candidates.push(workspace.join("target/release/smarttoken.exe"));
        candidates.push(workspace.join("target/debug/smarttoken.exe"));
        candidates.push(
            workspace.join("target/x86_64-pc-windows-msvc/release/smarttoken.exe"),
        );
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn spawn_engine(app: &tauri::App) -> Option<Child> {
    if server_ready() {
        return None;
    }
    let engine = match find_engine(app) {
        Some(p) => p,
        None => {
            eprintln!("SmartToken engine binary not found; UI will show API offline.");
            return None;
        }
    };
    let root = std::env::var("SMARTTOKEN_ROOT")
        .map(PathBuf::from)
        .ok()
        .or_else(|| app.path().app_data_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&root);
    let port = ENGINE_PORT.to_string();
    let root_arg = root.to_string_lossy().to_string();
    let mut cmd = Command::new(&engine);
    cmd.args(["--root", &root_arg, "serve", "--port", &port]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    match cmd.spawn() {
        Ok(mut child) => {
            if wait_for_server(Duration::from_secs(8)) {
                Some(child)
            } else {
                let _ = child.kill();
                None
            }
        }
        Err(e) => {
            eprintln!("failed to spawn SmartToken engine: {e}");
            None
        }
    }
}

fn stop_engine(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<EngineProcess>() {
        if let Ok(mut guard) = state.0.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
            }
        }
    }
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    stop_engine(&app);
    app.exit(0);
}

fn main() {
    let app = tauri::Builder::default()
        .setup(|app| {
            let child = spawn_engine(app);
            app.manage(EngineProcess(Mutex::new(child)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![quit_app])
        .build(tauri::generate_context!())
        .expect("error while building SmartToken desktop shell");
    app.run(|app_handle, event| {
        if matches!(
            event,
            RunEvent::ExitRequested { .. } | RunEvent::Exit
        ) {
            stop_engine(app_handle);
        }
    });
}
