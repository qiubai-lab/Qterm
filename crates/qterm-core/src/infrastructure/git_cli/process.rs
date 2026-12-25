use super::*;

pub(super) fn candidates() -> Vec<PathBuf> {
    let mut values = Vec::new();
    if let Some(configured) = std::env::var_os("QTERM_GIT_PATH") {
        values.push(PathBuf::from(configured));
    }
    values.push(PathBuf::from(if cfg!(windows) { "git.exe" } else { "git" }));
    if cfg!(windows) {
        for variable in [
            "ProgramW6432",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "LocalAppData",
        ] {
            if let Some(root) = std::env::var_os(variable) {
                let root = PathBuf::from(root);
                values.push(if variable == "LocalAppData" {
                    root.join("Programs/Git/cmd/git.exe")
                } else {
                    root.join("Git/cmd/git.exe")
                });
            }
        }
    } else {
        values.extend(
            [
                "/usr/bin/git",
                "/usr/local/bin/git",
                "/opt/homebrew/bin/git",
            ]
            .map(PathBuf::from),
        );
    }
    values
}

pub(super) fn run_process<I, S>(
    executable: &Path,
    args: I,
    budget: GitExecutionBudget,
) -> Result<ProcessOutput, GitError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut command = Command::new(executable);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;

        // GUI executables have no parent console. Git only uses pipes here,
        // including when several status commands run at the same time.
        command.creation_flags(CREATE_NO_WINDOW.0);
    }
    let mut child = command
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_EDITOR", "true")
        .env("GIT_PAGER", "cat")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                GitError::Missing
            } else {
                GitError::Io
            }
        })?;
    let stdout = child.stdout.take().ok_or(GitError::Io)?;
    let stderr = child.stderr.take().ok_or(GitError::Io)?;
    let (activity, activity_receiver) = std_mpsc::sync_channel(1);
    let stderr_activity = activity.clone();
    let stdout_reader = thread::spawn(move || {
        read_bounded_with_activity(stdout, || {
            let _ = activity.try_send(());
        })
    });
    let stderr_reader = thread::spawn(move || {
        read_bounded_with_activity(stderr, || {
            let _ = stderr_activity.try_send(());
        })
    });
    let started = Instant::now();
    let mut last_activity = started;
    let status = loop {
        while activity_receiver.try_recv().is_ok() {
            last_activity = Instant::now();
        }
        match child.try_wait().map_err(|_| GitError::Io)? {
            Some(status) => break status,
            None if budget.expired(started, last_activity, Instant::now()) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(GitError::Timeout);
            }
            None => thread::sleep(Duration::from_millis(10)),
        }
    };
    let stdout = stdout_reader.join().map_err(|_| GitError::Io)??;
    let stderr = stderr_reader.join().map_err(|_| GitError::Io)??;
    if !status.success() {
        return Err(classify_failure(&stderr));
    }
    Ok(ProcessOutput { stdout })
}

#[cfg(test)]
pub(super) fn read_bounded(mut reader: impl Read) -> Result<Vec<u8>, GitError> {
    read_bounded_with_activity(&mut reader, || {})
}

fn read_bounded_with_activity(
    mut reader: impl Read,
    mut report_activity: impl FnMut(),
) -> Result<Vec<u8>, GitError> {
    let mut result = Vec::new();
    let mut buffer = [0_u8; 8192];
    let mut exceeded = false;
    loop {
        let read = reader.read(&mut buffer).map_err(|_| GitError::Io)?;
        if read == 0 {
            break;
        }
        report_activity();
        if result.len() + read <= OUTPUT_LIMIT {
            result.extend_from_slice(&buffer[..read]);
        } else {
            exceeded = true;
        }
    }
    if exceeded {
        Err(GitError::OutputTooLarge)
    } else {
        Ok(result)
    }
}

pub(crate) fn classify_failure(stderr: &[u8]) -> GitError {
    let raw = String::from_utf8_lossy(stderr);
    let sanitized = redact_url_userinfo(raw.trim());
    let detail = sanitized.chars().take(1200).collect::<String>();
    let lower = detail.to_ascii_lowercase();
    if lower.contains("not a git repository") {
        GitError::NotRepository
    } else if lower.contains("dubious ownership") || lower.contains("safe.directory") {
        GitError::Conflict("仓库所有权未被 Git 信任，请先在终端配置 safe.directory".into())
    } else if lower.contains("would be overwritten")
        || lower.contains("resolve your current index first")
    {
        GitError::Conflict(detail)
    } else {
        GitError::CommandFailed(detail)
    }
}

pub(crate) fn sanitize_submodule_operation_error(error: GitError) -> GitError {
    match error {
        GitError::CommandFailed(_) | GitError::Conflict(_) => {
            GitError::CommandFailed("子仓库操作失败，请检查执行主机的 Git 配置与凭据".into())
        }
        other => other,
    }
}

pub(crate) fn redact_url_userinfo(value: &str) -> String {
    let mut result = value.to_owned();
    let mut search_from = 0;
    loop {
        let lower = result.to_ascii_lowercase();
        let match_index = ["https://", "http://", "ssh://"]
            .iter()
            .filter_map(|scheme| {
                lower[search_from..]
                    .find(scheme)
                    .map(|index| search_from + index)
            })
            .min();
        let Some(scheme_start) = match_index else {
            break;
        };
        let authority_start = result[scheme_start..]
            .find("://")
            .map(|index| scheme_start + index + 3)
            .unwrap_or(result.len());
        let authority_end = result[authority_start..]
            .find(|character: char| {
                character == '/'
                    || character.is_whitespace()
                    || matches!(character, '\'' | '"' | ')' | ']')
            })
            .map(|index| authority_start + index)
            .unwrap_or(result.len());
        let userinfo_end = result[authority_start..authority_end]
            .rfind('@')
            .map(|index| authority_start + index);
        if let Some(userinfo_end) = userinfo_end {
            result.replace_range(authority_start..=userinfo_end, "***@");
            search_from = authority_start + 4;
        } else {
            search_from = authority_end.max(authority_start + 1);
        }
        if search_from >= result.len() {
            break;
        }
    }
    result
}

#[cfg(test)]
mod activity_tests {
    use super::*;

    struct ChunkedReader {
        chunks: Vec<Vec<u8>>,
    }

    impl Read for ChunkedReader {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let Some(chunk) = self.chunks.pop() else {
                return Ok(0);
            };
            buffer[..chunk.len()].copy_from_slice(&chunk);
            Ok(chunk.len())
        }
    }

    #[test]
    fn reports_activity_for_every_output_chunk() {
        let reader = ChunkedReader {
            chunks: vec![b"three".to_vec(), b"two".to_vec(), b"one".to_vec()],
        };
        let mut activities = 0;

        let output = read_bounded_with_activity(reader, || activities += 1).expect("read output");

        assert_eq!(output, b"onetwothree");
        assert_eq!(activities, 3);
    }
}
