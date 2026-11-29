import { useCallback, useEffect, useRef, useState } from "react";
import { invoke, listen, toJobFailure } from "../../lib/bridge";
import { uid } from "../../lib/format";
import type { ConversionResult, JobProgressEvent, OverlayPackOptions } from "../../lib/types";
import { STAGE_LABEL } from "../../lib/types";
import { useApp } from "../../store/app";

export interface OverlayBuildState {
  busy: boolean;
  stage: string;
  percent: number | null;
  result: ConversionResult | null;
  error: string | null;
}

const INITIAL: OverlayBuildState = {
  busy: false,
  stage: "",
  percent: null,
  result: null,
  error: null,
};

export function useOverlayBuild() {
  const setLastResult = useApp((s) => s.setLastResult);
  const toast = useApp((s) => s.toast);
  const [state, setState] = useState<OverlayBuildState>(INITIAL);
  const jobIdRef = useRef<string | null>(null);
  const unsubRef = useRef<(() => void) | null>(null);

  useEffect(
    () => () => {
      unsubRef.current?.();
    },
    [],
  );

  const build = useCallback(
    async (options: OverlayPackOptions) => {
      const jobId = uid();
      jobIdRef.current = jobId;
      setState({ busy: true, stage: "准备生成…", percent: null, result: null, error: null });

      const unsub = await listen<JobProgressEvent>("job-progress", (event) => {
        if (event.jobId !== jobId) return;
        setState((prev) => ({
          ...prev,
          stage: event.message || STAGE_LABEL[event.stage],
          percent: event.percent,
        }));
      });
      unsubRef.current?.();
      unsubRef.current = unsub;

      try {
        const result = await invoke<ConversionResult>("build_overlay", { options, jobId });
        setLastResult(result);
        setState((prev) => ({ ...prev, busy: false, stage: "完成", percent: 100, result }));
        toast(
          "success",
          "覆盖包生成成功",
          `${result.report.output_file_count} 个文件 · 校验${result.verification.passed ? "通过" : "存在失败"}`,
        );
      } catch (err) {
        const failure = toJobFailure(err);
        if (failure.kind === "cancelled") {
          setState((prev) => ({ ...prev, busy: false, stage: "已取消" }));
          toast("info", "已取消生成", failure.message);
        } else {
          setState((prev) => ({ ...prev, busy: false, error: failure.message }));
          toast("error", "覆盖包生成失败", failure.message);
        }
      } finally {
        unsub();
        if (unsubRef.current === unsub) unsubRef.current = null;
        jobIdRef.current = null;
      }
    },
    [setLastResult, toast],
  );

  const cancel = useCallback(async () => {
    const jobId = jobIdRef.current;
    if (!jobId) return;
    try {
      await invoke("cancel_job", { jobId });
    } catch {
      /* the build promise will surface the failure */
    }
  }, []);

  return { ...state, build, cancel };
}
