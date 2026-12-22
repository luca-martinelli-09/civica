<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import ArrowUpDownIcon from '@lucide/svelte/icons/arrow-up-down';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CalendarRangeIcon from '@lucide/svelte/icons/calendar-range';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import LayersIcon from '@lucide/svelte/icons/layers';
	import ShapesIcon from '@lucide/svelte/icons/shapes';
	import UsersIcon from '@lucide/svelte/icons/users';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { filtering, passes, type FilterField, clearFilters } from '#lib/filters.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import OrderDialog from './order-dialog.svelte';
	import { offerStatus } from './status.js';
	import { api, type Schemas } from '#lib/api.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	type Offer = Schemas['Offer'];

	// con più stagioni l'elenco parte da quella aperta più recente; le offerte senza stagione restano
	const ALL = 'tutte';
	const seasonField = $derived<FilterField>({
		key: 'stagione',
		label: m.offers_season(),
		icon: CalendarRangeIcon,
		kind: 'select',
		fixed: true,
		default: [data.seasons.find((s) => s.status === 'open')?.id ?? ALL],
		options: [
			{ value: ALL, label: m.offers_season_all() },
			...data.seasons.map((s) => ({ value: s.id, label: s.code }))
		]
	});
	const fields = $derived<FilterField[]>([
		...(data.seasons.length > 1 ? [seasonField] : []),
		{
			key: 'stato',
			label: m.offers_status(),
			icon: CircleDotIcon,
			kind: 'select',
			options: Object.entries(offerStatus).map(([value, label]) => ({ value, label: label() }))
		},
		{
			key: 'tipo',
			label: m.offers_type(),
			icon: ShapesIcon,
			kind: 'select',
			nullable: true,
			options: data.types.map((t) => ({ value: t.id, label: t.name }))
		},
		{
			key: 'unita',
			label: m.offers_unit(),
			icon: LayersIcon,
			kind: 'select',
			options: data.units.map((u) => ({ value: u.id, label: u.name }))
		},
		{
			key: 'posti',
			label: m.offers_places(),
			icon: UsersIcon,
			kind: 'select',
			options: [
				{ value: 'liberi', label: m.offers_places_free() },
				{ value: 'completa', label: m.offers_places_full() },
				{ value: 'attesa', label: m.offers_places_waitlist() }
			]
		},
		{
			key: 'inizio',
			label: m.offers_starts(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al']
		}
	]);
	const full = (o: Offer) => !!o.capacity && o.taken >= o.capacity;
	const places: Record<string, (o: Offer) => boolean> = {
		liberi: (o) => !full(o),
		completa: full,
		attesa: (o) => o.waitlisted > 0
	};

	const param = (k: string) => page.url.searchParams.get(k) ?? '';
	const season = $derived(
		data.seasons.length > 1 ? param('stagione') || seasonField.default![0] : ''
	);
	const rows = $derived(
		data.offers.filter(
			(o) =>
				(!param('cerca') || o.name.toLowerCase().includes(param('cerca').toLowerCase())) &&
				(!season || season === ALL || o.season_id === season || !o.season_id) &&
				(!param('stato') || o.status === param('stato')) &&
				passes(param('tipo'), o.offer_type_id) &&
				(!param('unita') || o.section_id === param('unita')) &&
				(!places[param('posti')] || places[param('posti')](o)) &&
				(!param('dal') || (!!o.starts_on && o.starts_on >= param('dal'))) &&
				(!param('al') || (!!o.starts_on && o.starts_on <= param('al')))
		)
	);
	const filtered = $derived(
		filtering(page.url.searchParams, fields, ['cerca']) ||
			(!!season && season !== ALL && data.offers.length > 0)
	);

	const columns: Column<Offer>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true, sort: 'nome', value: (o) => o.name },
		{ label: m.offers_type(), cell: typeCell, sort: 'tipo', value: (o) => o.type_name },
		{
			label: m.offers_status(),
			cell: statusCell,
			end: true,
			sort: 'stato',
			value: (o) => offerStatus[o.status]?.() ?? o.status
		},
		{ label: m.offers_capacity(), cell: capacityCell, sort: 'iscritti', value: (o) => o.taken },
		{
			label: m.offers_starts(),
			cell: startsCell,
			has: (o) => !!o.starts_on,
			sort: 'inizio',
			value: (o) => o.starts_on
		}
	];
	let ordering = $state(false);
	const manages = $derived(data.me.permissions.includes('offer.manage'));
	const canCreate = $derived(manages && data.types.length > 0 && data.units.length > 0);
</script>

{#snippet nameCell(o: Offer)}
	<a
		class="font-semibold underline-offset-4 hover:underline"
		href={resolve('/(app)/offerte/[id]', { id: o.id })}>{o.name}</a
	>
{/snippet}
{#snippet typeCell(o: Offer)}{o.type_name ?? ''}{/snippet}
{#snippet statusCell(o: Offer)}
	<Badge variant={o.status === 'published' ? 'secondary' : 'outline'}>
		{offerStatus[o.status]?.() ?? o.status}
	</Badge>
{/snippet}
{#snippet capacityCell(o: Offer)}
	{o.capacity
		? m.offers_taken_of({ taken: o.taken, capacity: o.capacity })
		: m.offers_taken({ taken: o.taken })}
	{#if o.waitlisted > 0}
		<span class="text-xs text-muted-foreground">
			· {m.offers_waitlisted({ count: o.waitlisted })}
		</span>
	{/if}
{/snippet}
{#snippet startsCell(o: Offer)}{o.starts_on ? date(o.starts_on) : ''}{/snippet}
{#snippet menu(o: Offer)}
	<RowMenu
		name={o.name}
		actions={[
			{ label: m.row_open(), href: resolve('/(app)/offerte/[id]', { id: o.id }) },
			...(manages
				? [{ label: m.edit(), href: resolve('/(app)/offerte/[id]/modifica', { id: o.id }) }]
				: [])
		]}
		remove={manages ? { run: () => api(`/offers/${o.id}`, { method: 'DELETE' }) } : undefined}
	/>
{/snippet}
{#snippet create()}
	<Button size="sm" href={resolve('/(app)/offerte/nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.offers_new()}
	</Button>
{/snippet}

<svelte:head><title>{m.offers_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.offers_title()} count={rows.length} description={m.offers_description()}>
	{#if manages}
		<Button
			size="sm"
			variant="outline"
			disabled={data.offers.length < 2}
			onclick={() => (ordering = true)}
		>
			<ArrowUpDownIcon data-icon="inline-start" />
			{m.offers_order()}
		</Button>
		<Button size="sm" href={resolve('/(app)/offerte/nuova')} disabled={!canCreate}>
			<PlusIcon data-icon="inline-start" />
			{m.offers_new()}
		</Button>
	{/if}
</PageHeader>

<OrderDialog bind:open={ordering} offers={data.offers} seasons={data.seasons} />

<FilterBar {fields} />

<DataTable
	{rows}
	key={(o) => o.id}
	label={m.offers_title()}
	{columns}
	{menu}
	empty={{ title: m.offers_none(), action: canCreate ? create : undefined }}
	{filtered}
	onclear={() =>
		// la stagione non si toglie, si allarga a tutte
		clearFilters(fields, ['cerca'], data.seasons.length > 1 ? { stagione: ALL } : {})}
/>
