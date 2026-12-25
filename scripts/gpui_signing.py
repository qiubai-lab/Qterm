"""Explicit, platform-specific signing for staged GPUI desktop candidates."""
import json
import re
import subprocess
from urllib.parse import urlsplit

from native_package import check


def add_options(parser):
    group = parser.add_argument_group("optional signing (never enabled by the preview workflow)")
    group.add_argument("--windows-certificate", metavar="THUMBPRINT",
                       help="sign EXE and optional MSI using this current-user certificate")
    group.add_argument("--windows-timestamp", metavar="URL",
                       help="contact this RFC 3161 timestamp service when signing")
    group.add_argument("--macos-identity", metavar="NAME",
                       help="use this full Developer ID Application name and secure timestamp")
    group.add_argument("--submit-for-notarization", metavar="KEYCHAIN_PROFILE",
                       help="upload the signed app to Apple's notary service and staple its ticket")
    group.add_argument("--linux-signing-key", metavar="FINGERPRINT",
                       help="create a detached ASCII signature of the Linux tarball with GnuPG")


def validate(args, platform):
    """Reject incomplete or incompatible requests before building or using a key."""
    windows = args.windows_certificate is not None or args.windows_timestamp is not None
    macos = args.macos_identity is not None or args.submit_for_notarization is not None
    linux = args.linux_signing_key is not None
    if not (windows or macos or linux):
        return False
    check(not args.check_graphs, "Signing requires a package")
    if windows:
        check(platform == "windows", "Windows signing requires a native Windows package")
        check(re.fullmatch(r"[a-fA-F0-9]{40}", args.windows_certificate or ""),
              "Provide the full 40-digit certificate thumbprint")
        url = urlsplit(args.windows_timestamp or "")
        check(url.scheme in ("http", "https") and url.hostname and url.username is None
              and not url.query and not url.fragment and not any(c.isspace() for c in url.netloc),
              "Provide --windows-timestamp with a timestamp URL without credentials or query")
    if macos:
        check(platform == "macos", "Developer ID signing requires a native macOS package")
        check(re.fullmatch(r"Developer ID Application: [^\r\n]+ \([A-Z0-9]{10}\)",
                           args.macos_identity or ""), "Provide a full Developer ID Application identity")
        if args.submit_for_notarization is not None:
            check(args.submit_for_notarization.strip()
                  and not args.submit_for_notarization.startswith("-"), "Missing keychain profile name")
    if linux:
        check(platform == "linux", "GnuPG signing requires a Linux package")
        check(re.fullmatch(r"[a-fA-F0-9]{40}|[a-fA-F0-9]{64}", args.linux_signing_key),
              "Provide a complete GnuPG signing key or signing subkey fingerprint")
    return True


def sign_windows(path, args):
    # /sha1 is a certificate selector. Both digests use SHA-256.
    subprocess.run(["signtool.exe", "sign", "/sha1", args.windows_certificate,
                    "/fd", "SHA256", "/tr", args.windows_timestamp, "/td", "SHA256", path],
                   check=True)
    verify_windows(path)


def verify_windows(path):
    # /tw also rejects missing timestamps: SignTool returns 2 for warnings.
    subprocess.run(["signtool.exe", "verify", "/pa", "/all", "/tw", path], check=True)


def sign_macos(bundle, args):
    if args.macos_identity:
        options = ["--sign", args.macos_identity, "--options", "runtime", "--timestamp"]
    else:
        options = ["--sign", "-", "--timestamp=none"]
    subprocess.run(["codesign", "--force", *options, bundle], check=True)
    subprocess.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)
    if not args.submit_for_notarization:
        return

    # Apple accepts a ZIP for submission. The ticket must be stapled to the
    # application before the final archive and checksum are produced.
    upload = bundle.parent.parent / "notary-submission.zip"
    subprocess.run(["ditto", "-c", "-k", "--keepParent", bundle, upload], check=True)
    result = subprocess.run(["xcrun", "notarytool", "submit", upload, "--keychain-profile",
                             args.submit_for_notarization, "--wait", "--output-format", "json"],
                            stdout=subprocess.PIPE, check=True)
    report = json.loads(result.stdout)
    check(report.get("status") == "Accepted",
          f"Notarization was not accepted. Submission ID {report.get('id', 'unknown')}")
    subprocess.run(["xcrun", "stapler", "staple", bundle], check=True)


def verify_notarized(bundle):
    # Check the extracted bundle, including the metadata round trip through ditto.
    subprocess.run(["xcrun", "stapler", "validate", bundle], check=True)
    subprocess.run(["syspolicy_check", "distribution", bundle], check=True)


def sign_linux(archive, fingerprint):
    signature = archive.with_name(archive.name + ".asc")
    subprocess.run(["gpg", "--batch", "--local-user", fingerprint + "!", "--armor",
                    "--output", signature, "--detach-sign", archive], check=True)
    verify_linux(archive, signature, fingerprint)
    return signature


def verify_linux(archive, signature, fingerprint):
    result = subprocess.run(["gpg", "--batch", "--no-auto-key-retrieve", "--status-fd", "1",
                             "--verify", signature, archive], check=True, stdout=subprocess.PIPE)
    signers = [line.split()[2] for line in result.stdout.splitlines()
               if line.startswith(b"[GNUPG:] VALIDSIG ") and len(line.split()) >= 3]
    check(signers == [fingerprint.upper().encode("ascii")], "Unexpected Linux package signer")
