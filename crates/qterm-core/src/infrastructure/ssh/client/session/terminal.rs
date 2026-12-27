use super::*;

pub(super) async fn run_terminal_session(
    entry: &Arc<SessionEntry>,
    handle: &mut client::Handle<ClientHandler>,
    shell_cache: &crate::infrastructure::persistence::json_remote_shell_cache::JsonRemoteShellCache,
    shell_target: Option<crate::domain::shell_integration::RemoteShellTarget>,
    request: SessionConnectRequest,
    cancel: &mut oneshot::Receiver<()>,
    controls: &mut mpsc::Receiver<SessionControl>,
) -> bool {
    let remote_shell = match shell_target
        .as_ref()
        .filter(|_| !request.history_free_bash_enabled)
    {
        Some(target) => shell_integration::resolve_remote_shell(handle, shell_cache, target).await,
        None => None,
    };

    let mut terminal = match handle.channel_open_session().await {
        Ok(channel) => channel,
        Err(_) => {
            entry.fail(SessionFailure::ConnectionFailed);
            let _ = handle
                .disconnect(Disconnect::ByApplication, "session failed", "en")
                .await;
            return false;
        }
    };
    let terminal_size = initial_terminal_size(&request);
    let terminal_modes = remote_shell
        .filter(|shell| shell.suppress_pty_echo())
        .map(|_| vec![(russh::Pty::ECHO, 0)])
        .unwrap_or_default();
    if terminal
        .request_pty(
            false,
            crate::domain::shell_integration::TERM,
            terminal_size.columns,
            terminal_size.rows,
            0,
            0,
            &terminal_modes,
        )
        .await
        .is_err()
        || (!request.history_free_bash_enabled && terminal.request_shell(false).await.is_err())
    {
        entry.fail(SessionFailure::ConnectionFailed);
        let _ = handle
            .disconnect(Disconnect::ByApplication, "session failed", "en")
            .await;
        return false;
    }
    if request.history_free_bash_enabled
        && super::history_free::initialize(entry, &mut terminal, &request, cancel)
            .await
            .is_err()
    {
        let cancelled = entry.state() == SessionState::Closing;
        if !cancelled {
            entry.fail(SessionFailure::HistoryFreeStartupFailed);
        }
        let _ = terminal.close().await;
        let _ = handle
            .disconnect(Disconnect::ByApplication, "shell startup failed", "en")
            .await;
        return cancelled;
    }
    if let Some(shell) = remote_shell
        && terminal
            .data(
                shell
                    .initialization_command(request.initial_directory.as_ref())
                    .as_bytes(),
            )
            .await
            .is_err()
    {
        entry.fail(SessionFailure::ConnectionFailed);
        let _ = handle
            .disconnect(Disconnect::ByApplication, "session failed", "en")
            .await;
        return false;
    }
    let (mut terminal_read, terminal_write) = terminal.split();
    entry.transition(SessionState::Connected);
    while entry.state() == SessionState::Connected {
        tokio::select! {
            _ = &mut *cancel => {
                entry.transition(SessionState::Closing);
            }
            control = controls.recv() => match control {
                Some(SessionControl::Write(data)) => {
                    if terminal_write.data_bytes(data).await.is_err() {
                        entry.fail(SessionFailure::ConnectionFailed);
                    }
                }
                Some(SessionControl::Resize(size)) => {
                    if terminal_write.window_change(size.columns, size.rows, 0, 0).await.is_err() {
                        entry.fail(SessionFailure::ConnectionFailed);
                    }
                }
                Some(SessionControl::StoreTerminalStaging { upload_id, session_token, sources, events, cancel }) => {
                    match handle.channel_open_session().await {
                        Ok(channel) if channel.request_subsystem(true, "sftp").await.is_ok() => {
                            let clipboard_entry = Arc::clone(entry);
                            let registered = entry.clipboard_directories();
                            crate::infrastructure::task_runtime::spawn(async move {
                                let (directory, result) = run_terminal_staging(
                                    channel.into_stream(),
                                    &session_token,
                                    sources,
                                    &registered,
                                    &events,
                                    cancel,
                                )
                                .await;
                                clipboard_entry.publish_clipboard_result(&upload_id, directory, result, events);
                            });
                        }
                        _ => {
                            for source in sources.into_iter().filter(|source| source.cleanup_after) {
                                let _ = std::fs::remove_file(source.path);
                            }
                            entry.publish_clipboard_result(&upload_id, None, TerminalStagingEvent::Failed, events);
                        }
                    }
                }
                Some(SessionControl::StartTransfer { id, request, events, cancel }) => {
                    match handle.channel_open_session().await {
                        Ok(channel) if channel.request_subsystem(true, "sftp").await.is_ok() => {
                            let transfer_entry = Arc::clone(entry);
                            crate::infrastructure::task_runtime::spawn(async move {
                                run_transfer(channel.into_stream(), request, events, cancel).await;
                                transfer_entry.finish_transfer(&id);
                            });
                        }
                        _ => {
                            events(TransferEvent::Failed);
                            entry.finish_transfer(&id);
                        }
                    }
                }
                Some(SessionControl::ListDirectory { path, reply }) => {
                    match handle.channel_open_session().await {
                        Ok(channel) if channel.request_subsystem(true, "sftp").await.is_ok() => {
                            crate::infrastructure::task_runtime::spawn(async move {
                                let result = list_remote_directory(channel.into_stream(), path).await;
                                let _ = reply.send(result);
                            });
                        }
                        _ => {
                            let _ = reply.send(Err(()));
                        }
                    }
                }
                Some(SessionControl::ReadFile { path, limit, reply }) => {
                    match handle.channel_open_session().await {
                        Ok(channel) if channel.request_subsystem(true, "sftp").await.is_ok() => {
                            crate::infrastructure::task_runtime::spawn(async move {
                                let result = read_remote_file(channel.into_stream(), path, limit).await;
                                let _ = reply.send(result);
                            });
                        }
                        _ => { let _ = reply.send(Err(SessionControlError::FileUnavailable)); }
                    }
                }
                Some(SessionControl::WriteTextFile { path, text, expected_revision, reply }) => {
                    match handle.channel_open_session().await {
                        Ok(channel) if channel.request_subsystem(true, "sftp").await.is_ok() => {
                            crate::infrastructure::task_runtime::spawn(async move {
                                let result = write_remote_text_file(channel.into_stream(), path, text, expected_revision).await;
                                let _ = reply.send(result);
                            });
                        }
                        _ => { let _ = reply.send(Err(SessionControlError::FileUnavailable)); }
                    }
                }
                Some(SessionControl::MutateEntry { request, reply }) => {
                    match handle.channel_open_session().await {
                        Ok(channel) if channel.request_subsystem(true, "sftp").await.is_ok() => {
                            crate::infrastructure::task_runtime::spawn(async move {
                                let result = mutate_remote_entry(channel.into_stream(), request).await;
                                let _ = reply.send(result);
                            });
                        }
                        _ => { let _ = reply.send(Err(SessionControlError::FileUnavailable)); }
                    }
                }
                Some(SessionControl::StartNetworkRule { reply, .. }) => {
                    let _ = reply.send(Err(SessionControlError::NetworkUnavailable));
                }
                Some(SessionControl::StopNetworkRule { reply, .. }) => {
                    let _ = reply.send(Err(SessionControlError::NetworkUnavailable));
                }
                Some(SessionControl::RunGit { reply, .. }) => {
                    let _ = reply.send(Err(crate::domain::git::GitError::SessionUnavailable));
                }
                Some(SessionControl::RunGitCommitFiles { reply, .. }) => {
                    let _ = reply.send(Err(crate::domain::git::GitError::SessionUnavailable));
                }
                Some(SessionControl::RunGitCommitFileDiff { reply, .. }) => {
                    let _ = reply.send(Err(crate::domain::git::GitError::SessionUnavailable));
                }
                Some(SessionControl::RunGitConflictDetail { reply, .. }) => {
                    let _ = reply.send(Err(crate::domain::git::GitError::SessionUnavailable));
                }
                Some(SessionControl::RunGitChangeDiff { reply, .. }) => {
                    let _ = reply.send(Err(crate::domain::git::GitError::SessionUnavailable));
                }
                Some(SessionControl::RunGitResolveConflict { reply, .. }) => {
                    let _ = reply.send(Err(crate::domain::git::GitError::SessionUnavailable));
                }
                None => {
                    entry.transition(SessionState::Closing);
                }
            },
            message = terminal_read.wait() => match message {
                Some(ChannelMsg::Data { data }) | Some(ChannelMsg::ExtendedData { data, .. }) => {
                    tokio::select! {
                        _ = &mut *cancel => { entry.transition(SessionState::Closing); }
                        result = entry.output(&request, data.to_vec()) => {
                            if result.is_err() { entry.transition(SessionState::Closing); }
                        }
                    }
                }
                Some(ChannelMsg::Eof | ChannelMsg::Close) | None => {
                    entry.transition(SessionState::Closing);
                }
                _ => {}
            }
        }
    }
    let _ = terminal_write.eof().await;
    let _ = terminal_write.close().await;
    let clipboard_directories = entry.clipboard_directories();
    if !clipboard_directories.is_empty()
        && let Ok(channel) = handle.channel_open_session().await
        && channel.request_subsystem(true, "sftp").await.is_ok()
    {
        cleanup_clipboard_directories(channel.into_stream(), clipboard_directories).await;
    }
    let _ = handle
        .disconnect(Disconnect::ByApplication, "session closed", "en")
        .await;
    true
}
