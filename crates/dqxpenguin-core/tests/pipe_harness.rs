#![forbid(unsafe_code)]

use dqxpenguin_core::runtime::{CompatibilityBackend, LaunchRequest, ProtonVerb, UmuProtonBackend};
use std::{path::Path, process::Command};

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
    dqxpenguin_core::host_env::apply_scrubbed_env(&mut command);
    command.arg(std::env::var_os("PIPE_BACKEND").unwrap_or_else(|| "wine".into()));
    assert!(command.status().unwrap().success());
}
