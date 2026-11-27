import {
	type DragEvent,
	type ReactNode,
	type RefObject,
	useRef,
	useState,
} from "react";
import { t } from "../../../i18n";

import { filesFromDrop } from "./finderModel";

function isFileDrag(event: DragEvent<HTMLDivElement>) {
	const transfer = event.dataTransfer;
	return (
		Array.from(transfer.types).includes("Files") ||
		Array.from(transfer.items ?? []).some((item) => item.kind === "file")
	);
}

export function FinderUploadArea({
	children,
	enabled,
	inputRef,
	onFiles,
}: {
	children: ReactNode;
	enabled: boolean;
	inputRef: RefObject<HTMLInputElement>;
	onFiles: (files: File[]) => void;
}) {
	const depth = useRef(0);
	const [dragging, setDragging] = useState(false);
	return (
		<div
			className={`finder-drop${dragging && enabled ? " is-dragging" : ""}`}
			data-drop-hint={t("松开即可上传")}
			onDragEnter={(event) => {
				if (!isFileDrag(event)) return;
				event.preventDefault();
				depth.current++;
				setDragging(true);
			}}
			onDragOver={(event) => {
				if (!isFileDrag(event)) return;
				event.preventDefault();
				event.dataTransfer.dropEffect = enabled ? "copy" : "none";
			}}
			onDragLeave={() => {
				depth.current = Math.max(0, depth.current - 1);
				if (!depth.current) setDragging(false);
			}}
			onDrop={(event) => {
				depth.current = 0;
				setDragging(false);
				const files = filesFromDrop(event.dataTransfer);
				if (!files.length && !isFileDrag(event)) return;
				event.preventDefault();
				event.stopPropagation();
				if (enabled && files.length) onFiles(files);
			}}
		>
			<input
				ref={inputRef}
				type="file"
				multiple
				hidden
				disabled={!enabled}
				onChange={(event) => {
					const files = Array.from(event.currentTarget.files ?? []);
					event.currentTarget.value = "";
					if (enabled && files.length) onFiles(files);
				}}
			/>
			{children}
		</div>
	);
}
