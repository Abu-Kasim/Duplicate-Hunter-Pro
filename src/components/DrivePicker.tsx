import type { TranslationKey } from "../i18n";
import { useI18n } from "../i18n";
import type { DriveInfo, DriveType } from "../types/scan";
import { Badge } from "./Badge";
import { Button } from "./Button";
import { Panel } from "./Panel";

const DRIVE_TYPE_LABEL_KEYS: Record<DriveType, TranslationKey> = {
  fixed: "drive.fixed",
  removable: "drive.removable",
  network: "drive.network",
  cdrom: "drive.cdrom",
  ramdisk: "drive.ramdisk",
  unknown: "drive.unknown",
};

interface DrivePickerProps {
  drives: DriveInfo[];
  onAdd: (root: string) => void;
  onClose: () => void;
}

/** Inline drive chooser. A drive is only added when the user clicks Add. */
export function DrivePicker({ drives, onAdd, onClose }: DrivePickerProps) {
  const { t } = useI18n();

  return (
    <Panel title={t("scan.drivePickerTitle")}>
      {drives.length === 0 ? (
        <p className="text-xs text-text-muted">{t("scan.drivePickerEmpty")}</p>
      ) : (
        <ul className="space-y-1.5">
          {drives.map((drive) => (
            <li
              key={drive.root}
              className="flex items-center justify-between gap-3 rounded-lg border border-border-subtle bg-surface-2/50 px-3 py-2"
            >
              <div className="flex min-w-0 items-center gap-3">
                <span dir="ltr" className="font-mono text-xs text-text-secondary">
                  {drive.root}
                </span>
                <Badge>{t(DRIVE_TYPE_LABEL_KEYS[drive.driveType])}</Badge>
              </div>
              <Button onClick={() => onAdd(drive.root)}>{t("scan.driveAdd")}</Button>
            </li>
          ))}
        </ul>
      )}
      <div className="mt-3 flex justify-end">
        <Button onClick={onClose}>{t("common.close")}</Button>
      </div>
    </Panel>
  );
}
