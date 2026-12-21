// watchdawg dashboard frontend: polls the Go server, which in turn asks the
// Rust binary for `status --json`. Rendering only — no power logic lives here.

interface Status {
  disablesleep: string;
  watchdogRunning: boolean;
  pid: number | null;
  remainingSeconds: number | null;
  expired: boolean;
  batteryPercent: number | null;
  onAC: boolean | null;
  batteryFloor: number;
  tempLimit: number;
  tempStreak: number;
  battTempLimit: number;
  smcTool: string;
  smcReadable: boolean;
  socTemp: number | null;
  battTemp: number | null;
  fanRpm: number | null;
  staleWarning: boolean;
  logFile: string;
  stateDir: string;
  defaultMinutes: number;
  checkInterval: number;
  now: number;
}

interface LogResponse { lines: string[]; missing?: boolean }

const app = document.getElementById('app') as HTMLElement;

function esc(v: unknown): string {
  return String(v ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c] as string));
}

function kv(k: string, v: string): string {
  return `<div class="kv"><span class="k">${esc(k)}</span><span class="v">${esc(v)}</span></div>`;
}

function formatRemaining(s: Status): string {
  if (s.remainingSeconds === null) return '—';
  if (s.remainingSeconds <= 0) return '已到期，等待恢复';
  const m = Math.floor(s.remainingSeconds / 60);
  const sec = s.remainingSeconds % 60;
  return m > 0 ? `${m} 分 ${sec} 秒` : `${sec} 秒`;
}

function batteryText(s: Status): string {
  if (s.batteryPercent === null) return '未知';
  const src = s.onAC === true ? '插电' : s.onAC === false ? '电池' : '未知';
  return `${s.batteryPercent}% (${src})`;
}

function tempText(v: number | null): string {
  return v === null ? '读取失败' : `${v.toFixed(1)}°C`;
}

function render(s: Status, log: LogResponse | null, updatedAt: Date): void {
  const badge = s.watchdogRunning
    ? '<span class="badge on">运行中</span>'
    : s.disablesleep === '1'
      ? '<span class="badge warn">休眠已禁用但看门狗未运行</span>'
      : '<span class="badge off">未运行</span>';

  const stale = s.staleWarning
    ? '<div class="alert">休眠已被禁用但看门狗未运行——重启残留。请执行 watchdawg off 恢复。</div>'
    : '';

  const logText = log && log.lines.length
    ? log.lines.join('\n')
    : (log && log.missing ? '（暂无日志文件）' : '（日志为空）');

  app.innerHTML = `
    <header>
      <h1>watchdawg 看门狗</h1>
      ${badge}
      <span class="sub">更新于 ${esc(updatedAt.toLocaleTimeString('zh-CN'))}</span>
      <span style="flex:1"></span>
      <button id="refresh">刷新</button>
    </header>
    ${stale}
    <div class="grid">
      <div class="card">
        <h2>剩余时间</h2>
        <div class="big">${esc(formatRemaining(s))}</div>
        ${kv('看门狗进程', s.pid !== null ? 'PID ' + s.pid : '未运行')}
        ${kv('disablesleep', s.disablesleep)}
      </div>
      <div class="card">
        <h2>电源</h2>
        <div class="big">${esc(s.batteryPercent !== null ? s.batteryPercent + '%' : '—')}</div>
        ${kv('供电来源', s.onAC === true ? '插电' : s.onAC === false ? '电池' : '未知')}
        ${kv('电量保护线', s.batteryFloor + '%')}
      </div>
      <div class="card">
        <h2>温度</h2>
        <div class="big">${esc(tempText(s.socTemp))}</div>
        ${kv('SoC 过热阈值', s.tempLimit + '°C × ' + s.tempStreak + ' 次')}
        ${kv('电池温度', tempText(s.battTemp) + ' / ' + s.battTempLimit + '°C')}
        ${kv('风扇转速', s.fanRpm === null ? '—' : s.fanRpm + ' RPM')}
      </div>
    </div>
    <div class="card">
      <h2>配置</h2>
      <div class="grid">
        <div>${kv('默认时长', s.defaultMinutes + ' 分钟')}${kv('检查间隔', s.checkInterval + ' 秒')}</div>
        <div>${kv('过热保护', s.smcReadable ? '可用' : '不可用（SMC 读取失败）')}${kv('SMC 数据源', s.smcTool)}</div>
        <div>${kv('状态目录', s.stateDir)}${kv('日志文件', s.logFile)}</div>
      </div>
    </div>
    <div class="card">
      <div class="row"><h2>看门狗日志（最近 120 行）</h2></div>
      <pre class="log">${esc(logText)}</pre>
    </div>
  `;
  document.getElementById('refresh')?.addEventListener('click', () => void tick(true));
}

async function tick(force = false): Promise<void> {
  try {
    const res = await fetch('/api/status', { cache: 'no-store' });
    if (!res.ok) throw new Error('HTTP ' + res.status);
    const s = (await res.json()) as Status;
    let log: LogResponse | null = null;
    try {
      const lr = await fetch('/api/log?lines=120', { cache: 'no-store' });
      if (lr.ok) log = (await lr.json()) as LogResponse;
    } catch { /* log is optional */ }
    render(s, log, new Date());
  } catch (e) {
    if (force) app.innerHTML = `<p class="err">无法读取状态：${esc((e as Error).message)}</p>`;
  }
}

void tick(true);
window.setInterval(() => { if (!document.hidden) void tick(); }, 5000);
