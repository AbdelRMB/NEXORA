import { afterEach, describe, expect, it } from "vitest";

import { mockEmit } from "@/mocks/bindings";
import { bindBackendEvents } from "@/shared/lib/events";
import type { Job } from "@/shared/lib/ipc";
import { queryKeys } from "@/shared/lib/query-keys";
import { createTestQueryClient } from "@/test/factories";

let unbind: () => void = () => undefined;
afterEach(() => {
  unbind();
});

function setup() {
  const client = createTestQueryClient();
  unbind = bindBackendEvents(client);
  return client;
}

describe("bindBackendEvents", () => {
  it("invalidates the settings when they change", () => {
    const client = setup();
    client.setQueryData(queryKeys.settings.all, { a: 1 });
    mockEmit("settings.changed", { keys: ["a"] });
    expect(client.getQueryState(queryKeys.settings.all)?.isInvalidated).toBe(true);
  });

  it("keeps the job list up to date from progress events", () => {
    const client = setup();
    client.setQueryData<Job[]>(queryKeys.jobs.all, []);
    mockEmit("jobs.progress", { id: "1", kind: "scan", state: "running", done: 1, total: 4 });
    mockEmit("jobs.progress", { id: "1", kind: "scan", state: "running", done: 3, total: 4 });
    mockEmit("jobs.progress", { id: "2", kind: "fetch", state: "queued", done: 0, total: 0 });
    const jobs = client.getQueryData<Job[]>(queryKeys.jobs.all);
    expect(jobs?.map((j) => [j.id, j.done])).toEqual([
      ["1", 3],
      ["2", 0],
    ]);

    mockEmit("jobs.finished", { id: "1", kind: "scan", state: "succeeded" });
    expect(client.getQueryData<Job[]>(queryKeys.jobs.all)?.map((j) => j.id)).toEqual(["2"]);
  });

  it("reloads everything after lost events", () => {
    const client = setup();
    client.setQueryData(queryKeys.app.info(), {});
    client.setQueryData(queryKeys.jobs.all, []);
    mockEmit("app.resync", {});
    expect(client.getQueryState(queryKeys.app.info())?.isInvalidated).toBe(true);
    expect(client.getQueryState(queryKeys.jobs.all)?.isInvalidated).toBe(true);
  });

  it("stops listening after cleanup", () => {
    const client = setup();
    unbind();
    client.setQueryData(queryKeys.settings.all, {});
    mockEmit("settings.changed", { keys: ["a"] });
    expect(client.getQueryState(queryKeys.settings.all)?.isInvalidated).toBe(false);
  });
});
