const labels = {
  zh: {
    owner: "所属账号", ownerId: "所属账号 ID", localUser: "系统用户名", unassigned: "未绑定账号",
    invalid: "请输入有效账号 ID，填 0 可查看未绑定设备。",
    unsupported: "服务端未确认设备归属，已停止显示结果。请升级服务端或清除账号条件。",
    presets: "按全站设备状态筛选并替换当前条件", narrow: "筛选", all: "全部设备",
    identity: "设备 / ID", heartbeat: "状态 / 最近心跳", remote: "远程连接",
    discard: (count: number) => `切换视图会清除已选的 ${count} 台设备。要继续吗？`,
  },
  en: {
    owner: "Owner", ownerId: "Owner ID", localUser: "OS username", unassigned: "Unassigned",
    invalid: "Enter an account ID or 0 for unassigned devices.",
    unsupported: "The server did not confirm device ownership. Upgrade it or clear the owner filter to view results.",
    presets: "Replace filters with a fleet-wide view", narrow: "Filter by", all: "All devices",
    identity: "Device / ID", heartbeat: "Status / last heartbeat", remote: "Remote access",
    discard: (count: number) => `Switching views will clear your device selection (${count}). Continue?`,
  },
  ru: {
    owner: "Владелец", ownerId: "ID владельца", localUser: "Пользователь ОС", unassigned: "Без владельца",
    invalid: "Введите ID владельца или 0 для устройств без владельца.",
    unsupported: "Сервер не подтвердил владельца. Обновите сервер или сбросьте фильтр владельца для показа результатов.",
    presets: "Заменить текущие фильтры выборкой по всем устройствам", narrow: "Фильтр по", all: "Все устройства",
    identity: "Устройство / ID", heartbeat: "Статус / последний сигнал", remote: "Подключение",
    discard: (count: number) => `При смене вида выбор устройств (${count}) будет сброшен. Продолжить?`,
  },
};

export function fleetLabels(language: string) {
  return language.startsWith("zh") ? labels.zh : language.startsWith("ru") ? labels.ru : labels.en;
}
