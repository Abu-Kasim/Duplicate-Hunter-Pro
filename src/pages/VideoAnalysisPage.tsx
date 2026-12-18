import { PageSection } from "../components/PageSection";
import { PlaceholderPanel } from "../components/PlaceholderPanel";
import { useI18n } from "../i18n";

export function VideoAnalysisPage() {
  const { t } = useI18n();

  return (
    <PageSection title={t("video.title")} description={t("video.description")}>
      <PlaceholderPanel phase="5">{t("video.planned")}</PlaceholderPanel>
    </PageSection>
  );
}
