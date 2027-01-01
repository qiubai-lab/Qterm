"""Publish a checked pair of desktop artifacts and the tested main image for one tag."""
import json
import os
from pathlib import Path
import re
import subprocess

from native_package import check, digest


def verify_packages(directory, tag):
    check(re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag), "Expected a vX.Y.Z release tag")
    prefix = f"Qterm-GPUI-{tag[1:]}-"
    names = [prefix + suffix for suffix in ("macos-arm64.zip", "windows-x64.msi", "windows-x64.zip")]
    expected = set(names) | {name + ".sha256" for name in names}
    actual = {item.name for item in directory.iterdir()}
    check(actual == expected, f"Missing or unexpected release files: {sorted(actual ^ expected)}")
    lines = []
    for name in names:
        package = directory / name
        checksum = directory / (name + ".sha256")
        for item in (package, checksum):
            check(item.is_file() and not item.is_symlink() and item.stat().st_size, f"Invalid {item}")
        line = f"{digest(package)}  {name}\n"
        check(checksum.read_bytes() == line.encode("ascii"), f"Checksum or filename mismatch: {name}")
        lines.append(line)
    (directory / "SHA256SUMS").write_bytes("".join(lines).encode("ascii"))
    return sorted(directory.iterdir())


def verify_draft(release, tag, files):
    check(release["draft"] and release["tag_name"] == tag, "Expected an unpublished draft for this tag")
    expected = {path.name: "sha256:" + digest(path) for path in files}
    uploaded = {asset["name"]: asset["digest"] for asset in release["assets"] if asset["state"] == "uploaded"}
    check(len(release["assets"]) == len(files) and uploaded == expected,
          "GitHub assets differ from verified files. Leaving release in draft.")


def run(*args):
    subprocess.run(args, check=True)


def output(*args):
    return subprocess.check_output(args, text=True).strip()


def tested_image(image, sha):
    # Only promote the main workflow's accepted, commit-specific image.
    source = f"{image}:sha-{sha}"
    run("docker", "pull", source)
    info = json.loads(output("docker", "image", "inspect", source))[0]
    check((info["Os"], info["Architecture"]) == ("linux", "amd64"), "Unexpected container platform")
    check(info["Config"]["Labels"]["org.opencontainers.image.revision"] == sha,
          "Container and desktop revisions differ")
    refs = [ref for ref in info["RepoDigests"] if ref.startswith(image + "@")]
    check(len(refs) == 1 and re.fullmatch(r"sha256:[a-f0-9]{64}", refs[0].split("@")[1]),
          "Expected one immutable GHCR digest")
    return refs[0]


def publish_image(source, destination):
    run("docker", "buildx", "imagetools", "create", "--prefer-index=false", "--tag", destination, source)
    manifest = output("docker", "buildx", "imagetools", "inspect", destination)
    check(re.search(r"(?m)^Digest:\s+" + re.escape(source.split("@")[1]) + r"\s*$", manifest),
          f"{destination} digest differs from the tested image")


def main():
    tag = os.environ["GITHUB_REF_NAME"]
    repo = os.environ["GITHUB_REPOSITORY"]
    files = verify_packages(Path("packages"), tag)
    image = "ghcr.io/" + repo.lower()
    source = tested_image(image, os.environ["GITHUB_SHA"])
    notes = Path("release-notes.md")
    changes = Path(__file__).resolve().parents[1] / "docs" / "releases" / f"{tag}.md"
    highlights = changes.read_text(encoding="utf-8").strip() + "\n\n" if changes.is_file() else ""
    notes.write_text(f"""## Qterm {tag}

{highlights}### 安装

- **macOS Apple Silicon** — 解压 `macos-arm64.zip`，将 `Qterm GPUI.app` 拖入应用程序目录。使用本地临时签名，未经公证。
- **Windows x64** — 使用 MSI 安装或解压便携 ZIP。默认构建未签名。
- **Linux AMD64 容器** — `docker pull {image}:{tag}`，也可固定到 `{source}`。

桌面客户端使用独立的 `~/.qterm-gpui` 配置目录。迁移前请先退出旧版并备份，参见[桌面指南](https://github.com/{repo}/blob/{tag}/desktop-gpui/README.md)。

### SHA-256 校验

每个安装包都附带同名 `.sha256` 文件，`SHA256SUMS` 汇总三个安装包。macOS 可运行 `shasum -a 256 -c <文件名>.sha256`，Windows 可用 `Get-FileHash <文件名> -Algorithm SHA256` 对比校验值。
""", encoding="utf-8")

    # Resume a draft after an interrupted upload, never overwrite a published release.
    view = ("gh", "release", "view", tag, "--json", "isDraft,databaseId")
    existing = subprocess.run(view, text=True, stdout=subprocess.PIPE)
    if existing.returncode:
        run("gh", "release", "create", tag, "--verify-tag", "--draft",
            "--title", f"Qterm {tag}", "--notes-file", notes)
        draft = json.loads(output(*view))
    else:
        draft = json.loads(existing.stdout)
    check(draft["isDraft"], f"{tag} is already published")
    run("gh", "release", "upload", tag, *files, "--clobber")
    release = json.loads(output("gh", "api", f"repos/{repo}/releases/{draft['databaseId']}"))
    verify_draft(release, tag, files)

    publish_image(source, f"{image}:{tag}")
    publish_image(source, f"{image}:latest")
    run("gh", "release", "edit", tag, "--notes-file", notes, "--draft=false", "--latest")
    print(f"Published {tag} with {len(files)} assets and {image}:{tag}, {image}:latest ({source})")


if __name__ == "__main__":
    main()
