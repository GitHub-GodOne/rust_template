import { reportError } from "../../../utils/diagnostics";
import { message } from "antd";
import { useRef, useState } from "react";
import { t } from "../../../i18n";

type Progress = {
	name: string;
	index: number;
	total: number;
	percent: number;
	stage?: string;
};

type UploadFile = (
	file: File,
	update: (progress: Pick<Progress, "percent" | "stage">) => void,
) => Promise<"paused" | undefined>;

export function useFinderUpload(
	enabled: boolean,
	uploadFile: UploadFile,
	onBatchComplete: () => void,
) {
	const [progress, setProgress] = useState<Progress>();
	const inputRef = useRef<HTMLInputElement>(null);
	const pending = useRef(Promise.resolve());

	const run = async (files: File[]) => {
		let succeeded = 0;
		let paused = 0;
		let failed = 0;
		try {
			for (const [offset, file] of files.entries()) {
				const item = {
					name: file.name,
					index: offset + 1,
					total: files.length,
				};
				setProgress({ ...item, percent: 0 });
				try {
					const outcome = await uploadFile(file, (progress) =>
						setProgress({ ...item, ...progress }),
					);
					if (outcome === "paused") paused += 1;
					else succeeded += 1;
				} catch (error) {
					failed += 1;
					reportError(
						`${file.name}：${error instanceof Error ? error.message : t("上传失败")}`, error,
					);
				}
			}
			if (succeeded > 0) onBatchComplete();
			if (failed || paused) {
				message.warning(
					t(
						"上传结果：{0} 个成功，{1} 个失败，{2} 个暂停",
						succeeded,
						failed,
						paused,
					),
				);
			} else {
				message.success(t("已上传 {0} 个文件", succeeded));
			}
		} finally {
			setProgress(undefined);
		}
	};

	const enqueueFiles = (files: File[]) => {
		if (!enabled || files.length === 0) return;
		// Capture the destination and upload mode at drop time, including when a
		// second selection arrives while an earlier batch is still uploading.
		pending.current = pending.current
			.then(() => run(files))
			.catch((error) => {
				reportError(error instanceof Error ? error.message : t("上传失败"), error);
			});
	};

	return { progress, inputRef, enqueueFiles };
}
