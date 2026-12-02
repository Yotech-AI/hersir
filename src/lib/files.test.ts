// GA-57: files picked in the New task drawer are kept as paths until Create task; the list shows each one's name and folder,
// and a file picked twice is listed once.
import { describe, expect, it } from "vitest";
import { addPaths, fileExt, fileFolder, fileName, isUpload, keepUploads, NOT_UPLOADED } from "./files";

describe("fileName and fileFolder", () => {
  it("split a path into the file's name and the folder it is in", () => {
    expect(fileName("/home/jef/Downloads/invoice 2026.pdf")).toBe("invoice 2026.pdf");
    expect(fileFolder("/home/jef/Downloads/invoice 2026.pdf")).toBe("/home/jef/Downloads");
  });
  it("handle a file at the root, a bare name and a trailing slash", () => {
    expect(fileName("/notes.md")).toBe("notes.md");
    expect(fileFolder("/notes.md")).toBe("/");
    expect(fileName("notes.md")).toBe("notes.md");
    expect(fileFolder("notes.md")).toBe("");
    expect(fileName("/home/jef/shots/")).toBe("shots");
    expect(fileFolder("/home/jef/shots/")).toBe("/home/jef");
  });
  it("GA-374: a file uploaded to another computer shows its name, and no upload id as its folder", () => {
    const uploaded = "remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/invoice 2026.pdf";
    expect(fileName(uploaded)).toBe("invoice 2026.pdf");
    expect(fileFolder(uploaded)).toBe("");
  });
});

describe("addPaths", () => {
  it("adds new paths after the ones already listed, in the order picked", () => {
    expect(addPaths(["/a/one.png"], ["/b/two.pdf", "/c/three.txt"])).toEqual(["/a/one.png", "/b/two.pdf", "/c/three.txt"]);
  });
  it("lists a file picked twice once, also when it comes twice in one pick", () => {
    expect(addPaths(["/a/one.png"], ["/a/one.png", "/b/two.pdf", "/b/two.pdf"])).toEqual(["/a/one.png", "/b/two.pdf"]);
  });
  it("keeps two files with the same name from different folders", () => {
    expect(addPaths(["/a/shot.png"], ["/b/shot.png"])).toEqual(["/a/shot.png", "/b/shot.png"]);
  });
  it("leaves the list it is given alone", () => {
    const list = ["/a/one.png"];
    addPaths(list, ["/b/two.pdf"]);
    expect(list).toEqual(["/a/one.png"]);
  });
});

// GA-41: the type badge on a file chip (the chat's files and the New task drawer's).
describe("fileExt", () => {
  it("is the extension, at most 4 letters, upper case", () => {
    expect(fileExt("invoice 2026.pdf")).toBe("PDF");
    expect(fileExt("notes.markdown")).toBe("MARK");
    expect(fileExt("archive.tar.gz")).toBe("GZ");
  });
  it("is FILE without an extension", () => {
    expect(fileExt("Makefile")).toBe("FILE");
  });
});

// GA-381 QA (GA-375's #1): on another computer's workspace only uploads (remote:<upload id>/<name>, GA-374's
// remote::files::token_parts) are kept of check_files' answer; any other path the host answers is dropped, and said once.
describe("isUpload", () => {
  it("is an upload's path: remote:, a UUID, a slash and a file name", () => {
    expect(isUpload("remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/invoice 2026.pdf")).toBe(true);
    expect(isUpload("remote:01A22D4E-5046-760C-84B9-4FA1EAE2878A/shot.png")).toBe(true);
  });
  it("is no path on either computer, and no remote: path that leaves its upload or isn't one", () => {
    for (const p of [
      "/home/jef/Downloads/spec.pdf", "C:\\Users\\jef\\spec.pdf", "spec.pdf", "", "file:///etc/passwd",
      "remote:", "remote:spec.pdf", "remote:../../etc/passwd", "remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/",
      "remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/../../.ssh/id_ed25519", "remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/a/b.txt",
      "remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/a\\b.txt", "remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/C:x",
      "remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/line\nbreak", "remote:01a22d4e-5046-760c-84b9/short.txt",
      " remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/spec.pdf", "REMOTE:01a22d4e-5046-760c-84b9-4fa1eae2878a/spec.pdf/",
    ]) expect(isUpload(p), p).toBe(false);
  });
});

describe("keepUploads", () => {
  const A = "remote:01a22d4e-5046-760c-84b9-4fa1eae2878a/a.pdf";
  const B = "remote:01a22d4e-5046-760c-84b9-4fa1eae2878b/b.png";
  it("keeps an answer of only uploads as it is", () => {
    expect(keepUploads(2, { ok: [A, B], failed: [] })).toEqual({ ok: [A, B], failed: [] });
    expect(keepUploads(2, { ok: [A], failed: ["b.png is over 100 MB"] })).toEqual({ ok: [A], failed: ["b.png is over 100 MB"] });
  });
  it("drops any other path, and says once that a file wasn't uploaded", () => {
    expect(keepUploads(3, { ok: ["/home/jef/a.pdf", A, "C:\\x.txt"], failed: ["c is a folder"] }))
      .toEqual({ ok: [A], failed: ["c is a folder", NOT_UPLOADED] });
    expect(keepUploads(1, { ok: ["/home/jef/a.pdf"], failed: [] })).toEqual({ ok: [], failed: [NOT_UPLOADED] });
    expect(NOT_UPLOADED).toBe("a file wasn't uploaded, add it again");
  });
  it("keeps an upload once, and at most one per file asked about", () => {
    expect(keepUploads(2, { ok: [A, A, B], failed: [] })).toEqual({ ok: [A, B], failed: [NOT_UPLOADED] });
    expect(keepUploads(1, { ok: [A, B], failed: [] })).toEqual({ ok: [A], failed: [NOT_UPLOADED] });
    expect(keepUploads(0, { ok: [A], failed: [] })).toEqual({ ok: [], failed: [NOT_UPLOADED] });
  });
  it("takes an answer without its lists as an empty one", () => {
    expect(keepUploads(1, {} as never)).toEqual({ ok: [], failed: [] });
  });
});
