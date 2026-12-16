import { describe, expect, it } from "vitest";

import { mockProject } from "@/mocks/bindings";

import {
  activeFilters,
  EMPTY_CRITERIA,
  filterProjects,
  fuzzyMatch,
  gitState,
  groupOf,
  matchProject,
  sortRows,
} from "./catalog";

const NOW = Date.UTC(2026, 11, 16);
const DAY = 24 * 3600 * 1000;
const git = mockProject().git;

const projects = [
  mockProject({
    id: "1",
    title: "nexora",
    name: "nexora",
    path: "C:\\code\\nexora",
    language: "go",
    technologies: ["go", "node"],
    favorite: true,
    lastOpenedAt: NOW - DAY,
    createdAt: 3,
    tags: [{ id: "t1", name: "work", color: "" }],
    volumeId: "vol-c",
  }),
  mockProject({
    id: "2",
    title: "website",
    name: "website",
    path: "D:\\sites\\website",
    language: "typescript",
    technologies: ["node", "typescript"],
    lastOpenedAt: NOW - 30 * DAY,
    createdAt: 1,
    description: "Personal blog",
    remote: null,
    volumeId: "vol-d",
    git: git && { ...git, unstaged: 2 },
  }),
  mockProject({
    id: "3",
    title: "old-tool",
    name: "old-tool",
    path: "C:\\code\\old-tool",
    status: "archived",
    language: "rust",
    createdAt: 2,
  }),
  mockProject({
    id: "4",
    title: "gone",
    name: "gone",
    path: "C:\\code\\gone",
    status: "missing",
    language: "",
    git: git && { ...git, ahead: 3 },
  }),
];

describe("fuzzy search", () => {
  it("matches characters in order, best for substrings and word starts", () => {
    expect(fuzzyMatch("nx", "nexora")?.indices).toEqual([0, 2]);
    expect(fuzzyMatch("xz", "nexora")).toBeNull();
    const substring = fuzzyMatch("ora", "nexora");
    const scattered = fuzzyMatch("nxa", "nexora");
    expect(substring?.indices).toEqual([3, 4, 5]);
    expect((substring?.score ?? 0) > (scattered?.score ?? 0)).toBe(true);
    expect(fuzzyMatch("", "x")).toEqual({ score: 0, indices: [] });
  });

  it("searches the name, path, tags and description", () => {
    const [nexora, website] = projects as [(typeof projects)[0], (typeof projects)[1]];
    expect(matchProject(nexora, "work")).not.toBeNull(); // tag
    expect(matchProject(website, "blog")).not.toBeNull(); // description
    expect(matchProject(website, "sites")?.path.length).toBeGreaterThan(0); // path
    expect(matchProject(website, "zzz")).toBeNull();
    // The name ranks above the path.
    const byName = matchProject(nexora, "nexora")?.score ?? 0;
    const oldTool = projects[2];
    if (!oldTool) throw new Error("fixture");
    const byPath = matchProject(oldTool, "code")?.score ?? 0;
    expect(byName).toBeGreaterThan(byPath);
  });
});

describe("filters", () => {
  const ids = (criteria: Partial<typeof EMPTY_CRITERIA>) =>
    filterProjects(projects, { ...EMPTY_CRITERIA, ...criteria }, NOW).map((r) => r.project.id);

  it("hides archived and hidden projects by default", () => {
    expect(ids({})).toEqual(["1", "2", "4"]);
    expect(ids({ view: "archived" })).toEqual(["3"]);
    expect(ids({ view: "missing" })).toEqual(["4"]);
    expect(ids({ view: "all" })).toHaveLength(4);
  });

  it("combines the filters", () => {
    expect(ids({ favorites: true })).toEqual(["1"]);
    expect(ids({ recent: true })).toEqual(["1"]);
    expect(ids({ tags: ["t1"] })).toEqual(["1"]);
    expect(ids({ languages: ["typescript", "go"] })).toEqual(["1", "2"]);
    expect(ids({ technologies: ["node"], volumes: ["vol-d"] })).toEqual(["2"]);
    expect(ids({ github: "no" })).toEqual(["2"]);
    expect(ids({ git: ["modified"] })).toEqual(["2"]);
    expect(ids({ git: ["ahead", "modified"] })).toEqual(["2", "4"]);
    expect(ids({ text: "web", languages: ["go"] })).toEqual([]);
    expect(
      activeFilters({ ...EMPTY_CRITERIA, favorites: true, tags: ["a", "b"], github: "yes" }),
    ).toBe(4);
  });
});

describe("sorts and groups", () => {
  const rows = filterProjects(projects, { ...EMPTY_CRITERIA, view: "all" }, NOW);
  const order = (key: Parameters<typeof sortRows>[1]["key"], descending = false) =>
    sortRows(rows, { key, descending }, false).map((r) => r.project.id);

  it("keeps the favorites first, then sorts", () => {
    expect(order("name")).toEqual(["1", "4", "3", "2"]);
    expect(order("discovered")).toEqual(["1", "2", "3", "4"]);
    expect(order("opened", true)).toEqual(["1", "2", "4", "3"]);
    expect(order("git")).toEqual(["1", "2", "4", "3"]);
  });

  it("puts the best matches first while searching", () => {
    const found = filterProjects(projects, { ...EMPTY_CRITERIA, text: "web" }, NOW);
    expect(sortRows(found, { key: "name", descending: false }, true)[0]?.project.id).toBe("2");
  });

  it("groups by language, tag, volume, parent folder, owner and status", () => {
    const [nexora, , , gone] = projects as [
      (typeof projects)[0],
      unknown,
      unknown,
      (typeof projects)[0],
    ];
    expect(groupOf(nexora, "language")).toBe("go");
    expect(groupOf(gone, "language")).toBe("~none");
    expect(groupOf(nexora, "tag")).toBe("work");
    expect(groupOf(nexora, "volume")).toBe("vol-c");
    expect(groupOf(nexora, "parent")).toBe("C:\\code");
    expect(groupOf(nexora, "owner")).toBe("owner");
    expect(groupOf(gone, "status")).toBe("~status:missing");
    expect(gitState(gone)).toBe("ahead");
  });
});

describe("performance", () => {
  it("filters, searches and sorts 1,000 projects in less than 100 ms", () => {
    const many = Array.from({ length: 1000 }, (_, i) =>
      mockProject({
        id: String(i),
        title: `project-${String(i)}-${["api", "web", "cli", "lib"][i % 4] ?? ""}`,
        path: `C:\\code\\team-${String(i % 30)}\\project-${String(i)}`,
        language: ["go", "typescript", "rust"][i % 3] ?? "",
        tags: [{ id: `t${String(i % 7)}`, name: `tag-${String(i % 7)}`, color: "" }],
      }),
    );
    const start = performance.now();
    const rows = filterProjects(
      many,
      { ...EMPTY_CRITERIA, text: "prj web", languages: ["go", "typescript"] },
      NOW,
    );
    sortRows(rows, { key: "name", descending: false }, true);
    const elapsed = performance.now() - start;
    expect(rows.length).toBeGreaterThan(0);
    expect(elapsed).toBeLessThan(100);
  });
});
