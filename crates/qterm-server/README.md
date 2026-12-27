# Qterm Server 本地试用

此包独立提供终端、文件、Git 和网络 API。无需浏览器、Node.js 或桌面进程。健康检查为 `/healthz`，业务入口在 `/api/v2/` 下，访问首页会得到 404。服务进程会从自己的可执行文件启动 `screen-worker` 子进程，运行时请保留可执行文件和执行权限。

远程工作区要求支持增量初始化、共享事件通道和保存回执的 V2 版本，请同步升级 GPUI 桌面端和服务端。已有的服务地址、连接配置、凭证与主机信任无需迁移。升级前请先保存文件，重启服务会结束内存会话和草稿。

先核对包旁的 SHA-256 文件。以下示例只监听本机回环地址。请在解压后的程序目录中运行，使用专用测试账户和全新的数据目录。服务端的终端和文件操作拥有该服务账户的权限，连接前请确认当前选中的环境。服务登录密码和凭证库主密码分别管理。

## Windows x64

下面使用 PowerShell 7.1 或更新版本。首次启动时会提示输入一行 12 至 1024 字节的登录密码。命令只把哈希写入当前用户的本地数据目录，重启时沿用已存在的文件。

```powershell
$base = Join-Path $env:LOCALAPPDATA 'QtermServerPreview'
$null = New-Item -ItemType Directory -Force -Path $base
$file = Join-Path $base 'login.phc'
if (-not (Test-Path -LiteralPath $file)) {
    $hash = Read-Host -MaskInput '试用服务登录密码' | .\qterm-server.exe hash-password
    if ($LASTEXITCODE -ne 0 -or -not $hash) { throw '生成密码哈希失败' }
    [IO.File]::WriteAllText($file, $hash, [Text.Encoding]::ASCII)
}
$env:QTERM_PASSWORD_FILE = $null
$env:QTERM_PASSWORD_HASH_FILE = $file
$env:QTERM_LISTEN = '127.0.0.1:8080'
$env:QTERM_PUBLIC_ORIGIN = 'http://127.0.0.1:8080'
$env:QTERM_DATA_DIR = Join-Path $base 'data'
.\qterm-server.exe
```

## Linux x64

在 Bash 中运行下面的子 Shell。按需为服务账户安装 Shell、Git 和 CA 证书。目录与文件只给该账户开放。

```bash
(
  set -eu
  umask 077
  base="$HOME/.local/share/QtermServerPreview"
  mkdir -p "$base"
  file="$base/login.phc"
  if [ ! -e "$file" ]; then
    read -r -s -p '试用服务登录密码 ' password
    printf '\n'
    hash=$(printf '%s' "$password" | ./qterm-server hash-password)
    unset password
    printf '%s\n' "$hash" > "$file"
  fi
  unset QTERM_PASSWORD_FILE
  export QTERM_PASSWORD_HASH_FILE="$file"
  export QTERM_LISTEN=127.0.0.1:8080
  export QTERM_PUBLIC_ORIGIN=http://127.0.0.1:8080
  export QTERM_DATA_DIR="$base/data"
  exec ./qterm-server
)
```

## 修改与重置连接密码

桌面连接并解锁后，在「服务环境 → 修改连接密码…」输入当前连接密码、服务端主密码和两次新密码。支持 HTTPS 和本机回环地址。新密码立即生效，当前终端继续运行，设备信任取消。

忘记连接密码时，管理员可先保存工作并停止服务，使用相同的服务账户及数据目录执行以下命令。输入两次新密码，单行 12–1024 字节。重置不需要旧密码，也不会更改或解锁凭证库。

```powershell
$base = Join-Path $env:LOCALAPPDATA 'QtermServerPreview'
$env:QTERM_DATA_DIR = Join-Path $base 'data'
$env:QTERM_PASSWORD_HASH_FILE = Join-Path $base 'login.phc'
$env:QTERM_PASSWORD_FILE = $null
.\qterm-server.exe reset-password
```

```bash
base="$HOME/.local/share/QtermServerPreview"
unset QTERM_PASSWORD_FILE
QTERM_DATA_DIR="$base/data" QTERM_PASSWORD_HASH_FILE="$base/login.phc" ./qterm-server reset-password
```

如需恢复初始密码，在对应命令末尾追加 `--use-initial` 并输入 `RESET` 确认。完成后按原方式启动服务。自定义密码哈希保存在数据目录的 `auth/login-password.json`，优先于原始文件。启动仍需保留有效的 `login.phc`。请备份整个数据目录和初始哈希文件，不要单独删除 `auth/` 或 `server.lock`。旧版程序只识别初始密码，回退前请确认其安全性。

## 连接与退出

1. 在另一终端运行 `curl http://127.0.0.1:8080/healthz`。在 PowerShell 中可用 `curl.exe`。
2. 在 GPUI 桌面进入「服务」，输入 `http://127.0.0.1:8080` 和上面设置的密码。不要在地址后添加 `/api/v2`。
3. 退出前保存文件，显式关闭不再需要的终端。只关闭客户端可能保留服务端会话。用 Ctrl+C 停止服务会结束其内存会话。升级或回退前请停机备份数据目录和哈希文件。

跨机器使用时，请在 HTTPS 反向代理后部署，按外部访问地址设置 `QTERM_PUBLIC_ORIGIN`，保留 Origin 和 WebSocket 升级。仅设置该变量不会提供 TLS。请参考源码树中的 `docs/server-runtime.md` 和 `docs/container-deployment.md`。两个登录文件变量只能启用一个。不要把哈希文件、数据目录或配置副本打入分发包。
