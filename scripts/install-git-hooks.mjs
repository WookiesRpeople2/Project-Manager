import { execFileSync } from "node:child_process";
import { chmodSync, copyFileSync, mkdirSync } from "node:fs";
import { resolve } from "node:path";

const git = (args) =>
  execFileSync("git", args, {
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  }).trim();

let toplevel;
try {
  toplevel = git(["rev-parse", "--show-toplevel"]);
} catch {
  process.exit(0);
}

const common = git(["rev-parse", "--git-common-dir"]);
const hooksDir = resolve(toplevel, common, "hooks");
mkdirSync(hooksDir, { recursive: true });
const dest = resolve(hooksDir, "pre-push");
copyFileSync(resolve(toplevel, ".githooks/pre-push"), dest);
chmodSync(dest, 0o755);
