// Dosya Yolu: REPO_ROOT/apps/desktop/src/views/suite-quick-actions.tsx
// Amac: Office modulleri icin ortak dar hizli islem panelini render eder
// Modul - FileType: View - TSX
// Version: 0.13.0
// Aciklama: Gercek controller komutlari, erisilebilir etiketler ve tema tokenlari ile tek sutunlu aksiyon paneli
// Bagimli Oldugu Katman: View -> Language

import { For } from "solid-js";

import type { DesktopLabelKey } from "../language/labels";
import type { LanguageService } from "../language/language-service";

type QuickActionIcon = "new" | "open" | "save" | "saveAs" | "preview" | "print" | "pdf" | "undo" | "redo" | "find";

export interface SuiteQuickAction {
  readonly icon: QuickActionIcon;
  readonly label: DesktopLabelKey;
  readonly shortcut?: string;
  readonly shortcutHint?: string;
  readonly disabled?: () => boolean;
  readonly onAction?: () => void;
  readonly unavailableReason?: DesktopLabelKey;
}

const ICON_PATHS: Readonly<Record<QuickActionIcon, string>> = {
  new: "M14 3H6v18h12V7zM14 3v5h4M12 11v6M9 14h6",
  open: "M3 7h7l2 2h9l-2 10H4zM4 7V5h6l2 2",
  save: "M5 3h12l2 2v16H5zM8 3v6h8V3M8 15h8v6H8z",
  saveAs: "M5 3h12l2 2v7M5 3v18h8M8 3v6h8V3M8 15h4v6H8zM14 20l1-4 5-5 3 3-5 5z",
  preview: "M6 3h8l4 4v4M14 3v5h4M6 3v18h8M9 11h4M9 14h2M20 21l-3-3M18 15a3 3 0 1 1-6 0 3 3 0 1 1 6 0",
  print: "M7 8V3h10v5M7 17H4v-7h16v7h-3M7 14h10v7H7zM17 12h1",
  pdf: "M6 3h9l4 4v5M15 3v5h4M6 3v18h9M9 12h4M9 16h3M15 17h7M19 14l3 3-3 3",
  undo: "M9 7 4 12l5 5M5 12h8a6 6 0 0 1 6 6",
  redo: "m15 7 5 5-5 5M19 12h-8a6 6 0 0 0-6 6",
  find: "M16 16l5 5M18 11a7 7 0 1 1-14 0 7 7 0 1 1 14 0",
};

interface SuiteQuickActionsProps {
  readonly language: LanguageService;
  readonly groups: readonly (readonly SuiteQuickAction[])[];
}

export function SuiteQuickActions(props: SuiteQuickActionsProps) {
  return (
    <nav class="suite-quick-actions" aria-label={props.language.text("quickActions")}>
      <For each={props.groups}>
        {(group) => (
          <div class="suite-quick-actions__group">
            <For each={group}>
              {(action) => {
                const label = () => props.language.text(action.label);
                const title = () => [
                  label(),
                  action.shortcutHint,
                  action.unavailableReason === undefined
                    ? undefined : props.language.text(action.unavailableReason),
                ].filter(Boolean).join(" — ");
                return (
                  <button
                    type="button"
                    class="suite-quick-actions__button"
                    data-quick-action={action.icon}
                    title={title()}
                    aria-label={label()}
                    aria-keyshortcuts={action.shortcut}
                    disabled={action.onAction === undefined || action.disabled?.() === true}
                    onClick={() => action.onAction?.()}
                  >
                    <svg viewBox="0 0 24 24" aria-hidden="true">
                      <path d={ICON_PATHS[action.icon]} />
                    </svg>
                  </button>
                );
              }}
            </For>
          </div>
        )}
      </For>
    </nav>
  );
}
