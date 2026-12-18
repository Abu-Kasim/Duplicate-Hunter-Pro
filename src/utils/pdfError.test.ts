import { describe, expect, it } from "vitest";
import { pdfErrorKind } from "./pdfError";

describe("pdfErrorKind", () => {
  it("maps pdf.js error names to stable kinds", () => {
    expect(pdfErrorKind({ name: "PasswordException" })).toBe("password");
    expect(pdfErrorKind({ name: "InvalidPDFException" })).toBe("corrupted");
    expect(pdfErrorKind({ name: "MissingPDFException" })).toBe("missing");
    expect(pdfErrorKind({ name: "UnexpectedResponseException" })).toBe("missing");
    expect(pdfErrorKind({ name: "SomethingElse" })).toBe("unknown");
  });

  it("never throws on odd inputs", () => {
    expect(pdfErrorKind(null)).toBe("unknown");
    expect(pdfErrorKind("boom")).toBe("unknown");
    expect(pdfErrorKind(42)).toBe("unknown");
  });
});
