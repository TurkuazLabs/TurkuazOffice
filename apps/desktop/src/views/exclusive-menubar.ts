// Dosya Yolu: REPO_ROOT/apps/desktop/src/views/exclusive-menubar.ts
// Amac: Writer ve Sheet native details menulerinde tek popup davranisini korur
// Modul - FileType: View - TypeScript
// Version: 0.13.0
// Aciklama: Dis tiklama, komut secimi ve Escape ile menu kapatma; IME ve klavye odagini korur
// Bagimli Oldugu Katman: View -> Config

import { onCleanup, onMount } from "solid-js";

import { KEYBOARD_KEYS } from "../config/keyboard";

export function createExclusiveMenubar(
  getRoot: () => HTMLElement,
  menuClass: "writer-menu" | "sheet-menu",
): { readonly onMenuClick: (event: MouseEvent) => void } {
  const openSelector = `details.${menuClass}[open]`;
  const closeMenus = (): void => {
    for (const menu of getRoot().querySelectorAll<HTMLDetailsElement>(openSelector)) {
      menu.open = false;
    }
  };

  const onMenuClick = (event: MouseEvent): void => {
    if (!(event.target instanceof Element)) return;
    const root = getRoot();
    const summary = event.target.closest("summary");
    const menu = summary?.parentElement;
    if (menu instanceof HTMLDetailsElement && menu.classList.contains(menuClass) && root.contains(menu)) {
      event.preventDefault();
      const shouldOpen = !menu.open;
      closeMenus();
      menu.open = shouldOpen;
      return;
    }
    if (event.target.closest(`.${menuClass}__popup button`)) {
      closeMenus();
    }
  };

  const onOutsidePointer = (event: PointerEvent): void => {
    if (event.target instanceof Node && !getRoot().contains(event.target)) closeMenus();
  };

  const onEscape = (event: KeyboardEvent): void => {
    if (event.key.toLowerCase() !== KEYBOARD_KEYS.escape || event.isComposing) return;
    const root = getRoot();
    const open = root.querySelector<HTMLDetailsElement>(openSelector);
    if (open === null) return;
    const focusWasInside = root.contains(document.activeElement);
    closeMenus();
    if (focusWasInside) open.querySelector<HTMLElement>("summary")?.focus();
    event.preventDefault();
    event.stopPropagation();
  };

  onMount(() => {
    document.addEventListener("pointerdown", onOutsidePointer, true);
    document.addEventListener("keydown", onEscape, true);
  });
  onCleanup(() => {
    document.removeEventListener("pointerdown", onOutsidePointer, true);
    document.removeEventListener("keydown", onEscape, true);
  });

  return { onMenuClick };
}
