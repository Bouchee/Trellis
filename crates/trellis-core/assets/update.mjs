// Build-time bridge to the CLI registry. Reuse the init bundle's string table.
import { readFileSync, writeFileSync } from "node:fs";
import { gzipSync, gunzipSync } from "node:zlib";
import { collectPlatformTemplates, getInitToolChoices } from "../../../packages/cli/dist/configurators/index.js";
import { AI_TOOLS } from "../../../packages/cli/dist/types/ai-tools.js";
import { replacePythonCommandLiterals, setResolvedPythonCommand } from "../../../packages/cli/dist/configurators/shared.js";
import { getAllMigrationVersions } from "../../../packages/cli/dist/migrations/index.js";
import { compareVersions } from "../../../packages/cli/dist/utils/compare-versions.js";

import { getAllScripts, getAllAgents } from "../../../packages/cli/dist/templates/trellis/index.js";

const common = [
  ...Array.from(getAllScripts().keys(), p => ".trellis/scripts/" + p),
  ...Array.from(getAllAgents().keys(), p => ".trellis/agents/" + p),
  ".trellis/config.yaml", ".trellis/.gitignore", ".trellis/workflow.md", "AGENTS.md",
];
const asset = new URL("./legacy-update.json.gz", import.meta.url);
const bundle = JSON.parse(gunzipSync(readFileSync(new URL("./legacy-templates.json.gz", import.meta.url))));
const ids = new Map(bundle.strings.map((s, i) => [s, i]));
const extra = [];
const dirs = {};
function platforms(python) {
  setResolvedPythonCommand(python);
  const platforms = {};
  for (const { key, platformId } of getInitToolChoices()) {
    dirs[key] = AI_TOOLS[platformId].configDir;
    const files = {};
    for (const [path, raw] of collectPlatformTemplates(platformId) ?? []) {
      const body = replacePythonCommandLiterals(raw).replaceAll("\r\n", "\n");
      if (!ids.has(body)) {
        ids.set(body, ids.size);
        extra.push(body);
      }
      files[path] = [ids.get(body), true];
    }
    platforms[key] = files;
  }
  return platforms;
}
const migrations = getAllMigrationVersions().sort(compareVersions).map(v => {
  const file = new URL("../../../packages/cli/src/migrations/manifests/" + v + ".json", import.meta.url);
  const { version, breaking, recommendMigrate, migrations } = JSON.parse(readFileSync(file, "utf8"));
  return { version, breaking, recommendMigrate, migrations };
});
const statusline = readFileSync(new URL("../../../packages/cli/src/templates/claude/hooks/statusline.py",import.meta.url),"utf8").replaceAll("\r\n","\n");
const output = JSON.stringify({ statusline, common, python: platforms("python"), python3: platforms("python3"), dirs, migrations, extra });
if (process.argv.includes("--check")) {
  if (gunzipSync(readFileSync(asset)).toString() !== output) throw new Error("Stale update assets");
} else {
  writeFileSync(asset, gzipSync(output, { level: 9 }));
}
