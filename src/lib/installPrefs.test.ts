import { describe, expect, it } from "vitest";
import { splitPath, targetFor } from "./installPrefs";

describe("install folders", () => {
  it("splits the default folder", () => {
    expect(splitPath("C:\\Users\\a\\AppData\\Local\\Catail PDF")).toEqual({
      base: "C:\\Users\\a\\AppData\\Local",
      folder: "Catail PDF",
    });
    expect(splitPath("D:\\Apps\\")).toEqual({ base: "D:", folder: "Apps" });
  });

  it("puts each app in its own folder inside the picked one", () => {
    expect(targetFor("D:\\Uygulamalar", "Catail PDF")).toBe("D:\\Uygulamalar\\Catail PDF");
    expect(targetFor("D:\\Uygulamalar\\", "Catail PDF")).toBe("D:\\Uygulamalar\\Catail PDF");
    // Picking the app's own folder doesn't nest it twice.
    expect(targetFor("D:\\Uygulamalar\\catail pdf", "Catail PDF")).toBe("D:\\Uygulamalar\\catail pdf");
    expect(targetFor("D:\\", "Catail")).toBe("D:\\Catail");
  });
});
