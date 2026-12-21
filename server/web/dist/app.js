var c=document.getElementById("app");function a(e){return String(e??"").replace(/[&<>"']/g,(n)=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"})[n])}function t(e,n){return`<div class="kv"><span class="k">${a(e)}</span><span class="v">${a(n)}</span></div>`}function u(e){if(e.remainingSeconds===null)return"—";if(e.remainingSeconds<=0)return"已到期，等待恢复";let n=Math.floor(e.remainingSeconds/60),i=e.remainingSeconds%60;return n>0?`${n} 分 ${i} 秒`:`${i} 秒`}function o(e){return e===null?"读取失败":`${e.toFixed(1)}°C`}function m(e,n,i){let s=e.watchdogRunning?'<span class="badge on">运行中</span>':e.disablesleep==="1"?'<span class="badge warn">休眠已禁用但看门狗未运行</span>':'<span class="badge off">未运行</span>',r=e.staleWarning?'<div class="alert">休眠已被禁用但看门狗未运行——重启残留。请执行 watchdawg off 恢复。</div>':"",d=n&&n.lines.length?n.lines.join(`
`):n&&n.missing?"（暂无日志文件）":"（日志为空）";c.innerHTML=`
    <header>
      <h1>watchdawg 看门狗</h1>
      ${s}
      <span class="sub">更新于 ${a(i.toLocaleTimeString("zh-CN"))}</span>
      <span style="flex:1"></span>
      <button id="refresh">刷新</button>
    </header>
    ${r}
    <div class="grid">
      <div class="card">
        <h2>剩余时间</h2>
        <div class="big">${a(u(e))}</div>
        ${t("看门狗进程",e.pid!==null?"PID "+e.pid:"未运行")}
        ${t("disablesleep",e.disablesleep)}
      </div>
      <div class="card">
        <h2>电源</h2>
        <div class="big">${a(e.batteryPercent!==null?e.batteryPercent+"%":"—")}</div>
        ${t("供电来源",e.onAC===!0?"插电":e.onAC===!1?"电池":"未知")}
        ${t("电量保护线",e.batteryFloor+"%")}
      </div>
      <div class="card">
        <h2>温度</h2>
        <div class="big">${a(o(e.socTemp))}</div>
        ${t("SoC 过热阈值",e.tempLimit+"°C × "+e.tempStreak+" 次")}
        ${t("电池温度",o(e.battTemp)+" / "+e.battTempLimit+"°C")}
        ${t("风扇转速",e.fanRpm===null?"—":e.fanRpm+" RPM")}
      </div>
    </div>
    <div class="card">
      <h2>配置</h2>
      <div class="grid">
        <div>${t("默认时长",e.defaultMinutes+" 分钟")}${t("检查间隔",e.checkInterval+" 秒")}</div>
        <div>${t("过热保护",e.smcReadable?"可用":"不可用（SMC 读取失败）")}${t("SMC 数据源",e.smcTool)}</div>
        <div>${t("状态目录",e.stateDir)}${t("日志文件",e.logFile)}</div>
      </div>
    </div>
    <div class="card">
      <div class="row"><h2>看门狗日志（最近 120 行）</h2></div>
      <pre class="log">${a(d)}</pre>
    </div>
  `,document.getElementById("refresh")?.addEventListener("click",()=>void l(!0))}async function l(e=!1){try{let n=await fetch("/api/status",{cache:"no-store"});if(!n.ok)throw Error("HTTP "+n.status);let i=await n.json(),s=null;try{let r=await fetch("/api/log?lines=120",{cache:"no-store"});if(r.ok)s=await r.json()}catch{}m(i,s,new Date)}catch(n){if(e)c.innerHTML=`<p class="err">无法读取状态：${a(n.message)}</p>`}}l(!0);window.setInterval(()=>{if(!document.hidden)l()},5000);
