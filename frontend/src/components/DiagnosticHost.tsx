import { CloseCircleFilled, InfoCircleFilled } from "@ant-design/icons";
import { Button, Input, Modal, Typography } from "antd";
import { useEffect, useState, useSyncExternalStore } from "react";
import { t } from "../i18n";
import { diagnostics, reportError } from "../utils/diagnostics";
import "./diagnostics.css";

export function DiagnosticHost() {
  const { current, hint, history, showingHistory } = useSyncExternalStore(
    diagnostics.subscribe,
    diagnostics.snapshot,
  );
  const [query, setQuery] = useState("");
  const [failedCopyId, setFailedCopyId] = useState<string>();
  useEffect(() => {
    const onError = (event: ErrorEvent) => {
      if (event.error) reportError(event.error);
    };
    const onUnhandled = (event: PromiseRejectionEvent) =>
      reportError(event.reason);
    window.addEventListener("error", onError);
    window.addEventListener("unhandledrejection", onUnhandled);
    return () => {
      window.removeEventListener("error", onError);
      window.removeEventListener("unhandledrejection", onUnhandled);
    };
  }, []);
  const rows = current
    ? [
        [t("提示代码"), current.code],
        [t("提示信息"), current.message],
        [t("全局流水号"), current.traceId],
        [t("服务"), current.service],
        [t("HTTP 状态"), String(current.status ?? "—")],
        [t("系统名称"), t("网页客户端")],
        [t("发生时间"), new Date(current.time).toLocaleString()],
        [t("所在页面"), current.page],
      ]
    : [];
  const text = rows.map(([k, v]) => `${k}　${v}`).join("\n");
  return (
    <Modal
      open={Boolean(current || hint) || showingHistory}
      centered
      width={560}
      maskClosable={false}
      closable={!hint || showingHistory}
      zIndex={2100}
      className={
        hint && !showingHistory
          ? "diagnostic-modal validation-modal"
          : "diagnostic-modal"
      }
      title={
        showingHistory ? (
          t("错误记录")
        ) : hint ? (
          <span>
            <InfoCircleFilled className="validation-icon" /> {t("提示")}
          </span>
        ) : (
          <span>
            <CloseCircleFilled className="diagnostic-icon" /> {t("错误")}
          </span>
        )
      }
      onCancel={diagnostics.close}
      footer={
        <>
          {current && !hint && !showingHistory && (
            <>
              <Button onClick={diagnostics.history}>{t("错误记录")}</Button>
              <Button
                onClick={async () => {
                  try {
                    await navigator.clipboard.writeText(text);
                  } catch {
                    setFailedCopyId(current.traceId);
                  }
                }}
              >
                {t("复制排查信息")}
              </Button>
            </>
          )}
          <Button type="primary" onClick={diagnostics.close}>
            {t("确定")}
          </Button>
        </>
      }
    >
      {showingHistory ? (
        <>
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("搜索流水号、提示代码或服务")}
            allowClear
          />
          <div className="diagnostic-history">
            {history
              .filter((r) =>
                [r.traceId, r.code, r.service, r.page].some((v) =>
                  v.toLowerCase().includes(query.toLowerCase()),
                ),
              )
              .map((r) => (
                <div key={r.traceId}>
                  <strong>{r.code}</strong> · {r.service} {r.status} <br />
                  <Typography.Text copyable>{r.traceId}</Typography.Text>
                  <br />
                  <small>
                    {new Date(r.time).toLocaleString()}　{r.page}
                  </small>
                </div>
              ))}
          </div>
          {!history.length && <p>{t("暂无错误记录")}</p>}
        </>
      ) : hint ? (
        <p className="validation-message">{hint}</p>
      ) : (
        <>
          <dl className="diagnostic-fields">
            {rows.map(([k, v]) => (
              <div key={k}>
                <dt>{k}</dt>
                <dd>{v}</dd>
              </div>
            ))}
          </dl>
          {current && failedCopyId === current.traceId && (
            <Input.TextArea
              aria-label={t("手动复制排查信息")}
              value={text}
              readOnly
              autoFocus
              onFocus={(e) => e.target.select()}
            />
          )}
        </>
      )}
    </Modal>
  );
}
