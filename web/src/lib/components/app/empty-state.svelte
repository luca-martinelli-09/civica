<script lang="ts">
	import { getContext, type Component, type Snippet } from 'svelte';
	import { page } from '$app/state';
	import InboxIcon from '@lucide/svelte/icons/inbox';
	import SearchXIcon from '@lucide/svelte/icons/search-x';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import { m } from '#lib/paraglide/messages.js';

	/**
	 * Lo stato vuoto di ogni lista, uguale ovunque. Due casi: la lista non ha ancora niente
	 * (titolo, spiegazione e l'azione di creazione, se c'è il permesso) oppure i filtri non
	 * trovano niente (solo «Cancella filtri»).
	 */
	let {
		title,
		description,
		icon,
		action,
		filtered = false,
		onclear,
		compact = getContext<boolean | undefined>('in-card') ?? false
	}: {
		/** «Nessun …». */
		title: string;
		description?: string;
		icon?: Component;
		/** L'azione principale, di solito «+ Nuovo …»; si omette senza permesso. */
		action?: Snippet;
		/** Vuota per colpa dei filtri. */
		filtered?: boolean;
		onclear?: () => void;
		/** Dentro una card: una riga con il testo e l'azione, senza riquadro. La variante grande
		 * resta per l'elenco principale di una pagina. */
		compact?: boolean;
	} = $props();

	const Icon = $derived(filtered ? SearchXIcon : (icon ?? InboxIcon));
	// oltre l'ultima pagina l'elenco non è vuoto: lo dice `Pagination`, col collegamento
	const pastEnd = $derived(Number(page.url.searchParams.get('pagina')) > 1);
</script>

{#if compact}
	<div class="flex flex-wrap items-center justify-between gap-3 py-1 text-sm">
		<p class="text-muted-foreground">{filtered ? m.empty_filtered_title() : title}</p>
		{#if filtered ? onclear : action}
			{#if filtered}
				<Button size="sm" variant="ghost" onclick={onclear}>{m.filters_clear_all()}</Button>
			{:else}
				{@render action?.()}
			{/if}
		{/if}
	</div>
{:else if !pastEnd}
	<Empty.Root class="min-h-48 rounded-xl border border-dashed bg-card md:min-h-56">
		<Empty.Header>
			<Empty.Media variant="icon"><Icon /></Empty.Media>
			<Empty.Title>{filtered ? m.empty_filtered_title() : title}</Empty.Title>
			{#if filtered}
				<Empty.Description>{m.empty_filtered_description()}</Empty.Description>
			{:else if description}
				<Empty.Description>{description}</Empty.Description>
			{/if}
		</Empty.Header>
		{#if filtered ? onclear : action}
			<Empty.Content>
				{#if filtered}
					<Button size="sm" variant="outline" onclick={onclear}>{m.filters_clear_all()}</Button>
				{:else}
					{@render action?.()}
				{/if}
			</Empty.Content>
		{/if}
	</Empty.Root>
{/if}
