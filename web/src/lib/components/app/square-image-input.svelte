<script lang="ts">
	import { ApiError } from '#lib/api.js';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	const SIDE = 512;
	const MAX_BYTES = 512 * 1024;

	/**
	 * Sceglie un file, ne ritaglia il quadrato centrale a 512×512 e lo passa a `onchange`. Con `icon`
	 * l'immagine resta intera ed esce in PNG, come serve alle icone delle app.
	 */
	let {
		hasImage,
		onchange,
		onremove,
		icon = false,
		label = m.projects_image_choose(),
		removeLabel = m.projects_image_remove()
	}: {
		hasImage: boolean;
		onchange: (blob: Blob) => Promise<void>;
		onremove: () => Promise<void>;
		icon?: boolean;
		label?: string;
		removeLabel?: string;
	} = $props();

	let input = $state<HTMLInputElement>();
	let busy = $state(false);
	let error = $state<string | null>(null);
	// togliere l'immagine si conferma: gli errori li mostra la finestra
	let confirmation = $state<Confirmation | null>(null);

	const toBlob = (canvas: HTMLCanvasElement, type: string, quality: number) =>
		new Promise<Blob | null>((done) => canvas.toBlob(done, type, quality));

	async function shrink(file: File): Promise<Blob> {
		const bitmap = await createImageBitmap(file);
		if (icon) return drawIcon(bitmap);
		const side = Math.min(bitmap.width, bitmap.height);
		const canvas = Object.assign(document.createElement('canvas'), { width: SIDE, height: SIDE });
		const ctx = canvas.getContext('2d')!;
		// sfondo bianco: il JPEG non ha trasparenza e un PNG trasparente verrebbe nero
		ctx.fillStyle = '#fff';
		ctx.fillRect(0, 0, SIDE, SIDE);
		ctx.drawImage(
			bitmap,
			(bitmap.width - side) / 2,
			(bitmap.height - side) / 2,
			side,
			side,
			0,
			0,
			SIDE,
			SIDE
		);
		bitmap.close();
		// WebP se il browser lo sa scrivere, altrimenti JPEG; la qualità scende finché sta nel limite
		let type = 'image/webp';
		for (let quality = 0.85; quality > 0.2; quality -= 0.15) {
			let blob = await toBlob(canvas, type, quality);
			if (blob?.type !== type) {
				type = 'image/jpeg';
				blob = await toBlob(canvas, type, quality);
			}
			if (blob && blob.size <= MAX_BYTES) return blob;
		}
		throw new ApiError(400, 'image.invalid');
	}

	async function drawIcon(bitmap: ImageBitmap): Promise<Blob> {
		const canvas = Object.assign(document.createElement('canvas'), { width: SIDE, height: SIDE });
		const ctx = canvas.getContext('2d')!;
		ctx.fillStyle = '#fff';
		ctx.fillRect(0, 0, SIDE, SIDE);
		// i telefoni ritagliano l'icona in un cerchio: un logo sta nell'80% centrale, che si vede
		// sempre; un'immagine già quadrata riempie tutto
		const scale =
			bitmap.width === bitmap.height
				? SIDE / bitmap.width
				: (SIDE * 0.8) / Math.hypot(bitmap.width, bitmap.height);
		const [w, h] = [bitmap.width * scale, bitmap.height * scale];
		ctx.drawImage(bitmap, (SIDE - w) / 2, (SIDE - h) / 2, w, h);
		bitmap.close();
		const blob = await toBlob(canvas, 'image/png', 1);
		if (blob && blob.size <= MAX_BYTES) return blob;
		throw new ApiError(400, 'image.invalid');
	}

	async function run(action: () => Promise<void>) {
		busy = true;
		error = null;
		try {
			await action();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_image_invalid();
		} finally {
			busy = false;
		}
	}

	function pick(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (file) run(async () => onchange(await shrink(file)));
	}
</script>

<div class="flex flex-col gap-2">
	<div class="flex flex-wrap gap-2">
		<Button variant="outline" disabled={busy} onclick={() => input?.click()}>
			{#if busy}<Spinner data-icon="inline-start" />{/if}
			{label}
		</Button>
		<input
			bind:this={input}
			type="file"
			accept="image/*"
			class="hidden"
			tabindex="-1"
			aria-hidden="true"
			onchange={pick}
		/>
		{#if hasImage}
			<Button
				variant="ghost"
				disabled={busy}
				onclick={() => (confirmation = { title: removeLabel, run: onremove })}>{removeLabel}</Button
			>
		{/if}
	</div>
	{#if error}<ErrorAlert message={error} />{/if}
</div>

<ConfirmDialog bind:confirmation />
