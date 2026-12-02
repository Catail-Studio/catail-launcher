import { describe, expect, it } from "vitest";
import { errorCode, formatSize, installable, isNewer, statusOf, updatable } from "./apps";
import type { AppView } from "./ipc";

const base: AppView = {
  id: "x",
  name: "X",
  mark: "X",
  tagline: { tr: "", en: "" },
  page: { tr: "", en: "" },
  storeId: null,
  installed: null,
  running: false,
  latest: null,
  checked: false,
  busy: false,
};
const release = (version: string) => ({ version, fileName: `X_${version}_x64-setup.exe`, size: 1 });

describe("statusOf", () => {
  it("waits for the first lookup before saying anything about releases", () => {
    expect(statusOf(base)).toBe("unknown");
    expect(statusOf({ ...base, checked: true })).toBe("notReleased");
    expect(statusOf({ ...base, checked: true, latest: release("0.1.0") })).toBe("notInstalled");
  });
  it("tells installed from updatable", () => {
    const installed = { version: "0.9.9", exe: "C:/x.exe" };
    expect(statusOf({ ...base, installed })).toBe("installed");
    expect(statusOf({ ...base, installed, checked: true, latest: release("0.9.9") })).toBe("installed");
    expect(statusOf({ ...base, installed, checked: true, latest: release("0.9.10") })).toBe("updatable");
    expect(statusOf({ ...base, installed, busy: true })).toBe("busy");
  });
  it("collects apps for the bulk buttons", () => {
    const apps = [
      { ...base, id: "a", checked: true, latest: release("1.0.0") },
      { ...base, id: "b", checked: true, latest: release("1.0.0"), installed: { version: "0.9.0", exe: null } },
      { ...base, id: "c", checked: true },
    ];
    expect(installable(apps).map((a) => a.id)).toEqual(["a"]);
    expect(updatable(apps).map((a) => a.id)).toEqual(["b"]);
  });
});

describe("helpers", () => {
  it("compares versions as numbers", () => {
    expect(isNewer("0.9.10", "0.9.9")).toBe(true);
    expect(isNewer("1.0", "1.0.0")).toBe(false);
    expect(isNewer("v2.0.0", "1.9.9")).toBe(true);
  });
  it("formats sizes", () => {
    expect(formatSize(8392064, "en")).toBe("8 MB");
    expect(formatSize(6421514, "tr")).toBe("6,1 MB");
    expect(formatSize(512, "en")).toBe("512 B");
  });
  it("reads error codes", () => {
    expect(errorCode("NETWORK: timed out")).toBe("NETWORK");
    expect(errorCode("UNVERIFIED")).toBe("UNVERIFIED");
    expect(errorCode("something odd")).toBe("UNKNOWN");
  });
});
