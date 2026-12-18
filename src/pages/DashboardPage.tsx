import { Badge } from "../components/Badge";
import { PageSection } from "../components/PageSection";
import { Panel } from "../components/Panel";
import { useAppInfo } from "../hooks/useAppInfo";
import { useI18n } from "../i18n";
import { useNavigation } from "../store/navigation";

function InfoRow({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex items-baseline justify-between gap-4">
      <dt className="text-text-muted">{label}</dt>
      <dd className="font-mono text-[11px] text-text-secondary">{value}</dd>
    </div>
  );
}

export function DashboardPage() {
  const { t } = useI18n();
  const { navigate } = useNavigation();
  const appInfo = useAppInfo();

  return (
    <PageSection title={t("dashboard.title")} description={t("dashboard.description")}>
      <div className="grid gap-4 sm:grid-cols-2">
        <Panel title={t("dashboard.backendStatus")}>
          {appInfo.status === "loading" && (
            <p className="text-sm text-text-secondary">{t("common.loading")}</p>
          )}

          {appInfo.status === "ready" && (
            <div className="space-y-3">
              <Badge tone="success">{t("dashboard.connected")}</Badge>
              <dl className="space-y-1 text-xs">
                <InfoRow label="App" value={`${appInfo.info.name} ${appInfo.info.version}`} />
                <InfoRow label="System" value={`${appInfo.info.os} · ${appInfo.info.arch}`} />
              </dl>
            </div>
          )}

          {(appInfo.status === "unavailable" || appInfo.status === "error") && (
            <div className="space-y-2">
              <Badge tone="warning">{t("common.backendUnavailable")}</Badge>
              <p className="text-xs leading-relaxed text-text-muted">
                {t("common.backendUnavailableHint")}
              </p>
              {appInfo.status === "error" && (
                <p className="font-mono text-[11px] text-danger">{appInfo.message}</p>
              )}
            </div>
          )}
        </Panel>

        <Panel title={t("dashboard.engineStatus")}>
          <div className="space-y-2">
            <Badge tone="success">{t("dashboard.engineReady")}</Badge>
            <p className="text-xs leading-relaxed text-text-muted">
              {t("dashboard.engineReadyHint")}
            </p>
          </div>
        </Panel>

        <Panel title={t("dashboard.storageSummary")} className="sm:col-span-2">
          <p className="text-sm font-medium">{t("dashboard.noScansYet")}</p>
          <p className="mt-1 text-xs text-text-muted">{t("dashboard.noScansYetHint")}</p>
          <button
            type="button"
            onClick={() => navigate("scan")}
            className="mt-4 rounded-lg bg-accent px-3.5 py-1.5 text-xs font-semibold text-white transition-opacity hover:opacity-90"
          >
            {t("dashboard.startScan")}
          </button>
        </Panel>
      </div>
    </PageSection>
  );
}
