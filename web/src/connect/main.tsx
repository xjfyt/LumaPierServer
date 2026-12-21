import { useEffect, useRef, useState, type FormEvent } from "react";
import { createRoot } from "react-dom/client";
import {
  ArrowClockwise, ArrowRight, ArrowSquareOut, CaretLeft, CaretRight, ClockCounterClockwise,
  Desktop, Devices, Eye, GlobeHemisphereWest, List, MonitorArrowUp, Moon, Question,
  ShieldCheck, SignOut, SquaresFour, Sun, UserCircle, X,
} from "@phosphor-icons/react";
import {
  classic, clearRecent, ClientError, clientSession, connectionEntry, currentAccount, directory, formatId, matchesOwnedDevice, normalizeId,
  pageSize, preference, prepareConnection, recentDevices, recentKey, savePreference,
  signIn, signOut, StorageError, type Account, type Challenge, type ConnectionMode, type Device,
} from "./client";
import { isFresh, takeConsoleLaunch, type ConsoleLaunch } from "./handoff";
import { language, messages, type Language, type Messages } from "./messages";
import "./style.css";

function Dialog({ text, watching, onLogin, close }: {
  text: Messages; watching: boolean; onLogin?: (account: Account) => void; close: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [challenge, setChallenge] = useState<Challenge>();
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    ref.current?.showModal();
    ref.current?.querySelector("input")?.focus();
  }, []);
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    setError("");
    setBusy(true);
    try {
      const result = await signIn(new FormData(event.currentTarget), challenge);
      if ("secret" in result) setChallenge(result);
      else onLogin?.(result);
    } catch (reason) {
      setError(reason instanceof StorageError ? text.storage :
        reason instanceof ClientError && reason.status < 500 ? text.invalid : text.failed);
    } finally {
      setBusy(false);
    }
  }
  return <dialog ref={ref} aria-labelledby="dialog-title" onClose={close}
    onCancel={(event) => { if (busy) event.preventDefault(); }}>
    <div className="dialog-title">
      <h2 id="dialog-title">{onLogin ? text.account : text.howTitle}</h2>
      <button className="icon" disabled={busy} aria-label={text.close} onClick={() => ref.current?.close()}><X /></button>
    </div>
    {watching && <p className="watch-badge"><Eye aria-hidden/>{text.watch}</p>}
    {onLogin ? <form onSubmit={submit}>
      {challenge ? <label>{challenge.tfa_type === "tfa_check" ? text.authenticator : text.email}
        <input name="code" autoComplete="one-time-code" inputMode="numeric" autoFocus required />
      </label> : <>
        <p>{text.accountHint}</p>
        <label>{text.username}<input name="username" required autoComplete="username" /></label>
        <label>{text.password}<input name="password" type="password" required autoComplete="current-password" /></label>
      </>}
      {error && <p className="error" role="alert">{error}</p>}
      <button className="primary" disabled={busy}>{busy ? text.wait : challenge ? text.verify : text.signIn}<ArrowRight /></button>
    </form> : <ol>{[[text.where, text.whereHint], [text.confirm, text.confirmHint], [text.finish, text.finishHint]]
      .map(([title, hint]) => <li key={title}><strong>{title}</strong><p>{hint}</p></li>)}</ol>}
  </dialog>;
}

function App({ launch, entry }: { launch?: ConsoleLaunch; entry: { kind: ConnectionMode; id: string } }) {
  const [lang, setLang] = useState<Language>(language);
  const text = messages[lang];
  const [dark, setDark] = useState(() => (preference("appearance") ||
    (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light")) === "dark");
  const [dialog, setDialog] = useState<"login" | "connect" | "help">();
  const [account, setAccount] = useState<Account | null>(null);
  const [checking, setChecking] = useState(true);
  const [id, setId] = useState(() => launch ? "" : entry.id);
  const lockedWatch = entry.kind === "watch";
  const [watching, setWatching] = useState(() => lockedWatch || history.state?.lumapierWatch === true);
  const [invalid, setInvalid] = useState(false);
  const [review, setReview] = useState(false);
  const [error, setError] = useState<"failed" | "expired" | "storage" | "differentAccount">();
  const [recent, setRecent] = useState(false);
  const [list, setList] = useState(false);
  const [page, setPage] = useState(1);
  const [revision, setRevision] = useState(0);
  const [devices, setDevices] = useState<Device[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<"failed" | "storage">();
  const input = useRef<HTMLInputElement>(null);
  const connectButton = useRef<HTMLButtonElement>(null);
  const directoryTab = useRef<HTMLButtonElement>(null);
  const afterLogin = useRef<HTMLButtonElement | null>(null);
  const awaitingLogin = useRef<ConsoleLaunch | undefined>(undefined);
  const cancelled = useRef(false);

  function reviewLaunch(intent: ConsoleLaunch, user: Account) {
    if (user.guid !== intent.owner) {
      setId("");
      setError("differentAccount");
      return;
    }
    setId(intent.id);
    setReview(true);
  }

  async function checkSession(intent?: ConsoleLaunch) {
    setChecking(true);
    setError(undefined);
    try {
      const user = await currentAccount();
      if (cancelled.current) return;
      if (!watching && intent && user && user.guid === intent.owner && isFresh(intent) &&
          await matchesOwnedDevice(intent) && isFresh(intent) && !cancelled.current) {
        location.replace(prepareConnection(intent.id, user.guid, lang, intent.issuedAt));
        return;
      }
      if (cancelled.current) return;
      setAccount(user);
      if (intent && user) reviewLaunch(intent, user);
      else if (intent) {
        awaitingLogin.current = intent;
        setDialog("connect");
      }
    } catch (reason) {
      if (cancelled.current) return;
      setAccount(null);
      if (intent && reason instanceof ClientError && reason.status === 401) {
        awaitingLogin.current = intent;
        setDialog("connect");
      }
      setError(reason instanceof StorageError ? "storage" :
        reason instanceof ClientError && reason.status === 401 ? "expired" : "failed");
    } finally { setChecking(false); }
  }

  useEffect(() => {
    document.documentElement.lang = lang;
    document.title = (watching ? text.watch : text.app) + " · LumaPier";
    document.documentElement.dataset.theme = dark ? "dark" : "light";
  }, [lang, dark, text, watching]);

  useEffect(() => {
    const reload = () => { cancelled.current = true; location.reload(); };
    const leaving = () => { cancelled.current = true; };
    const restore = (event: PageTransitionEvent) => { if (event.persisted) reload(); };
    const changed = (event: StorageEvent) => { if (!event.key || event.key === clientSession) reload(); };
    addEventListener("storage", changed);
    addEventListener("pageshow", restore);
    addEventListener("pagehide", leaving);
    addEventListener("hashchange", reload);
    void checkSession(launch);
    return () => {
      removeEventListener("storage", changed);
      removeEventListener("pageshow", restore);
      removeEventListener("pagehide", leaving);
      removeEventListener("hashchange", reload);
    };
  }, [launch]);

  useEffect(() => {
    // The browser keeps the page inert until the modal leaves the DOM.
    afterLogin.current?.focus();
    afterLogin.current = null;
  }, [account]);

  useEffect(() => {
    setLoadError(undefined);
    setDevices([]);
    setTotal(0);
    setLoading(false);
    if (!account) return;
    if (recent) {
      setDevices(recentDevices(account.guid));
      const sync = (event: StorageEvent) => {
        if (event.key === recentKey(account.guid)) setDevices(recentDevices(account.guid));
      };
      addEventListener("storage", sync);
      return () => removeEventListener("storage", sync);
    }
    const controller = new AbortController();
    setLoading(true);
    directory(page, controller.signal).then((result) => {
      if (controller.signal.aborted) return;
      if (result.total <= (page - 1) * pageSize && page > 1) setPage(1);
      else { setDevices(result.devices); setTotal(result.total); }
    }).catch((reason) => {
      if (controller.signal.aborted) return;
      if (reason instanceof ClientError && reason.status === 401) {
        setAccount(null);
        setReview(false);
        setError("expired");
      } else setLoadError(reason instanceof StorageError ? "storage" : "failed");
    }).finally(() => { if (!controller.signal.aborted) setLoading(false); });
    return () => controller.abort();
  }, [account, recent, page, revision]);

  function editId(value: string) {
    setId(value);
    if (error === "differentAccount") setError(undefined);
    setInvalid(false);
    setReview(false);
  }

  function selectMode(watch: boolean) {
    if (lockedWatch || checking) return;
    // Keep the user's choice when coming back from the viewer or reloading
    // after a session change. It does not affect new tabs or other devices.
    history.replaceState({ ...history.state, lumapierWatch: watch }, "");
    setWatching(watch);
  }

  function connect(value: string) {
    if (unavailable || cancelled.current) return;
    const target = normalizeId(value);
    if (!target) { setInvalid(true); input.current?.focus(); return; }
    setId(target);
    setInvalid(false);
    if (!account) { setDialog("connect"); return; }
    try {
      location.assign(prepareConnection(target, account.guid, lang, Date.now(), watching ? "watch" : "control"));
    } catch (reason) {
      if (reason instanceof ClientError && reason.status === 401) {
        setAccount(null);
        setError("expired");
      } else setError(reason instanceof StorageError ? "storage" : "failed");
    }
  }

  async function logout() {
    setChecking(true);
    try { await signOut(); setAccount(null); editId(""); setError(undefined); }
    catch (reason) { setError(reason instanceof StorageError ? "storage" : "failed"); }
    finally { setChecking(false); }
  }
  function forgetRecent() {
    if (!account || !window.confirm(text.confirmClear)) return;
    try { clearRecent(account.guid); setDevices([]); }
    catch { setError("storage"); }
  }
  const appearance = dark ? text.light : text.dark;
  const busy = loading || checking;
  const checkError = !account && error !== "expired" ? error : undefined;
  const libraryError = checkError || loadError;
  const unavailable = checking || checkError === "storage";
  const targetId = normalizeId(id);
  const showTarget = review || targetId.length > 12;
  const refresh = () => setRevision((value) => value + 1);
  return <>
    <header><div className="top">
      <div className="brand"><img src="/webclient/ui/lumapier.svg" alt="" width={34} height={34}/>
        <strong>LumaPier</strong><span>{text.app}</span>
      </div>
      <nav>
        <button className="icon" aria-label={text.help} title={text.help} onClick={() => setDialog("help")}><Question /></button>
        <label className="icon language" title={text.language}><GlobeHemisphereWest/>
          <select aria-label={text.language} value={lang} onChange={(event) => {
            setLang(event.target.value as Language);
            savePreference("language", event.target.value);
          }}>
            <option value="zh-CN">简体中文</option><option value="en">English</option><option value="ru">Русский</option>
          </select>
        </label>
        <button className="icon" aria-label={appearance} title={appearance} onClick={() => {
          setDark(!dark); savePreference("appearance", dark ? "light" : "dark");
        }}>{dark ? <Sun/> : <Moon/>}</button>
        <div className="account">
          {account ? <><span title={account.name}>{account.display_name || account.name}</span>
            <button className="icon" title={text.signOut} aria-label={text.signOut} disabled={checking} onClick={logout}><SignOut/></button></>
            : <button className="login" disabled={unavailable} onClick={() => setDialog("login")}><UserCircle/>{text.signIn}</button>}
        </div>
      </nav>
    </div></header>
    <main>
      <section className="hero" aria-labelledby="connect-title">
        <h1 id="connect-title">{watching ? text.watchTitle : text.title}</h1>
        <p id="mode-hint" role="status">{watching ? text.watchHint : text.hint}</p>
        {lockedWatch ? <div className="watch-badge"><Eye aria-hidden/>{text.watch}</div> :
          <div className="modes" role="group" aria-label={text.mode}>
            <button disabled={checking} aria-pressed={!watching} onClick={() => selectMode(false)}>
              <Desktop aria-hidden/>{text.control}
            </button>
            <button disabled={checking} aria-pressed={watching} onClick={() => selectMode(true)}>
              <Eye aria-hidden/>{text.watch}
            </button>
          </div>}
        <form className="connect" onSubmit={(event) => { event.preventDefault(); connect(id); }}>
          <div className="id-input">
            <Desktop weight="duotone"/>
            <input ref={input} readOnly={checking && !!launch} aria-label={text.id} autoComplete="off" autoCapitalize="off" autoCorrect="off" enterKeyHint="go" spellCheck={false}
              placeholder={text.placeholder} aria-invalid={invalid} aria-describedby={invalid ? "invalid-id" : undefined}
              onChange={(event) => editId(event.target.value)} value={id} />
            {id && <button className="icon" type="button" aria-label={text.clear} onClick={() => {
              editId(""); input.current?.focus();
            }}><X/></button>}
          </div>
          <button ref={connectButton} className="primary" disabled={unavailable} aria-describedby={showTarget ? "mode-hint review-id" : "mode-hint"}>
            {watching ? text.startWatch : text.connect}<ArrowRight weight="bold"/>
          </button>
        </form>
        {showTarget && <p className="review" role={review ? "status" : undefined} id="review-id">
          {review ? (watching ? text.reviewWatch : text.review) : text.id} <bdi dir="ltr">{formatId(targetId)}</bdi>
        </p>}
        {invalid ? <p className="error" id="invalid-id" role="alert">{text.invalidId}</p>
          : <p className="tip"><ShieldCheck weight="duotone"/>{text.tip}</p>}
      </section>
      {error && !checkError && <p role="alert" className="error">{text[error]}</p>}
      <section className="library" aria-label={text.devices}>
        <div className="bar">
          <div className="tabs">
            <button aria-pressed={recent} onClick={() => setRecent(true)}><ClockCounterClockwise/>{text.recent}</button>
            <button ref={directoryTab} aria-pressed={!recent} onClick={() => { setRecent(false); setPage(1); }}><Devices/>{text.devices}</button>
          </div>
          <div className="tools">
            {account && <button className="icon" disabled={busy} aria-label={text.refresh} title={text.refresh}
              onClick={refresh}><ArrowClockwise/></button>}
            {account && !!devices.length && <div className="switch">
              <button className="icon" aria-label={text.grid} title={text.grid} aria-pressed={!list} onClick={() => setList(false)}><SquaresFour/></button>
              <button className="icon" aria-label={text.list} title={text.list} aria-pressed={list} onClick={() => setList(true)}><List/></button>
            </div>}
          </div>
        </div>
        {busy || libraryError || !account || !devices.length ?
          <div className="empty" role="status">
            {recent ? <MonitorArrowUp weight="duotone"/> : <Devices weight="duotone"/>}
            <strong>{busy ? text.wait : libraryError ? text[libraryError] : !account ? text.loggedOut : recent ? text.noRecent : text.noDevices}</strong>
            {!busy && (libraryError ?
              <button className="text" onClick={checkError ? () => checkSession() : refresh}><ArrowClockwise/>{text.retry}</button> :
              <><p>{!account ? text.loggedOutHint : recent ? text.noRecentHint : text.noDevicesHint}</p>
              {!account && <button className="text" onClick={() => setDialog("login")}>{text.account}<ArrowRight/></button>}</>)}
          </div> :
          <div className={list ? "devices rows" : "devices"}>
            {devices.map((device) => <button key={device.id} className="device" onClick={() => connect(device.id)}
              aria-describedby={watching ? "mode-hint" : undefined}>
              <Desktop weight="duotone"/><span><strong>{device.name || formatId(device.id)}</strong>
                <small>{[device.name ? formatId(device.id) : "", device.platform].filter(Boolean).join(" · ")}</small></span>
              {watching ? <Eye aria-label={text.watch}/> : <ArrowRight />}
            </button>)}
          </div>}
        {account && recent && !busy && !!devices.length &&
          <button className="text forget" onClick={forgetRecent}>{text.clearRecent}</button>}
        {!recent && total > pageSize && <div className="pager">
          <button className="icon" disabled={page === 1} aria-label={text.previous} onClick={() => setPage(page - 1)}><CaretLeft/></button>
          <span>{page} / {Math.ceil(total / pageSize)}</span>
          <button className="icon" disabled={page * pageSize >= total} aria-label={text.next} onClick={() => setPage(page + 1)}><CaretRight/></button>
        </div>}
      </section>
    </main>
    <footer>
      {!watching && <a href={classic}>{text.classic}<ArrowSquareOut/></a>}
      <a href="/_admin/" target="_blank" rel="noopener noreferrer">{text.console}<ArrowSquareOut/></a>
    </footer>
    {dialog && <Dialog text={text} watching={watching} close={() => { awaitingLogin.current = undefined; setDialog(undefined); }} onLogin={dialog !== "help" ? (user) => {
      afterLogin.current = dialog === "connect" ? connectButton.current : directoryTab.current;
      setAccount(user); setDialog(undefined); setError(undefined); setPage(1); setRecent(false);
      const pending = awaitingLogin.current;
      awaitingLogin.current = undefined;
      if (pending) reviewLaunch(pending, user);
      else setReview(dialog === "connect");
    } : undefined} />}
  </>;
}

const launch = takeConsoleLaunch(location.hash);
const entry = connectionEntry(location.hash);
if (entry.kind === "guest") {
  location.replace(classic + location.hash);
} else if (entry.kind === "invalid") {
  const lang = language();
  document.documentElement.lang = lang;
  document.title = messages[lang].invalidLink + " · LumaPier";
  createRoot(document.getElementById("connect-root")!).render(<main>
    <section className="hero" role="alert">
      <h1>{messages[lang].invalidLink}</h1>
      <p>{messages[lang].invalidLinkHint}</p>
    </section>
  </main>);
} else {
  if (launch) history.replaceState(null, "", location.pathname);
  createRoot(document.getElementById("connect-root")!).render(<App launch={launch} entry={entry}/>);
}
