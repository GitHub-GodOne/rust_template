export const MAX_RECORDING_SECONDS = 300;

/** Builds a 16-bit PCM WAV from the same timeline used by the player. */
export function createWavRecording(
	sampleRate: number,
	channels: number,
	startedAt: number,
) {
	const block = channels * 2;
	const framesPerSecond = sampleRate * block;
	const limit = MAX_RECORDING_SECONDS * framesPerSecond;
	const silence = new Uint8Array(framesPerSecond);
	const parts: BlobPart[] = [];
	let size = 0;
	let hasAudio = false;
	const position = (time: number) =>
		Math.min(
			limit,
			Math.max(0, Math.round((time - startedAt) * sampleRate) * block),
		);
	const pad = (end: number) => {
		while (size < end) {
			const length = Math.min(silence.byteLength, end - size);
			parts.push(silence.subarray(0, length));
			size += length;
		}
	};
	return {
		append(pcm: ArrayBuffer, scheduledAt: number) {
			const target = position(scheduledAt);
			// Queue resets can make two scheduled packets overlap. Keep one copy.
			const offset = Math.max(0, size - target);
			pad(target);
			const length = Math.min(
				pcm.byteLength - (pcm.byteLength % block) - offset,
				limit - size,
			);
			if (length > 0) {
				parts.push(new Uint8Array(pcm, offset, length));
				size += length;
				hasAudio = true;
			}
		},
		finish(time: number): Blob | undefined {
			if (!hasAudio) return;
			pad(position(time));
			const header = new DataView(new ArrayBuffer(44));
			header.setUint32(0, 0x52494646); // RIFF
			header.setUint32(4, 36 + size, true);
			header.setUint32(8, 0x57415645); // WAVE
			header.setUint32(12, 0x666d7420); // fmt
			header.setUint32(16, 16, true);
			header.setUint16(20, 1, true);
			header.setUint16(22, channels, true);
			header.setUint32(24, sampleRate, true);
			header.setUint32(28, framesPerSecond, true);
			header.setUint16(32, block, true);
			header.setUint16(34, 16, true);
			header.setUint32(36, 0x64617461); // data
			header.setUint32(40, size, true);
			return new Blob([header.buffer, ...parts], { type: "audio/wav" });
		},
	};
}
