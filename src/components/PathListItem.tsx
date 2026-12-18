interface PathListItemProps {
  path: string;
  actionLabel: string;
  onAction: () => void;
}

/**
 * One full path with a remove action.
 * The path itself is rendered left-to-right even in RTL layouts.
 */
export function PathListItem({ path, actionLabel, onAction }: PathListItemProps) {
  return (
    <li className="flex items-center gap-3 rounded-lg border border-border-subtle bg-surface-2/50 px-3 py-2">
      <span
        dir="ltr"
        title={path}
        className="min-w-0 flex-1 truncate text-start font-mono text-xs text-text-secondary"
      >
        {path}
      </span>
      <button
        type="button"
        onClick={onAction}
        className="shrink-0 rounded-md px-2 py-1 text-[11px] text-text-muted transition-colors hover:bg-surface-3 hover:text-danger"
      >
        {actionLabel}
      </button>
    </li>
  );
}
