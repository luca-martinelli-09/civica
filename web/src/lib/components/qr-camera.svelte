<script lang="ts">
	import CameraIcon from '@lucide/svelte/icons/camera';
	import { onDestroy, tick } from 'svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Lettura dei QR con la fotocamera, dove il browser la sa fare (Chrome su Android): ogni codice
	 * nuovo arriva a `onscan`; altrove il pulsante non c'è e resta il campo da scrivere o il lettore.
	 */
	let { onscan, busy = false }: { onscan: (value: string) => Promise<void>; busy?: boolean } =
		$props();

	let video = $state<HTMLVideoElement | null>(null);
	let camera = $state<MediaStream | null>(null);
	const supported = typeof window !== 'undefined' && 'BarcodeDetector' in window;

	async function start() {
		camera = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'environment' } });
		await tick();
		video!.srcObject = camera;
		await video!.play();
		// @ts-expect-error BarcodeDetector non è ancora nei tipi di TypeScript
		const detector = new window.BarcodeDetector({ formats: ['qr_code'] });
		let last = '';
		while (camera && video) {
			const [found] = await detector.detect(video).catch(() => []);
			const value: string | undefined = found?.rawValue;
			if (value && value !== last && !busy) {
				last = value;
				await onscan(value);
			}
			await new Promise((r) => setTimeout(r, 300));
		}
	}
	function stop() {
		camera?.getTracks().forEach((t) => t.stop());
		camera = null;
	}
	onDestroy(stop);
</script>

{#if supported}
	{#if camera}
		<video bind:this={video} class="aspect-square w-full rounded-lg bg-black object-cover" muted
		></video>
		<Button variant="outline" onclick={stop}>{m.volunteer_camera_stop()}</Button>
	{:else}
		<Button variant="outline" onclick={start}>
			<CameraIcon data-icon="inline-start" />
			{m.volunteer_camera()}
		</Button>
	{/if}
{/if}
