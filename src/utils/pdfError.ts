export type PdfErrorKind = "password" | "corrupted" | "missing" | "unknown";

/**
 * Maps a pdf.js load error to a stable kind by its error name.
 * Used to show a clear message instead of a broken viewer.
 */
export function pdfErrorKind(error: unknown): PdfErrorKind {
  const name =
    typeof error === "object" && error !== null && "name" in error
      ? String((error as { name: unknown }).name)
      : "";
  switch (name) {
    case "PasswordException":
      return "password";
    case "InvalidPDFException":
      return "corrupted";
    case "MissingPDFException":
    case "UnexpectedResponseException":
      return "missing";
    default:
      return "unknown";
  }
}
