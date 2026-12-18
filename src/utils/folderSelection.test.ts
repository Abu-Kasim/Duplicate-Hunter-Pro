import { describe, expect, it } from "vitest";
import { normalizeFolderSelection } from "./folderSelection";

describe("normalizeFolderSelection", () => {
  it("treats cancellation (null) as an empty selection, not an error", () => {
    expect(normalizeFolderSelection(null)).toEqual([]);
  });

  it("wraps a single selected folder", () => {
    expect(normalizeFolderSelection("C:\\Data")).toEqual(["C:\\Data"]);
  });

  it("keeps multiple selected folders in order", () => {
    expect(normalizeFolderSelection(["C:\\Alpha", "D:\\Beta"])).toEqual([
      "C:\\Alpha",
      "D:\\Beta",
    ]);
  });

  it("preserves unicode paths unchanged", () => {
    const unicode = "C:\\مجلد الاختبار";
    expect(normalizeFolderSelection([unicode])).toEqual([unicode]);
  });
});
