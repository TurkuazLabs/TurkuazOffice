// Dosya Yolu: REPO_ROOT/apps/desktop/src/views/theme-settings.tsx
// Amac: Office gorunum ayari, manuel ve otomatik tema kontrolleri
// Modul - FileType: View - TSX
// Version: 0.13.1
// Aciklama: Secim, saat araligi, sistem fallback, kalicilik ve yalniz gorunum reset arayuzu
// Bagimli Oldugu Katman: View -> Service -> Language

import { createSignal, For, onCleanup, onMount, Show } from "solid-js";
import { THEME_METHODS, THEME_SELECTIONS, type ThemePreference, type ThemeSelection, type ThemeMethod } from "../config/theme";
import type { DesktopLabelKey } from "../language/labels";
import type { LanguageService } from "../language/language-service";
import type { ThemePreferenceService } from "../services/theme-preference.service";

const THEME_LABELS: Readonly<Record<ThemeSelection, DesktopLabelKey>> = {
  auto: "themeAuto", light: "themeLight", dark: "themeDark", turkuaz: "themeTurkuaz",
};
const METHOD_LABELS: Readonly<Record<ThemeMethod, DesktopLabelKey>> = { time: "themeTime", system: "themeSystem" };
export function ThemeSettings(props: { readonly service: ThemePreferenceService; readonly language: LanguageService }) {
  let root!: HTMLDetailsElement;
  const [draft, setDraft] = createSignal<ThemePreference>({...props.service.preference()});
  const [invalid, setInvalid] = createSignal(false);
  const edit = (value: Partial<ThemePreference>) => { setDraft(current => ({...current, ...value})); setInvalid(false); };
  const show = (event: Event) => {
    if ((event.currentTarget as HTMLDetailsElement).open) {
      setDraft({...props.service.preference()}); setInvalid(false);
    }
  };
  const outside = (event: PointerEvent) => {
    if (event.target instanceof Node && !root.contains(event.target)) root.open = false;
  };
  const escape = (event: KeyboardEvent) => {
    if (!root.open || event.key !== "Escape" || event.isComposing) return;
    const inside = root.contains(document.activeElement);
    root.open = false;
    if (inside) root.querySelector("summary")?.focus();
    event.preventDefault();
    event.stopPropagation();
  };
  onMount(() => {
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", escape, true);
  });
  onCleanup(() => {
    document.removeEventListener("pointerdown", outside, true);
    document.removeEventListener("keydown", escape, true);
  });
  return (
    <details ref={root} class="theme-settings" onToggle={show}>
      <summary>{props.language.text("themeSettings")}</summary>
      <form class="theme-settings__panel" onSubmit={(event) => {
        event.preventDefault();
        setInvalid(!props.service.update(draft()));
      }}>
        <label>
          <span>{props.language.text("themeSettings")}</span>
          <select value={draft().selection} onChange={event => edit({selection: event.currentTarget.value as ThemeSelection})}>
            <For each={THEME_SELECTIONS}>{value => <option value={value}>{props.language.text(THEME_LABELS[value])}</option>}</For>
          </select>
        </label>
        <Show when={draft().selection === "auto"}>
          <label>
            <span>{props.language.text("themeMethod")}</span>
            <select value={draft().method} onChange={event => edit({method: event.currentTarget.value as ThemeMethod})}>
              <For each={THEME_METHODS.filter(method => method !== "system" || props.service.systemAvailable() || draft().method === "system")}>{value => <option value={value}>{props.language.text(METHOD_LABELS[value])}</option>}</For>
            </select>
          </label>
          <label><span>{props.language.text("themeLightStart")}</span><input type="time" value={draft().lightStart} onInput={event => edit({lightStart: event.currentTarget.value})} /></label>
          <label><span>{props.language.text("themeDarkStart")}</span><input type="time" value={draft().darkStart} onInput={event => edit({darkStart: event.currentTarget.value})} /></label>
          <Show when={props.service.resolution().fallback}><span role="status">{props.language.text("themeSystemFallback")}</span></Show>
        </Show>
        <Show when={invalid()}><span role="alert">{props.language.text("themeInvalid")}</span></Show>
        <Show when={!props.service.persisted()}><span role="status">{props.language.text("themeStorageFailed")}</span></Show>
        <div class="theme-settings__actions">
          <button type="submit">{props.language.text("themeApply")}</button>
          <button type="button" onClick={() => { props.service.reset(); setDraft({...props.service.preference()}); setInvalid(false); }}>{props.language.text("themeReset")}</button>
        </div>
      </form>
    </details>
  );
}
