import { Fragment, useEffect, useId, useMemo, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { Dialog } from "@cloudflare/kumo/components/dialog";
import {
  ArrowBendDownLeft, ArrowUpRight, MagnifyingGlass, MagnifyingGlassMinus,
  Monitor, SquaresFour, Star, X,
} from "@phosphor-icons/react";
import { searchConsole, type SearchSection } from "../lib/consoleSearch";
import { dialogPanelClass } from "./DialogLayout";

export function ConsoleSearch({ sections, disabled }: { sections: SearchSection[]; disabled?: boolean }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const location = useLocation();
  const navigate = useNavigate();
  const mac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);
  const shortcut = mac ? "⌘ K" : "Ctrl K";

  useEffect(() => setOpen(false), [location.key, disabled]);
  useEffect(() => {
    if (disabled) return;
    const shortcutHandler = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.repeat || event.altKey || event.shiftKey ||
          !(event.ctrlKey || event.metaKey) || (event.key.toLowerCase() !== "k" && event.code !== "KeyK")) return;
      if (!open) {
        if (event.target instanceof HTMLElement && (event.target.isContentEditable ||
            event.target.closest('input, textarea, select, [role="textbox"], [role="combobox"]'))) return;
        if (document.querySelector('dialog[open], [role="dialog"]:not([hidden], #console-toast-layer *), [role="alertdialog"]:not([hidden])')) return;
      }
      event.preventDefault();
      if (!open) trigger.current?.click();
    };
    window.addEventListener("keydown", shortcutHandler);
    return () => window.removeEventListener("keydown", shortcutHandler);
  }, [disabled, open]);

  return (
    <Dialog.Root open={open && !disabled} onOpenChange={setOpen}>
      <Dialog.Trigger render={
        <button type="button" ref={trigger} disabled={disabled} aria-label={t("consoleSearch")}
          aria-keyshortcuts="Control+k Meta+k" title={`${t("consoleSearch")} (${shortcut})`}
          className="console-search-trigger inline-flex size-11 items-center justify-center gap-2 rounded-lg text-sm transition-colors hover:bg-kumo-tint md:size-9 xl:w-52 xl:border xl:border-kumo-line xl:bg-kumo-recessed xl:px-3" />
      }>
        <MagnifyingGlass size={17} aria-hidden />
        <span className="hidden flex-1 truncate text-left text-kumo-subtle xl:block">{t("consoleSearch")}</span>
        <kbd className="hidden rounded border border-kumo-line bg-kumo-base px-1.5 font-sans text-xs text-kumo-subtle xl:block">{shortcut}</kbd>
      </Dialog.Trigger>
      <Dialog className={`${dialogPanelClass} h-[min(30rem,78dvh)] bg-kumo-base`}>
        <Dialog.Title className="sr-only">{t("consoleSearch")}</Dialog.Title>
        <SearchPanel sections={sections} go={(to) => {
          setOpen(false);
          navigate(to);
        }} />
      </Dialog>
    </Dialog.Root>
  );
}

function SearchPanel({ sections, go }: { sections: SearchSection[]; go: (to: string) => void }) {
  const { t } = useTranslation();
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const listId = useId();
  const composing = useRef(false);
  const devices = sections.some(({ items }) => items.some(({ to }) => to === "/peers"));
  const placeholder = t(devices ? "consoleSearchAll" : "consoleSearchPages");
  const hits = useMemo(() => searchConsole(sections, query, t), [sections, query, t]);
  const selected = hits[index] ? index : 0;
  const active = hits[selected];

  useEffect(() => {
    const list = document.getElementById(listId);
    if (list) list.scrollTop = 0;
  }, [query, listId]);

  return (
    <>
      <div className="flex shrink-0 items-center gap-2 border-b border-kumo-line py-2 pl-4 pr-2">
        <MagnifyingGlass className="shrink-0 text-kumo-brand" size={20} aria-hidden />
        <input autoFocus autoComplete="off" autoCapitalize="none" spellCheck={false} maxLength={128}
          className="min-w-0 flex-1 rounded-md bg-transparent px-1 py-2 text-base placeholder:text-kumo-placeholder"
          role="combobox" aria-autocomplete="list" aria-label={placeholder} placeholder={placeholder}
          aria-expanded="true" aria-controls={listId} aria-activedescendant={active ? `${listId}-${selected}` : undefined}
          value={query} onChange={(event) => { setQuery(event.target.value); setIndex(0); }}
          onCompositionStart={() => { composing.current = true; }}
          onCompositionEnd={() => { composing.current = false; }}
          onKeyDown={(event) => {
            if (composing.current || event.nativeEvent.isComposing || event.keyCode === 229) {
              event.stopPropagation();
              return;
            }
            if (!active) return;
            if (event.key === "Enter") {
              event.preventDefault();
              go(active.to);
            } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
              event.preventDefault();
              const next = (selected + (event.key === "ArrowDown" ? 1 : -1) + hits.length) % hits.length;
              setIndex(next);
              document.getElementById(`${listId}-${next}`)?.scrollIntoView({ block: "nearest" });
            }
          }} />
        <Dialog.Close aria-label={t("close")} className="grid size-11 shrink-0 place-items-center rounded-lg text-kumo-subtle hover:bg-kumo-tint sm:size-9">
          <X size={18} aria-hidden />
        </Dialog.Close>
      </div>
      <div id={listId} role="listbox" aria-label={t("consoleSearch")}
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain p-2">
        {hits.map((item, i) => {
          const Icon = item.id ? Monitor : item.key === "deviceWall" ? SquaresFour : item.key === "deviceWatchWall" ? Star : ArrowUpRight;
          return (
            <Fragment key={item.to}>
              {hits[i - 1]?.group !== item.group && (
                <div aria-hidden className="px-3 pb-1 pt-2.5 text-xs font-medium text-kumo-subtle">{item.group}</div>
              )}
              <button type="button" role="option" aria-selected={i === selected} id={`${listId}-${i}`} tabIndex={-1}
                onPointerMove={(event) => { if (event.pointerType === "mouse") setIndex(i); }}
                onMouseDown={(event) => event.preventDefault()} onClick={() => go(item.to)}
                className="flex min-h-11 w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-sm aria-selected:bg-kumo-tint aria-selected:font-medium aria-selected:text-kumo-brand sm:min-h-10">
                <Icon size={17} className="shrink-0" aria-hidden />
                <span className="sr-only">{item.group} · </span>
                <span className="min-w-0 wrap-anywhere">{item.title}{item.id && <strong className="ml-2 font-mono">{item.id}</strong>}</span>
                {i === selected && <ArrowBendDownLeft size={17} className="ml-auto shrink-0" aria-hidden />}
              </button>
            </Fragment>
          );
        })}
        {!active && (
          <div role="status" className="flex h-full flex-col items-center justify-center gap-3 text-sm text-kumo-subtle">
            <MagnifyingGlassMinus size={28} aria-hidden />{t("consoleSearchEmpty")}
          </div>
        )}
      </div>
      <Dialog.Description className={`${devices ? "flex" : "hidden sm:flex"} shrink-0 flex-wrap items-center gap-x-4 gap-y-1 border-t border-kumo-line bg-kumo-recessed px-4 py-2.5 text-xs text-kumo-subtle`}>
        <span className="hidden sm:block">↑ ↓ {t("consoleSearchMove")}</span>
        <span className="hidden sm:block">↵ {t("consoleSearchOpen")}</span>
        {devices && <span className="sm:ml-auto">{t("consoleSearchCustom")}</span>}
      </Dialog.Description>
    </>
  );
}
