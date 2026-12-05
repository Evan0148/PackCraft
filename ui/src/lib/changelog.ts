export interface ChangelogEntry {
  version: string;
  date: string;
  title: string;
  changes: string[];
}

// 发布新版本时在数组顶部添加一条，version 必须与 workspace 版本一致。
export const CHANGELOG: ChangelogEntry[] = [
  {
    version: "0.6.1",
    date: "2026-12-05",
    title: "自动更新与分离音效",
    changes: [
      "自动更新在 Program Files 等受保护目录下会请求 UAC 管理员授权，授权后替换 EXE 并重启。",
      "取消授权时保留当前版本并显示明确提示；可写目录继续使用无提权的快速更新。",
      "新增更新包 SHA-256 校验和管理员更新进程的受限目标校验。",
      "分离覆盖包新增音效分组，可单独导出 sounds.json 与声音文件。",
    ],
  },
  {
    version: "0.6.0",
    date: "2026-12-05",
    title: "更新日志、1.21.11 修复与客户端部署",
    changes: [
      "新增：应用更新后首次启动展示本次更新日志，设置页可再次查看。",
      "修复 1.21.10 / 1.21.11 核心着色器迁移：LineWidth 顶点属性、Globals / Fog uniform block、雾距离顶点输出。",
      "修复 CIT 模型 ../ 相对贴图未解析、转换后贴图丢失的问题；兼容 pack.mcmeta 描述中的裸换行。",
      "新增官方 1.21.11 着色器基准，1.21.11 不再复用 1.21.10。",
      "客户端部署支持探测多个网易 / MCL 客户端并显示版本，支持 1.21 目标。",
      "混淆包 / 加密包会给出明确提示，不再只显示底层压缩错误。",
    ],
  },
  {
    version: "0.5.0",
    date: "2026-11-30",
    title: "真实预览与界面细节",
    changes: [
      "转换页新增真实 Minecraft 预览，分析后可看到包图标与自定义天空全景。",
      "界面细节、动效与主题配色优化。",
    ],
  },
  {
    version: "0.4.0",
    date: "2026-11-29",
    title: "Inno Setup 安装器与 Gitee 镜像",
    changes: [
      "Windows 安装器改用 Inno Setup，自动更新通过便携 ZIP 替换单文件 EXE。",
      "新增 Gitee 发行镜像与独立更新清单，下载失败时自动切换源。",
    ],
  },
  {
    version: "0.3.1",
    date: "2026-11-29",
    title: "Gitee 更新修复",
    changes: ["修复 Gitee 清单路径与附件上传，更新源回退更稳定。"],
  },
  {
    version: "0.3.0",
    date: "2026-11-29",
    title: "应用内更新",
    changes: [
      "新增应用内检查更新、签名校验与自动安装。",
      "版本号改为语义化版本，设置页加入更新控件。",
    ],
  },
];

export const LATEST_CHANGELOG_VERSION = CHANGELOG[0]?.version ?? "";

function versionParts(version: string): number[] {
  return version
    .split("-")[0]
    .split(".")
    .map((part) => {
      const value = Number.parseInt(part, 10);
      return Number.isFinite(value) ? value : 0;
    });
}

export function compareVersions(a: string, b: string): number {
  const left = versionParts(a);
  const right = versionParts(b);
  for (let index = 0; index < Math.max(left.length, right.length); index += 1) {
    const diff = (left[index] ?? 0) - (right[index] ?? 0);
    if (diff !== 0) return diff;
  }
  return 0;
}

export function entriesForUpdate(lastSeen: string, current: string): ChangelogEntry[] {
  if (!current.trim()) return [];
  const upToCurrent = CHANGELOG.filter((entry) => compareVersions(entry.version, current) <= 0);
  if (!lastSeen.trim()) {
    const exact = upToCurrent.find((entry) => compareVersions(entry.version, current) === 0);
    return exact ? [exact] : upToCurrent.slice(0, 1);
  }
  return upToCurrent.filter((entry) => compareVersions(entry.version, lastSeen) > 0);
}
