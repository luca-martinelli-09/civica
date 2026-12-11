<script lang="ts">
	import type { Snippet } from 'svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * La barra di Annulla e Salva in fondo a ogni modulo, sempre nello stesso posto: fissa in
	 * basso mentre si scorre, allineata a destra.
	 */
	let {
		pending = false,
		submitLabel = m.save(),
		cancelHref,
		oncancel,
		extra
	}: {
		pending?: boolean;
		submitLabel?: string;
		cancelHref?: string;
		oncancel?: () => void;
		/** A sinistra: azioni secondarie (es. Elimina). */
		extra?: Snippet;
	} = $props();
</script>

<div
	class="sticky bottom-0 z-10 -mx-1 flex flex-wrap items-center gap-2 rounded-t-xl border-t bg-background/95 px-1 py-3 backdrop-blur supports-[backdrop-filter]:bg-background/80"
>
	{#if extra}<div class="flex items-center gap-2">{@render extra()}</div>{/if}
	<div class="ml-auto flex items-center gap-2">
		{#if cancelHref}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- chi chiama passa un indirizzo da resolve() -->
			<Button variant="ghost" href={cancelHref}>{m.cancel()}</Button>
		{:else if oncancel}
			<Button variant="ghost" onclick={oncancel}>{m.cancel()}</Button>
		{/if}
		<Button type="submit" disabled={pending}>
			{#if pending}<Spinner data-icon="inline-start" />{/if}
			{pending ? m.saving() : submitLabel}
		</Button>
	</div>
</div>
