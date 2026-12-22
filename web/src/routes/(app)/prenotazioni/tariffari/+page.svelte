<script lang="ts">
	import { resolve } from '$app/paths';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** I tariffari degli spazi: più tariffe a scelta per chi prenota, come i biglietti di un museo. */
	let { data }: PageProps = $props();

	const remove = (x: Schemas['PriceList']) => api(`/price-lists/${x.id}`, { method: 'DELETE' });
	const who = (c: unknown) => {
		const x = c as { field?: string; value?: unknown } | null;
		if (!x) return null;
		if (x.field === 'person.is_member') return m.price_list_who_members();
		if (x.field === 'person.standing_groups')
			return data.groups.find((g) => g.code === x.value)?.name ?? String(x.value);
		if (x.field === 'person.enrolled_offers')
			return data.offers.find((o) => o.code === x.value)?.name ?? String(x.value);
		return m.price_list_who_other();
	};
	const columns: Column<Schemas['PriceList']>[] = [
		{ label: m.price_list_col_name(), cell: nameCell, primary: true },
		{ label: m.price_list_col_items(), cell: itemsCell },
		{ label: m.price_list_col_spaces(), cell: spacesCell, right: true }
	];
</script>

{#snippet nameCell(l: Schemas['PriceList'])}<span class="font-medium">{l.name}</span>{/snippet}
{#snippet itemsCell(l: Schemas['PriceList'])}
	<span class="flex flex-col gap-1">
		{#each l.items as i (i.code)}
			<span class="flex flex-wrap items-center gap-2">
				<span>
					{i.label}{i.capacity ? ` · ${m.price_list_capacity_n({ count: i.capacity })}` : ''}
				</span>
				{#if who(i.condition)}<Badge variant="outline">{who(i.condition)}</Badge>{/if}
				<span class="tabular-nums">{money(i.amount_cents)}</span>
			</span>
		{/each}
	</span>
{/snippet}
{#snippet spacesCell(l: Schemas['PriceList'])}{l.spaces}{/snippet}
{#snippet menu(l: Schemas['PriceList'])}
	<RowMenu
		name={l.name}
		actions={[
			{ label: m.edit(), href: resolve('/(app)/prenotazioni/tariffari/[id]', { id: l.id }) }
		]}
		remove={l.spaces > 0 ? undefined : { run: () => remove(l), label: m.widget_remove() }}
	/>
{/snippet}

<!-- nello stato vuoto `outline`: il primario è già in testata -->
{#snippet add(variant: 'default' | 'outline' = 'outline')}
	<Button {variant} href={resolve('/(app)/prenotazioni/tariffari/[id]', { id: 'nuovo' })}>
		<PlusIcon data-icon="inline-start" />
		{m.price_list_new()}
	</Button>
{/snippet}

<svelte:head><title>{m.price_list_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.price_list_title()} description={m.price_list_description()}>
	{@render add('default')}
</PageHeader>

<DataTable
	rows={data.lists}
	key={(l) => l.id}
	name={(l) => l.name}
	label={m.price_list_title()}
	{columns}
	{menu}
	empty={{ title: m.price_list_none(), action: add }}
/>
