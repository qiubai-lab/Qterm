"""Audit the entire desktop lockfile. Limit the Linux desktop exception to 1.0.2."""
import json
from pathlib import Path
import subprocess

from native_package import check

ROOT = Path(__file__).resolve().parents[1]
ADVISORY = "RUSTSEC-2026-0724"
PACKAGE = ("zbus", "5.19.0")
LINUX = "x86_64-unknown-linux-gnu"
DESKTOPS = ("x86_64-pc-windows-msvc", "aarch64-apple-darwin", "x86_64-apple-darwin")


def graph(app, target):
    workspace = "desktop-gpui" if app == "qterm-desktop" else "crates"
    output = subprocess.check_output(
        ["cargo", "tree", "--locked", "--all-features", "--target", target,
         "-p", app, "--prefix", "none", "--format", "{p}"],
        cwd=ROOT / workspace, encoding="utf-8")
    packages = {tuple(line.split()[:2]) for line in output.splitlines()}
    check((app, "v1.0.2") in packages, f"Expected {app} 1.0.2 for {target}")
    return (PACKAGE[0], "v" + PACKAGE[1]) in packages


def validate(status, findings):
    issues = findings["list"]
    check(findings["count"] == len(issues), "Incomplete cargo audit results")
    if status == 0 and not issues:
        return
    check(status == 1 and len(issues) == 1, "Desktop dependency audit failed")
    issue = issues[0]
    package = issue["package"]
    check(issue["advisory"]["id"] == ADVISORY
          and (package["name"], package["version"]) == PACKAGE
          and package["source"] == "registry+https://github.com/rust-lang/crates.io-index",
          "Unexpected desktop advisory or package")
    check(graph("qterm-desktop", LINUX), "Expected zbus 5.19.0 in the Linux desktop graph")
    for target in DESKTOPS:
        check(not graph("qterm-desktop", target), f"Affected zbus in desktop build for {target}")
    check(not graph("qterm-server", "all"), "Affected zbus in the server graph")
    print(f"::warning::{ADVISORY} accepted for Qterm 1.0.2 Linux desktop source builds only. "
          "zbus 5.19.0 can lose its D-Bus connection on an unknown header. "
          "Windows, macOS and server graphs exclude this dependency.")


def main():
    result = subprocess.run(["cargo", "audit", "--file", "desktop-gpui/Cargo.lock", "--json"],
                            cwd=ROOT, stdout=subprocess.PIPE)
    report = json.loads(result.stdout)
    for category, warnings in report["warnings"].items():
        for warning in warnings:
            print(category, warning["package"]["name"], warning["advisory"]["id"])
    for issue in report["vulnerabilities"]["list"]:
        print(issue["package"]["name"], issue["package"]["version"],
              issue["advisory"]["id"], issue["advisory"]["title"])
    validate(result.returncode, report["vulnerabilities"])


if __name__ == "__main__":
    main()
