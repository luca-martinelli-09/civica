<script lang="ts">
	import type { Snippet } from 'svelte';
	import { page } from '$app/state';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * La barra di Annulla e Salva in fondo a ogni modulo, sempre nello stesso posto: fissa in
	 * basso mentre si scorre, a tutta larghezza del contenuto come la testata (stesso fondo, bordo
	 * sottile in alto), coi pulsanti a destra della colonna del modulo. `clean`: un modulo di
	 * modifica ancora com'è salvato, i due pulsanti spenti finché non si cambia qualcosa.
	 */
	let {
		pending = false,
		clean = false,
		submitLabel = m.save(),
		cancelHref,
		oncancel,
		full = false,
		extra
	}: {
		pending?: boolean;
		clean?: boolean;
		submitLabel?: string;
		cancelHref?: string;
		oncancel?: () => void;
		/** Il modulo è largo quanto il contenuto: i pulsanti vanno al suo bordo destro. */
		full?: boolean;
		/** A sinistra: azioni secondarie (es. Elimina). */
		extra?: Snippet;
	} = $props();

	// nel portale, sul telefono, sta sopra la barra di navigazione in basso
	const portal = $derived(page.route.id?.startsWith('/portale') ?? false);
</script>

<!-- da qualunque colonna esce fino ai bordi di #contenuto (`@container/contenuto`, coi suoi
     margini interni): 50% è metà della colonna, 50cqw metà del contenuto -->
<div
	class={[
		'sticky z-10 mx-[calc(50%-50cqw-1rem)] border-t bg-background/95 px-4 py-3 backdrop-blur sm:mx-[calc(50%-50cqw-1.5rem)] sm:px-6',
		portal
			? // sul telefono flottante, come la barra di navigazione sotto di lei
				'bottom-[calc(5.5rem+env(safe-area-inset-bottom))] max-md:mx-0! max-md:rounded-2xl max-md:border max-md:px-3! max-md:py-2 max-md:shadow-lg md:bottom-0'
			: 'bottom-0'
	]}
>
	<div class={['mx-auto flex w-full flex-wrap items-center gap-2', !full && 'max-w-230']}>
		{#if extra}<div class="flex items-center gap-2">{@render extra()}</div>{/if}
		<div class="ml-auto flex items-center gap-2">
			{#if clean}<span class="text-sm text-muted-foreground">{m.unsaved_none()}</span>{/if}
			{#if cancelHref}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- chi chiama passa un indirizzo da resolve() -->
				<Button variant="ghost" href={cancelHref} onclick={oncancel}>{m.cancel()}</Button>
			{:else if oncancel}
				<Button variant="ghost" disabled={clean || pending} onclick={oncancel}>{m.cancel()}</Button>
			{/if}
			<Button type="submit" disabled={pending || clean}>
				{#if pending}<Spinner data-icon="inline-start" />{/if}
				{pending ? m.saving() : submitLabel}
			</Button>
		</div>
	</div>
</div>
