import { describe, expect, it } from "vitest";
import { displayTarget, isUnlinkedResource, unlinkedReason } from "./paths";

describe("displayTarget", () => {
  it("turns a drive-letter file URL back into a native path", () => {
    expect(displayTarget("file:///C:/Docs/Specs.pdf")).toBe(
      "C:\\Docs\\Specs.pdf"
    );
  });

  it("decodes the escapes the normaliser introduced", () => {
    // Round-trips what the Rust side produces for `C:\My Docs\draft #2.pdf`.
    expect(displayTarget("file:///C:/My%20Docs/draft%20%232.pdf")).toBe(
      "C:\\My Docs\\draft #2.pdf"
    );
  });

  it("restores the leading slashes of a UNC path", () => {
    expect(displayTarget("file://nas/share/spec.pdf")).toBe(
      "\\\\nas\\share\\spec.pdf"
    );
  });

  it("leaves web URLs alone", () => {
    expect(displayTarget("https://example.com/a.pdf")).toBe(
      "https://example.com/a.pdf"
    );
    // A %20 in a web URL is part of the URL and must not be decoded.
    expect(displayTarget("https://example.com/a%20b.pdf")).toBe(
      "https://example.com/a%20b.pdf"
    );
  });

  it("leaves folder paths alone", () => {
    expect(displayTarget("C:\\src\\payments")).toBe("C:\\src\\payments");
  });

  it("matches the scheme case-insensitively", () => {
    expect(displayTarget("FILE:///C:/tmp/a.txt")).toBe("C:\\tmp\\a.txt");
  });

  it("shows a POSIX path with forward slashes, on either platform", () => {
    // A path from a Mac must not be shown as \Users\me\cv.pdf just because
    // the window reading it happens to be on Windows: it is the path to a file
    // on another machine, and the only useful form is the one that machine
    // uses. The URL's shape decides, not the host.
    expect(displayTarget("file:///Users/me/My%20Docs/cv.pdf")).toBe(
      "/Users/me/My Docs/cv.pdf"
    );
  });

  it("falls back to the raw value on a malformed escape", () => {
    // decodeURIComponent throws on a lone '%'; showing it raw beats crashing
    // the card it is rendered in.
    const malformed = "file:///C:/bad%path";
    expect(displayTarget(malformed)).toBe(malformed);
  });
});

describe("isUnlinkedResource and unlinkedReason", () => {
  it("treats portable stubs as unlinked on both Windows and macOS and web links as always linked", () => {
    for (const os of ["windows", "macos"] as const) {
      expect(isUnlinkedResource("link", "https://example.com", os)).toBe(false);
      expect(isUnlinkedResource("link", "http://localhost:3000", os)).toBe(false);
      expect(isUnlinkedResource("folder", "orion", os)).toBe(true);
      expect(isUnlinkedResource("link", "file:cv.pdf", os)).toBe(true);
      expect(isUnlinkedResource("link", "file://", os)).toBe(true);
      expect(unlinkedReason("folder", "orion", os)).toMatch(/shared pack/i);
      expect(unlinkedReason("link", "file:cv.pdf", os)).toMatch(/shared pack/i);
      expect(unlinkedReason("link", "https://example.com", os)).toBeNull();
    }
  });

  it("distinguishes native absolute paths from foreign-OS paths on Windows and macOS", () => {
    // Windows host: drive + UNC paths are linked, POSIX paths are unlinked.
    expect(isUnlinkedResource("folder", "C:\\Users\\alice\\orion", "windows")).toBe(false);
    expect(isUnlinkedResource("folder", "\\\\nas\\share\\orion", "windows")).toBe(false);
    expect(isUnlinkedResource("link", "file:///C:/Users/alice/cv.pdf", "windows")).toBe(false);
    expect(isUnlinkedResource("link", "file://nas/share/cv.pdf", "windows")).toBe(false);
    expect(isUnlinkedResource("folder", "/Users/alice/orion", "windows")).toBe(true);
    expect(isUnlinkedResource("link", "file:///Users/alice/cv.pdf", "windows")).toBe(true);
    expect(unlinkedReason("folder", "/Users/alice/orion", "windows")).toMatch(/Windows/i);

    // macOS host: POSIX paths are linked, Windows drive + UNC paths are unlinked.
    expect(isUnlinkedResource("folder", "/Users/alice/orion", "macos")).toBe(false);
    expect(isUnlinkedResource("link", "file:///Users/alice/cv.pdf", "macos")).toBe(false);
    expect(isUnlinkedResource("folder", "C:\\Users\\alice\\orion", "macos")).toBe(true);
    expect(isUnlinkedResource("folder", "\\\\nas\\share\\orion", "macos")).toBe(true);
    expect(isUnlinkedResource("link", "file:///C:/Users/alice/cv.pdf", "macos")).toBe(true);
    expect(isUnlinkedResource("link", "file://nas/share/cv.pdf", "macos")).toBe(true);
    expect(unlinkedReason("folder", "C:\\Users\\alice\\orion", "macos")).toMatch(/macOS/i);
  });
});
