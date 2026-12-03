import { describe, expect, it } from "vitest";
import { getAllDroids } from "../../src/templates/droid/index.js";

describe("Factory Droid role tools", () => {
  const roles = getAllDroids();
  for (const role of ["implement", "check", "research"]) {
    it(`ships a usable tool list for trellis-${role}`, () => {
      const file = roles.find((agent) => agent.name === `trellis-${role}`);
      const toolsLine = file?.content.match(/^tools: (.+)$/m)?.[1];
      const tools: unknown = JSON.parse(toolsLine ?? "null");
      expect(tools).toEqual(
        role === "research"
          ? ["Read", "Create", "Glob", "Grep", "Execute", "WebSearch", "FetchUrl"]
          : ["Read", "Create", "Edit", "Execute", "Glob", "Grep"],
      );
    });
  }
});
