import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  chmodSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const workspace = fileURLToPath(new URL("..", import.meta.url));

const gitEnv = (env = {}) => {
  const next = { ...process.env, ...env };
  for (const key of Object.keys(next)) {
    if (key.startsWith("GIT_")) delete next[key];
  }
  return next;
};

const git = (cwd, args, env = {}) =>
  execFileSync("git", args, {
    cwd,
    env: gitEnv(env),
    encoding: "utf8",
  });

const push = (repo, args, env) => {
  try {
    git(repo, ["push", ...args], env);
    return 0;
  } catch (error) {
    return error.status ?? 1;
  }
};

const setupRepo = () => {
  const dir = mkdtempSync(join(tmpdir(), "pm-hooks-"));
  const origin = join(dir, "origin.git");
  const repo = join(dir, "repo");
  const log = join(dir, "pnpm.log");
  const bin = join(dir, "bin");

  git(dir, ["init", "--bare", "-b", "main", origin]);
  git(dir, ["init", "-b", "main", repo]);
  git(repo, ["config", "user.email", "dev@example.com"]);
  git(repo, ["config", "user.name", "Dev"]);
  writeFileSync(join(repo, "README.md"), "project\n");
  mkdirSync(join(repo, ".githooks"), { recursive: true });
  writeFileSync(
    join(repo, ".githooks/pre-push"),
    readFileSync(join(workspace, ".githooks/pre-push")),
  );
  git(repo, ["add", "."]);
  git(repo, ["commit", "-m", "init"]);
  git(repo, ["remote", "add", "origin", origin]);

  mkdirSync(bin);
  writeFileSync(
    join(bin, "pnpm"),
    "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$PNPM_LOG\"\nprintf 'GIT_DIR=%s\\n' \"${GIT_DIR-}\" >> \"$PNPM_LOG\"\nexit \"$PNPM_EXIT\"\n",
  );
  chmodSync(join(bin, "pnpm"), 0o755);
  execFileSync("node", [join(workspace, "scripts/install-git-hooks.mjs")], {
    cwd: repo,
  });

  const envFor = (exitCode) => ({
    PATH: `${bin}:${process.env.PATH}`,
    PNPM_LOG: log,
    PNPM_EXIT: String(exitCode),
  });

  return {
    dir,
    repo,
    log,
    envFor,
    calls() {
      try {
        return readFileSync(log, "utf8");
      } catch {
        return "";
      }
    },
  };
};

test("pre-push runs pnpm check and blocks the push when the check fails", () => {
  const fixture = setupRepo();
  try {
    const status = push(fixture.repo, ["-u", "origin", "HEAD"], fixture.envFor(1));
    assert.equal(status, 1);
    assert.equal(fixture.calls(), "check\nGIT_DIR=\n");
    const remoteHeads = git(fixture.repo, ["ls-remote", "--heads", "origin"]);
    assert.equal(remoteHeads, "");
  } finally {
    rmSync(fixture.dir, { recursive: true, force: true });
  }
});

test("pre-push lets the push through when pnpm check passes", () => {
  const fixture = setupRepo();
  try {
    const status = push(fixture.repo, ["-u", "origin", "HEAD"], fixture.envFor(0));
    assert.equal(status, 0);
    assert.equal(fixture.calls(), "check\nGIT_DIR=\n");
    const remoteHeads = git(fixture.repo, ["ls-remote", "--heads", "origin"]);
    assert.match(remoteHeads, /refs\/heads\/main$/m);
  } finally {
    rmSync(fixture.dir, { recursive: true, force: true });
  }
});

test("deleting a remote branch does not run pnpm check", () => {
  const fixture = setupRepo();
  try {
    assert.equal(push(fixture.repo, ["-u", "origin", "HEAD"], fixture.envFor(0)), 0);
    git(fixture.repo, ["branch", "gone"]);
    assert.equal(
      push(fixture.repo, ["origin", "gone:gone"], fixture.envFor(0)),
      0,
    );
    writeFileSync(fixture.log, "");
    const status = push(
      fixture.repo,
      ["origin", "--delete", "gone"],
      fixture.envFor(1),
    );
    assert.equal(status, 0);
    assert.equal(fixture.calls(), "");
  } finally {
    rmSync(fixture.dir, { recursive: true, force: true });
  }
});

test("a hook edit applies on the next push without reinstalling", () => {
  const fixture = setupRepo();
  try {
    const hook = join(fixture.repo, ".githooks/pre-push");
    writeFileSync(hook, "#!/bin/sh\nexit 1\n");
    chmodSync(hook, 0o755);
    const status = push(fixture.repo, ["-u", "origin", "HEAD"], fixture.envFor(0));
    assert.equal(status, 1);
    assert.equal(fixture.calls(), "");
  } finally {
    rmSync(fixture.dir, { recursive: true, force: true });
  }
});

test("installing hooks outside a git checkout does nothing", () => {
  const dir = mkdtempSync(join(tmpdir(), "pm-hooks-nogit-"));
  try {
    execFileSync("node", [join(workspace, "scripts/install-git-hooks.mjs")], {
      cwd: dir,
    });
    assert.deepEqual(readdirSync(dir), []);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
