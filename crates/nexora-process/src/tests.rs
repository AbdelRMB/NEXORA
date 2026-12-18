use super::*;

fn runner() -> Runner {
    Runner::new()
}

fn code(result: &Result<Output, RunError>) -> Option<ErrorCode> {
    result.as_ref().err().map(|e| e.error.code())
}

#[test]
fn look_path_refuses_unsafe_programs() {
    let r = runner();
    assert_eq!(r.look_path("").unwrap_err().code(), ErrorCode::InvalidArgument);
    assert_eq!(
        r.look_path("dir/tool").unwrap_err().code(),
        ErrorCode::InvalidArgument
    );
    assert_eq!(
        r.look_path("nexora-no-such-program").unwrap_err().code(),
        ErrorCode::ProcessNotFound
    );
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.exe");
    assert_eq!(
        r.look_path(&missing.to_string_lossy()).unwrap_err().code(),
        ErrorCode::ProcessNotFound
    );
    #[cfg(windows)]
    {
        let batch = dir.path().join("run.cmd");
        std::fs::write(&batch, "@echo off").unwrap();
        assert_eq!(
            r.look_path(&batch.to_string_lossy()).unwrap_err().code(),
            ErrorCode::ProcessNotFound
        );
        assert!(r.look_path("cmd").unwrap().is_absolute());
    }
}

#[cfg(windows)]
#[test]
fn search_skips_relative_folders_and_batch_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("tool.exe"), "").unwrap();
    std::fs::write(dir.path().join("script.cmd"), "").unwrap();
    let abs = dir.path().to_string_lossy().into_owned();
    assert_eq!(
        look_path_in("tool", &format!(".;relative;{abs}")),
        Some(dir.path().join("tool.exe"))
    );
    assert_eq!(
        look_path_in("tool", "."),
        None,
        "the current folder is never searched"
    );
    assert_eq!(
        look_path_in("script", &abs),
        None,
        "batch files run through cmd.exe"
    );
    assert_eq!(look_path_in("script.cmd", &abs), None);
}

#[test]
fn a_limit_gives_up_when_cancelled() {
    let limit = Arc::new(Limit {
        running: Mutex::new(0),
        max: 1,
        freed: Condvar::new(),
    });
    let held = limit.acquire(None).unwrap();
    let token = CancelToken::new();
    token.cancel();
    assert_eq!(
        limit.acquire(Some(&token)).err().unwrap().code(),
        ErrorCode::Cancelled
    );
    drop(held);
    assert!(limit.acquire(Some(&CancelToken::new())).is_ok());
}

#[cfg(windows)]
mod windows {
    use super::*;

    #[test]
    fn output_and_exit_code() {
        let ok = runner().run(Cmd::new("cmd").args(["/c", "echo ok"])).unwrap();
        assert_eq!(ok.stdout_text().trim(), "ok");
        assert_eq!(ok.exit_code, 0);

        let failed = runner().run(Cmd::new("cmd").args(["/c", "echo hello& exit 3"]));
        let err = failed.unwrap_err();
        assert_eq!(err.error.code(), ErrorCode::ProcessFailed);
        assert_eq!(err.error.params().get("exitCode").map(String::as_str), Some("3"));
        assert_eq!(
            err.output.unwrap().stdout_text().trim(),
            "hello",
            "the output is kept on failure"
        );
    }

    #[test]
    fn lines_are_delivered_as_they_come() {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let seen = lines.clone();
        runner()
            .run(
                Cmd::new("cmd")
                    .args(["/c", "echo a& echo b"])
                    .on_line(move |stream, line| {
                        seen.lock().unwrap().push((stream, line.trim().to_string()));
                    }),
            )
            .unwrap();
        let lines = lines.lock().unwrap();
        assert_eq!(
            *lines,
            [
                (Stream::Stdout, "a".to_string()),
                (Stream::Stdout, "b".to_string())
            ]
        );
    }

    #[test]
    fn utf16_output() {
        let out = runner()
            .run(
                Cmd::new("cmd")
                    .args(["/u", "/c", "echo héllo"])
                    .encoding(Encoding::Utf16Le),
            )
            .unwrap();
        assert_eq!(out.stdout_text().trim(), "héllo");
    }

    #[test]
    fn standard_input_and_working_folder() {
        let out = runner()
            .run(Cmd::new("findstr").args(["/r", "."]).stdin("one\r\ntwo\r\n"))
            .unwrap();
        assert_eq!(out.stdout_text().lines().collect::<Vec<_>>(), ["one", "two"]);
        let dir = tempfile::tempdir().unwrap();
        let out = runner()
            .run(
                Cmd::new("cmd")
                    .args(["/c", "cd"])
                    .dir(dir.path().to_string_lossy()),
            )
            .unwrap();
        let shown = PathBuf::from(out.stdout_text().trim());
        assert_eq!(
            std::fs::canonicalize(shown).unwrap(),
            std::fs::canonicalize(dir.path()).unwrap()
        );
    }

    #[test]
    fn clean_environment() {
        let echo = || {
            Cmd::new("cmd")
                .args(["/c", "echo %OS%-%NEXORA_TEST%"])
                .env("NEXORA_TEST", "1")
        };
        assert_eq!(runner().run(echo()).unwrap().stdout_text().trim(), "Windows_NT-1");
        assert_eq!(
            runner().run(echo().clean_env()).unwrap().stdout_text().trim(),
            "%OS%-1"
        );
    }

    #[test]
    fn output_too_large_stops_the_command() {
        let started = Instant::now();
        let result = runner().run(
            Cmd::new("cmd")
                .args([
                    "/c",
                    "for /l %i in (1,1,200000) do @echo xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
                ])
                .max_output(4096),
        );
        assert_eq!(code(&result), Some(ErrorCode::ProcessOutputTooLarge));
        assert_eq!(result.unwrap_err().output.unwrap().stdout.len(), 4096);
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn cancellation_stops_the_command() {
        let token = CancelToken::new();
        let cancel = token.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            cancel.cancel();
        });
        let started = Instant::now();
        let result = runner().run(Cmd::new("ping").args(["-n", "30", "127.0.0.1"]).cancel(token));
        assert_eq!(code(&result), Some(ErrorCode::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// The timeout kills the whole tree, including a grandchild started by
    /// the program.
    #[test]
    fn timeout_kills_the_process_tree() {
        let script = "$p = Start-Process -FilePath ping -ArgumentList '-n','60','127.0.0.1' -PassThru -WindowStyle Hidden; \
                      Write-Output $p.Id; Start-Sleep 60";
        let result = runner().run(
            Cmd::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", script])
                .timeout(Duration::from_secs(8)),
        );
        assert_eq!(code(&result), Some(ErrorCode::ProcessTimeout));
        let output = result.unwrap_err().output.unwrap();
        let pid: u32 = output.stdout_text().trim().parse().expect("grandchild pid");
        std::thread::sleep(Duration::from_millis(500));
        assert!(
            !nexora_platform::procs::is_alive(pid),
            "the grandchild survived the timeout"
        );
    }

    #[test]
    fn launch_refuses_unsafe_programs_and_starts_executables() {
        let r = runner();
        let dir = tempfile::tempdir().unwrap();
        let batch = dir.path().join("x.cmd");
        std::fs::write(&batch, "").unwrap();
        assert_eq!(
            r.launch(Path::new("ping.exe"), &[], None).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
        assert_eq!(
            r.launch(&batch, &[], None).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
        assert_eq!(
            r.launch(&dir.path().join("none.exe"), &[], None)
                .unwrap_err()
                .code(),
            ErrorCode::ProcessNotFound
        );
        let ping = r.look_path("ping").unwrap();
        r.launch(&ping, &["-n".into(), "1".into(), "127.0.0.1".into()], None)
            .unwrap();
    }
}

#[test]
fn an_installer_takes_switches_only() {
    let runner = Runner::new();
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("setup.exe");
    std::fs::write(&exe, b"").unwrap();
    for bad in [
        &["/S", "& calc"][..],
        &["/S /D=C:\\x"],
        &["S"],
        &["/"],
        &["/a\"b"],
    ] {
        let err = runner.launch_installer(&exe, bad).unwrap_err();
        assert_eq!(err.code(), ErrorCode::InvalidArgument, "{bad:?}");
    }
    let err = runner
        .launch_installer(Path::new("setup.exe"), &["/S"])
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::InvalidArgument);
    let err = runner
        .launch_installer(&tmp.path().join("missing.exe"), &["/S"])
        .unwrap_err();
    assert_eq!(err.code(), ErrorCode::ProcessNotFound);
    assert!(is_switch("/UPDATE") && is_switch("/D=C"));
}
