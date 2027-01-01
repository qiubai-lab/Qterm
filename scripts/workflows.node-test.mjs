import assert from "node:assert/strict";
import { readFile, readdir } from "node:fs/promises";
import test from "node:test";
import { parse } from "yaml";

const directory = ".github/workflows";
const workflow = async (file) => parse(await readFile(`${directory}/${file}`, "utf8"));

test("only GPUI produces desktop bundles", async () => {
  for (const file of await readdir(directory)) {
    if (!/\.ya?ml$/.test(file)) continue;
    for (const job of Object.values((await workflow(file)).jobs)) {
      for (const step of job.steps ?? []) {
        assert.notEqual(step["working-directory"], "src-tauri");
        assert.doesNotMatch(step.run ?? "", /tauri build|src-tauri\/Cargo|pnpm (?:package:desktop|tauri)(?:\s|$)/);
      }
    }
  }
  const { on, jobs: { build, release } } = await workflow("build-desktop.yml");
  assert.ok(on.push.branches.includes("main"));
  assert.deepEqual(on.push.tags, ["v*"]);
  assert.match(build.env.FULL_CHECKS, /github.event_name != 'workflow_dispatch' \|\| inputs.full_checks/);
  assert.equal(build.env.PACKAGE, "${{ github.event_name == 'workflow_dispatch' || github.ref_type == 'tag' }}");
  assert.deepEqual(build.strategy.matrix.include.map(({ platform }) => platform).sort(),
    ["macos-arm64", "windows-x64"]);
  const pack = build.steps.find(({ run }) => run?.includes("scripts/package-gpui.py"));
  assert.equal(pack.if, "env.PACKAGE == 'true'");
  assert.match(pack.run, /--msi/);
  const upload = build.steps.find(({ uses }) => uses?.startsWith("actions\/upload-artifact@"));
  assert.equal(upload.if, pack.if);
  assert.match(upload.with.path, /desktop-gpui\/target\/candidates\/Qterm-GPUI-/);
  assert.equal(release.if, "github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')");
  assert.deepEqual(release.needs, ["audit", "build"]);
  assert.deepEqual(release.concurrency, { group: "gpui-release", "cancel-in-progress": false });
  assert.equal(release.permissions.packages, "write");
  assert.equal(release.steps.at(-1).run, "python3 scripts/gpui_release.py");
  assert.ok(!release.steps.some(({ uses }) => uses?.includes("build-push-action")));
});

test("every main push checks the server and publishes only development image tags", async () => {
  const { on, jobs: { verify, container } } = await workflow("server.yml");
  assert.deepEqual(on.push, { branches: ["main"] });
  assert.equal(verify.uses, "./.github/workflows/check-server.yml");
  assert.equal(container.needs, "verify");
  assert.equal(on.workflow_dispatch.inputs.publish_image.default, false);
  assert.match(container.if, /github.event_name == 'workflow_dispatch'/);
  assert.equal(container.env.PUBLISH,
    "${{ github.ref == 'refs/heads/main' && (github.event_name == 'push' || inputs.publish_image) }}");
  const meta = container.steps.find(({ uses }) => uses?.startsWith("docker/metadata-action@"));
  assert.equal(meta.with.flavor, "latest=false");
  assert.deepEqual(meta.with.tags.trim().split("\n"), [
    "type=sha,format=long",
    "type=raw,value=main,enable=${{ github.ref == 'refs/heads/main' }}",
  ]);
  assert.match(meta.with.labels, /org\.opencontainers\.image\.revision=\$\{\{ github\.sha \}\}/);
  const build = container.steps.find(({ uses }) => uses?.startsWith("docker/build-push-action@"));
  assert.equal(build.with.platforms, "linux/amd64");
  assert.equal(build.with.load, true);
  assert.ok(!build.with.push);
  const publish = container.steps.filter(({ uses, run }) =>
    uses?.startsWith("docker/login-action@") || run?.includes("docker push"));
  assert.equal(publish.length, 2);
  const acceptance = container.steps.find(({ run }) => run?.includes("test-server-compose.py"));
  assert.ok(container.steps.indexOf(acceptance) > container.steps.indexOf(build));
  for (const step of publish) {
    assert.ok(container.steps.indexOf(step) > container.steps.indexOf(acceptance));
    assert.equal(step.if, "env.PUBLISH == 'true'");
  }
  assert.equal(publish[1].env.TAGS, "${{ steps.meta.outputs.tags }}");
});

test("development branches and PRs reuse path-filtered server checks without publishing", async () => {
  const { on, permissions, jobs } = await workflow("check-server.yml");
  assert.ok("workflow_call" in on);
  assert.deepEqual(on.push.branches, ["dev", "dev-webruntime"]);
  assert.ok(on.push.paths.includes("desktop-gpui/Cargo.toml"));
  assert.deepEqual(on.pull_request.paths, on.push.paths);
  assert.deepEqual(permissions, { contents: "read" });
  assert.deepEqual(Object.keys(jobs), ["verify"]);
  assert.ok(jobs.verify.steps.some(({ run }) => run?.includes("test-server-live.py")));
});

test("the site can be built without desktop packages or a second frontend build", async () => {
  const manifest = JSON.parse(await readFile("package.json", "utf8"));
  for (const dep of Object.keys({ ...manifest.dependencies, ...manifest.devDependencies })) {
    assert.ok(!dep.startsWith("@tauri-apps/"), dep);
  }
  const { jobs: { build } } = await workflow("site.yml");
  const commands = build.steps.map(step => step.run);
  assert.ok(commands.includes("pnpm build:site"));
  assert.ok(commands.indexOf("pnpm check:site") > commands.indexOf("pnpm build:site"));
  assert.ok(!commands.includes("pnpm build"));
});

test("main pushes and PRs verify the site without uploading or deploying Pages", async () => {
  const { on, jobs: { build, deploy } } = await workflow("site.yml");
  assert.deepEqual(on.push.branches, ["main"]);
  assert.ok("workflow_dispatch" in on);
  const upload = build.steps.find(({ uses }) => uses?.startsWith("actions/upload-pages-artifact@"));
  assert.equal(upload.if, "github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main'");
  assert.equal(deploy.if, upload.if);
  assert.equal(deploy.needs, "build");
});
