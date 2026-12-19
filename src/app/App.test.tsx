// @vitest-environment jsdom
import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { App } from "./App";

beforeEach(() => {
  window.localStorage.clear();
});

afterEach(() => {
  cleanup();
});

describe("v0.1.0 navigation", () => {
  it("opens the Scan Files page by default", () => {
    render(<App />);
    expect(screen.getByRole("heading", { level: 1, name: "Scan Files" })).toBeTruthy();
  });

  it("shows only the five working sections in the sidebar", () => {
    render(<App />);
    const sidebar = screen.getByRole("navigation");
    const labels = within(sidebar)
      .getAllByRole("button")
      .map((button) => button.textContent?.trim());
    expect(labels).toEqual([
      "Scan Files",
      "Duplicate Results",
      "Quarantine",
      "Scan History",
      "Settings",
    ]);
  });

  it("does not expose the Dashboard or the Phase 5 placeholder tabs", () => {
    render(<App />);
    expect(screen.queryByRole("button", { name: "Dashboard" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Image Similarity" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Video Analysis" })).toBeNull();
    expect(screen.queryByText("Image Similarity")).toBeNull();
    expect(screen.queryByText("Video Analysis")).toBeNull();
  });
});
