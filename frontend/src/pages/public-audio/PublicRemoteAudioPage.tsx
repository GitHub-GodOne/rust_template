import { useQuery } from "@tanstack/react-query";
import { type FormEvent, useEffect, useRef, useState } from "react";
import { useParams } from "react-router-dom";
import type { RemoteAudioQualityKey } from "../../api/admin/remoteAudio";
import {
	type PublicRemoteAudioPage as Station,
	fetchPublicRemoteAudioPage,
	parsePublicRadioUrl,
} from "../../api/publicRemoteAudio";
import { t } from "../../i18n";
import { useRemoteAudioStore } from "../../stores/remoteAudio";
import { usePublicRecording } from "./usePublicRecording";
import "./publicRemoteAudio.css";

const qualityLabel = (key: RemoteAudioQualityKey) =>
	key === "high" ? t("高音质") : key === "low" ? t("省流") : t("标准");

const icons = {
	wave: "M2 10v4m4-7v10m4-14v18m4-14v10m4-13v16m4-10v4",
	settings: "M3 7h18M3 17h18M8 4v6m8 4v6",
	volume: "M3 9v6h4l5 4V5L7 9H3m13-1a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14",
	muted: "M3 9v6h4l5 4V5L7 9H3m13 0 5 6m0-6-5 6",
	record:
		"M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zm0 5a4 4 0 1 0 0 8 4 4 0 0 0 0-8z",
	stop: "M8 7h8a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H8a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1z",
	download: "M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4",
};

function RadioIcon({ name }: { name: keyof typeof icons }) {
	return (
		<svg aria-hidden="true" viewBox="0 0 24 24" fill="none">
			<path
				d={icons[name]}
				stroke="currentColor"
				strokeWidth="1.7"
				strokeLinecap="round"
				strokeLinejoin="round"
			/>
		</svg>
	);
}

function formatTraffic(bytes: number) {
	if (bytes < 1024) return `${bytes} B`;
	if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KB`;
	if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`;
	return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
}

function TrafficStats({ attempted }: { attempted: boolean }) {
	const bytes = useRemoteAudioStore((state) => state.bytesReceived);
	const bitrate = useRemoteAudioStore((state) => state.bitrateKbps);
	const playing = useRemoteAudioStore((state) => state.status === "playing");
	return (
		<section
			className="public-radio-traffic"
			aria-labelledby="public-radio-traffic-title"
		>
			<h2 id="public-radio-traffic-title">{t("流量统计")}</h2>
			<dl>
				<div>
					<dt>{t("接收流量")}</dt>
					<dd>{formatTraffic(attempted ? bytes : 0)}</dd>
				</div>
				<div>
					<dt>{t("当前码率")}</dt>
					<dd>{attempted && playing ? `${Math.round(bitrate)} kbps` : "—"}</dd>
				</div>
			</dl>
		</section>
	);
}

function RadioPlayer({
	slug,
	origin,
	station,
}: { slug: string; origin: string; station: Station }) {
	const status = useRemoteAudioStore((state) => state.status);
	const reconnectAttempt = useRemoteAudioStore(
		(state) => state.reconnectAttempt,
	);
	const error = useRemoteAudioStore((state) => state.error);
	const volume = useRemoteAudioStore((state) => state.volume);
	const muted = useRemoteAudioStore((state) => state.muted);
	const [quality, setQuality] = useState<RemoteAudioQualityKey>();
	const [password, setPassword] = useState("");
	const [missingPassword, setMissingPassword] = useState(false);
	const [attempted, setAttempted] = useState(false);
	const [settingsOpen, setSettingsOpen] = useState(false);
	const passwordField = useRef<HTMLInputElement>(null);
	const {
		recording,
		download,
		notice,
		start: startRecording,
		stop: stopRecording,
	} = usePublicRecording(slug);
	const selectedQuality = quality ?? station.default_quality;
	const active = status !== "idle";
	const action = active
		? status === "connecting"
			? t("取消连接")
			: t("停止收听")
		: t("开始收听");

	useEffect(() => () => useRemoteAudioStore.getState().stop(), []);
	useEffect(() => {
		if (status === "idle") stopRecording();
	}, [status, stopRecording]);

	const startListening = (nextQuality: RemoteAudioQualityKey) => {
		setMissingPassword(false);
		setAttempted(true);
		passwordField.current?.blur();
		// Start the sound output in the same click/submit, before network I/O.
		void useRemoteAudioStore
			.getState()
			.startPublic(slug, password, nextQuality, origin)
			.catch(() => {
				// The player stores the failure so asynchronous errors use the same UI.
			});
	};

	const selectQuality = (nextQuality: RemoteAudioQualityKey) => {
		if (nextQuality === selectedQuality) return;
		setQuality(nextQuality);
		if (useRemoteAudioStore.getState().status !== "idle") {
			stopRecording();
			startListening(nextQuality);
		}
	};

	const onSubmit = (event: FormEvent<HTMLFormElement>) => {
		event.preventDefault();
		const player = useRemoteAudioStore.getState();
		if (player.status !== "idle") {
			stopRecording();
			player.stop();
			return;
		}
		if (station.requires_password && !password.trim()) {
			setMissingPassword(true);
			passwordField.current?.focus();
			return;
		}
		startListening(selectedQuality);
	};

	const feedback = missingPassword
		? t("请输入访问密码")
		: attempted && error
			? error
			: !active && !station.supported
				? station.message || t("音频采集暂不可用")
				: "";

	return (
		<article
			className="public-radio-player"
			aria-labelledby="public-radio-title"
		>
			<div className="public-radio-art">
				<RadioIcon name="wave" />
			</div>
			<header className="public-radio-heading">
				<h1 id="public-radio-title">{station.title}</h1>
				{station.subtitle.trim() && <p>{station.subtitle}</p>}
			</header>

			<form className="public-radio-transport" onSubmit={onSubmit}>
				{station.requires_password && !active && (
					<label className="public-radio-password">
						<span>{t("访问密码")}</span>
						<input
							ref={passwordField}
							type="password"
							maxLength={128}
							autoComplete="current-password"
							aria-invalid={missingPassword || undefined}
							aria-describedby={feedback ? "public-radio-feedback" : undefined}
							value={password}
							onChange={(event) => {
								setPassword(event.target.value);
								setMissingPassword(false);
							}}
						/>
					</label>
				)}
				<div className="public-radio-playback">
					<button
						className="public-radio-play"
						type="submit"
						aria-label={action}
					>
						<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
							{active ? (
								<rect x="6" y="6" width="12" height="12" rx="2" />
							) : (
								<path d="M8 5.5c0-1.05 1.14-1.69 2.03-1.14l10.22 6.49a1.35 1.35 0 0 1 0 2.3l-10.22 6.49C9.14 20.19 8 19.55 8 18.5z" />
							)}
						</svg>
					</button>
					<output className="public-radio-status">
						{status === "playing" ? (
							<>
								<span className="public-radio-live-dot" />
								{t("直播中")}
							</>
						) : status === "connecting" ? (
							reconnectAttempt ? (
								t("正在重新连接")
							) : (
								t("正在连接")
							)
						) : (
							t("开始收听")
						)}
					</output>
				</div>
				{feedback && (
					<output id="public-radio-feedback" className="public-radio-feedback">
						{feedback}
					</output>
				)}
			</form>

			<div className="public-radio-settings">
				<div className="public-radio-tools">
					<button
						type="button"
						aria-label={t("收听设置")}
						title={t("收听设置")}
						aria-expanded={settingsOpen}
						aria-controls="public-radio-options"
						onClick={() => setSettingsOpen(!settingsOpen)}
					>
						<RadioIcon name="settings" />
					</button>
					{(status === "playing" || recording) && (
						<button
							type="button"
							className={recording ? "is-recording" : undefined}
							aria-label={recording ? t("停止录音") : t("开始录音")}
							title={recording ? t("停止录音") : t("开始录音")}
							onClick={() => (recording ? stopRecording() : startRecording())}
						>
							<RadioIcon name={recording ? "stop" : "record"} />
						</button>
					)}
				</div>
				{recording && (
					<output className="public-radio-status">{t("正在录音")}</output>
				)}
				{!recording && download && (
					<a
						className="public-radio-download"
						href={download.url}
						download={download.name}
					>
						<RadioIcon name="download" /> {t("下载录音")}
					</a>
				)}
				{notice && <output className="public-radio-status">{notice}</output>}
				<div
					id="public-radio-options"
					className="public-radio-options"
					hidden={!settingsOpen}
				>
					<fieldset className="public-radio-quality">
						<legend>{t("音质")}</legend>
						<div className="public-radio-quality-choices">
							{station.qualities.map((item) => (
								<button
									key={item.key}
									type="button"
									aria-pressed={item.key === selectedQuality}
									onClick={() => selectQuality(item.key)}
								>
									{qualityLabel(item.key)}
								</button>
							))}
						</div>
					</fieldset>
					{recording && (
						<p className="public-radio-feedback">
							{t("切换音质会结束本次录音")}
						</p>
					)}
					<div className="public-radio-volume">
						<button
							type="button"
							aria-label={muted ? t("取消静音") : t("静音")}
							onClick={() => useRemoteAudioStore.getState().setMuted(!muted)}
						>
							<RadioIcon name={muted || volume === 0 ? "muted" : "volume"} />
						</button>
						<input
							type="range"
							min="0"
							max="100"
							value={Math.round(volume * 100)}
							aria-label={t("音量")}
							onChange={(event) => {
								const player = useRemoteAudioStore.getState();
								player.setVolume(Number(event.target.value) / 100);
								if (player.muted) player.setMuted(false);
							}}
						/>
					</div>
					{settingsOpen && <TrafficStats attempted={attempted} />}
				</div>
			</div>
		</article>
	);
}

export function PublicRemoteAudioPage() {
	const { slug = "" } = useParams();
	return <StationDirectory key={slug} slug={slug} />;
}

function StationDirectory({ slug }: { slug: string }) {
	const [selected, setSelected] = useState("");
	const query = useQuery({
		queryKey: ["public-remote-audio", slug],
		queryFn: () => fetchPublicRemoteAudioPage(slug),
		retry: false,
	});
	const stations = (query.data?.stations ?? []).filter((station) => {
		const source = parsePublicRadioUrl(station.url);
		return (
			source &&
			(source.origin !== window.location.origin || source.slug !== slug)
		);
	});
	const entry = stations.find((station) => station.url === selected);
	const source = entry ? parsePublicRadioUrl(entry.url) : undefined;
	const insecure =
		window.location.protocol === "https:" && source?.origin.startsWith("http:");
	const remote = useQuery({
		queryKey: ["public-remote-audio", source?.origin, source?.slug],
		queryFn: () =>
			fetchPublicRemoteAudioPage(source?.slug ?? "", source?.origin),
		enabled: Boolean(source && !insecure),
		retry: false,
		refetchOnWindowFocus: false,
	});
	const station = entry
		? insecure || remote.isError
			? undefined
			: remote.data
		: query.data;
	const loading = entry ? !insecure && remote.isPending : query.isPending;
	const activeQuery = entry ? remote : query;

	return (
		<main className="public-radio-shell">
			<div className="public-radio-content">
				<div className="public-radio-directory">
					{stations.length > 0 && (
						<label className="public-radio-station-picker">
							<span>{t("收听电台")}</span>
							<select
								value={entry?.url ?? ""}
								onChange={(event) => setSelected(event.target.value)}
							>
								<option value="">{query.data?.title}</option>
								{stations.map((item) => (
									<option value={item.url} key={item.url}>
										{item.name}
									</option>
								))}
							</select>
						</label>
					)}
					{station ? (
						<RadioPlayer
							key={entry?.url ?? slug}
							slug={source?.slug ?? slug}
							origin={
								source && source.origin !== window.location.origin
									? source.origin
									: ""
							}
							station={station}
						/>
					) : loading ? (
						<output className="public-radio-status">{t("正在加载")}</output>
					) : (
						<section className="public-radio-player public-radio-unavailable">
							<div className="public-radio-art">
								<RadioIcon name="wave" />
							</div>
							<header className="public-radio-heading">
								<h1>{entry ? entry.name : t("这个电台暂未开放")}</h1>
								<p>
									{insecure
										? t("HTTPS 页面只能收听 HTTPS 电台")
										: entry
											? t("无法连接所选电台")
											: t("链接可能已关闭或地址已经更改")}
								</p>
							</header>
							{!insecure && (
								<button
									type="button"
									onClick={() => void activeQuery.refetch()}
									disabled={activeQuery.isFetching}
								>
									{activeQuery.isFetching ? t("正在加载") : t("重试")}
								</button>
							)}
						</section>
					)}
				</div>
			</div>
		</main>
	);
}
