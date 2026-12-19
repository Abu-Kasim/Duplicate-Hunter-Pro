// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { I18nProvider } from "../i18n";
import { SettingsPage } from "./SettingsPage";

beforeEach(() => {
  window.localStorage.clear();
});

afterEach(() => {
  cleanup();
});

describe("Settings - About the Developer", () => {
  it("shows the developer block, the clickable links and the app version", () => {
    render(
      <I18nProvider>
        <SettingsPage />
      </I18nProvider>,
    );

    expect(screen.getByText("👨‍💻 Developer & Contact")).toBeTruthy();
    expect(screen.getByText("Developed by: Abu Kasim")).toBeTruthy();
    expect(screen.getByRole("button", { name: "GitHub: github.com/Abu-Kasim" })).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Telegram channel: t.me/programs_edditing" }),
    ).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Official blog: filefreesy.blogspot.com" }),
    ).toBeTruthy();
    expect(screen.getByRole("button", { name: "All links: linktr.ee/abukasim" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Direct contact: @Abu_Kasim" })).toBeTruthy();
    expect(screen.getByText("0.1.0")).toBeTruthy();
  });
});
