import { readFile, readdir } from "node:fs/promises";
import path from "node:path";
import { siteConfig } from "./site/seo.mjs";
import { verifySite } from "./site/verify.mjs";

const site = path.resolve("dist-site");
const config = siteConfig();
await verifySite(site, config);

async function files(directory) {
  return (await Promise.all((await readdir(directory, { withFileTypes: true })).map(async entry => {
    const file = path.join(directory, entry.name);
    return entry.isDirectory() ? files(file) : [file];
  }))).flat();
}

const demoCode = (await Promise.all((await files(site)).filter(file => file.endsWith(".js")).map(file => readFile(file, "utf8")))).join("\n");
for (const marker of ["file-preview-document", "file-browser-navigation", "git-repository", "network-pane"]) {
  if (!demoCode.includes(marker)) throw new Error(`Shared product panel missing from demo: ${marker}`);
}
for (const marker of ["__TAURI_INTERNALS__", "plugin:opener|open_url", "tauri://", "demo-files-body", "demo-git-body", "demo-network-body", "files_read_text", "files_session_connect", "git_snapshot", "git_remote_execute", "network_rule_start", "network_rule_list", "transfer_select_upload_files", "browser_proxy_launch", "plugin:clipboard-manager|read_text", "plugin:clipboard-manager|write_text"]) {
  if (demoCode.includes(marker)) throw new Error(`Forked demo panel or native service leaked into site: ${marker}`);
}
console.log("Verified browser-only demo and workspace panels.");
