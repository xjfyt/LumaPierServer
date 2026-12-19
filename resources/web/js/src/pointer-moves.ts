// Keep ordinary 60/120 Hz input immediate. A faster mouse can still send 250
// positions per second without a layout read and a message for every sample.
const HOVER_INTERVAL_MS = 4;

export function createPointerMoves(send: (event: PointerEvent) => void) {
  let pending: PointerEvent | undefined;
  let timer: number | undefined;
  let nextAt = 0;

  function cancel() {
    if (timer !== undefined) window.clearTimeout(timer);
    timer = undefined;
    pending = undefined;
    nextAt = 0;
  }

  function flush() {
    const event = pending;
    cancel();
    if (event) send(event);
  }

  function dispatch(now = performance.now()) {
    flush();
    nextAt = now + HOVER_INTERVAL_MS;
  }

  function move(event: PointerEvent) {
    // Only an unmodified absolute mouse position can supersede the last one.
    if (event.pointerType !== "mouse" || event.buttons !== 0 || !event.isPrimary ||
        event.altKey || event.ctrlKey || event.shiftKey || event.metaKey || document.pointerLockElement) {
      flush();
      send(event);
      return;
    }
    if (pending && pending.pointerId !== event.pointerId) flush();
    pending = event;
    const now = performance.now();
    if (now >= nextAt) dispatch(now);
    else if (timer === undefined) timer = window.setTimeout(dispatch, Math.ceil(nextAt - now));
  }

  return { move, flush, cancel };
}
