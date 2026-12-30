#![forbid(unsafe_code)]

use dewdrop_core::{
    host_env,
    paths::create_private_dir_all,
    runtime::{
        CompatibilityBackend, LaunchRequest, OsProcessRunner, ProtonVerb, SpawnSpec,
        SystemWineBackend, UmuProtonBackend,
    },
};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

#[test]
fn server_waits_for_an_idle_prefix() {
    let backend = UmuProtonBackend {
        umu_run: "/usr/bin/umu-run".into(),
        proton_path: "/tools/Proton Build".into(),
    };
    let spec = backend
        .build_launch_spec(&LaunchRequest {
            executable: "/test dir/pipe_server.exe".into(),
            prefix_dir: "/test dir/prefix".into(),
            cwd: Some("/test dir".into()),
            dxvk_device_filter: Some("9070".into()),
            wine_path: Some(r"C:\Game Files".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(spec.program, Path::new("/usr/bin/umu-run"));
    assert_eq!(spec.cwd.as_deref(), Some(Path::new("/test dir")));
    assert_eq!(spec.args, ["/test dir/pipe_server.exe"]);
    assert!(spec.scrub_appimage_env);
    assert_eq!(spec.env["WINEPREFIX"], "/test dir/prefix");
    assert_eq!(spec.env["PROTONPATH"], "/tools/Proton Build");
    assert_eq!(spec.env["GAMEID"], "umu-default");
    assert_eq!(spec.env["PROTON_VERB"], "waitforexitandrun");
    assert_eq!(spec.env["PROTON_USE_WOW64"], "1");
    assert_eq!(spec.env["DXVK_FILTER_DEVICE_NAME"], "9070");
    assert_eq!(spec.env["WINEPATH"], r"C:\Game Files");
    assert_eq!(spec.env.len(), 7);
}

#[test]
fn client_can_enter_the_running_prefix() {
    let backend = UmuProtonBackend {
        umu_run: "umu-run".into(),
        proton_path: "/tools/proton".into(),
    };
    let spec = backend
        .build_launch_spec(&LaunchRequest {
            executable: "pipe_client.exe".into(),
            prefix_dir: "/test/prefix".into(),
            proton_verb: ProtonVerb::RunInPrefix,
            extra_env: [
                ("UMU_CONTAINER_NSENTER".into(), "1".into()),
                ("GAMEID".into(), "123456".into()),
            ]
            .into(),
            dll_overrides: vec![("version.dll".into(), "n,b".into())],
            disable_xalia: true,
            use_wined3d: true,
            enable_proton_log: true,
            proton_log_dir: Some("/logs".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(spec.args, ["pipe_client.exe"]);
    assert_eq!(spec.env["PROTON_VERB"], "runinprefix");
    assert_eq!(spec.env["GAMEID"], "123456");
    assert_eq!(spec.env["UMU_CONTAINER_NSENTER"], "1");
    assert_eq!(spec.env["WINEDLLOVERRIDES"], "version=n,b");
    assert_eq!(spec.env["PROTON_USE_XALIA"], "0");
    assert_eq!(spec.env["PROTON_USE_WINED3D"], "1");
    assert_eq!(spec.env["PROTON_LOG"], "1");
    assert_eq!(spec.env["PROTON_LOG_DIR"], "/logs");
}

#[test]
#[ignore = "requires compiled Win32 fixtures and Wine or UMU (see fixture README)"]
fn live_pipe_and_registry() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/win_pipe_harness/run_harness.sh");
    let mut command = Command::new(script);
    host_env::apply_scrubbed_env(&mut command);
    command.arg(env::var_os("PIPE_BACKEND").unwrap_or_else(|| "wine".into()));
    assert!(command.status().unwrap().success());
}

fn spawn_spec(spec: &SpawnSpec, log_path: &Path) -> Child {
    let program = host_env::resolve_program(&spec.program).expect("resolve backend executable");
    let mut command = Command::new(program);
    if spec.scrub_appimage_env {
        host_env::apply_scrubbed_env(&mut command);
    }
    for key in [
        "UMU_CONTAINER_NSENTER",
        "WINEARCH",
        "STEAM_COMPAT_DATA_PATH",
        "WINEDLLOVERRIDES",
    ] {
        command.env_remove(key);
    }
    if let Some(cwd) = &spec.cwd {
        command.current_dir(cwd);
    }
    let stdout = File::create(log_path).expect("create log file");
    let stderr = stdout.try_clone().expect("clone log file handle");
    command
        .args(&spec.args)
        .envs(&spec.env)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr)
        .spawn()
        .expect("spawn harness process")
}

fn wait_with_timeout(child: &mut Child, timeout: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait().expect("poll child process") {
            return Some(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn tail_lines(path: &Path, count: usize) -> String {
    let Ok(bytes) = fs::read(path) else {
        return String::from("<log unreadable>");
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(count);
    lines[start..].join("\n")
}

fn finish_wineserver(prefix: &Path) -> bool {
    let Some(wineserver) = host_env::find_in_path("wineserver", &[]) else {
        return true;
    };
    let mut wait_cmd = Command::new(&wineserver);
    host_env::apply_scrubbed_env(&mut wait_cmd);
    let mut wait_child = match wait_cmd
        .arg("-w")
        .env("WINEPREFIX", prefix)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(_) => return false,
    };
    if let Some(status) = wait_with_timeout(&mut wait_child, Duration::from_secs(15))
        && status.success()
    {
        return true;
    }
    let mut kill_cmd = Command::new(&wineserver);
    host_env::apply_scrubbed_env(&mut kill_cmd);
    let _ = kill_cmd
        .arg("-k")
        .env("WINEPREFIX", prefix)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    false
}

#[test]
#[ignore = "requires compiled Win32 fixtures and Wine or UMU (see fixture README)"]
fn live_backend_launch_spec_pipe_and_registry() {
    let backend_name = env::var("PIPE_BACKEND").unwrap_or_else(|_| "wine".into());
    let backend: Box<dyn CompatibilityBackend> = match backend_name.as_str() {
        "wine" => Box::new(
            SystemWineBackend::discover(&OsProcessRunner)
                .expect("system wine must be installed and discoverable"),
        ),
        "umu" => {
            let umu_run = host_env::find_in_path("umu-run", &[])
                .expect("umu-run must be installed and on PATH");
            let proton_path = PathBuf::from(
                env::var_os("PROTONPATH").expect("set PROTONPATH to a Proton directory"),
            );
            Box::new(UmuProtonBackend {
                umu_run,
                proton_path,
            })
        }
        other => panic!("unsupported PIPE_BACKEND='{other}' (expected 'wine' or 'umu')"),
    };

    let bin_dir = env::var_os("PIPE_HARNESS_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/win_pipe_harness")
        });
    let src_server = bin_dir.join("pipe_server.exe");
    let src_client = bin_dir.join("pipe_client.exe");
    assert!(
        src_server.is_file() && src_client.is_file(),
        "compiled fixtures missing in {} — run tests/fixtures/win_pipe_harness/build_harness.sh",
        bin_dir.display()
    );

    let home = dirs::home_dir().expect("HOME must be set");
    let work = tempfile::Builder::new()
        .prefix(".dewdrop-pipe-rs.")
        .tempdir_in(home)
        .expect("create temporary harness directory under HOME");
    let prefix = work.path().join("prefix");
    create_private_dir_all(&prefix).expect("create isolated temporary prefix");
    let dst_server = work.path().join("pipe_server.exe");
    let dst_client = work.path().join("pipe_client.exe");
    fs::copy(&src_server, &dst_server).expect("copy pipe_server.exe");
    fs::copy(&src_client, &dst_client).expect("copy pipe_client.exe");

    let mut extra_env = BTreeMap::from([("WINEDEBUG".to_owned(), "-all".to_owned())]);
    let mut dll_overrides = Vec::new();
    if backend_name == "umu" {
        extra_env.insert("UMU_RUNTIME_UPDATE".to_owned(), "0".to_owned());
    } else {
        dll_overrides.push(("mscoree".to_owned(), String::new()));
        dll_overrides.push(("mshtml".to_owned(), String::new()));
    }

    let server_spec = backend
        .build_launch_spec(&LaunchRequest {
            executable: dst_server,
            prefix_dir: prefix.clone(),
            cwd: Some(work.path().to_path_buf()),
            dll_overrides: dll_overrides.clone(),
            proton_verb: ProtonVerb::WaitForExitAndRun,
            extra_env: extra_env.clone(),
            ..Default::default()
        })
        .expect("build server launch spec");
    let client_spec = backend
        .build_launch_spec(&LaunchRequest {
            executable: dst_client,
            prefix_dir: prefix.clone(),
            cwd: Some(work.path().to_path_buf()),
            dll_overrides,
            proton_verb: ProtonVerb::RunInPrefix,
            extra_env,
            ..Default::default()
        })
        .expect("build client launch spec");

    let server_log = work.path().join("server.log");
    let client_log = work.path().join("client.log");
    let ready_marker = work.path().join("pipe_server.exe.ready");

    let mut server = spawn_spec(&server_spec, &server_log);
    let ready_deadline = Instant::now() + Duration::from_secs(90);
    while !ready_marker.is_file() {
        if server.try_wait().expect("poll server process").is_some() {
            break;
        }
        if Instant::now() >= ready_deadline {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }

    let client_status = if ready_marker.is_file() {
        let mut client = spawn_spec(&client_spec, &client_log);
        wait_with_timeout(&mut client, Duration::from_secs(45))
    } else {
        None
    };

    let server_status = wait_with_timeout(&mut server, Duration::from_secs(45));
    let wineserver_ok = if backend_name == "wine" {
        finish_wineserver(&prefix)
    } else {
        true
    };
    let server_ok_marker = work.path().join("pipe_server.exe.ok").is_file();
    let client_ok_marker = work.path().join("pipe_client.exe.ok").is_file();

    assert!(
        server_status.is_some_and(|s| s.success())
            && client_status.is_some_and(|s| s.success())
            && wineserver_ok
            && server_ok_marker
            && client_ok_marker,
        "pipe harness failed (backend={backend_name}, server={server_status:?}, client={client_status:?}, wineserver_ok={wineserver_ok}, server_ok_marker={server_ok_marker}, client_ok_marker={client_ok_marker})\n--- server.log (last 20 lines) ---\n{}\n--- client.log (last 20 lines) ---\n{}",
        tail_lines(&server_log, 20),
        tail_lines(&client_log, 20)
    );
}
