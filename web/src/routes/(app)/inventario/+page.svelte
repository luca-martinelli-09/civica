<script lang="ts">
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ArchiveIcon from '@lucide/svelte/icons/archive';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import HandIcon from '@lucide/svelte/icons/hand';
	import LayersIcon from '@lucide/svelte/icons/layers';
	import MapPinIcon from '@lucide/svelte/icons/map-pin';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import ShapesIcon from '@lucide/svelte/icons/shapes';
	import SparklesIcon from '@lucide/svelte/icons/sparkles';
	import WrenchIcon from '@lucide/svelte/icons/wrench';
	import QrCodeIcon from '@lucide/svelte/icons/qr-code';
	import { resolve } from '$app/paths';
	import { api, type Schemas } from '#lib/api.js';
	import { page } from '$app/state';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import { date, today as todayIso } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { alertLabel } from '#lib/components/inventory/loan-labels.js';
	import CategoriesDialog from './categories-dialog.svelte';
	import StockCard from './stock-card.svelte';
	import RequestsCard from './requests-card.svelte';
	import type { PageProps } from './$types';
	import DocumentsPdf from '#lib/components/app/documents-pdf.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { batch } from '#lib/batch.js';
	import { reload } from '#lib/reload.js';

	/** I beni dell'ente: dove sono, in che stato, chi li ha. */
	let { data }: PageProps = $props();

	let categoryOpen = $state(false);
	const locations = $derived(data.options.locations);
	// revisione entro 30 giorni o già passata
	const today = todayIso();
	const soon = new Date(Date.now() + 30 * 86_400_000).toLocaleDateString('sv');
	const statusLabel = (code: string) =>
		data.options.statuses.find((s) => s.code === code)?.label ?? code;

	// i filtri stanno nell'indirizzo e il caricamento li passa all'API
	const filterFields = $derived<FilterField[]>([
		{
			key: 'location',
			label: m.inventory_location(),
			icon: MapPinIcon,
			kind: 'select',
			nullable: true,
			options: locations.map((l) => ({ value: l, label: l }))
		},
		{
			key: 'category',
			label: m.inventory_category(),
			icon: ShapesIcon,
			kind: 'select',
			options: data.categories
				.filter((c) => c.mode === 'item')
				.map((c) => ({ value: c.code, label: c.name }))
		},
		{
			key: 'status',
			label: m.inventory_status(),
			icon: CircleDotIcon,
			kind: 'select',
			options: data.options.statuses.map((s) => ({ value: s.code, label: s.label }))
		},
		{
			key: 'condizione',
			label: m.lc_inventory_condition(),
			icon: SparklesIcon,
			kind: 'select',
			options: data.options.conditions.map((s) => ({ value: s.code, label: s.label }))
		},
		...(data.structure.units.length > 1
			? [
					{
						key: 'sezione',
						label: m.spaces_section(),
						icon: LayersIcon,
						kind: 'select' as const,
						options: data.structure.units.map((u) => ({ value: u.id, label: u.name }))
					}
				]
			: []),
		{ key: 'consegnato', label: m.lc_inventory_on_loan(), icon: HandIcon, kind: 'bool' },
		{ key: 'revisione', label: m.inventory_due_filter(), icon: WrenchIcon, kind: 'bool' },
		{ key: 'dismesso', label: m.lc_inventory_disposed(), icon: ArchiveIcon, kind: 'bool' }
	]);

	// in blocco: ubicazione, stato (non «consegnato», che dà la consegna) o condizione
	let selected = $state<string[]>([]);
	let editing = $state(false);
	let action = $state('location');
	let value = $state('');
	const actions = [
		{ value: 'location', label: m.inventory_location() },
		{ value: 'status', label: m.inventory_status() },
		{ value: 'condition', label: m.inventory_condition() }
	];
	const choices = $derived(
		action === 'status'
			? data.options.statuses
					.filter((s) => s.behavior !== 'on_loan')
					.map((s) => ({ value: s.code, label: s.label }))
			: data.options.conditions.map((s) => ({ value: s.code, label: s.label }))
	);
	const editSelected = () =>
		batch(
			'/assets/batch',
			{ asset_ids: selected, action, value } satisfies Schemas['AssetBatch'],
			async (ids) => {
				selected = ids;
				await reload();
			}
		).then(() => (selected = []));

	const alertColumns: Column<Schemas['Loan']>[] = [
		{ label: m.inventory_name(), cell: alertItem, primary: true },
		{ label: m.inventory_holder(), cell: alertHolder },
		{ label: m.inventory_status(), cell: alertBadges, end: true }
	];

	const columns = $derived<Column<Schemas['AssetRow']>[]>([
		{ label: m.inventory_code(), cell: code, sort: 'codice' },
		{ label: m.inventory_name(), cell: name, primary: true, sort: 'nome' },
		{ label: m.inventory_location(), cell: location, has: (a) => !!a.location, sort: 'posizione' },
		{ label: m.inventory_status(), cell: status, end: true, sort: 'stato' },
		{
			label: m.inventory_holder(),
			cell: holder,
			has: (a) => !!a.holder_name,
			sort: 'consegnatario'
		}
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
				{m.inventory_due_badge({ date: date(a.next_due) })}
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

{#snippet alertItem(l: Schemas['Loan'])}
	<span class="flex flex-col">
		{#if l.asset_id}
			<a
				class="font-medium underline-offset-2 hover:underline"
				href={resolve('/(app)/inventario/[id]', { id: l.asset_id })}
				>{l.item}{l.code ? ` · ${l.code}` : ''}</a
			>
		{:else}
			<span class="font-medium">{l.quantity} × {l.item}</span>
		{/if}
	</span>
{/snippet}

{#snippet alertHolder(l: Schemas['Loan'])}
	{#if l.person_id}
		<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
		<a
			class="underline-offset-2 hover:underline"
			href={`${resolve('/(app)/persone/[id]', { id: l.person_id })}?sezione=inventario`}
			>{l.holder_name}</a
		>
		<!-- eslint-enable svelte/no-navigation-without-resolve -->
	{:else}
		{l.holder_name}
	{/if}
{/snippet}

{#snippet alertBadges(l: Schemas['Loan'])}
	<span class="flex flex-wrap gap-1">
		{#each l.alerts as a (a)}
			<Badge variant="destructive">{alertLabel[a]?.()}</Badge>
		{/each}
	</span>
{/snippet}

{#snippet rowMenu(a: Schemas['AssetRow'])}
	<RowMenu
		name={a.name}
		actions={[
			{ label: m.row_open(), href: resolve('/(app)/inventario/[id]', { id: a.id }) },
			{ label: m.edit(), href: resolve('/(app)/inventario/[id]/modifica', { id: a.id }) }
		]}
		remove={{ run: () => api(`/assets/${a.id}`, { method: 'DELETE' }) }}
	/>
{/snippet}

{#snippet add()}
	<Button href={resolve('/(app)/inventario/nuovo')}>
		<PlusIcon data-icon="inline-start" />
		{m.inventory_new()}
	</Button>
{/snippet}

<!-- eslint-disable svelte/no-navigation-without-resolve -- le schede vengono da resolve(), più la sezione -->

<svelte:head><title>{m.inventory_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.inventory_title()}
	count={data.assets.total}
	description={m.inventory_description()}
>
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
		<PageSection bare title={m.loan_alerts()}>
			{#snippet description()}{m.loan_alerts_hint()}{/snippet}
			<DataTable
				rows={data.alerts}
				key={(l) => l.id}
				label={m.loan_alerts()}
				columns={alertColumns}
			/>
		</PageSection>
	{/if}

	<FilterBar fields={filterFields} searchLabel={m.inventory_search()} search="q" />
	<DataTable
		rows={data.assets.items}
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
		filtered={filtering(page.url.searchParams, filterFields, ['q'])}
		onclear={() => clearFilters(filterFields, ['q'])}
		defaultSort="code"
		bind:selected
		paged
	/>
	<SelectionBar
		count={selected.length}
		label={m.inventory_selected({ count: selected.length })}
		onclear={() => (selected = [])}
	>
		<Button size="sm" onclick={() => ((action = 'location'), (value = ''), (editing = true))}
			>{m.bulk_edit()}</Button
		>
		<DocumentsPdf items={selected.map((id) => ({ kind: 'asset', id }))} />
	</SelectionBar>
	<Pagination total={data.assets.total} perPage={data.assets.per_page} />

	<StockCard
		stocks={data.stocks}
		categories={data.categories}
		lists={data.lists}
		structure={data.structure}
		options={data.options}
	/>
</div>

<CategoriesDialog bind:open={categoryOpen} lists={data.lists} />

<FormDialog
	bind:open={editing}
	title={m.bulk_edit()}
	description={m.inventory_selected({ count: selected.length })}
	onsubmit={editSelected}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="assets-what">{m.bulk_edit_what()}</Field.FieldLabel>
			<Choice id="assets-what" items={actions} bind:value={action} onchange={() => (value = '')} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="assets-value">{m.bulk_edit_new_value()}</Field.FieldLabel>
			{#if action === 'location'}
				<Input id="assets-value" list="assets-locations" bind:value />
				<datalist id="assets-locations">
					{#each locations as l (l)}<option value={l}></option>{/each}
				</datalist>
				<Field.FieldDescription>{m.inventory_bulk_location_hint()}</Field.FieldDescription>
			{:else}
				<Choice id="assets-value" required items={choices} bind:value />
			{/if}
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
