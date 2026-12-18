import { describe, expect, it } from "vitest";
import { formatBytes, formatCount } from "./format";

describe("formatBytes", () => {
  it("formats zero", () => {
    expect(formatBytes(0)).toBe("0 B");
  });

  it("formats exact units", () => {
    expect(formatBytes(1024)).toBe("1 KB");
    expect(formatBytes(1024 ** 3)).toBe("1 GB");
  });

  it("formats fractional units", () => {
    expect(formatBytes(1536)).toBe("1.5 KB");
  });

  it("rounds large values without decimals", () => {
    expect(formatBytes(150 * 1024 * 1024)).toBe("150 MB");
  });

  it("never invents a number for invalid input", () => {
    expect(formatBytes(-1)).toBe("—");
    expect(formatBytes(Number.NaN)).toBe("—");
  });
});

describe("formatCount", () => {
  it("groups thousands", () => {
    expect(formatCount(1_234_567)).toBe("1,234,567");
  });
});
