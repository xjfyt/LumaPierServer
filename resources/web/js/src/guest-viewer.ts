import Connection from "./connection";
import { guestLaunch, guestMode, webLaunch, webViewer } from "./guest";
import type { DisplayInfo } from "./message";
import { createPointerMoves } from "./pointer-moves";

const en = {
  video: "Video",
  done: "Done",
  scale: "Scale",
  fit: "Fit to window",
  original: "Original size (1∶1)",
  pan: "Pan locally",
  quality: "Quality",
  low: "Low bandwidth",
  balanced: "Balanced",
  best: "Best quality",
  cap: "Requested FPS limit",
  adaptive: "The device adjusts video to network conditions. Static scenes may send no frames.",
  resolution: "Resolution",
  rendered: "Rendered",
  traffic: "VP9 video",
  refresh: "Refresh image",
  changed: "Display list updated",
  reconfiguring: "Display changed. Waiting for video…",
  noDisplay: "No display detected. Waiting for a display…",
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
  video: "画面",
  done: "完成",
  scale: "显示比例",
  fit: "适应窗口",
  original: "原始大小 (1∶1)",
  pan: "本地平移",
  quality: "画质",
  low: "流畅",
  balanced: "均衡",
  best: "高清",
  cap: "帧率上限",
  adaptive: "设备会按网络状况调整画面。画面静止时，实时帧率可能降至零。",
  resolution: "画面分辨率",
  rendered: "实时绘制",
  traffic: "视频接收速率",
  refresh: "刷新画面",
  changed: "显示器列表已更新",
  reconfiguring: "显示器已变更，正在等待新画面…",
  noDisplay: "未检测到显示器，正在等待设备恢复显示…",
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
  video: "Видео",
  done: "Готово",
  scale: "Масштаб",
  fit: "Вписать в окно",
  original: "Исходный (1∶1)",
  pan: "Сдвиг экрана",
  quality: "Качество",
  low: "Экономия трафика",
  balanced: "Баланс",
  best: "Высокое",
  cap: "Лимит кадров/с",
  adaptive: "Поток зависит от сети. Для неподвижного изображения частота может упасть до нуля.",
  resolution: "Разрешение",
  rendered: "Отрисовка",
  traffic: "Поток VP9",
  refresh: "Обновить кадр",
  changed: "Список экранов обновлён",
  reconfiguring: "Экран изменился. Ожидание видео…",
  noDisplay: "Нет доступных экранов. Ожидание подключения…",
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
// The bundled TypeScript 4.4 DOM declarations predate dialog methods.
type VideoDialog = HTMLDialogElement & {
  readonly open: boolean;
  showModal(): void;
  close(): void;
};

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
  const options = root.querySelector<HTMLButtonElement>("#guest-options")!;
  const panel = root.querySelector<VideoDialog>("#guest-video")!;
  const stage = root.querySelector<HTMLElement>(".guest-stage")!;
  const zoom = root.querySelector<HTMLSelectElement>("#guest-zoom")!;
  const pan = root.querySelector<HTMLButtonElement>("#guest-pan")!;
  const change = root.querySelector<HTMLElement>("#guest-change")!;
  const resolution = root.querySelector<HTMLElement>("#guest-resolution")!;
  const rendered = root.querySelector<HTMLElement>("#guest-rendered")!;
  const traffic = root.querySelector<HTMLElement>("#guest-traffic")!;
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
  let localPan = false;
  let drag: { id: number; x: number; y: number } | undefined;
  let changeTimer: number | undefined;
  let sampleTimer: number | undefined;
  let painted = 0;
  let previousBytes = 0;
  let previousTime = 0;
  let frameWidth = 0;
  let frameHeight = 0;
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

  function canControl() {
    return active && keyboard && !localPan && !panel.open;
  }

  function textReady() {
    return canControl() && textInput && !textInput.hidden && document.activeElement === textInput;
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
    if (drag && canvas.hasPointerCapture(drag.id)) canvas.releasePointerCapture(drag.id);
    drag = undefined;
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

  function stopTools() {
    if (sampleTimer !== undefined) window.clearInterval(sampleTimer);
    sampleTimer = undefined;
    window.clearTimeout(changeTimer);
    options.hidden = pan.hidden = change.hidden = true;
    if (panel.open) panel.close();
  }

  function startStats() {
    previousTime = waitingSince ?? performance.now();
    rendered.textContent = traffic.textContent = "—";
    sampleTimer = window.setInterval(() => {
      const now = performance.now();
      const seconds = (now - previousTime) / 1000;
      if (seconds <= 0) return;
      const rate = (connection.videoBytes - previousBytes) * 8 / seconds;
      rendered.textContent = (painted / seconds).toFixed(1) + " FPS";
      traffic.textContent = rate >= 1e6 ? (rate / 1e6).toFixed(2) + " Mb/s" : (rate / 1e3).toFixed(1) + " kb/s";
      previousBytes = connection.videoBytes;
      previousTime = now;
      painted = 0;
    }, 1000);
  }

  function end(key: CopyKey, release = false) {
    if (ended) return;
    resetInput(release);
    ended = true;
    active = false;
    stopTools();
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
    const original = zoom.value === "original";
    if (!original || !keyboard) localPan = false;
    options.hidden = false;
    pan.hidden = !original || !keyboard;
    pan.ariaPressed = String(localPan);
    stage.dataset.pan = String(original && (!keyboard || localPan));
    const touch = matchMedia("(pointer: coarse)").matches;
    if (ime) {
      ime.hidden = !keyboard || localPan || !textInput || touch;
      ime.ariaPressed = String(localIme);
      ime.title = text.imeHint;
    }
    if (textInput) {
      textInput.hidden = !keyboard || localPan || (!touch && !localIme);
      textInput.placeholder = localIme ? text.imeHint : "";
    }
    canvas.tabIndex = localIme && keyboard ? -1 : 0;
    show(localPan ? "pan" : keyboard ? "active" : "viewOnly", keyboard && !localPan ? "success" : "warning");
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

  options.addEventListener("click", () => {
    if (!active) return;
    resetInput(true);
    panel.showModal();
  });
  panel.addEventListener("close", () => {
    if (active) focusInput();
  });
  panel.addEventListener("click", event => {
    if (event.target !== panel) return;
    const box = panel.getBoundingClientRect();
    if (event.clientX < box.left || event.clientX >= box.right ||
        event.clientY < box.top || event.clientY >= box.bottom) panel.close();
  });
  zoom.addEventListener("change", () => {
    if (!active) return;
    resetInput(true);
    stage.dataset.zoom = zoom.value;
    stage.scrollTo(0, 0);
    updateInput();
  });
  pan.addEventListener("click", () => {
    if (!active || !keyboard || pan.hidden) return;
    resetInput(true);
    localPan = !localPan;
    updateInput();
    focusInput();
  });
  const quality = root.querySelector<HTMLSelectElement>("#guest-quality")!;
  const rate = root.querySelector<HTMLSelectElement>("#guest-rate")!;
  quality.addEventListener("change", () => {
    if (active) connection.setImageQuality(quality.value);
  });
  rate.addEventListener("change", () => {
    if (active) connection.setFrameRate(Number(rate.value));
  });
  root.querySelector("#guest-refresh")!.addEventListener("click", () => {
    if (active) connection.refresh();
  });

  function waitForFrame(reason: CopyKey = "waiting") {
    resetInput(true);
    active = false;
    stopTools();
    painted = 0;
    previousBytes = connection.videoBytes;
    canvas.hidden = true;
    if (ime) ime.hidden = true;
    if (textInput) textInput.hidden = true;
    if (timing) timing.hidden = true;
    waitingSince = performance.now();
    show(reason);
    note.hidden = false;
    note.querySelector("strong")!.textContent = text[reason];
    window.clearTimeout(slowTimer);
    if (!displays.length) return;
    slowTimer = window.setTimeout(() => {
      if (ended || active) return;
      if (requestedScreen !== undefined) {
        // A missing or already-selected display can be ignored without a reply.
        // Drop in-flight decodes and keep input disabled until the next draw.
        if (!displays[screen]) {
          // Without a confirmed index, a refresh alone cannot establish input coordinates.
          note.querySelector("strong")!.textContent = text.reconfiguring;
          connection.switchDisplay(requestedScreen);
          connection.refresh();
          return;
        }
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
    if (event.name === "peer_info" || event.name === "display_update") {
      const sync = event.name === "display_update";
      const previous = displays[screen];
      moves.cancel();
      displays = JSON.parse(event.displays || "[]") as DisplayInfo[];
      if (!sync) screen = Number(event.current_display) || 0;
      display.replaceChildren(...displays.map((item, index) =>
        new Option(item.name ? `${index + 1} · ${item.name}` : String(index + 1), String(index))));
      display.value = String(requestedScreen ?? screen);
      displayField.hidden = displays.length < 2;
      if (sync) {
        const current = displays[screen];
        // Preserve a confirmed display and its decoder if only another head changed.
        if (previous && current && (requestedScreen === undefined || displays[requestedScreen]) &&
            previous.name === current.name && previous.x === current.x && previous.y === current.y &&
            previous.width === current.width && previous.height === current.height) {
          change.textContent = text.changed;
          change.hidden = false;
          window.clearTimeout(changeTimer);
          changeTimer = window.setTimeout(() => { change.hidden = true; }, 3000);
          return;
        }
        if (requestedScreen !== undefined && !displays[requestedScreen]) requestedScreen = undefined;
        waitForFrame(displays.length ? "reconfiguring" : "noDisplay");
        void connection.loadVideoDecoder();
        if (!displays.length) return;
        if (!current && requestedScreen === undefined) {
          requestedScreen = 0;
          connection.switchDisplay(0);
        } else if (requestedScreen === undefined) {
          connection.refresh();
        }
        display.value = String(requestedScreen ?? screen);
        return;
      }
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
  connection.setDraw((frame, receivedAt, source) => {
    if (ended || (!active && waitingSince === undefined)) return;
    // After hot unplug the host may have switched on its own and ignore a
    // request for that same index. A freshly decoded frame identifies it.
    if (!displays[screen] && requestedScreen !== undefined && source === requestedScreen && displays[source]) {
      screen = source;
      requestedScreen = undefined;
      display.value = String(screen);
    }
    if (requestedScreen !== undefined || !displays[screen]) return;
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
    painted++;
    if (canvas.width !== frameWidth || canvas.height !== frameHeight) {
      frameWidth = canvas.width;
      frameHeight = canvas.height;
      resolution.textContent = String(canvas.width) + " × " + canvas.height;
      canvas.style.setProperty("--guest-aspect", String(canvas.width / canvas.height));
    }
    if (active || waitingSince === undefined) return;
    startStats();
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
    if (!canControl()) return;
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
    if (drag && event.pointerId === drag.id) {
      stage.scrollTo(drag.x - event.clientX, drag.y - event.clientY);
      return;
    }
    if (!canControl()) return;
    // A drag that started outside this display or before revocation has no
    // matching button-down in this input session.
    if (event.buttons && !pointers.has(event.pointerId)) return;
    moves.move(event);
  });
  canvas.addEventListener("pointerdown", (event) => {
    if (stage.dataset.pan === "true" && active && event.pointerType === "mouse" && event.button === 0) {
      event.preventDefault();
      drag = { id: event.pointerId, x: stage.scrollLeft + event.clientX, y: stage.scrollTop + event.clientY };
      canvas.setPointerCapture(event.pointerId);
      return;
    }
    if (!canControl()) return;
    event.preventDefault();
    flushComposition();
    focusInput();
    canvas.setPointerCapture(event.pointerId);
    pointer(event, 1);
  });
  canvas.addEventListener("pointerup", (event) => pointer(event, 2));
  for (const type of ["pointercancel", "lostpointercapture"] as const) {
    canvas.addEventListener(type, (event) => {
      if (drag?.id === event.pointerId) drag = undefined;
      releasePointer(event.pointerId, true);
    });
  }
  canvas.addEventListener("wheel", (event) => {
    if (!canControl()) return;
    event.preventDefault();
    moves.flush();
    const step = (value: number) => value ? (value > 0 ? -1 : 1) : 0;
    connection.inputMouse(3, step(event.deltaX), step(event.deltaY));
  }, { passive: false });

  for (const type of ["keydown", "keyup"] as const) {
    canvas.addEventListener(type, (event) => {
      if (!canControl() || localIme) return;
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
    if (!canControl() || !clipboard) return;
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
