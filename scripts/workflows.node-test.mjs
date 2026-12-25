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
  const { jobs: { build, release } } = await workflow("build-desktop.yml");
  assert.match(build.env.FULL_CHECKS, /github.event_name != 'workflow_dispatch' \|\| inputs.full_checks/);
  assert.deepEqual(build.strategy.matrix.include.map(({ platform }) => platform).sort(),
    ["macos-arm64", "windows-x64"]);
  const pack = build.steps.find(({ run }) => run?.includes("scripts/package-gpui.py"));
  assert.equal(pack.if, "env.PACKAGE == 'true'");
  assert.match(pack.run, /--msi/);
  const upload = build.steps.find(({ uses }) => uses?.startsWith("actions\/upload-artifact@"));
  assert.match(upload.with.path, /desktop-gpui\/target\/candidates\/Qterm-GPUI-/);
  assert.equal(release.if, "github.event_name == 'push' && startsWith(github.ref, 'refs/tags/v')");
  assert.deepEqual(release.needs, ["audit", "build"]);
  assert.equal(release.permissions.packages, "write");
  assert.equal(release.steps.at(-1).run, "python3 scripts/gpui_release.py");
  assert.ok(!release.steps.some(({ uses }) => uses?.includes("build-push-action")));
});

test("manual container builds default to verification and only main can publish", async () => {
  const { on, jobs: { container } } = await workflow("server.yml");
  assert.equal(on.workflow_dispatch.inputs.publish_image.default, false);
  assert.ok(on.push.paths.includes("desktop-gpui/Cargo.toml"));
  assert.match(container.if, /github.event_name == 'workflow_dispatch'/);
  assert.match(container.env.PUBLISH, /^\$\{\{ github\.ref == 'refs\/heads\/main' && /);
  const build = container.steps.find(({ uses }) => uses?.startsWith("docker/build-push-action@"));
  assert.equal(build.with.platforms, "linux/amd64");
  assert.equal(build.with.load, true);
  assert.ok(!build.with.push);
  for (const step of container.steps.filter(({ uses, run }) =>
    uses?.startsWith("docker/login-action@") || run?.includes("docker push"))) {
    assert.equal(step.if, "env.PUBLISH == 'true'");
  }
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
