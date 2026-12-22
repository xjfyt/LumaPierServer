import { useLayoutEffect, useRef } from "react";

// Fade a single surface without translating sticky headers, moving click
// targets, or waiting for an outgoing page. Polling never changes the key.
export function revealView(surface: HTMLElement) {
  if (!surface.animate || document.documentElement.hasAttribute("data-keyboard")) return;
  const motion = window.matchMedia("(prefers-reduced-motion: no-preference)");
  if (!motion.matches) return;

  const animation = surface.animate(
    [{ opacity: 0.65 }, { opacity: 1 }],
    { duration: 165, easing: "cubic-bezier(.2,.7,.25,1)" },
  );
  const stop = () => {
    motion.removeEventListener("change", stop);
    document.removeEventListener("keydown", stop, { capture: true });
    animation.cancel();
  };
  motion.addEventListener("change", stop);
  document.addEventListener("keydown", stop, { capture: true });
  animation.onfinish = stop;
  return stop;
}

// Nested switches skip their first paint so they don't compound a page fade.
export function useViewEntrance(key: string | boolean, onMount = false) {
  const ref = useRef<HTMLDivElement>(null);
  const previous = useRef(key);
  useLayoutEffect(() => {
    const changed = previous.current !== key;
    previous.current = key;
    if (ref.current && (onMount || changed)) return revealView(ref.current);
  }, [key, onMount]);
  return ref;
}
