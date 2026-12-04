// GA-397 QA: Hersir Cloud's refusals, read the same way by the PWA's API calls (pair.ts cloud) and its sign-in to a relay
// channel (reverb.ts auth): the code where Hersir Cloud puts it (`error` as a string) or nested (`error.code`).
import { describe, expect, it } from "vitest";
import { CloudError, refusalOf, signedOut } from "./errors";

describe("refusalOf (GA-397)", () => {
  it("reads Hersir Cloud's own shape: error is the code itself", () => {
    expect(refusalOf({ error: "removed", message: "This device was removed." })).toEqual({ code: "removed", message: "This device was removed." });
    expect(refusalOf({ error: "signed_out" })).toEqual({ code: "signed_out", message: "" });
  });

  it("reads the nested shape, and a top-level code", () => {
    expect(refusalOf({ error: { code: "expired", message: "That code has expired." } })).toEqual({ code: "expired", message: "That code has expired." });
    expect(refusalOf({ error: { code: "expired" }, message: "Outer sentence." })).toEqual({ code: "expired", message: "Outer sentence." });
    expect(refusalOf({ code: "not_paired", message: "Not paired." })).toEqual({ code: "not_paired", message: "Not paired." });
  });

  it("gives no code for an answer without one, an empty code, or no JSON at all", () => {
    expect(refusalOf({ message: "Unauthenticated." })).toEqual({ code: null, message: "Unauthenticated." });
    expect(refusalOf({ error: "" })).toEqual({ code: null, message: "" });
    expect(refusalOf(null)).toEqual({ code: null, message: "" });
    expect(refusalOf("Bad gateway")).toEqual({ code: null, message: "" });
    expect(refusalOf({ error: 42, message: 7 })).toEqual({ code: null, message: "" });
  });

  it("signedOut is a 401 CloudError only", () => {
    expect(signedOut(new CloudError("x", 401, "removed"))).toBe(true);
    expect(signedOut(new CloudError("x", 403, "removed"))).toBe(false);
    expect(signedOut(new Error("x"))).toBe(false);
  });
});
