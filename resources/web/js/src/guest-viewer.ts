import Connection from "./connection";
import { guestLaunch, guestMode, webLaunch, webViewer } from "./guest";
import type { DisplayInfo } from "./message";
import { createPointerMoves } from "./pointer-moves";

const en = {
  title: "Guest remote desktop",
  remote: "Remote desktop",
  back: "Return to Web client",
  missing: "Choose a device to start a new session.",
  failed: "Unable to connect. Check the ID and your access to the device.",
  offline: "The remote device is offline.",
  stopped: "The administrator ended this session.",
  viewOnly: "View only",
  exit: "Exit full screen",
  disconnect: "Disconnect",
  fullscreen: "Full screen",
  display: "Display",
  password: "Device password",
  submit: "Connect",
  canvas: "Remote screen",
  inputText: "Send text to device",
  localIme: "Local IME",
  imeHint: "Switch languages locally. Only confirmed text is sent.",
  connecting: "Connecting to the device…",
  approval: "Enter the device password or wait for approval.",
  wrongPassword: "That password did not work. Try again.",
  active: "Connected",
  waiting: "Waiting for the first frame…",
  slow: "No image yet. Check screen sharing on the remote device.",
  switchTimeout: "Display change not confirmed. Refreshing the last confirmed display…",
  videoError: "Video could not start. Reopen the session in a supported browser.",
  waitTime: "Wait for video",
  drawTime: "Receive to draw",
  closed: "Session ended",
  unavailable: "The guest session is unavailable. Reopen the link or ask for a new one.",
};
const zh = {
  title: "访客远程桌面",
  remote: "远程桌面",
  back: "返回网页远控",
  missing: "请选择设备，重新发起连接。",
  failed: "连接未成功，请检查设备 ID 和访问权限。",
  offline: "远程设备不在线。",
  stopped: "管理员已结束本次会话。",
  viewOnly: "仅查看",
  exit: "退出全屏",
  disconnect: "断开连接",
  fullscreen: "全屏",
  display: "显示器",
  password: "设备密码",
  submit: "连接",
  canvas: "远程画面",
  inputText: "向设备输入文字",
  localIme: "本机输入法",
  imeHint: "在本机用 Shift 切换中英文，选词后自动发送",
  connecting: "正在连接设备…",
  approval: "请输入设备密码，或等待设备上的人员批准。",
  wrongPassword: "密码不正确，请重试。",
  active: "已连接",
  waiting: "正在等待首帧…",
  slow: "尚未显示画面，请检查被控端是否允许共享屏幕。",
  switchTimeout: "切屏未获确认，正在刷新上次确认的显示器…",
  videoError: "画面加载失败，请使用支持的浏览器重新连接。",
  waitTime: "等待视频",
  drawTime: "收帧到绘制",
  closed: "会话已结束",
  unavailable: "访客会话不可用。请重新打开访客链接，或联系管理员获取新链接。",
};
const ru = {
  title: "Гостевой удалённый рабочий стол",
  remote: "Удалённый рабочий стол",
  back: "Вернуться в веб-клиент",
  missing: "Выберите устройство для нового подключения.",
  failed: "Нет подключения. Проверьте ID и права доступа к устройству.",
  offline: "Устройство не в сети.",
  stopped: "Администратор завершил сеанс.",
  viewOnly: "Только просмотр",
  exit: "Выйти из полноэкранного режима",
  disconnect: "Отключиться",
  fullscreen: "На весь экран",
  display: "Экран",
  password: "Пароль устройства",
  submit: "Подключиться",
  canvas: "Удалённый экран",
  inputText: "Отправить текст на устройство",
  localIme: "Локальный ввод",
  imeHint: "Переключайте язык локально. Отправляется только готовый текст.",
  connecting: "Подключение к устройству…",
  approval: "Введите пароль устройства или дождитесь подтверждения.",
  wrongPassword: "Пароль не подошёл. Попробуйте снова.",
  active: "Подключено",
  waiting: "Ожидание первого кадра…",
  slow: "Нет изображения. Проверьте разрешение на показ экрана на удалённом устройстве.",
  switchTimeout: "Смена экрана не подтверждена. Обновляем последний подтверждённый экран…",
  videoError: "Не удалось запустить видео. Откройте сеанс в поддерживаемом браузере.",
  waitTime: "Ожидание видео",
  drawTime: "От приёма до вывода",
  closed: "Сеанс завершён",
  unavailable: "Гостевой сеанс недоступен. Откройте ссылку снова или запросите новую.",
};

type CopyKey = keyof typeof en;
type GuestWindow = Window & {
  onGlobalEvent?: (event: string) => void;
  init?: () => Promise<void>;
  YUVCanvas: {
    attach(canvas: HTMLCanvasElement, options?: { webGL: boolean }): { drawFrame(frame: unknown): void };
  };
};

const controlKeys: Record<string, string> = {
  ArrowLeft: "LeftArrow",
  ArrowRight: "RightArrow",
  ArrowUp: "UpArrow",
  ArrowDown: "DownArrow",
  Enter: "Return",
  Escape: "Escape",
  Backspace: "Backspace",
  Delete: "Delete",
  Home: "Home",
  End: "End",
  PageUp: "PageUp",
  PageDown: "PageDown",
  Insert: "Insert",
  Alt: "Alt",
  Control: "Control",
  Shift: "Shift",
  Meta: "Meta",
};

function copy() {
  const lang = String(webLaunch?.lang || (webViewer && localStorage.getItem("lumapier.language")) || navigator.language || "").toLowerCase();
  if (lang.startsWith("zh")) return zh;
  return lang.startsWith("ru") ? ru : en;
}

function recordDevice(name = "", platform = "") {
  if (!webLaunch) return;
  try {
    const key = "lumapier.recent." + webLaunch.owner;
    const list = JSON.parse(localStorage.getItem(key) || "[]");
    const device = { id: webLaunch.id, name, platform, time: Date.now() };
    const prior = Array.isArray(list) ? list.filter((item) => item && item.id !== device.id) : [];
    localStorage.setItem(key, JSON.stringify([device, ...prior.slice(0, 8)]));
  } catch {
    // History is optional, including when browser storage is full.
  }
}

function startViewer(root: HTMLElement) {
  const text = copy();
  const browser = window as unknown as GuestWindow;
  const peer = root.querySelector<HTMLElement>("#guest-peer")!;
  const status = root.querySelector<HTMLElement>("#guest-status")!;
  const timing = root.querySelector<HTMLElement>("#guest-timing");
  const disconnect = root.querySelector<HTMLButtonElement>("#guest-disconnect")!;
  const fullscreen = root.querySelector<HTMLButtonElement>("#guest-fullscreen")!;
  const display = root.querySelector<HTMLSelectElement>("#guest-display")!;
  const displayField = root.querySelector<HTMLElement>("#guest-display-field")!;
  const passwordForm = root.querySelector<HTMLFormElement>("#guest-password-form")!;
  const password = root.querySelector<HTMLInputElement>("#guest-password")!;
  const canvas = root.querySelector<HTMLCanvasElement>("#guest-canvas")!;
  const textInput = root.querySelector<HTMLTextAreaElement>("#guest-text-input");
  const ime = root.querySelector<HTMLButtonElement>("#guest-ime");

  const note = root.querySelector<HTMLElement>("#guest-note")!;
  const viewOnly = webLaunch?.viewOnly === true;
  const title = viewOnly ? text.viewOnly : webViewer ? text.remote : text.title;
  const target = guestMode ? guestLaunch?.peer_id : webLaunch?.id;
  if (webViewer) {
    const appearance = localStorage.getItem("lumapier.appearance");
    if (appearance === "dark" || appearance === "light") document.documentElement.style.colorScheme = appearance;
  }
  document.title = title + " · LumaPier";
  document.documentElement.lang = text === zh ? "zh-CN" : text === ru ? "ru" : "en";
  root.querySelectorAll<HTMLElement>("[data-guest-label]").forEach((element) => {
    const key = element.dataset.guestLabel as CopyKey;
    if (element instanceof HTMLCanvasElement) {
      element.setAttribute("aria-label", text[key]);
    } else {
      element.textContent = key === "title" ? title : text[key];
    }
  });
  const show = (key: CopyKey, tone = "neutral") => {
    status.textContent = text[key];
    status.dataset.tone = tone;
  };
  const finish = (key: CopyKey) => {
    disconnect.hidden = true;
    fullscreen.hidden = true;
    canvas.hidden = true;
    note.hidden = false;
    note.querySelector("strong")!.textContent = text[key];
    note.querySelector("a")!.hidden = !webViewer;
    show("closed", key === "closed" || key === "stopped" ? "neutral" : "error");
  };
  if (!target) {
    finish(webViewer ? "missing" : "unavailable");
    return;
  }

  const connection = new Connection();
  let context: CanvasRenderingContext2D | null = null;
  let video: ReturnType<GuestWindow["YUVCanvas"]["attach"]> | undefined;
  const pressed = new Map<string, string>();
  const pointers = new Map<number, { button: number; x: number; y: number }>();
  let composing = false;
  let pendingComposition = "";
  let commitTimer: number | undefined;
  let localIme = false;
  let displays: DisplayInfo[] = [];
  let screen = 0;
  let requestedScreen: number | undefined;
  let waitingSince: number | undefined;
  let slowTimer: number | undefined;
  let recorded = false;
  let active = false;
  let ended = false;
  let keyboard = !viewOnly;
  let clipboard = !viewOnly;
  const moves = createPointerMoves(event => pointer(event, 0));

  peer.textContent = target;
  fullscreen.hidden = !document.fullscreenEnabled;
  disconnect.disabled = false;
  show("connecting");
  note.hidden = false;
  note.querySelector("strong")!.textContent = text.connecting;
  note.dataset.pending = "true";

  function releasePointer(id: number, release: boolean) {
    const held = pointers.get(id);
    if (!held) return;
    pointers.delete(id);
    if (release && active && keyboard) connection.inputMouse(2 | (held.button << 3), held.x, held.y);
    if (canvas.hasPointerCapture?.(id)) canvas.releasePointerCapture(id);
  }

  function clearText() {
    composing = false;
    if (textInput) textInput.value = "";
  }

  function textReady() {
    return active && keyboard && textInput && !textInput.hidden && document.activeElement === textInput;
  }

  function flushComposition() {
    if (commitTimer === undefined) return;
    window.clearTimeout(commitTimer);
    commitTimer = undefined;
    const value = pendingComposition;
    pendingComposition = "";
    if (value && textReady()) {
      moves.flush();
      connection.inputString(value);
    }
  }

  function resetInput(release: boolean) {
    moves.cancel();
    window.clearTimeout(commitTimer);
    commitTimer = undefined;
    pendingComposition = "";
    clearText();
    // Release before a local transition. A permission notice or remote close
    // can only clear local state, never send input on the old authorization.
    for (const id of pointers.keys()) releasePointer(id, release);
    if (release && active && keyboard) {
      for (const name of pressed.values()) connection.inputKey(name, false, false, false, false, false, false);
    }
    pressed.clear();
  }

  function end(key: CopyKey, release = false) {
    if (ended) return;
    resetInput(release);
    ended = true;
    active = false;
    window.clearTimeout(slowTimer);
    if (timing) timing.hidden = true;
    connection.close();
    password.value = "";
    passwordForm.hidden = true;
    canvas.hidden = true;
    displayField.hidden = true;
    if (ime) ime.hidden = true;
    if (textInput) textInput.hidden = true;
    delete note.dataset.pending;
    finish(key === "unavailable" && webViewer ? "failed" : key);
    if (document.fullscreenElement === root) void document.exitFullscreen().catch(() => {});
  }

  function updateInput() {
    if (!keyboard) resetInput(false);
    if (!active) return;
    const touch = matchMedia("(pointer: coarse)").matches;
    if (ime) {
      ime.hidden = !keyboard || !textInput || touch;
      ime.ariaPressed = String(localIme);
      ime.title = text.imeHint;
    }
    if (textInput) {
      textInput.hidden = !keyboard || (!touch && !localIme);
      textInput.placeholder = localIme ? text.imeHint : "";
    }
    canvas.tabIndex = localIme && keyboard ? -1 : 0;
    show(keyboard ? "active" : "viewOnly", keyboard ? "success" : "warning");
  }

  function focusInput() {
    const target = localIme && textInput && !textInput.hidden ? textInput : canvas;
    target.focus({ preventScroll: true });
  }

  ime?.addEventListener("click", () => {
    if (!active || !keyboard || ime.hidden) return;
    resetInput(true);
    localIme = !localIme;
    updateInput();
    focusInput();
  });

  function waitForFrame() {
    resetInput(true);
    active = false;
    canvas.hidden = true;
    if (ime) ime.hidden = true;
    if (textInput) textInput.hidden = true;
    if (timing) timing.hidden = true;
    waitingSince = performance.now();
    show("waiting");
    note.hidden = false;
    note.querySelector("strong")!.textContent = text.waiting;
    window.clearTimeout(slowTimer);
    slowTimer = window.setTimeout(() => {
      if (ended || active) return;
      if (requestedScreen !== undefined) {
        // A missing or already-selected display can be ignored without a reply.
        // Drop in-flight decodes and keep input disabled until the next draw.
        requestedScreen = undefined;
        display.value = String(screen);
        note.querySelector("strong")!.textContent = text.switchTimeout;
        void connection.loadVideoDecoder();
      } else {
        note.querySelector("strong")!.textContent = text.slow;
      }
      connection.refresh();
    }, 6000);
  }

  browser.onGlobalEvent = (raw) => {
    if (ended) return;
    const event = JSON.parse(raw) as Record<string, string>;
    if (event.name === "peer_info") {
      moves.cancel();
      displays = JSON.parse(event.displays || "[]") as DisplayInfo[];
      screen = Number(event.current_display) || 0;
      display.replaceChildren(...displays.map((item, index) =>
        new Option(item.name ? `${index + 1} · ${item.name}` : String(index + 1), String(index))));
      display.value = String(screen);
      displayField.hidden = displays.length < 2;
      passwordForm.hidden = true;
      password.value = "";
      if (!active && waitingSince === undefined) waitForFrame();
    } else if (event.name === "switch_display") {
      // Retain the latest confirmed geometry even when a newer request is pending.
      screen = Number(event.display);
      if (displays[screen] && Number(event.width) > 0 && Number(event.height) > 0) {
        Object.assign(displays[screen], {
          x: Number(event.x), y: Number(event.y), width: Number(event.width), height: Number(event.height),
        });
      }
      if (requestedScreen !== undefined && requestedScreen !== screen) return;
      if (requestedScreen === undefined) waitForFrame();
      requestedScreen = undefined;
      display.value = String(screen);
    } else if (event.name === "permission") {
      if ("keyboard" in event) keyboard = !viewOnly && event.keyboard === "true";
      if ("clipboard" in event) clipboard = !viewOnly && event.clipboard === "true";
      updateInput();
    } else if (event.name === "connection_ready") {
      show("approval");
    }
  };

  connection.setMsgbox((kind, _, reason) => {
    if (ended) return;
    if (kind === "input-password" || kind === "re-input-password") {
      show(kind === "re-input-password" ? "wrongPassword" : "approval",
        kind === "re-input-password" ? "error" : "neutral");
      note.hidden = true;
      passwordForm.hidden = false;
      password.focus();
    } else if (kind === "error") {
      if (reason === "Closed manually by web console") end("stopped");
      else if (reason === "Video decoder unavailable") end("videoError");
      else if (webViewer && reason === "Remote desktop is offline") end("offline");
      else end(active ? "closed" : "unavailable");
    } else if (kind === "connecting") {
      show("connecting");
    }
  });
  connection.setDraw((frame, receivedAt) => {
    if (ended || requestedScreen !== undefined || (!active && waitingSince === undefined)) return;
    // Acquire a context only after decoding. The same canvas must retain
    // pointer capture and focus if a later native frame requires WASM.
    if (typeof frame === "object" && "nativeFrame" in frame) {
      const image = frame.nativeFrame;
      context ??= canvas.getContext("2d", { alpha: false, desynchronized: true });
      if (!context) throw new Error("Canvas unavailable");
      if (canvas.width !== image.displayWidth) canvas.width = image.displayWidth;
      if (canvas.height !== image.displayHeight) canvas.height = image.displayHeight;
      context.drawImage(image, 0, 0);
    } else {
      video ??= browser.YUVCanvas.attach(canvas, context ? { webGL: false } : undefined);
      video.drawFrame(frame);
    }
    if (active || waitingSince === undefined) return;
    window.clearTimeout(slowTimer);
    if (timing) {
      const wait = Math.max(0, Math.round(receivedAt - waitingSince));
      const draw = Math.max(0, Math.round(performance.now() - receivedAt));
      timing.textContent = `${text.waitTime} ${wait} ms · ${text.drawTime} ${draw} ms`;
      timing.hidden = false;
    }
    waitingSince = undefined;
    if (!recorded) {
      recorded = true;
      recordDevice(connection._peerInfo?.hostname, connection._peerInfo?.platform);
    }
    active = true;
    canvas.hidden = false;
    note.hidden = true;
    updateInput();
    focusInput();
  });

  passwordForm.addEventListener("submit", (event) => {
    event.preventDefault();
    if (!password.value) return;
    passwordForm.hidden = true;
    note.hidden = false;
    connection.login(password.value);
    password.value = "";
  });
  disconnect.addEventListener("click", () => end("closed", true));
  document.addEventListener("fullscreenchange", () => {
    moves.cancel();
    fullscreen.textContent = document.fullscreenElement ? text.exit : text.fullscreen;
  });
  fullscreen.addEventListener("click", () => {
    const transition = document.fullscreenElement ? document.exitFullscreen() : root.requestFullscreen();
    void transition.catch(() => { fullscreen.hidden = true; });
  });
  display.addEventListener("change", () => {
    if (ended) return;
    const next = Number(display.value);
    if (requestedScreen === undefined && next === screen) return;
    requestedScreen = next;
    waitForFrame();
    connection.switchDisplay(requestedScreen);
  });

  function pointer(event: PointerEvent, type: 0 | 1 | 2) {
    if (!active || !keyboard) return;
    const held = pointers.get(event.pointerId);
    if (type === 2 && !held) return;
    if (type) moves.flush();
    const geometry = displays[screen];
    const rect = canvas.getBoundingClientRect();
    if (!geometry || !rect.width || !rect.height) {
      if (type === 2) releasePointer(event.pointerId, true);
      return;
    }
    const scale = (position: number, start: number, shown: number, size: number) =>
      Math.round(Math.max(0, Math.min(1, (position - start) / shown)) * Math.max(0, size - 1));
    const x = geometry.x + scale(event.clientX, rect.left, rect.width, geometry.width);
    const y = geometry.y + scale(event.clientY, rect.top, rect.height, geometry.height);
    const modifiers = [event.altKey, event.ctrlKey, event.shiftKey, event.metaKey] as const;
    const button = held?.button ?? (event.button === 1 ? 4 : event.button === 2 ? 2 : 1);
    if (type === 1) pointers.set(event.pointerId, { button, x, y });
    else if (type === 2) pointers.delete(event.pointerId);
    else if (held) { held.x = x; held.y = y; }
    connection.inputMouse(0, x, y, ...modifiers);
    if (type) connection.inputMouse(type | (button << 3), x, y, ...modifiers);
  }
  canvas.addEventListener("contextmenu", (event) => event.preventDefault());
  canvas.addEventListener("pointermove", (event) => {
    if (!active || !keyboard) return;
    // A drag that started outside this display or before revocation has no
    // matching button-down in this input session.
    if (event.buttons && !pointers.has(event.pointerId)) return;
    moves.move(event);
  });
  canvas.addEventListener("pointerdown", (event) => {
    if (!active || !keyboard) return;
    event.preventDefault();
    flushComposition();
    focusInput();
    canvas.setPointerCapture(event.pointerId);
    pointer(event, 1);
  });
  canvas.addEventListener("pointerup", (event) => pointer(event, 2));
  for (const type of ["pointercancel", "lostpointercapture"] as const) {
    canvas.addEventListener(type, (event) => releasePointer(event.pointerId, true));
  }
  canvas.addEventListener("wheel", (event) => {
    if (!active || !keyboard) return;
    event.preventDefault();
    moves.flush();
    const step = (value: number) => value ? (value > 0 ? -1 : 1) : 0;
    connection.inputMouse(3, step(event.deltaX), step(event.deltaY));
  }, { passive: false });

  for (const type of ["keydown", "keyup"] as const) {
    canvas.addEventListener(type, (event) => {
      if (!active || !keyboard || localIme) return;
      const down = type === "keydown";
      // event.key changes when Shift is released before its letter. Keep
      // the original name for this physical key until its matching release.
      const id = event.code && event.code !== "Unidentified" ? event.code : event.key.toLowerCase();
      let name = pressed.get(id);
      if (down) {
        if (event.isComposing || (event.repeat && !name)) return;
        name ||= controlKeys[event.key] ||
          (event.key.length === 1 || /^F([1-9]|1[0-2])$/.test(event.key) ? event.key : "");
      }
      if (!name) return;
      event.preventDefault();
      moves.flush();
      if (down) pressed.set(id, name);
      else pressed.delete(id);
      connection.inputKey(name, down, false, event.altKey, event.ctrlKey, event.shiftKey, event.metaKey);
    });
  }
  canvas.addEventListener("blur", () => resetInput(true));
  canvas.addEventListener("paste", (event) => {
    if (!active || !keyboard || !clipboard) return;
    event.preventDefault();
    moves.flush();
    const value = event.clipboardData?.getData("text");
    if (value) connection.inputString(value);
  });
  if (textInput) {
    textInput.addEventListener("blur", () => resetInput(true));
    textInput.addEventListener("keydown", event => {
      if (!textReady() || composing || event.isComposing || event.keyCode === 229 || event.key === "Process") return;
      flushComposition();
      const { key, altKey, ctrlKey, shiftKey, metaKey } = event;
      // Let the OS handle layout switches and AltGr. Printable characters
      // and paste arrive as text; the IME owns Enter/arrows while selecting.
      if (["Shift", "Control", "Alt", "Meta", " "].includes(key) || (ctrlKey && altKey)) return;
      if (((ctrlKey || metaKey) && key.toLowerCase() === "v") || (shiftKey && key === "Insert")) return;
      const shortcut = key.length === 1 && (ctrlKey || metaKey || altKey);
      const name = controlKeys[key] || (shortcut || /^F([1-9]|1[0-2])$/.test(key) ? key : "");
      if (!name) return;
      event.preventDefault();
      moves.flush();
      connection.inputKey(name, true, false, altKey, ctrlKey, shiftKey, metaKey);
      connection.inputKey(name, false, false, false, false, false, false);
    });
    textInput.addEventListener("paste", event => {
      if (!textReady() || !clipboard) event.preventDefault();
    });
    textInput.addEventListener("compositionstart", () => {
      flushComposition();
      composing = !!textReady();
    });
    textInput.addEventListener("compositionend", event => {
      // Empty data means cancellation even if the browser still shows the draft.
      const value = event?.data ?? textInput.value;
      if (composing && textReady() && value) {
        // Chromium finalizes a draft immediately before blur. Allow blur
        // to cancel it, but flush ahead of the next deliberate input.
        pendingComposition = value;
        commitTimer = window.setTimeout(flushComposition, 0);
      }
      clearText();
    });
    textInput.addEventListener("beforeinput", event => {
      if (!textReady() || (!clipboard && event.inputType === "insertFromPaste")) {
        event.preventDefault();
        clearText();
        return;
      }
      if (composing || event.isComposing || textInput.value) return;
      // A virtual keyboard can issue only beforeinput when the field is empty.
      if (event.inputType === "deleteContentBackward") {
        event.preventDefault();
        flushComposition();
        moves.flush();
        connection.inputKey("Backspace", true, false, false, false, false, false);
        connection.inputKey("Backspace", false, false, false, false, false, false);
      }
    });
    textInput.addEventListener("input", event => {
      const input = event as InputEvent;
      if (!textReady() || (!clipboard && input.inputType === "insertFromPaste")) return clearText();
      if (composing || input.isComposing) return;
      if (input.inputType === "insertCompositionText" || input.inputType === "insertFromComposition") return clearText();
      const value = textInput.value;
      clearText();
      if (!value) return;
      flushComposition();
      moves.flush();
      connection.inputString(value);
    });
  }
  window.addEventListener("blur", () => resetInput(true));
  window.addEventListener("resize", moves.cancel);
  document.addEventListener("pointerlockchange", moves.cancel);
  document.addEventListener("visibilitychange", () => { if (document.hidden) resetInput(true); });
  window.addEventListener("pagehide", () => end("closed", true), { once: true });

  const start = async () => {
    await browser.init?.();
    if (!ended) await connection.start(target);
  };
  void start().catch(() => end("unavailable"));
}

if (guestMode || webViewer) {
  const root = document.getElementById("guest-viewer");
  if (root) startViewer(root);
}
