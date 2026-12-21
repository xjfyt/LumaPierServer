import { preference } from "./client";

const zh = {
  app: "网页远控", console: "管理控制台", classic: "经典版", help: "使用帮助",
  signIn: "登录", signOut: "退出登录", account: "登录客户端", username: "用户名", password: "密码",
  accountHint: "请使用此服务器上的客户端账号。", authenticator: "验证器动态码", email: "邮箱验证码",
  verify: "验证并登录", close: "关闭", wait: "请稍候", invalid: "请检查账号、密码或验证码后重试。",
  failed: "暂时无法访问服务器，请稍后重试。", expired: "登录已失效，请重新登录。",
  differentAccount: "当前网页账号与控制台不同。请切换账号后从控制台重新发起连接。",
  retry: "重试", storage: "无法使用浏览器存储。请允许此站点保存数据，检查可用空间后重试。",
  review: "已登录，请核对 ID 后点击“连接”。", clearRecent: "清空记录",
  confirmClear: "确定清空当前账号在此浏览器中的最近连接记录吗？",
  title: "连接远程设备", hint: "输入对方设备上显示的 ID，发起远程桌面连接。",
  id: "远程 ID", placeholder: "输入远程 ID", connect: "连接", clear: "清空输入",
  invalidId: "请填写有效的设备 ID。带空格的数字可以直接粘贴。",
  tip: "仅连接你有权访问的设备。", recent: "最近连接", devices: "设备列表",
  noRecent: "暂无连接记录", noRecentHint: "成功连接后，最近使用的设备会出现在这里。",
  noDevices: "暂时没有可用设备", noDevicesHint: "请联系管理员分配设备，或在上方输入远程 ID。",
  loggedOut: "登录后查看设备", loggedOutHint: "使用客户端账号查看最近连接和已分配的设备。",
  previous: "上一页", next: "下一页", refresh: "刷新", grid: "网格视图", list: "列表视图",
  howTitle: "如何发起连接", where: "获取设备 ID", whereHint: "请对方打开客户端，找到本机 ID。你也可以从设备列表中选择。",
  confirm: "等待对方确认", confirmHint: "连接请求发出后，等待对方同意，或按设备设置输入设备密码。",
  finish: "结束会话", finishHint: "使用完毕请断开连接。在共用电脑上，请同时退出账号。",
  language: "界面语言", light: "切换到浅色", dark: "切换到深色",
};
export type Messages = typeof zh;
const en: Messages = {
  app: "Web client", console: "Admin console", classic: "Classic", help: "Help",
  signIn: "Sign in", signOut: "Sign out", account: "Sign in to the client", username: "Username", password: "Password",
  accountHint: "Use your client account on this server.", authenticator: "Authenticator code", email: "Email code",
  verify: "Verify and sign in", close: "Close", wait: "Please wait", invalid: "Check your credentials or verification code and try again.",
  failed: "The server is unavailable. Try again later.", expired: "Your session has expired. Sign in again.",
  differentAccount: "The web client and console use different accounts. Switch accounts and try again from the console.",
  retry: "Retry", storage: "Browser storage is unavailable. Allow site data and check free space, then try again.",
  review: "Signed in. Check the device ID and select Connect to continue.", clearRecent: "Clear history",
  confirmClear: "Clear this account’s recent connections in this browser?",
  title: "Connect to a device", hint: "Enter the ID shown on the remote device to request access.",
  id: "Remote ID", placeholder: "Enter remote ID", connect: "Connect", clear: "Clear input",
  invalidId: "Enter a valid device ID. Spaces in numeric IDs are fine.",
  tip: "Only connect to devices you have permission to access.", recent: "Recent", devices: "Devices",
  noRecent: "No recent connections", noRecentHint: "Devices will appear here after your first connection.",
  noDevices: "No devices available", noDevicesHint: "Ask your administrator for access or enter a remote ID above.",
  loggedOut: "Sign in to view devices", loggedOutHint: "Use your client account to see recent connections and assigned devices.",
  previous: "Previous", next: "Next", refresh: "Refresh", grid: "Grid view", list: "List view",
  howTitle: "How to connect", where: "Get the ID", whereHint: "Ask the other person for their ID or select a device from the list.",
  confirm: "Wait for approval", confirmHint: "Wait for the other person to accept or use the device password when prompted.",
  finish: "End your session", finishHint: "Disconnect when you finish. Sign out on shared computers.",
  language: "Language", light: "Switch to light mode", dark: "Switch to dark mode",
};
const ru: Messages = {
  app: "Веб-клиент", console: "Консоль", classic: "Классический вид", help: "Справка",
  signIn: "Войти", signOut: "Выйти", account: "Вход в клиент", username: "Имя пользователя", password: "Пароль",
  accountHint: "Используйте учётную запись клиента на этом сервере.", authenticator: "Код из приложения", email: "Код из письма",
  verify: "Подтвердить и войти", close: "Закрыть", wait: "Подождите", invalid: "Проверьте данные учётной записи или код и повторите попытку.",
  failed: "Сервер недоступен. Повторите попытку позже.", expired: "Сеанс истёк. Войдите снова.",
  differentAccount: "Учётные записи веб-клиента и консоли различаются. Смените учётную запись и повторите подключение из консоли.",
  retry: "Повторить", storage: "Хранилище браузера недоступно. Разрешите сайту сохранять данные, проверьте свободное место и повторите попытку.",
  review: "Вы вошли. Проверьте ID устройства и нажмите «Подключиться».", clearRecent: "Очистить историю",
  confirmClear: "Очистить историю подключений этой учётной записи в этом браузере?",
  title: "Удалённый доступ", hint: "Введите ID удалённого устройства, чтобы запросить подключение.",
  id: "Удалённый ID", placeholder: "Введите ID", connect: "Подключиться", clear: "Очистить",
  invalidId: "Укажите верный ID устройства. В числовом ID допустимы пробелы.",
  tip: "Подключайтесь только к устройствам с разрешения владельца.", recent: "Недавние", devices: "Устройства",
  noRecent: "Недавних подключений нет", noRecentHint: "Здесь появятся устройства после первого подключения.",
  noDevices: "Нет доступных устройств", noDevicesHint: "Обратитесь к администратору или введите ID выше.",
  loggedOut: "Войдите, чтобы увидеть устройства", loggedOutHint: "Здесь будут недавние подключения и назначенные устройства.",
  previous: "Назад", next: "Далее", refresh: "Обновить", grid: "Плитки", list: "Список",
  howTitle: "Как подключиться", where: "Узнайте ID", whereHint: "Спросите ID у владельца или выберите устройство в списке.",
  confirm: "Дождитесь подтверждения", confirmHint: "Дождитесь разрешения или введите пароль устройства по запросу.",
  finish: "Завершите сеанс", finishHint: "Отключитесь после работы. На общем компьютере выйдите из учётной записи.",
  language: "Язык", light: "Светлая тема", dark: "Тёмная тема",
};

export const messages = { "zh-CN": zh, en, ru };
export type Language = keyof typeof messages;
export function language(): Language {
  const lang = (preference("language") || navigator.language).toLowerCase();
  return lang.startsWith("zh") ? "zh-CN" : lang.startsWith("ru") ? "ru" : "en";
}
