import { describe, expect, it } from "vitest";

import { shortPath } from "./path";

describe("shortPath", () => {
  it.each([
    ["C:\\Users\\me\\code\\work\\app", "C:\\…\\work\\app"],
    ["D:\\work\\app", "D:\\work\\app"],
    ["D:\\a\\b\\c", "D:\\a\\b\\c"],
    ["/home/me/code/work/app", "/…/work/app"],
    ["\\\\server\\share\\team\\work\\app", "\\…\\work\\app"],
  ])("shortens %s", (path, expected) => {
    expect(shortPath(path)).toBe(expected);
  });
});
