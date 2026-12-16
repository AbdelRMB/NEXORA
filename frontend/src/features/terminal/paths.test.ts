import { describe, expect, it } from "vitest";

import { findPaths } from "./paths";

const found = (line: string) =>
  findPaths(line).map((m) => [line.slice(m.start, m.end), m.path, m.line, m.column]);

describe("findPaths", () => {
  it("finds absolute and relative paths with their location", () => {
    expect(found(String.raw`error at C:\code\app\main.go:12:5: undefined`)).toEqual([
      [String.raw`C:\code\app\main.go:12:5`, String.raw`C:\code\app\main.go`, 12, 5],
    ]);
    expect(found("src/app/App.tsx:40 warning")).toEqual([
      ["src/app/App.tsx:40", "src/app/App.tsx", 40, 0],
    ]);
    expect(found(String.raw`Program.cs(7,13): error CS1002`)).toEqual([]);
    expect(found(String.raw`src\Program.cs(7,13): error CS1002`)).toEqual([
      [String.raw`src\Program.cs(7,13)`, String.raw`src\Program.cs`, 7, 13],
    ]);
    expect(found(String.raw`run .\build.ps1 then D:\data`)).toEqual([
      [String.raw`.\build.ps1`, String.raw`.\build.ps1`, 0, 0],
      [String.raw`D:\data`, String.raw`D:\data`, 0, 0],
    ]);
  });

  it("ignores URLs, bare words and trailing punctuation", () => {
    expect(found("see https://github.com/owner/repo/blob/main/a.ts for details")).toEqual([]);
    expect(found("version 1.2.3 and file.txt and a/b")).toEqual([]);
    expect(found(String.raw`Saved to C:\out\report.pdf.`)).toEqual([
      [String.raw`C:\out\report.pdf`, String.raw`C:\out\report.pdf`, 0, 0],
    ]);
  });
});
