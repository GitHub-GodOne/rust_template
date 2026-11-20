import { useCallback, useEffect, useRef, useState } from "react";
import { t } from "../../i18n";
import { tapPublicAudio } from "../../stores/remoteAudio";
import { createWavRecording, MAX_RECORDING_SECONDS } from "./wavRecording";

export function usePublicRecording(slug: string) {
	const current = useRef<{
		finish: () => Blob | undefined;
		dispose: () => void;
	}>();
	const [recording, setRecording] = useState(false);
	const [download, setDownload] = useState<{ url: string; name: string }>();
	const [notice, setNotice] = useState("");

	useEffect(() => () => current.current?.dispose(), []);
	useEffect(
		() => () => {
			if (download) URL.revokeObjectURL(download.url);
		},
		[download],
	);

	const stop = useCallback(
		(timeLimit = false) => {
			const session = current.current;
			if (!session) return;
			current.current = undefined;
			session.dispose();
			setRecording(false);
			const wave = session.finish();
			if (!wave) {
				setNotice(t("没有收到可录制的音频"));
				return;
			}
			const timestamp = new Date()
				.toISOString()
				.slice(0, 19)
				.replace(/[:T]/g, "-");
			setDownload({
				url: URL.createObjectURL(wave),
				name: `${slug}-${timestamp}.wav`,
			});
			setNotice(timeLimit ? t("已达到 5 分钟录音上限") : "");
		},
		[slug],
	);

	const start = () => {
		if (current.current) return;
		const input = tapPublicAudio((pcm, time) => wave.append(pcm, time));
		if (!input) return;
		const wave = createWavRecording(input.sampleRate, input.channels, input.now());
		const timer = window.setTimeout(
			() => stop(true),
			MAX_RECORDING_SECONDS * 1000,
		);
		current.current = {
			finish: () => wave.finish(input.now()),
			dispose: () => {
				window.clearTimeout(timer);
				input.unsubscribe();
			},
		};
		setNotice("");
		setRecording(true);
	};

	return { recording, download, notice, start, stop };
}
