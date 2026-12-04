import { execFileSync } from "node:child_process";
import { chmodSync } from "node:fs";
import { resolve } from "node:path";

const gitEnv = { ...process.env };
for (const key of Object.keys(gitEnv)) {
  if (key.startsWith("GIT_")) delete gitEnv[key];
}

const git = (args) =>
  execFileSync("git", args, {
    encoding: "utf8",
    env: gitEnv,
    stdio: ["ignore", "pipe", "pipe"],
  }).trim();

let toplevel;
try {
  toplevel = git(["rev-parse", "--show-toplevel"]);
} catch {
  process.exit(0);
}

chmodSync(resolve(toplevel, ".githooks/pre-push"), 0o755);
git(["config", "core.hooksPath", ".githooks"]);
