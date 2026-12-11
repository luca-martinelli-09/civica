<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import QrCodeIcon from '@lucide/svelte/icons/qr-code';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import type { Schemas } from '#lib/api.js';
	import { page } from '$app/state';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { alertLabel } from '#lib/components/inventory/loan-labels.js';
	import CategoriesDialog from './categories-dialog.svelte';
	import StockCard from './stock-card.svelte';
	import RequestsCard from './requests-card.svelte';
	import type { PageProps } from './$types';

	/** I beni dell'ente: dove sono, in che stato, chi li ha. */
	let { data }: PageProps = $props();

	let categoryOpen = $state(false);
	const locations = $derived(
		[...new Set(data.assets.map((a) => a.location).filter(Boolean))].sort() as string[]
	);
	// revisione entro 30 giorni o già passata
	const today = new Date().toLocaleDateString('sv');
	const soon = new Date(Date.now() + 30 * 86_400_000).toLocaleDateString('sv');
	const statusLabel = (code: string) =>
		data.options.statuses.find((s) => s.code === code)?.label ?? code;

	// i filtri stanno nell'indirizzo e il caricamento li passa all'API
	const filterFields = $derived<FilterField[]>([
		{
			key: 'location',
			label: m.inventory_location(),
			kind: 'select',
			options: locations.map((l) => ({ value: l, label: l }))
		},
		{
			key: 'category',
			label: m.inventory_category(),
			kind: 'select',
			options: data.categories
				.filter((c) => c.mode === 'item')
				.map((c) => ({ value: c.code, label: c.name }))
		},
		{
			key: 'status',
			label: m.inventory_status(),
			kind: 'select',
			options: data.options.statuses.map((s) => ({ value: s.code, label: s.label }))
		}
	]);
	const dueField: FilterField = {
		key: 'due',
		label: m.inventory_due_filter(),
		kind: 'select',
		options: [{ value: 'true', label: m.inventory_due_filter() }]
	};
	function clearFilters() {
		const next = cleared(page.url.searchParams, filterFields, ['q', 'due']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	const columns = $derived<Column<Schemas['AssetRow']>[]>([
		{ label: m.inventory_code(), cell: code },
		{ label: m.inventory_name(), cell: name, primary: true },
		{ label: m.inventory_location(), cell: location, has: (a) => !!a.location },
		{ label: m.inventory_status(), cell: status, end: true },
		{ label: m.inventory_holder(), cell: holder, has: (a) => !!a.holder_name }
	]);
</script>

{#snippet code(a: Schemas['AssetRow'])}
	<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
	<a
		class="font-mono underline-offset-2 hover:underline"
		href={resolve('/(app)/inventario/[id]', { id: a.id })}>{a.code}</a
	>
{/snippet}

{#snippet name(a: Schemas['AssetRow'])}
	<span class="flex flex-col">
		<span>{a.name}</span>
		<span class="text-xs text-muted-foreground">{a.category_name}</span>
	</span>
{/snippet}

{#snippet location(a: Schemas['AssetRow'])}{a.location ?? '—'}{/snippet}

{#snippet status(a: Schemas['AssetRow'])}
	<span class="flex flex-wrap gap-1">
		<Badge variant="secondary">{statusLabel(a.status)}</Badge>
		{#if a.next_due && a.next_due <= soon}
			<Badge variant={a.next_due < today ? 'destructive' : 'outline'}>
				{m.inventory_due_badge({ date: new Date(a.next_due).toLocaleDateString(getLocale()) })}
			</Badge>
		{/if}
	</span>
{/snippet}

{#snippet holder(a: Schemas['AssetRow'])}
	{#if a.holder_person_id}
		<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
		<a
			class="underline-offset-2 hover:underline"
			href={`${resolve('/(app)/persone/[id]', { id: a.holder_person_id })}?sezione=inventario`}
			>{a.holder_name}</a
		>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
	{:else}
		{a.holder_name ?? '—'}
	{/if}
{/snippet}

{#snippet rowMenu(a: Schemas['AssetRow'])}
	<RowMenu
		name={a.name}
		actions={[{ label: m.row_open(), href: resolve('/(app)/inventario/[id]', { id: a.id }) }]}
	/>
{/snippet}

{#snippet add()}
	<Button href={resolve('/(app)/inventario/nuovo')}>
		<PlusIcon data-icon="inline-start" />
		{m.inventory_new()}
	</Button>
{/snippet}

<!-- eslint-disable svelte/no-navigation-without-resolve -- le schede vengono da resolve(), più la sezione -->

<svelte:head><title>{m.inventory_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.inventory_title()} description={m.inventory_description()}>
	<Button variant="ghost" href={resolve('/(app)/inventario/giri')}>{m.stocktake_title()}</Button>
	<Button variant="ghost" onclick={() => (categoryOpen = true)}>
		{m.inventory_new_category()}
	</Button>
	<Button
		variant="outline"
		href={`${resolve('/(app)/inventario/etichette')}?${new URLSearchParams(data.query.location ? { location: data.query.location } : {})}`}
	>
		<QrCodeIcon data-icon="inline-start" />
		{m.inventory_labels()}
	</Button>
	<Button
		disabled={!data.categories.some((c) => c.mode === 'item')}
		href={resolve('/(app)/inventario/nuovo')}
	>
		<PlusIcon data-icon="inline-start" />
		{m.inventory_new()}
	</Button>
</PageHeader>

<div class="flex flex-col gap-4">
	<RequestsCard requests={data.requests} />
	{#if data.alerts.length}
		<Card.Root>
			<Card.Header>
				<Card.Title><h2>{m.loan_alerts()}</h2></Card.Title>
				<Card.Description>{m.loan_alerts_hint()}</Card.Description>
			</Card.Header>
			<Card.Content>
				<ul class="flex flex-col divide-y text-sm">
					{#each data.alerts as l (l.id)}
						<li class="flex flex-wrap items-center gap-2 py-2 first:pt-0 last:pb-0">
							<span class="flex flex-1 flex-col">
								{#if l.asset_id}
									<a
										class="font-medium underline-offset-2 hover:underline"
										href={resolve('/(app)/inventario/[id]', { id: l.asset_id })}
										>{l.item}{l.code ? ` · ${l.code}` : ''}</a
									>
								{:else}
									<span class="font-medium">{l.quantity} × {l.item}</span>
								{/if}
								{#if l.person_id}
									<a
										class="text-muted-foreground underline-offset-2 hover:underline"
										href={`${resolve('/(app)/persone/[id]', { id: l.person_id })}?sezione=inventario`}
										>{l.holder_name}</a
									>
								{:else}
									<span class="text-muted-foreground">{l.holder_name}</span>
								{/if}
							</span>
							{#each l.alerts as a (a)}
								<Badge variant="destructive">{alertLabel[a]?.()}</Badge>
							{/each}
						</li>
					{/each}
				</ul>
			</Card.Content>
		</Card.Root>
	{/if}

	<FilterBar fields={filterFields} quick={dueField} searchLabel={m.inventory_search()} search="q" />
	<DataTable
		rows={data.assets}
		key={(a) => a.id}
		label={m.inventory_title()}
		{columns}
		menu={rowMenu}
		name={(a) => a.name}
		empty={{
			title: m.inventory_empty_title(),
			description: m.inventory_none(),
			action: data.categories.some((c) => c.mode === 'item') ? add : undefined
		}}
		filtered={filtering(page.url.searchParams, filterFields, ['q', 'due'])}
		onclear={clearFilters}
	/>

	<StockCard
		stocks={data.stocks}
		categories={data.categories}
		lists={data.lists}
		structure={data.structure}
		options={data.options}
	/>
</div>

<CategoriesDialog bind:open={categoryOpen} lists={data.lists} />
