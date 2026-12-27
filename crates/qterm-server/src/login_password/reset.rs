//! Offline recovery uses the same exclusive lock as the server. It never opens
//! the vault or starts a listener, even when the credential record is damaged.
use super::store::{self, Credential};
use crate::{
    access_log::{AccessLog, Kind},
    config, state,
};
use std::io::{self, BufRead, IsTerminal, Read, Write};
use zeroize::Zeroizing;

fn prompt(label: &str) -> Result<Zeroizing<String>, String> {
    let stdin = io::stdin();
    if stdin.is_terminal() {
        return rpassword::prompt_password(label)
            .map(Zeroizing::new)
            .map_err(|_| "无法安全读取终端输入".into());
    }
    eprint!("{label}");
    let mut line = Zeroizing::new(String::new());
    let count = stdin
        .lock()
        .take(1027)
        .read_line(&mut line)
        .map_err(|_| "无法读取输入")?;
    if count == 0 || count > 1026 {
        return Err("输入为空或超出长度限制".into());
    }
    if line.ends_with('\n') {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    Ok(line)
}

fn replacement(initial: bool) -> Result<Credential, String> {
    if initial {
        config::initial_password()?;
        eprint!("将恢复部署文件中的初始连接密码。输入 RESET 确认：");
        io::stderr().flush().map_err(|_| "无法显示确认提示")?;
        let mut answer = String::new();
        io::stdin()
            .lock()
            .take(16)
            .read_line(&mut answer)
            .map_err(|_| "无法读取确认")?;
        if answer.trim_end_matches(['\r', '\n']) != "RESET" {
            return Err("已取消恢复初始密码".into());
        }
        return Ok(Credential::Initial);
    }
    let password = prompt("新连接密码（12–1024 字节）：")?;
    let confirm = prompt("再次输入新连接密码：")?;
    if password != confirm {
        return Err("两次输入的密码不一致".into());
    }
    super::hash(&password).map(Credential::Hash)
}

pub fn run(initial: bool) -> Result<(), String> {
    let root = config::data_dir()
        .canonicalize()
        .map_err(|_| "找不到已有服务数据目录，请检查 QTERM_DATA_DIR")?;
    let _lock = state::lock_directory(&root, false)?;
    eprintln!(
        "重置连接密码 · {}\n重置后需重新登录并重新信任设备。凭证库及主密码保持不变。",
        root.display()
    );
    let result = replacement(initial).and_then(|value| store::save(&root, value));
    let reason = match (&result, initial) {
        (Ok(()), true) => "initialRestored",
        (Ok(()), false) => "completed",
        (Err(_), _) => "resetFailed",
    };
    AccessLog::new(root.join("logs/access")).record(
        Kind::LoginPasswordReset,
        result.is_ok(),
        reason,
        Default::default(),
    );
    result?;
    eprintln!("连接密码已重置，请启动服务并重新登录。");
    Ok(())
}
