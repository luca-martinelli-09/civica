<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import Chip from '#lib/components/app/chip.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SortableList from '#lib/components/app/sortable-list.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import { offerStatus } from './status.js';

	/** L'ordine delle attività nel portale, sulle pagine pubbliche e nei widget, trascinandole. */
	let {
		open = $bindable(false),
		offers,
		seasons
	}: {
		open?: boolean;
		offers: Schemas['Offer'][];
		seasons: Schemas['Season'][];
	} = $props();

	type Offer = Schemas['Offer'];
	let items = $state.raw<Offer[]>([]);
	// all'apertura, le attività che ci si può trovare davanti, come le ordina il server (`open_offers`)
	$effect(() => {
		if (!open) return;
		const closed = new Set(seasons.filter((s) => s.status === 'closed').map((s) => s.id));
		items = offers
			.filter(
				(o) =>
					['draft', 'published'].includes(o.status) && !(o.season_id && closed.has(o.season_id))
			)
			.sort(
				(a, b) => (a.sort ?? Infinity) - (b.sort ?? Infinity) || a.name.localeCompare(b.name) || 0
			);
	});

	const save = () =>
		api('/offer-order', {
			method: 'PUT',
			body: { offers: items.map((o) => o.id) } satisfies Schemas['OfferOrder']
		});
</script>

<FormDialog
	bind:open
	title={m.offers_order_title()}
	description={m.offers_order_hint()}
	disabled={items.length < 2}
	onsubmit={save}
>
	<SortableList bind:items name={(o) => o.name}>
		{#snippet row(o)}
			<span class="min-w-0 flex-1 text-sm break-words">{o.name}</span>
			{#if o.featured}<Chip>{m.portal_featured()}</Chip>{/if}
			{#if o.status !== 'published'}<Chip tone="muted">{offerStatus[o.status]?.()}</Chip>{/if}
		{/snippet}
	</SortableList>
</FormDialog>
