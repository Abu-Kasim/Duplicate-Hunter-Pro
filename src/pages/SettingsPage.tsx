import { useEffect, useState } from "react";
import { Badge } from "../components/Badge";
import { LanguageSwitcher } from "../components/LanguageSwitcher";
import { PageSection } from "../components/PageSection";
import { Panel } from "../components/Panel";
import { useI18n } from "../i18n";
import { getSettings, saveSettings } from "../services/databaseService";
import { isTauriRuntime } from "../services/ipc";
import type { ApplicationSettings } from "../types/settings";

const REUSE_POLICIES: Array<ApplicationSettings["hashReusePolicy"]> = [
  "conservative",
  "fast",
];

export function SettingsPage() {
  const { t } = useI18n();
  const desktop = isTauriRuntime();

  const [settings, setSettings] = useState<ApplicationSettings | null>(null);
  const [settingsError, setSettingsError] = useState<string | null>(null);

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

    return () => {
      cancelled = true;
    };
  }, [desktop]);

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
      </div>
    </PageSection>
  );
}
