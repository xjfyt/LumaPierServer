import { afterEach, expect, it, vi } from "vitest";
import { revealView } from "./useViewEntrance";

function fixture(keyboard = false, allowed = true) {
  const media = Object.assign(new EventTarget(), { matches: allowed });
  const document = Object.assign(new EventTarget(), {
    documentElement: { hasAttribute: (name: string) => name === "data-keyboard" && keyboard },
  });
  vi.stubGlobal("document", document);
  vi.stubGlobal("window", { matchMedia: () => media });
  const animation = { cancel: vi.fn(), onfinish: null as null | (() => void) };
  const animate = vi.fn(() => animation);
  const stop = revealView({ animate } as unknown as HTMLElement);
  return { media, document, animation, animate, stop };
}

afterEach(() => { vi.unstubAllGlobals(); });

it("keeps keyboard navigation and reduced motion immediate", () => {
  expect(fixture(true).animate).not.toHaveBeenCalled();
  expect(fixture(false, false).animate).not.toHaveBeenCalled();
  expect(revealView({} as HTMLElement)).toBeUndefined();
});

it.each(["keyboard", "motion", "unmount", "finish"])("releases the view on %s", (reason) => {
  const { media, document, animation, animate, stop } = fixture();
  expect(animate).toHaveBeenCalledOnce();
  if (reason === "keyboard") document.dispatchEvent(new Event("keydown"));
  if (reason === "motion") media.dispatchEvent(new Event("change"));
  if (reason === "unmount") stop?.();
  if (reason === "finish") animation.onfinish?.();
  media.dispatchEvent(new Event("change"));
  document.dispatchEvent(new Event("keydown"));
  expect(animation.cancel).toHaveBeenCalledOnce();
});
