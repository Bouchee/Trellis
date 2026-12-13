// Run after pnpm build. Build-time only: installed Rust binaries need no Node.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync, gunzipSync } from "node:zlib";
import { configurePlatform, getInitToolChoices } from "../../../packages/cli/dist/configurators/index.js";
import { setResolvedPythonCommand } from "../../../packages/cli/dist/configurators/shared.js";
import { startRecordingWrites, stopRecordingWrites, setWriteMode } from "../../../packages/cli/dist/utils/file-writer.js";

const cli = fileURLToPath(new URL("../../../packages/cli/bin/trellis.js", import.meta.url));
const bundle = new URL("./legacy-templates.json.gz", import.meta.url);
const tools = getInitToolChoices();
const strings = [];
const ids = new Map();
const sentinel = "trellisfixture";
function intern(value) {
  const text = value.replaceAll("\r\n", "\n");
  if (!ids.has(text)) {
    ids.set(text, strings.length);
    strings.push(text);
  }
  return ids.get(text);
}

async function temporary(fn) {
  const dir = mkdtempSync(join(tmpdir(), "trellis-assets-"));
  try { return await fn(dir); }
  finally { rmSync(dir, { recursive: true, force: true }); }
}

function snapshot(dir, tracked, include = () => true, prefix = "") {
  const files = {};
  for (const item of readdirSync(join(dir, prefix), { withFileTypes: true }).sort((a,b) => a.name < b.name ? -1 : 1)) {
    const path = prefix + item.name;
    if (!include(path)) continue;
    if (item.isDirectory()) {
      Object.assign(files, snapshot(dir, tracked, include, path + "/"));
      continue;
    }
    if (!item.isFile()) throw new Error("Unexpected link " + path);
    let text = readFileSync(join(dir, path), "utf8");
    if (path.endsWith("/task.json")) {
      const task = JSON.parse(text);
      task.createdAt = null;
      text = JSON.stringify(task, null, 2);
    }
    if (text.includes(dir) || text.includes("\0")) throw new Error("Nonportable file " + path);
    files[path] = [intern(text), tracked.has(path)];
  }
  return files;
}

async function resources(python) {
  const env = { ...process.env, TRELLIS_PYTHON_CMD: python, TRELLIS_DEVELOPER: sentinel,
                PYTHONDONTWRITEBYTECODE: "1", CI: "true" };
  const run = (cwd, ...extra) => execFileSync(process.execPath,
    [cli, "init", "--codex", "--yes", "--no-monorepo", "--user", sentinel, ...extra],
    { cwd, env, stdio: "pipe", timeout: 30000 });
  const projects = {};
  for (const type of ["fullstack", "frontend", "backend", "join"]) {
    projects[type] = await temporary(async dir => {
      if (type === "frontend") writeFileSync(join(dir, "package.json"), "{}");
      if (type === "backend") writeFileSync(join(dir, "requirements.txt"), "");
      run(dir);
      if (type === "join") run(dir, "--force");
      const receipt = JSON.parse(readFileSync(join(dir, ".trellis/.template-hashes.json"), "utf8"));
      const files = snapshot(dir, new Set(Object.keys(receipt.hashes)), path =>
        [".trellis", "AGENTS.md", ".gitattributes"].includes(path.split("/")[0]) &&
        ![".trellis/.template-hashes.json", ".trellis/.developer", ".trellis/workspace/" + sentinel,
          ".trellis/.runtime", "__pycache__"].includes(path) && !path.endsWith("/__pycache__"));
      if (type !== "join") return files;
      const joiner = Object.fromEntries(Object.entries(files).filter(([k]) => k.includes("/00-join-")));
      if (!Object.keys(joiner).length) throw new Error("Missing joiner fixture");
      return joiner;
    });
  }
  setWriteMode("skip");
  setResolvedPythonCommand(python);
  const platforms = {};
  for (const tool of tools) {
    platforms[tool.key] = await temporary(async dir => {
      const paths = startRecordingWrites(dir);
      try { await configurePlatform(tool.platformId, dir, {}); }
      finally { stopRecordingWrites(); }
      return snapshot(dir, paths);
    });
  }
  return {projects, platforms};
}

// Keep the native detector in sync with the literal lists in project-detector.ts.
const detector = readFileSync(new URL("../../../packages/cli/src/utils/project-detector.ts", import.meta.url), "utf8");
function indicators(name) {
  const body = detector.split("const " + name + " = [")[1].split("];")[0];
  return [...body.matchAll(/^\s*"([^"]+)"/gm)].map(match => match[1]);
}
const output = JSON.stringify({
  frontend: indicators('FRONTEND_INDICATORS'), backend: indicators('BACKEND_INDICATORS'),
  frontendDeps: indicators('FRONTEND_DEPS'), backendDeps: indicators('BACKEND_DEPS'),
  defaults: tools.filter(t => t.defaultChecked).map(t => t.key),
  python3: await resources("python3"), python: await resources("python"), strings
});
if (process.argv.includes("--check")) {
  if (gunzipSync(readFileSync(bundle)).toString() !== output) throw new Error("Stale Rust template bundle");
} else {
  writeFileSync(bundle, gzipSync(output, {level:9}));
}
console.log(tools.length, "platforms,", strings.length, "unique bodies,", createHash("sha256").update(output).digest("hex"));
