import Websock from "./websock";
import * as message from "./message.js";
import * as rendezvous from "./rendezvous.js";
import { loadVp9, nativeVp9 } from "./codec";
import * as sha256 from "fast-sha256";
import * as globals from "./globals";
import { decompress, mapKey, sleep } from "./common";
import { connectGuest, guestMode, webLaunch, webViewer } from "./guest";

// A local viewing preference can only narrow the permissions granted by
// the device. Keep the guard at the protocol boundary as well as in the UI.
const viewOnly = webLaunch?.viewOnly === true;
const PORT = 21116;
const HOST = location.hostname;
const MAX_VIDEO_BATCHES = 4;
const MAX_PACKETS_PER_BATCH = 32;
//根据协议设置为ws或wss
const SCHEMA=location.protocol=="https:"?"wss://":"ws://";
const WS_HOST_PATHS = {
  rendezvous: "/ws/id",
  relay: "/ws/relay",
};

type MsgboxCallback = (type: string, title: string, text: string) => void;
type DrawFrame = Uint8Array | { nativeFrame: CanvasImageSource & { displayWidth: number; displayHeight: number } };
type DrawCallback = (data: DrawFrame, receivedAt: number, display?: number) => void;
type DecodeBatch = (frames: message.VP9[], done: (frame?: DrawFrame) => void) => void;
//const cursorCanvas = document.createElement("canvas");

export default class Connection {
  _ws: Websock | undefined;
  private _sessionId = 0;
  _id: string;
  _hash: message.Hash | undefined;
  _msgbox: MsgboxCallback;
  _draw: DrawCallback;
  _peerInfo: message.PeerInfo | undefined;
  private closed = false;
  private video?: AbortController;
  private videoQueue: { frames: message.VP9[]; receivedAt: number; display: number }[] = [];
  private decodeBatch?: DecodeBatch;
  private videoTimeout?: ReturnType<typeof setTimeout>;
  private useWasm = !guestMode && !webViewer;
  private needsKeyframe = false;
  private refreshAfter = 0;
  private firstDraw = true;
  videoBytes = 0;
  _password: Uint8Array | undefined;
  _guestServerKey: string | undefined;
  _options: any;
  private readonly _shiftedLetters = new Set<string>();
  //_cursors: { [name: number]: any };

  constructor() {
    this._msgbox = globals.msgbox;
    this._draw = globals.draw;
    this._id = "";
    //this._cursors = {};
  }

  async start(id: string) {
    this.closed = false;
    try {
      await this._start(id);
    } catch (e: any) {
      this.msgbox(
        "error",
        "Connection Error",
        e.type == "close" ? "Reset by the peer" : String(e)
      );
    }
  }

  async _start(id: string) {
    if (guestMode) {
      const guest = await connectGuest(id);
      if (this.closed) return;
      this._id = id;
      this._options = {};
      this._password = undefined;
      this._guestServerKey = guest.server_key;
      this.loadVideoDecoder();
      const peerKey = Uint8Array.from(atob(guest.peer_key), (character) => character.charCodeAt(0));
      return this.connectRelay(rendezvous.RelayResponse.fromPartial({ pk: peerKey }), guest.relay_ticket);
    }
    if (!this._options) {
      this._options = webViewer ? {} : globals.getPeers()[id] || {};
    }
    if (!this._password) {
      const p = this.getOption("password");
      if (p) {
        try {
          this._password = Uint8Array.from(JSON.parse("[" + p + "]"));
        } catch (e) {
          console.error(e);
        }
      }
    }
    if (webViewer && (!webLaunch || id !== webLaunch.id || !setting("key"))) {
      throw new Error("Web client configuration unavailable");
    }
    this.loadVideoDecoder();
    const uri = getDefaultUri();
    const ws = new Websock(uri, true);
    this._ws = ws;
    this._id = id;
    await ws.open();
    if (this.closed || ws !== this._ws) return;
    console.log(new Date() + ": Connected to rendezvoous server");
    const conn_type = rendezvous.ConnType.DEFAULT_CONN;
    const nat_type = rendezvous.NatType.SYMMETRIC;
    let token;
    if (webViewer) {
      const session = JSON.parse(localStorage.getItem("lumapier.web.session") || "null");
      if (!session?.token || session.owner !== webLaunch?.owner) throw new Error("Session changed");
      token = session.token;
    } else {
      token = localStorage.getItem("access_token") || undefined;
    }
    const punch_hole_request = rendezvous.PunchHoleRequest.fromPartial({
      id,
      licence_key: setting("key") || undefined,
      conn_type,
      nat_type,
      token,
    });
    ws.sendRendezvous({ punch_hole_request });
    const msg = (await ws.next()) as rendezvous.RendezvousMessage;
    ws.close();
    if (this.closed || ws !== this._ws) return;
    const phr = msg.punch_hole_response;
    const rr = msg.relay_response;
    if (phr) {
      if (phr?.other_failure) {
        this.msgbox("error", "Error", phr?.other_failure);
        return;
      }
      if (webViewer || phr.failure != rendezvous.PunchHoleResponse_Failure.UNRECOGNIZED) {
        switch (phr?.failure) {
          case rendezvous.PunchHoleResponse_Failure.ID_NOT_EXIST:
            this.msgbox("error", "Error", "ID does not exist");
            break;
          case rendezvous.PunchHoleResponse_Failure.OFFLINE:
            this.msgbox("error", "Error", "Remote desktop is offline");
            break;
          case rendezvous.PunchHoleResponse_Failure.LICENSE_MISMATCH:
            this.msgbox("error", "Error", "Key mismatch");
            break;
          case rendezvous.PunchHoleResponse_Failure.LICENSE_OVERUSE:
            this.msgbox("error", "Error", "Key overuse");
            break;
          default:
            this.msgbox("error", "Error", "Connection unavailable");
        }
      }
    } else if (rr) {
      if (!rr.version) {
        this.msgbox("error", "Error", "Remote version is low, not support web");
        return;
      }
      await this.connectRelay(rr);
    } else if (webViewer) {
      this.msgbox("error", "Error", "Connection unavailable");
    }
  }

  async connectRelay(rr: rendezvous.RelayResponse, guestTicket?: string) {
    const pk = rr.pk;
    let uri = guestTicket ? SCHEMA + location.host + "/api/web-guests/relay" : getConfiguredWsUri(true);
    if (!uri && rr.relay_server) {
      uri = rr.relay_server;
      uri = getrUriFromRs(uri, true, 2);
    } else if (!uri) {
      uri = getDefaultUri(true);
    }
    const uuid = rr.uuid;
    const protocols = guestTicket ? ["rustdesk-guest-v1", "ticket." + guestTicket] : undefined;
    const ws = new Websock(uri, false, protocols);
    this._ws = ws;
    await ws.open();
    if (this.closed || ws !== this._ws) return;
    console.log(new Date() + ": Connected to relay server");
    if (!guestTicket) {
      const request_relay = rendezvous.RequestRelay.fromPartial({
        licence_key: setting("key") || undefined,
        uuid,
      });
      ws.sendRendezvous({ request_relay });
    }
    const secure = (await this.secure(pk)) || false;
    if (this.closed || ws !== this._ws) return;
    if ((guestTicket || webViewer) && !secure) {
      this.close();
      throw new Error("The connection could not be encrypted");
    }
    globals.pushEvent("connection_ready", { secure, direct: false });
    await this.msgLoop();
  }

  async secure(pk: Uint8Array | undefined) {
    if (pk) {
      const RS_PK = "OeVuKk5nlHiXp+APNn0Y3pC1Iwpwn44JGqrQCsWqmBw=";
      try {
        pk = await globals.verify(pk, this._guestServerKey || setting("key") || RS_PK);
        if (pk) {
          const idpk = message.IdPk.decode(pk);
          if (idpk.id == this._id) {
            pk = idpk.pk;
          }
        }
        if (pk?.length != 32) {
          pk = undefined;
        }
      } catch (e) {
        console.error(e);
        pk = undefined;
      }
      if (!pk)
        console.error(
          "Handshake failed: invalid public key from rendezvous server"
        );
    }
    if (!pk) {
      // send an empty message out in case server is setting up secure and waiting for first message
      if (!guestMode && !webViewer) {
        const public_key = message.PublicKey.fromPartial({});
        this._ws?.sendMessage({ public_key });
      }
      return;
    }
    const msg = (await this._ws?.next()) as message.Message;
    let signedId: any = msg?.signed_id;
    if (!signedId) {
      console.error("Handshake failed: invalid message type");
      if (!guestMode && !webViewer) {
        const public_key = message.PublicKey.fromPartial({});
        this._ws?.sendMessage({ public_key });
      }
      return;
    }
    try {
      signedId = await globals.verify(signedId.id, Uint8Array.from(pk!));
    } catch (e) {
      console.error(e);
      // fall back to non-secure connection in case pk mismatch
      if (!guestMode && !webViewer) {
        console.error("pk mismatch, fall back to non-secure");
        const public_key = message.PublicKey.fromPartial({});
        this._ws?.sendMessage({ public_key });
      }
      return;
    }
    const idpk = message.IdPk.decode(signedId);
    const id = idpk.id;
    const theirPk = idpk.pk;
    if (id != this._id!) {
      console.error("Handshake failed: sign failure");
      if (!guestMode && !webViewer) {
        const public_key = message.PublicKey.fromPartial({});
        this._ws?.sendMessage({ public_key });
      }
      return;
    }
    if (theirPk.length != 32) {
      console.error(
        "Handshake failed: invalid public box key length from peer"
      );
      if (!guestMode && !webViewer) {
        const public_key = message.PublicKey.fromPartial({});
        this._ws?.sendMessage({ public_key });
      }
      return;
    }
    const [mySk, asymmetric_value] = globals.genBoxKeyPair();
    const secret_key = globals.genSecretKey();
    const symmetric_value = globals.seal(secret_key, theirPk, mySk);
    const public_key = message.PublicKey.fromPartial({
      asymmetric_value,
      symmetric_value,
    });
    this._ws?.sendMessage({ public_key });
    this._ws?.setSecretKey(secret_key);
    console.log("secured");
    return true;
  }

  async msgLoop() {
    const ws = this._ws;
    while (ws && !this.closed) {
      const msg = (await ws.next()) as message.Message;
      if (this.closed || ws !== this._ws) return;
      // console.log("msg", msg);
      if (msg?.hash) {
        this._hash = msg?.hash;
        const tmp = this.getOption('tmppwd')
        if(!this._password && tmp){
          this._password = Uint8Array.from(JSON.parse("[" + tmp + "]"));
          this.setOption('tmppwd', '')
        }
        if (!this._password)
          this.msgbox("input-password", "Password Required", "");
        this.login();
      } else if (msg?.test_delay) {
        const test_delay = msg?.test_delay;
        if (!test_delay.from_client) {
          this._ws?.sendMessage({ test_delay });
        }
      } else if (msg?.login_response) {
        const r = msg?.login_response;
        if (r.error) {
          if (r.error == "Wrong Password") {
            this._password = undefined;
            this.msgbox(
              "re-input-password",
              r.error,
              "Do you want to enter again?"
            );
          } else {
            this.msgbox("error", "Login Error", r.error);
          }
        } else if (r.peer_info) {
          this.handlePeerInfo(r.peer_info);
        }
      } else if (msg?.peer_info) {
        this.syncDisplays(msg.peer_info);
      } else if (msg?.video_frame) {
        this.handleVideoFrame(msg?.video_frame!);
      } else if (msg?.clipboard) {
        if (viewOnly) continue;
        const cb = msg?.clipboard;
        if (cb.compress) {
          const c = await decompress(cb.content);
          if (!c) continue;
          cb.content = c;
        }
        try {
          globals.copyToClipboard(new TextDecoder().decode(cb.content));
        } catch (e) {
          console.error(e);
        }
        // globals.pushEvent("clipboard", cb);
      } else if (msg?.cursor_data) {
        const cd = msg?.cursor_data;
        const c = await decompress(cd.colors);
        if (!c) continue;
        cd.colors = c;
        globals.pushEvent("cursor_data", cd);
        /*
        let ctx = cursorCanvas.getContext("2d");
        cursorCanvas.width = cd.width;
        cursorCanvas.height = cd.height;
        let imgData = new ImageData(
          new Uint8ClampedArray(c),
          cd.width,
          cd.height
        );
        ctx?.clearRect(0, 0, cd.width, cd.height);
        ctx?.putImageData(imgData, 0, 0);
        let url = cursorCanvas.toDataURL();
        const img = document.createElement("img");
        img.src = url;
        this._cursors[cd.id] = img;
        //cursorCanvas.width /= 2.;
        //cursorCanvas.height /= 2.;
        //ctx?.drawImage(img, cursorCanvas.width, cursorCanvas.height);
        url = cursorCanvas.toDataURL();
        document.body.style.cursor =
          "url(" + url + ")" + cd.hotx + " " + cd.hoty + ", default";
        console.log(document.body.style.cursor);
        */
      } else if (msg?.cursor_id) {
        globals.pushEvent("cursor_id", { id: msg?.cursor_id });
      } else if (msg?.cursor_position) {
        globals.pushEvent("cursor_position", msg?.cursor_position);
      } else if (msg?.misc) {
        if (!this.handleMisc(msg?.misc)) break;
      } else if (msg?.audio_frame) {
        globals.playAudio(msg?.audio_frame.data);
      }
    }
  }

  msgbox(type_: string, title: string, text: string) {
    this._msgbox?.(type_, title, text);
  }

  draw(frame: any, receivedAt = performance.now(), display?: number) {
    this._draw?.(frame, receivedAt, display);
  }

  close() {
    if (this.closed) return;
    this.closed = true;
    this.resetVideo();
    this._ws?.close();
    this._ws = undefined;
  }

  refresh() {
    const misc = message.Misc.fromPartial({ refresh_video: true });
    this._ws?.sendMessage({ misc });
  }

  setMsgbox(callback: MsgboxCallback) {
    this._msgbox = callback;
  }

  setDraw(callback: DrawCallback) {
    this._draw = callback;
  }

  login(password: string | undefined = undefined) {
    if (password) {
      const salt = this._hash?.salt;
      let p = hash([password, salt!]);
      this._password = p;
      const challenge = this._hash?.challenge;
      p = hash([p, challenge!]);
      this.msgbox("connecting", "Connecting...", "Logging in...");
      this._sendLoginMessage(p);
    } else {
      let p = this._password;
      if (p) {
        const challenge = this._hash?.challenge;
        p = hash([p, challenge!]);
      }
      this._sendLoginMessage(p);
    }
  }

  async reconnect() {
    this.close();
    await this.start(this._id);
  }

  _sendLoginMessage(password: Uint8Array | undefined = undefined) {
    if (!this._sessionId) {
      // Keep the same nonzero, exactly representable ID for this session's retries.
      const [hi, lo] = crypto.getRandomValues(new Uint32Array(2));
      this._sessionId = (hi & 0xfffff) * 0x100000000 + lo + 1;
    }
    const login_request = message.LoginRequest.fromPartial({
      username: this._id!,
      my_id: "web", // to-do
      my_name: "web", // to-do
      password,
      option: this.getOptionMessage(),
      video_ack_required: true,
      session_id: this._sessionId,
    });
    this._ws?.sendMessage({ login_request });
  }

  getOptionMessage(): message.OptionMessage | undefined {
    let n = 0;
    const msg = message.OptionMessage.fromPartial({});
    const q = this.getImageQualityEnum(this.getImageQuality(), true);
    const yes = message.OptionMessage_BoolOption.Yes;
    if (q != undefined) {
      msg.image_quality = q;
      n += 1;
    }
    if (this._options["show-remote-cursor"]) {
      msg.show_remote_cursor = yes;
      n += 1;
    }
    if (this._options["lock-after-session-end"]) {
      msg.lock_after_session_end = yes;
      n += 1;
    }
    if (this._options["privacy-mode"]) {
      msg.privacy_mode = yes;
      n += 1;
    }
    if (this._options["disable-audio"]) {
      msg.disable_audio = yes;
      n += 1;
    }
    if (viewOnly || this._options["disable-clipboard"]) {
      msg.disable_clipboard = yes;
      n += 1;
    }
    return n > 0 ? msg : undefined;
  }

  sendVideoReceived() {
    const misc = message.Misc.fromPartial({ video_received: true });
    this._ws?.sendMessage({ misc });
  }

  handleVideoFrame(vf: message.VideoFrame, receivedAt = performance.now()) {
    const frames = vf.vp9s?.frames;
    if (!this.video || !frames) return;
    for (const packet of frames) this.videoBytes += packet.data.byteLength;
    // A sender normally waits for video_received. Bound bursts without ever
    // presenting deltas across a gap in the reference chain.
    if (!frames.length || frames.length > MAX_PACKETS_PER_BATCH ||
        this.videoQueue.length >= (this.decodeBatch ? MAX_VIDEO_BATCHES : 1) ||
        (this.needsKeyframe && !frames[0].key)) {
      this.needsKeyframe = true;
      this.refreshAfterGap();
      this.sendVideoReceived();
      return;
    }
    this.needsKeyframe = false;
    this.refreshAfter = 0;
    this.videoQueue.push({ frames, receivedAt, display: vf.display });
    if (this.videoQueue.length === 1) this.decodeNext();
  }

  private refreshAfterGap() {
    // Wait for a free slot so the replacement keyframe itself can be queued.
    if (!this.needsKeyframe || !this.decodeBatch || this.videoQueue.length >= MAX_VIDEO_BATCHES) return;
    const now = performance.now();
    if (now < this.refreshAfter) return;
    this.refreshAfter = now + 1000;
    this.refresh();
  }

  private decodeNext() {
    const signal = this.video?.signal;
    const batch = this.videoQueue[0];
    if (!signal || !batch || !this.decodeBatch || this.videoTimeout !== undefined) return;
    const fail = () => {
      if (signal.aborted) return;
      if (this.useWasm) this.videoError();
      else this.fallbackVideo();
    };
    this.videoTimeout = setTimeout(fail, this.useWasm ? 15000 : 2000);
    try {
      this.decodeBatch(batch.frames, (frame) => {
        if (signal.aborted || this.videoQueue[0] !== batch) return;
        clearTimeout(this.videoTimeout);
        this.videoTimeout = undefined;
        if (frame) {
          try {
            this.draw(frame, batch.receivedAt, batch.display);
          } catch {
            fail();
            return;
          }
          if (this.firstDraw) {
            this.firstDraw = false;
            this.msgbox("", "", "");
          }
        }
        this.videoQueue.shift();
        if (!frame) this.skipToKeyframe();
        this.refreshAfterGap();
        this.sendVideoReceived();
        this.decodeNext();
      });
    } catch {
      fail();
    }
  }

  private skipToKeyframe() {
    while (this.videoQueue.length && !this.videoQueue[0].frames[0].key) {
      this.videoQueue.shift();
      this.sendVideoReceived();
    }
    if (!this.videoQueue.length) this.needsKeyframe = true;
  }

  private fallbackVideo() {
    // Keep the pending keyframe and all of its dependent packets, including
    // their original receive times. Never replay an already displayed frame.
    const queue = this.videoQueue;
    const needsKeyframe = this.needsKeyframe;
    const lostReferences = !this.firstDraw;
    this.useWasm = true;
    void this.loadVideoDecoder();
    this.videoQueue = queue;
    this.needsKeyframe = needsKeyframe;
    if (queue.length || lostReferences) this.skipToKeyframe();
  }

  syncDisplays(pi: message.PeerInfo) {
    // Field 25 is a topology update. current_display is always zero here,
    // even while streaming a secondary display. Never replay login actions.
    if (!this._peerInfo || this.closed || (!guestMode && !webViewer)) return;
    this._peerInfo.displays = pi.displays;
    globals.pushEvent("display_update", { displays: pi.displays });
  }

  handlePeerInfo(pi: message.PeerInfo) {
    this._peerInfo = pi;
    if (pi.displays.length == 0) {
      this.msgbox("error", "Remote Error", "No Display");
      return;
    }
    this.msgbox("success", "Successful", "Connected, waiting for image...");
    globals.pushEvent("peer_info", pi);
    const p = this.shouldAutoLogin();
    if (p) this.inputOsPassword(p);
    const username = this.getOption("info")?.username;
    if (username && !pi.username) pi.username = username;
    this.setOption("info", pi);
    if (this.getRemember()) {
      if (this._password?.length) {
        const p = this._password.toString();
        if (p != this.getOption("password")) {
          this.setOption("password", p);
        }
      }
    } else {
      this.setOption("password", undefined);
    }
  }

  shouldAutoLogin(): string {
    const l = this.getOption("lock-after-session-end");
    const a = !!this.getOption("auto-login");
    const p = this.getOption("os-password");
    if (p && l && a) {
      return p;
    }
    return "";
  }

  handleMisc(misc: message.Misc): boolean {
    if (misc.audio_format) {
      globals.initAudio(
        misc.audio_format.channels,
        misc.audio_format.sample_rate
      );
    } else if (misc.chat_message) {
      globals.pushEvent("chat", { text: misc.chat_message.text });
    } else if (misc.permission_info) {
      const p = misc.permission_info;
      console.info("Change permission " + p.permission + " -> " + p.enabled);
      let name;
      switch (p.permission) {
        case message.PermissionInfo_Permission.Keyboard:
          name = "keyboard";
          break;
        case message.PermissionInfo_Permission.Clipboard:
          name = "clipboard";
          break;
        case message.PermissionInfo_Permission.Audio:
          name = "audio";
          break;
        default:
          // Unsupported controls must not stop later frames or a close notification.
          return true;
      }
      globals.pushEvent("permission", { [name]: p.enabled });
    } else if (misc.switch_display) {
      this.loadVideoDecoder();
      globals.pushEvent("switch_display", misc.switch_display);
    } else if (misc.close_reason) {
      this.msgbox("error", "Connection Error", misc.close_reason);
      this.close();
      return false;
    }
    return true;
  }

  getRemember(): Boolean {
    return this._options["remember"] || false;
  }

  setRemember(v: Boolean) {
    this.setOption("remember", v);
  }

  getOption(name: string): any {
    return this._options[name];
  }

  setOption(name: string, value: any) {
    if (value == undefined) {
      delete this._options[name];
    } else {
      this._options[name] = value;
    }
    if (guestMode || webViewer) return;

    this._options["tm"] = new Date().getTime();
    const peers = globals.getPeers();
    peers[this._id] = this._options;
    localStorage.setItem("peers", JSON.stringify(peers));
  }

  inputKey(
    name: string,
    down: boolean,
    press: boolean,
    alt: Boolean,
    ctrl: Boolean,
    shift: Boolean,
    command: Boolean
  ) {
    if (viewOnly) return;
    const desktop = globals.isDesktop();
    const key_event = mapKey(name, desktop);
    if (!key_event) return;
    // Legacy peers expect the final character. Match key-up even if Shift was released first.
    if (desktop && /^VK_[A-Z]$/.test(name)) {
      const uppercase = down || press
        ? shift && !alt && !ctrl && !command
        : this._shiftedLetters.has(name);
      if (uppercase) key_event.chr = name.charCodeAt(3);
      if (!press) {
        if (down && uppercase) this._shiftedLetters.add(name);
        else this._shiftedLetters.delete(name);
      }
    }
    if (alt && (name == "VK_MENU" || name == "RAlt")) {
      alt = false;
    }
    if (ctrl && (name == "VK_CONTROL" || name == "RControl")) {
      ctrl = false;
    }
    if (shift && (name == "VK_SHIFT" || name == "RShift")) {
      shift = false;
    }
    if (command && (name == "Meta" || name == "RWin")) {
      command = false;
    }
    key_event.down = down;
    key_event.press = press;
    key_event.modifiers = this.getMod(alt, ctrl, shift, command);
    this._ws?.sendMessage({ key_event });
  }

  ctrlAltDel() {
    if (viewOnly) return;
    const key_event = message.KeyEvent.fromPartial({ down: true });
    if (this._peerInfo?.platform == "Windows") {
      key_event.control_key = message.ControlKey.CtrlAltDel;
    } else {
      key_event.control_key = message.ControlKey.Delete;
      key_event.modifiers = this.getMod(true, true, false, false);
    }
    this._ws?.sendMessage({ key_event });
  }

  inputString(seq: string) {
    if (viewOnly) return;
    const key_event = message.KeyEvent.fromPartial({ seq });
    this._ws?.sendMessage({ key_event });
  }

  switchDisplay(display: number) {
    const switch_display = message.SwitchDisplay.fromPartial({ display });
    const misc = message.Misc.fromPartial({ switch_display });
    this._ws?.sendMessage({ misc });
  }

  async inputOsPassword(seq: string) {
    if (viewOnly) return;
    this.inputMouse();
    await sleep(50);
    this.inputMouse(0, 3, 3);
    await sleep(50);
    this.inputMouse(1 | (1 << 3));
    this.inputMouse(2 | (1 << 3));
    await sleep(1200);
    const key_event = message.KeyEvent.fromPartial({ press: true, seq });
    this._ws?.sendMessage({ key_event });
  }

  lockScreen() {
    if (viewOnly) return;
    const key_event = message.KeyEvent.fromPartial({
      down: true,
      control_key: message.ControlKey.LockScreen,
    });
    this._ws?.sendMessage({ key_event });
  }

  getMod(alt: Boolean, ctrl: Boolean, shift: Boolean, command: Boolean) {
    const mod: message.ControlKey[] = [];
    if (alt) mod.push(message.ControlKey.Alt);
    if (ctrl) mod.push(message.ControlKey.Control);
    if (shift) mod.push(message.ControlKey.Shift);
    if (command) mod.push(message.ControlKey.Meta);
    return mod;
  }

  inputMouse(
    mask: number = 0,
    x: number = 0,
    y: number = 0,
    alt: Boolean = false,
    ctrl: Boolean = false,
    shift: Boolean = false,
    command: Boolean = false
  ) {
    if (viewOnly) return;
    const mouse_event = message.MouseEvent.fromPartial({
      mask,
      x,
      y,
      modifiers: this.getMod(alt, ctrl, shift, command),
    });
    this._ws?.sendMessage({ mouse_event });
  }

  toggleOption(name: string) {
    if (viewOnly) return;
    const v = !this._options[name];
    const option = message.OptionMessage.fromPartial({});
    const v2 = v
      ? message.OptionMessage_BoolOption.Yes
      : message.OptionMessage_BoolOption.No;
    switch (name) {
      case "show-remote-cursor":
        option.show_remote_cursor = v2;
        break;
      case "disable-audio":
        option.disable_audio = v2;
        break;
      case "disable-clipboard":
        option.disable_clipboard = v2;
        break;
      case "lock-after-session-end":
        option.lock_after_session_end = v2;
        break;
      case "privacy-mode":
        option.privacy_mode = v2;
        break;
      case "block-input":
        option.block_input = message.OptionMessage_BoolOption.Yes;
        break;
      case "unblock-input":
        option.block_input = message.OptionMessage_BoolOption.No;
        break;
      default:
        return;
    }
    if (name.indexOf("block-input") < 0) this.setOption(name, v);
    const misc = message.Misc.fromPartial({ option });
    this._ws?.sendMessage({ misc });
  }

  getImageQuality() {
    return this.getOption("image-quality");
  }

  getImageQualityEnum(
    value: string,
    ignoreDefault: Boolean
  ): message.ImageQuality | undefined {
    switch (value) {
      case "low":
        return message.ImageQuality.Low;
      case "best":
        return message.ImageQuality.Best;
      case "balanced":
        return ignoreDefault ? undefined : message.ImageQuality.Balanced;
      default:
        return undefined;
    }
  }

  setFrameRate(custom_fps: number) {
    if (![10, 15, 30, 60].includes(custom_fps)) return;
    const misc = message.Misc.fromPartial({ option: { custom_fps } });
    this._ws?.sendMessage({ misc });
  }

  setImageQuality(value: string) {
    const image_quality = this.getImageQualityEnum(value, false);
    if (image_quality == undefined) return;
    this.setOption("image-quality", value);
    const option = message.OptionMessage.fromPartial({ image_quality });
    const misc = message.Misc.fromPartial({ option });
    this._ws?.sendMessage({ misc });
  }

  private resetVideo() {
    this.video?.abort();
    clearTimeout(this.videoTimeout);
    this.videoTimeout = undefined;
    this.video = undefined;
    this.decodeBatch = undefined;
    this.videoQueue = [];
    this.needsKeyframe = false;
    this.refreshAfter = 0;
    this.firstDraw = true;
  }

  private videoError() {
    this.msgbox("error", "Video", "Video decoder unavailable");
    this.close();
  }

  async loadVideoDecoder() {
    if (this.closed) return;
    this.resetVideo();
    this.video = new AbortController();
    const { signal } = this.video;
    if (!this.useWasm) {
      this.decodeBatch = nativeVp9(signal, () => {
        if (!signal.aborted && !this.useWasm) this.fallbackVideo();
      });
      if (this.decodeBatch) return;
      this.useWasm = true;
    }
    const timeout = setTimeout(() => {
      if (!signal.aborted && !this.decodeBatch) this.videoError();
    }, 15000);
    signal.addEventListener("abort", () => clearTimeout(timeout), { once: true });
    try {
      const decoder = await loadVp9(signal, guestMode || webViewer);
      if (signal.aborted) return;
      this.decodeBatch = (frames, done) => {
        let pending = frames.length;
        for (const frame of frames) {
          // OGV transfers the buffer to its worker. Do not detach a shared
          // protobuf message when it contains several encoded frames.
          decoder.processFrame(frame.data.slice().buffer, (ok: boolean) => {
            if (!signal.aborted && --pending === 0) done(ok ? decoder.frameBuffer : undefined);
          });
        }
      };
      this.refreshAfterGap();
      this.decodeNext();
    } catch {
      if (!signal.aborted) this.videoError();
    } finally {
      clearTimeout(timeout);
    }
  }
}

function setting(key: string): string {
  // The account belongs to this deployment. Classic user overrides are private to the classic client.
  if (webViewer) return (window as any).lumapierConfig?.[key] || "";
  return localStorage.getItem(key) || "";
}

function getDefaultUri(isRelay: Boolean = false): string {
  const wsUri = getConfiguredWsUri(isRelay);
  if (wsUri) return wsUri;
  const host = setting("custom-rendezvous-server");
  return getrUriFromRs(host || HOST, isRelay);
}

function getConfiguredWsUri(isRelay: Boolean = false): string {
  const explicit = getConfiguredString(isRelay ? "ws_relay_host" : "ws_id_host");
  if (explicit) return normalizeWsUri(explicit);
  const configured = getConfiguredString("ws_host");
  if (!configured) return "";
  return normalizeWsUri(configured, isRelay ? WS_HOST_PATHS.relay : WS_HOST_PATHS.rendezvous);
}

function getConfiguredString(name: string): string {
  if (webViewer) return setting(name.replace(/_/g, "-")).trim();
  const configured = (window as any)[name];
  if (typeof configured === "string" && configured.trim()) {
    return configured.trim();
  }
  const key = name.replace(/_/g, "-");
  return (localStorage.getItem(key) || "").trim();
}

function normalizeWsUri(value: string, path: string = ""): string {
  let base = value.trim();
  if (!base) return "";
  base = base.replace(/^http:\/\//i, "ws://").replace(/^https:\/\//i, "wss://");
  if (base.startsWith("/")) {
    base = SCHEMA + location.host + base;
  }
  if (!/^wss?:\/\//i.test(base)) {
    base = SCHEMA + base.replace(/^\/+/, "");
  }
  return base.replace(/\/+$/, "") + path;
}
/*
function isHttps() {
  return window.location.protocol === "https:"
}

function domain(uri: string) {
    return uri.indexOf(":") > 0 ? uri.split(":")[0] : uri
}*/

function getrUriFromRs(
  uri: string,
  isRelay: Boolean = false,
  roffset: number = 0
): string {
    //v2
  //if (isHttps()) return "wss://" + domain(uri) + "/ws/" + (isRelay ? "relay" : "id");
  if (uri.indexOf(":") > 0) {
    const tmp = uri.split(":");
    const port = parseInt(tmp[1]);
    uri = tmp[0] + ":" + (port + (isRelay ? roffset || 3 : 2));
  } else {
    uri += ":" + (PORT + (isRelay ? 3 : 2));
  }
  return SCHEMA + uri;
}

function hash(datas: (string | Uint8Array)[]): Uint8Array {
  const hasher = new sha256.Hash();
  datas.forEach((data) => {
    if (typeof data == "string") {
      data = new TextEncoder().encode(data);
    }
    return hasher.update(data);
  });
  return hasher.digest();
}
