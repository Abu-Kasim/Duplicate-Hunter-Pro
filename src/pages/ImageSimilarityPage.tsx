import { PageSection } from "../components/PageSection";
import { PlaceholderPanel } from "../components/PlaceholderPanel";
import { useI18n } from "../i18n";

export function ImageSimilarityPage() {
  const { t } = useI18n();

  return (
    <PageSection title={t("images.title")} description={t("images.description")}>
      <PlaceholderPanel phase="5">{t("images.planned")}</PlaceholderPanel>
      <p className="mt-3 text-xs text-warning">{t("images.notProof")}</p>
    </PageSection>
  );
}
