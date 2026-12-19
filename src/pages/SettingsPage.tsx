import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Badge } from "../components/Badge";
import { LanguageSwitcher } from "../components/LanguageSwitcher";
import { PageSection } from "../components/PageSection";
import { Panel } from "../components/Panel";
import { useI18n, type TranslationKey } from "../i18n";
import { getSettings, saveSettings } from "../services/databaseService";
import { isTauriRuntime } from "../services/ipc";
import { getAppInfo } from "../services/systemService";
import type { ApplicationSettings } from "../types/settings";

const REUSE_POLICIES: Array<ApplicationSettings["hashReusePolicy"]> = [
  "conservative",
  "fast",
];

/** Links of the developer block; opened in the default browser, never in-app. */
const DEVELOPER_LINKS: Array<{ labelKey: TranslationKey; url: string }> = [
  { labelKey: "settings.about.github", url: "https://github.com/Abu-Kasim" },
  { labelKey: "settings.about.telegram", url: "https://t.me/programs_edditing" },
  { labelKey: "settings.about.blog", url: "https://filefreesy.blogspot.com" },
  { labelKey: "settings.about.links", url: "https://linktr.ee/abukasim" },
  { labelKey: "settings.about.contact", url: "https://t.me/Abu_Kasim" },
];

export function SettingsPage() {
  const { t } = useI18n();
  const desktop = isTauriRuntime();

  const [settings, setSettings] = useState<ApplicationSettings | null>(null);
  const [settingsError, setSettingsError] = useState<string | null>(null);
  // Fallback keeps the version visible in tests/browser; the desktop app
  // replaces it with the real value reported by the Rust backend.
  const [version, setVersion] = useState("0.1.0");

  useEffect(() => {
    if (!desktop) return;
    let cancelled = false;

    getSettings()
      .then((loaded) => {
        if (!cancelled) setSettings(loaded);
      })
      .catch((cause: unknown) => {
        if (!cancelled) setSettingsError(String(cause));
      });

    getAppInfo()
      .then((info) => {
        if (!cancelled) setVersion(info.version);
      })
      .catch(() => {
        // Keep the fallback version.
      });

    return () => {
      cancelled = true;
    };
  }, [desktop]);

  async function openExternal(url: string) {
    if (!desktop) return;
    try {
      await openUrl(url);
    } catch {
      // No browser or permission denied: nothing else to do.
    }
  }

  async function updateReusePolicy(policy: ApplicationSettings["hashReusePolicy"]) {
    if (settings === null) return;
    const next = { ...settings, hashReusePolicy: policy };
    setSettings(next);
    try {
      await saveSettings(next);
      setSettingsError(null);
    } catch (cause) {
      setSettingsError(String(cause));
    }
  }

  async function updateHashWorkers(workers: number) {
    if (settings === null) return;
    const next = { ...settings, hashWorkers: workers };
    setSettings(next);
    try {
      await saveSettings(next);
      setSettingsError(null);
    } catch (cause) {
      setSettingsError(String(cause));
    }
  }

  return (
    <PageSection title={t("settings.title")} description={t("settings.description")}>
      <div className="grid gap-4">
        <Panel title={t("settings.language")}>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="text-xs text-text-muted">{t("settings.languageHint")}</p>
            <LanguageSwitcher />
          </div>
        </Panel>

        <Panel title={t("settings.appearance")}>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <p className="text-xs text-text-muted">{t("settings.appearanceHint")}</p>
            <Badge>Dark</Badge>
          </div>
        </Panel>

        <Panel title={t("settings.scanner")}>
          <div className="space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="max-w-xl">
                <p className="text-sm font-medium">{t("settings.hashReuse")}</p>
                <p className="mt-0.5 text-xs text-text-muted">{t("settings.hashReuseHint")}</p>
              </div>
              <div className="inline-flex rounded-lg border border-border-subtle bg-surface-2 p-0.5">
                {REUSE_POLICIES.map((policy) => {
                  const isActive = settings?.hashReusePolicy === policy;
                  return (
                    <button
                      key={policy}
                      type="button"
                      disabled={settings === null}
                      aria-pressed={isActive}
                      onClick={() => void updateReusePolicy(policy)}
                      className={`rounded-md px-3 py-1 text-xs font-medium transition-colors disabled:opacity-40 ${
                        isActive
                          ? "bg-accent-soft text-text-primary"
                          : "text-text-muted hover:text-text-secondary"
                      }`}
                    >
                      {t(
                        policy === "conservative"
                          ? "settings.hashReuseConservative"
                          : "settings.hashReuseFast",
                      )}
                    </button>
                  );
                })}
              </div>
            </div>

            {!desktop && <p className="text-xs text-text-muted">{t("scan.desktopOnlyBody")}</p>}
            {settingsError !== null && <p className="text-xs text-danger">{settingsError}</p>}

            <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border-subtle pt-3">
              <div className="max-w-xl">
                <p className="text-sm font-medium">{t("settings.hashWorkers")}</p>
                <p className="mt-0.5 text-xs text-text-muted">{t("settings.hashWorkersHint")}</p>
              </div>
              <div className="inline-flex rounded-lg border border-border-subtle bg-surface-2 p-0.5">
                {[1, 2, 4, 8].map((workers) => {
                  const isActive = settings?.hashWorkers === workers;
                  return (
                    <button
                      key={workers}
                      type="button"
                      disabled={settings === null}
                      aria-pressed={isActive}
                      onClick={() => void updateHashWorkers(workers)}
                      className={`rounded-md px-3 py-1 text-xs font-medium transition-colors disabled:opacity-40 ${
                        isActive
                          ? "bg-accent-soft text-text-primary"
                          : "text-text-muted hover:text-text-secondary"
                      }`}
                    >
                      {workers}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-3">
              <p className="text-xs text-text-muted">{t("settings.scannerHint")}</p>
              <Badge>{t("common.plannedIn")} Phase 3</Badge>
            </div>
          </div>
        </Panel>

        <Panel title={t("settings.about.title")}>
          <div className="space-y-2 text-sm">
            <p className="font-medium">{t("settings.about.heading")}</p>
            <p className="text-text-secondary">{t("settings.about.developedBy")}</p>
            <ul className="space-y-1">
              {DEVELOPER_LINKS.map((link) => (
                <li key={link.url}>
                  <button
                    type="button"
                    onClick={() => void openExternal(link.url)}
                    className="text-start text-xs text-accent underline-offset-2 hover:underline"
                  >
                    {t(link.labelKey)}
                  </button>
                </li>
              ))}
            </ul>
            <p className="text-xs text-text-muted">
              {t("settings.about.version")}: <span className="font-mono">{version}</span>
            </p>
          </div>
        </Panel>
      </div>
    </PageSection>
  );
}
