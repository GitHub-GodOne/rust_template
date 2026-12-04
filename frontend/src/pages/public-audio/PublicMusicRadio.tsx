import { useQuery } from "@tanstack/react-query";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { useParams } from "react-router-dom";
import {
  type MusicBroadcast,
  fetchPublicMusicInfo,
  tuneMusicStation,
} from "../../api/publicRemoteAudio";
import { t } from "../../i18n";
import { showValidationHint } from "../../utils/diagnostics";
import { ListenButton, RadioFace, RadioShell } from "./RadioReceiver";

export function PublicMusicPlayer({
  slug,
  origin = "",
}: { slug: string; origin?: string }) {
  const query = useQuery({
    queryKey: ["public-music-radio", origin, slug],
    queryFn: () => fetchPublicMusicInfo(slug, origin),
    retry: false,
    meta: { inlineError: true },
    refetchOnWindowFocus: false,
  });
  const audioRef = useRef<HTMLAudioElement>(null);
  const session = useRef({
    token: "",
    generation: 0,
    timer: 0,
    endsAt: 0,
    trackId: 0,
    url: "",
    running: false,
    busy: false,
  });
  const [running, setRunning] = useState(false);
  const [needsGesture, setNeedsGesture] = useState(false);
  const [name, setName] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    const current = session.current;
    const audio = audioRef.current;
    return () => {
      current.generation++;
      window.clearTimeout(current.timer);
      if (audio) {
        audio.pause();
        audio.removeAttribute("src");
        audio.load();
      }
    };
  }, []);

  const stop = () => {
    const current = session.current;
    current.generation++;
    window.clearTimeout(current.timer);
    Object.assign(current, {
      token: "",
      endsAt: 0,
      trackId: 0,
      url: "",
      running: false,
      busy: false,
    });
    const audio = audioRef.current;
    if (audio) {
      audio.pause();
      audio.removeAttribute("src");
      audio.load();
    }
    setRunning(false);
    setNeedsGesture(false);
    setName("");
  };

  const fail = (failure: unknown) => {
    stop();
    setError(
      failure instanceof Error ? failure.message : t("无法连接所选电台"),
    );
  };

  const refresh = async () => {
    const current = session.current;
    if (!current.running || current.busy) return;
    current.busy = true;
    window.clearTimeout(current.timer);
    const generation = current.generation;
    try {
      const started = performance.now();
      const broadcast = await tuneMusicStation(
        slug,
        origin,
        password,
        current.token || undefined,
      );
      if (generation !== current.generation) return;
      const latency = (performance.now() - started) / 2;
      applyBroadcast(broadcast, latency);
    } catch (failure) {
      if (generation === current.generation) fail(failure);
    } finally {
      if (generation === current.generation) current.busy = false;
    }
  };

  function applyBroadcast(broadcast: MusicBroadcast, latency: number) {
    const current = session.current;
    const audio = audioRef.current;
    const root = origin || window.location.origin;
    const expectedPath = `/api/public/remote-audio/music/${encodeURIComponent(slug)}/media/${broadcast.track?.id}`;
    if (
      !audio ||
      broadcast.stream_path !== expectedPath ||
      !Number.isSafeInteger(broadcast.track?.id) ||
      !Number.isFinite(broadcast.offset_ms) ||
      broadcast.offset_ms < 0 ||
      !Number.isFinite(broadcast.remaining_ms) ||
      broadcast.remaining_ms <= 0
    ) {
      throw new Error(t("无法连接所选电台"));
    }
    const now = performance.now();
    const remaining = Math.max(0, broadcast.remaining_ms - latency);
    if (remaining < 200) {
      current.token = broadcast.token;
      current.timer = window.setTimeout(() => void refresh(), remaining + 100);
      return;
    }
    const changed =
      !current.url ||
      current.trackId !== broadcast.track.id ||
      Math.abs(current.endsAt - (now + remaining)) > 1000;
    current.endsAt = now + remaining;
    current.token = broadcast.token;
    current.trackId = broadcast.track.id;
    setName(broadcast.track.name);
    if (changed) {
      const url = new URL(expectedPath, root);
      url.searchParams.set("token", broadcast.token);
      current.url = url.href;
      audio.src = url.href;
    }
    const seek = () => {
      const offset =
        (broadcast.offset_ms + latency + performance.now() - now) / 1000;
      if (
        Number.isFinite(audio.duration) &&
        Math.abs(audio.currentTime - offset) > 0.6
      ) {
        audio.currentTime = Math.min(offset, Math.max(0, audio.duration - 0.2));
      }
    };
    if (audio.readyState > 0) seek();
    else audio.onloadedmetadata = seek;
    if (audio.paused) playMedia(audio);
    current.timer = window.setTimeout(
      () => void refresh(),
      Math.min(remaining + 80, 30_000),
    );
  }

  function playMedia(audio: HTMLAudioElement) {
    const generation = session.current.generation;
    const url = session.current.url;
    void audio
      .play()
      .then(() => {
        if (
          session.current.generation === generation &&
          session.current.url === url
        )
          setNeedsGesture(false);
      })
      .catch((failure: unknown) => {
        if (
          session.current.generation !== generation ||
          session.current.url !== url
        )
          return;
        if (failure instanceof DOMException && failure.name === "AbortError")
          return;
        if (
          failure instanceof DOMException &&
          failure.name === "NotAllowedError"
        ) {
          setNeedsGesture(true);
          return;
        }
        fail(new Error(t("当前曲目无法播放")));
      });
  }

  const toggle = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (needsGesture && audioRef.current) {
      playMedia(audioRef.current);
      return;
    }
    if (session.current.running) {
      stop();
      return;
    }
    if (query.data?.requires_password && !password) {
      showValidationHint(t("请输入访问密码"));
      return;
    }
    setError("");
    session.current.running = true;
    setRunning(true);
    void refresh();
  };

  return (
    <article
      className="public-radio-player"
      aria-labelledby="public-radio-title"
    >
      <RadioFace
        title={query.data?.title ?? t("音乐电台")}
        subtitle={
          name
            ? t("正在播放：{0}", name)
            : query.data
              ? t("按曲目列表循环播出")
              : undefined
        }
        playing={running && !!name && !needsGesture}
        status={
          needsGesture
            ? t("点按播放继续收听")
            : running
              ? name
                ? t("直播中")
                : t("正在连接")
              : query.isPending
                ? t("正在加载")
                : query.data
                  ? t("等待收听")
                  : t("未连接")
        }
      />
      {/* biome-ignore lint/a11y/useMediaCaption: This hidden audio element is driven by the station controls and plays uploaded music. */}
      <audio ref={audioRef} preload="none" hidden />
      {query.data ? (
        <form className="public-radio-transport" noValidate onSubmit={toggle}>
          {query.data.requires_password && !running && (
            <label className="public-radio-password">
              <span>{t("访问密码")}</span>
              <input
                type="password"
                required
                aria-required
                maxLength={128}
                autoComplete="current-password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
              />
            </label>
          )}
          <ListenButton
            stop={running && !needsGesture}
            label={running && !needsGesture ? t("停止收听") : t("开始收听")}
          />
          {error && <output className="public-radio-feedback">{error}</output>}
        </form>
      ) : (
        !query.isPending && (
          <div className="public-radio-unavailable">
            <p>{t("这个电台暂未开放")}</p>
            <button type="button" onClick={() => void query.refetch()}>
              {t("重试")}
            </button>
          </div>
        )
      )}
    </article>
  );
}

export function PublicMusicRadio() {
  const { slug = "" } = useParams();
  return (
    <RadioShell>
      <PublicMusicPlayer key={slug} slug={slug} />
    </RadioShell>
  );
}
