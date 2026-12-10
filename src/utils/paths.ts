/**
 * Turns a `file://` URL back into the native path it came from.
 *
 * A local file resource is stored as a URL because that is what the launcher
 * needs, but the user typed a path and a path is what is useful to read and to
 * paste — `file:///C:/My%20Docs/cv.pdf` is worse on both counts than
 * `C:\My Docs\cv.pdf`. Anything that is not a `file://` URL is returned
 * unchanged, so http(s) links and folder paths pass straight through.
 *
 * The shape of the URL decides which form it came from, rather than the host
 * deciding: a drive letter or an authority means a Windows path and gets
 * backslashes, and anything else keeps the slashes it already has. So a backup
 * written on one platform and opened on the other displays each path the way
 * the machine it belongs to writes it, instead of showing `\Users\me\cv.pdf`
 * for a file that lives on a Mac.
 */
export function displayTarget(target: string): string {
  if (!target.toLowerCase().startsWith("file://")) return target;

  const withoutScheme = target.slice("file://".length);
  let decoded: string;
  try {
    decoded = decodeURIComponent(withoutScheme);
  } catch {
    // A malformed escape sequence is not worth failing over; show it raw.
    return target;
  }

  // file:///C:/... — the empty authority leaves a leading slash before the
  // drive letter that has no place in a native path. A drive letter is proof
  // this is a Windows path whatever platform is reading it.
  if (/^\/[A-Za-z]:/.test(decoded)) {
    return decoded.slice(1).replace(/\//g, "\\");
  }

  // file://server/share/... — a real authority, so this is a UNC path.
  if (decoded && !decoded.startsWith("/")) {
    return "\\\\" + decoded.replace(/\//g, "\\");
  }

  // file:///Users/me/... — a POSIX path. Its separators are already correct
  // for the machine it refers to, on whichever machine it is being read.
  return decoded;
}

import type { ResourceType } from "../types";
import { platform } from "./platform";

function isAbsoluteNativePath(target: string, os: "windows" | "macos"): boolean {
  if (os === "macos") {
    return target.startsWith("/");
  }
  return (
    /^[A-Za-z]:[/\\]/.test(target) ||
    target.startsWith("\\\\") ||
    target.startsWith("//")
  );
}

function isPortableStub(type: ResourceType, targetPath: string): boolean {
  const trimmed = targetPath.trim();
  if (!trimmed) return false;
  if (type === "folder") {
    return (
      !trimmed.includes("/") &&
      !trimmed.includes("\\") &&
      !/^[A-Za-z]:$/.test(trimmed)
    );
  }
  const lower = trimmed.toLowerCase();
  return lower.startsWith("file:") && !lower.startsWith("file://") && trimmed.length > 5;
}

/**
 * Mirrors Rust `path_portability::is_unlinked_resource`: true when a local
 * folder or `file:` link cannot be launched as-is on `os` (either a portable
 * stub from a shared pack or a foreign-OS absolute path from a cross-OS backup).
 */
export function isUnlinkedResource(
  type: ResourceType,
  targetPath: string,
  os: "windows" | "macos" = platform().os
): boolean {
  const trimmed = targetPath.trim();
  if (type === "folder") {
    return !isAbsoluteNativePath(trimmed, os);
  }
  if (type === "link" && trimmed.toLowerCase().startsWith("file:")) {
    if (!trimmed.toLowerCase().startsWith("file://")) {
      return true;
    }
    let decoded: string;
    try {
      decoded = decodeURIComponent(trimmed.slice("file://".length));
    } catch {
      return true;
    }
    if (!decoded || decoded === "/") {
      return true;
    }
    if (/^\/[A-Za-z]:/.test(decoded)) {
      return !isAbsoluteNativePath(decoded.slice(1), os);
    }
    if (decoded.startsWith("/")) {
      return !isAbsoluteNativePath(decoded, os);
    }
    if (!decoded.includes("/")) {
      return true;
    }
    return !isAbsoluteNativePath("\\\\" + decoded.replace(/\//g, "\\"), os);
  }
  return false;
}

/**
 * Human-readable tooltip explaining why a local resource is unlinked, or
 * `null` when it is ready to launch on `os`.
 */
export function unlinkedReason(
  type: ResourceType,
  targetPath: string,
  os: "windows" | "macos" = platform().os
): string | null {
  if (!isUnlinkedResource(type, targetPath, os)) return null;
  if (isPortableStub(type, targetPath)) {
    return 'This local item came from a shared pack without a local path. Use "Link local path…" to attach your local copy.';
  }
  const osLabel = os === "macos" ? "macOS" : "Windows";
  return `This path is not valid on ${osLabel}. Use "Link local path…" to point it at a local folder or file on this machine.`;
}
