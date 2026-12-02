import { describe, expect, it } from "vitest";
import { allDicts, keysOf, translate } from "./index";

describe("i18n", () => {
  it("has the same keys in both languages", () => {
    expect(keysOf(allDicts.en).sort()).toEqual(keysOf(allDicts.tr).sort());
  });
  it("fills in values", () => {
    expect(translate("en", "status.installed", { version: "1.0.0" })).toBe("Installed · v1.0.0");
  });
});
