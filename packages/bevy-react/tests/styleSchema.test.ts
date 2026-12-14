import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

function fields(path: string, declaration: string, field: RegExp) {
  const source = readFileSync(new URL(path, import.meta.url), "utf8");
  const body = source.split(declaration)[1].split("\n}")[0];
  return Array.from(body.matchAll(field), (match) => match[1]);
}

it("exposes each serializable Rust style field in BevyStyle and vice versa", () => {
  const rust = fields(
    "../../../plugin/src/react/style.rs",
    "pub struct StyleProps {",
    /^\s*pub (\w+):/gm,
  ).map((name) => name.replace(/_([a-z])/g, (_, c) => c.toUpperCase()));

  const ts = fields(
    "../src/types.ts",
    "export interface BevyStyle {",
    /^\s*(\w+)\??:/gm,
  );

  expect(rust).toContain("backgroundColor");
  expect(ts.sort()).toEqual(rust.sort());
});
