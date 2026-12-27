import { FolderOpenOutlined, TeamOutlined } from "@ant-design/icons";
import { Alert, Button, Form, Input, Spin, Typography } from "antd";
import { useCallback, useEffect, useRef, useState } from "react";
import { useParams } from "react-router-dom";
import { t } from "../../i18n";
import { GuestRoom } from "./GuestRoom";
import { SharedFiles } from "./SharedFiles";
import {
  GuestError,
  type Joined,
  type SpaceInfo,
  describeError,
  guestRequest,
} from "./guest";
import "./public-space.css";

export default function PublicSpace() {
  const { slug } = useParams();
  const url = `/public/spaces/${encodeURIComponent(slug ?? "")}`;
  const [space, setSpace] = useState<SpaceInfo>();
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const invitation = useRef<{ url: string; access: string }>();
  useEffect(() => {
    // Pasting an invitation into an open password prompt only changes the hash.
    const open = () => {
      if (new URLSearchParams(window.location.hash.slice(1)).has("access"))
        setAttempt((value) => value + 1);
    };
    window.addEventListener("hashchange", open);
    return () => window.removeEventListener("hashchange", open);
  }, []);
  // biome-ignore lint/correctness/useExhaustiveDependencies: A retry starts a fresh request for the same URL.
  useEffect(() => {
    const access = new URLSearchParams(window.location.hash.slice(1)).get(
      "access",
    );
    if (access) {
      invitation.current = { url, access };
      window.history.replaceState(
        window.history.state,
        "",
        window.location.pathname + window.location.search,
      );
    }
    const controller = new AbortController();
    const { signal } = controller;
    setLoading(true);
    setSpace(undefined);
    setError("");
    (async () => {
      let info = await guestRequest<SpaceInfo>(url, undefined, signal);
      const grant =
        invitation.current?.url === url ? invitation.current.access : undefined;
      if (!info.viewer && (!info.protected || grant)) {
        try {
          info = await guestRequest<Joined>(
            url,
            info.protected ? { access: grant } : {},
            signal,
          );
        } catch (err) {
          if (!grant || !(err instanceof GuestError) || err.status !== 401)
            throw err;
          if (!signal.aborted) setError(describeError(err));
        }
      }
      if (!signal.aborted) invitation.current = undefined;
      if (!signal.aborted) {
        setSpace(info);
        document.title = info.name;
      }
    })()
      .catch((err) => {
        if (!signal.aborted) setError(describeError(err));
      })
      .finally(() => {
        if (!signal.aborted) setLoading(false);
      });
    return () => controller.abort();
  }, [url, attempt]);
  const onError = useCallback((err: unknown) => {
    if (
      err instanceof GuestError &&
      (err.status === 401 || err.status === 404)
    ) {
      // Re-enter only on explicit retry. A removed target or blocked cookies
      // must not trigger an endless cycle of new guest sessions.
      setSpace(undefined);
    }
    setError(describeError(err));
  }, []);
  async function enter(values: { nickname?: string; password?: string }) {
    setLoading(true);
    setError("");
    try {
      setSpace(await guestRequest<Joined>(url, values));
    } catch (err) {
      setError(describeError(err));
    } finally {
      setLoading(false);
    }
  }
  const warning = error && (
    <Alert
      type="error"
      showIcon
      message={error}
      closable
      afterClose={() => setError("")}
    />
  );
  if (space?.viewer) {
    const props = { space: { ...space, viewer: space.viewer }, url, onError };
    return (
      <main className="public-space">
        {error && <div className="public-error">{warning}</div>}
        {space.kind === "chat" ? (
          <GuestRoom {...props} />
        ) : (
          <SharedFiles {...props} />
        )}
      </main>
    );
  }
  return (
    <main className="public-space public-gate">
      {!space && loading ? (
        <Spin size="large" />
      ) : (
        <section className="public-card">
          {space && (
            <div className="public-symbol">
              {space.kind === "chat" ? (
                <TeamOutlined />
              ) : (
                <FolderOpenOutlined />
              )}
            </div>
          )}
          <Typography.Title level={3}>
            {space?.name ?? t("无法访问此入口")}
          </Typography.Title>
          {warning}
          {space ? (
            <Form layout="vertical" onFinish={enter}>
              {space.kind === "chat" && (
                <Form.Item name="nickname" label={t("昵称")}>
                  <Input
                    maxLength={24}
                    placeholder={t("留空自动生成访客昵称")}
                    autoComplete="nickname"
                  />
                </Form.Item>
              )}
              <Form.Item
                name="password"
                label={t("访问密码")}
                rules={[{ required: true, message: t("请输入访问密码") }]}
              >
                <Input.Password
                  maxLength={128}
                  autoComplete="current-password"
                />
              </Form.Item>
              <Button
                block
                type="primary"
                size="large"
                htmlType="submit"
                loading={loading}
              >
                {t("进入")}
              </Button>
            </Form>
          ) : (
            <Button block onClick={() => setAttempt((n) => n + 1)}>
              {t("重试")}
            </Button>
          )}
        </section>
      )}
    </main>
  );
}
