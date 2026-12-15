<script lang="ts">
	import { setContext, type Snippet } from 'svelte';
	import Chip from '#lib/components/app/chip.svelte';
	import { cn } from '#lib/utils.js';

	/**
	 * Una sezione della pagina: una card bianca con l'intestazione (titolo, conteggio, descrizione e
	 * l'azione a destra) e il contenuto sotto. È il contenitore di ogni blocco di dati nelle schede,
	 * nelle pagine di dettaglio e nelle dashboard; lo sfondo beige resta solo alla pagina.
	 * Con `bare` la sezione è una tabella: stessa intestazione, niente card intorno (la tabella ha
	 * già il suo bordo e il suo fondo).
	 */
	let {
		title,
		count,
		description,
		action,
		children,
		bare = false,
		class: className
	}: {
		title: string;
		count?: number;
		description?: Snippet;
		action?: Snippet;
		children?: Snippet;
		bare?: boolean;
		class?: string;
	} = $props();

	// dentro una sezione gli stati vuoti sono compatti (EmptyState lo legge), anche senza card
	setContext('in-card', true);
</script>

<section
	data-slot="page-section"
	class={cn(
		'flex min-w-0 flex-col gap-4',
		!bare && 'rounded-xl bg-card p-5 text-card-foreground ring-1 ring-foreground/10 md:p-6',
		className
	)}
>
	<header class="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
		<!-- con la spiegazione, sul telefono l'azione va sotto invece di stringerla in una colonna -->
		<div class={cn('flex min-w-0 flex-1 flex-col gap-1', description ? 'basis-64' : 'basis-40')}>
			<div class="flex items-center gap-2">
				<h2 class="type-section">{title}</h2>
				{#if count !== undefined}<Chip tone="muted" class="tabular-nums">{count}</Chip>{/if}
			</div>
			{#if description}<p class="text-sm text-muted-foreground">{@render description()}</p>{/if}
		</div>
		{#if action}<div class="flex max-w-full flex-wrap items-center gap-2">
				{@render action()}
			</div>{/if}
	</header>
	{#if children}<div class={cn('flex min-w-0 flex-col', bare ? 'gap-3' : 'gap-5')}>
			{@render children()}
		</div>{/if}
</section>
