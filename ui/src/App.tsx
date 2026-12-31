import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { invoke, listen } from "./lib/bridge";
import { entriesForUpdate, type ChangelogEntry } from "./lib/changelog";
import { PAGES, type PageKey } from "./lib/nav";
import type { AppInfo } from "./lib/types";
import { useApp } from "./store/app";
import { useQueue } from "./store/queue";
import { Titlebar } from "./components/Titlebar";
import { Sidebar, type IslandParent } from "./components/Sidebar";
import { Toaster } from "./components/Toaster";
import { ChangelogModal } from "./components/ChangelogModal";
import { OobeOverlay } from "./components/oobe/OobeOverlay";
import { ConvertPage } from "./pages/ConvertPage";
import { StudioPage } from "./pages/StudioPage";
import { QueuePage } from "./pages/QueuePage";
import { VerifyPage } from "./pages/VerifyPage";
import { ReportPage } from "./pages/ReportPage";
import { SettingsPage } from "./pages/SettingsPage";
import { SplitPage } from "./pages/SplitPage";
import { SoundPackPage } from "./pages/SoundPackPage";

function useGlobalDrop() {
  useEffect(() => {
    const cleanups: Array<() => void> = [];
    const enter = () => window.dispatchEvent(new Event("rpc-drag-enter"));
    const leave = () => window.dispatchEvent(new Event("rpc-drag-leave"));
    const drop = (paths: string[]) => {
      leave();
      if (paths.length) window.dispatchEvent(new CustomEvent("rpc-file-drop", { detail: paths }));
    };

    void (async () => {
      cleanups.push(await listen("tauri://drag-enter", enter));
      cleanups.push(await listen("tauri://drag-leave", leave));
      cleanups.push(await listen<{ paths: string[] }>("tauri://drag-drop", (event) => drop(event.paths ?? [])));
    })();

    const onDragOver = (event: DragEvent) => {
      event.preventDefault();
      enter();
    };
    const onDragLeave = (event: DragEvent) => {
      if (!event.relatedTarget) leave();
    };
    const onDrop = (event: DragEvent) => {
      event.preventDefault();
      const files = Array.from(event.dataTransfer?.files ?? []);
      drop(files.map((file) => `D:\\ResourcePacks\\${file.name}`));
    };
    window.addEventListener("dragover", onDragOver);
    window.addEventListener("dragleave", onDragLeave);
    window.addEventListener("drop", onDrop);
    return () => {
      cleanups.forEach((fn) => fn());
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("dragleave", onDragLeave);
      window.removeEventListener("drop", onDrop);
    };
  }, []);
}

export default function App() {
  const [page, setPage] = useState<PageKey>("convert");
  const [islandParent, setIslandParent] = useState<IslandParent | null>(null);
  const [collapsed, setCollapsed] = useState(() => (typeof window !== "undefined" ? window.innerWidth < 1200 : false));

  const navigate = useCallback((nextPage: PageKey) => {
    setIslandParent(null);
    setPage(nextPage);
  }, []);
  const init = useApp((s) => s.init);
  const ready = useApp((s) => s.ready);
  const patchSettings = useApp((s) => s.patchSettings);
  const persistSettings = useApp((s) => s.persistSettings);
  const queueCount = useQueue((s) => s.items.length);

  const [appVersion, setAppVersion] = useState<string | null>(null);
  const [updateEntries, setUpdateEntries] = useState<ChangelogEntry[]>([]);
  const [changelogOpen, setChangelogOpen] = useState(false);
  const [oobeOpen, setOobeOpen] = useState(false);
  const changelogChecked = useRef(false);

  useGlobalDrop();

  useEffect(() => {
    void init();
  }, [init]);

  useEffect(() => {
    if (!ready || changelogChecked.current) return;
    changelogChecked.current = true;
    const currentSettings = useApp.getState().settings;
    const needsOobe = !currentSettings.oobeCompleted;
    if (needsOobe) {
      setOobeOpen(true);
    }
    let alive = true;
    void (async () => {
      try {
        const info = await invoke<AppInfo>("get_app_info");
        if (!alive) return;
        setAppVersion(info.version);
        if (needsOobe) return;
        const lastSeen = useApp.getState().settings.lastSeenVersion ?? "";
        const entries = entriesForUpdate(lastSeen, info.version);
        if (entries.length > 0) {
          setUpdateEntries(entries);
          setChangelogOpen(true);
        }
      } catch {
        // The app remains usable if the version lookup fails.
      }
    })();
    return () => {
      alive = false;
    };
  }, [ready]);

  const dismissChangelog = () => {
    setChangelogOpen(false);
    if (!appVersion) return;
    patchSettings({ lastSeenVersion: appVersion });
    void persistSettings();
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!event.ctrlKey && !event.metaKey) return;
      const target = event.target as HTMLElement | null;
      if (target && /^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName)) return;
      const found = PAGES.find((item) => item.shortcut === event.key);
      if (found) {
        event.preventDefault();
        navigate(found.key);
      }
    };
    const onNavigate = (event: Event) => {
      const detail = (event as CustomEvent<PageKey>).detail;
      if (detail) navigate(detail);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("rpc-navigate", onNavigate);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("rpc-navigate", onNavigate);
    };
  }, []);

  const pageTitle = useMemo(() => PAGES.find((item) => item.key === page)?.label ?? "", [page]);

  const content = (() => {
    switch (page) {
      case "studio":
        return <StudioPage onIslandChange={setIslandParent} />;
      case "queue":
        return <QueuePage />;
      case "verify":
        return <VerifyPage />;
      case "report":
        return <ReportPage />;
      case "settings":
        return <SettingsPage onOpenOobe={() => setOobeOpen(true)} />;
      case "split":
        return <SplitPage onIslandChange={setIslandParent} />;
      case "sound":
        return <SoundPackPage />;
      default:
        return <ConvertPage />;
    }
  })();

  return (
    <div className="app-bg flex h-screen w-screen flex-col overflow-hidden">
      <Titlebar pageTitle={pageTitle} />
      <div className="flex min-h-0 flex-1">
        <Sidebar
          page={page}
          onChange={navigate}
          collapsed={collapsed}
          onToggleCollapsed={() => setCollapsed((prev) => !prev)}
          queueCount={queueCount}
          islandParent={islandParent}
        />
        <main className="@container relative min-w-0 flex-1">
          <div className="scroll-area h-full overflow-y-auto overflow-x-hidden">
            <div className="mx-auto w-full max-w-[1260px] px-8 pb-16 pt-7">
              <AnimatePresence mode="wait">
                <motion.div
                  key={page}
                  initial={{ opacity: 0, y: 10 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -6 }}
                  transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                >
                  {content}
                </motion.div>
              </AnimatePresence>
            </div>
          </div>
          {!ready && (
            <div className="absolute inset-0 z-10 flex items-center justify-center bg-canvas/60 backdrop-blur-sm">
              <div className="flex items-center gap-3 text-[12.5px] text-muted">
                <span className="h-2 w-2 animate-pulse rounded-full bg-accent" />
                正在载入本地引擎…
              </div>
            </div>
          )}
        </main>
      </div>
      <OobeOverlay
        open={oobeOpen}
        version={appVersion}
        onComplete={(landingPage) => {
          setOobeOpen(false);
          navigate(landingPage);
        }}
      />
      <ChangelogModal
        open={changelogOpen}
        onClose={dismissChangelog}
        entries={updateEntries}
        currentVersion={appVersion}
      />
      <Toaster />
    </div>
  );
}


