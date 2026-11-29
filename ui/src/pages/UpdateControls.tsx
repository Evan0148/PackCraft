import { isTauri } from "../lib/bridge";
import { Button } from "../components/ui";
import { updatePending, useUpdate } from "../store/update";

export function UpdateControls() {
  const state = useUpdate((s) => s.state);
  const check = useUpdate((s) => s.check);
  const install = useUpdate((s) => s.install);
  if (!isTauri) return null;

  let status: string;
  switch (state.kind) {
    case "idle": status = "仅在点击检查时连接发行源。"; break;
    case "checking": status = "正在检查更新…"; break;
    case "disabled": status = "当前构建未启用自动更新，请使用正式发行版。"; break;
    case "current": status = "已是最新正式版。"; break;
    case "available": status = `发现新版 v${state.version}。安装时会重启，请先保存当前工作。`; break;
    case "downloading": {
      const mib = (state.received / (1024 * 1024)).toFixed(1);
      status = state.total
        ? `正在下载更新：${Math.min(100, Math.floor(state.received / state.total * 100))}%`
        : `正在下载更新：已下载 ${mib} MiB`;
      break;
    }
    case "installing": status = "正在验证并安装更新，应用即将重启…"; break;
    case "error": status = state.message; break;
  }

  const canInstall = state.kind === "available" || (state.kind === "error" && state.offer !== undefined);
  return (
    <div className="panel-flat flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5">
      <div className="min-w-0 flex-1 basis-52">
        <div className="text-[12px] font-medium text-ink">应用更新</div>
        <p className="mt-1 break-words text-[11.5px] text-muted" role="status">{status}</p>
      </div>
      <div className="flex flex-wrap gap-2">
        <Button onClick={() => void check()} disabled={updatePending(state) || state.kind === "disabled"}>
          检查更新
        </Button>
        {canInstall && (
          <Button variant="primary" onClick={() => void install()}>
            {state.kind === "error" ? "重试安装" : "下载并安装"}
          </Button>
        )}
      </div>
    </div>
  );
}
