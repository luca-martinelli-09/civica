<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { offerStatus } from './status.js';
	import type { Schemas } from '#lib/api.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	type Offer = Schemas['Offer'];
	const date = (iso: string | null | undefined) =>
		iso ? new Date(iso).toLocaleDateString(getLocale()) : '';

	// con più stagioni l'elenco parte da quella aperta più recente; le offerte senza stagione restano
	const ALL = 'tutte';
	const seasonField = $derived<FilterField>({
		key: 'stagione',
		label: m.offers_season(),
		kind: 'select',
		fixed: true,
		default: [data.seasons.find((s) => s.status === 'open')?.id ?? ALL],
		options: [
			{ value: ALL, label: m.offers_season_all() },
			...data.seasons.map((s) => ({ value: s.id, label: s.code }))
		]
	});
	const statusField: FilterField = {
		key: 'stato',
		label: m.offers_status(),
		kind: 'select',
		options: Object.entries(offerStatus).map(([value, label]) => ({ value, label: label() }))
	};
	const fields = $derived<FilterField[]>([
		...(data.seasons.length > 1 ? [seasonField] : []),
		{
			key: 'tipo',
			label: m.offers_type(),
			kind: 'select',
			options: data.types.map((t) => ({ value: t.id, label: t.name }))
		},
		{
			key: 'unita',
			label: m.offers_unit(),
			kind: 'select',
			options: data.units.map((u) => ({ value: u.id, label: u.name }))
		}
	]);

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
				(!param('tipo') || o.offer_type_id === param('tipo')) &&
				(!param('unita') || o.section_id === param('unita'))
		)
	);
	const filtered = $derived(
		filtering(page.url.searchParams, fields, ['cerca', 'stato']) ||
			(!!season && season !== ALL && data.offers.length > 0)
	);
	function clearFilters() {
		const q = cleared(page.url.searchParams, fields, ['cerca', 'stato']);
		// la stagione non si toglie, si allarga a tutte
		if (data.seasons.length > 1) q.set('stagione', ALL);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${q}`, { reset: false });
	}

	const columns: Column<Offer>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.offers_type(), cell: typeCell },
		{ label: m.offers_status(), cell: statusCell, end: true },
		{ label: m.offers_capacity(), cell: capacityCell },
		{ label: m.offers_starts(), cell: startsCell, has: (o) => !!o.starts_on }
	];
	const canCreate = $derived(data.types.length > 0 && data.units.length > 0);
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
{#snippet startsCell(o: Offer)}{date(o.starts_on)}{/snippet}
{#snippet menu(o: Offer)}
	<RowMenu
		name={o.name}
		actions={[{ label: m.row_open(), href: resolve('/(app)/offerte/[id]', { id: o.id }) }]}
	/>
{/snippet}
{#snippet create()}
	<Button size="sm" href={resolve('/(app)/offerte/nuova')}>
		<PlusIcon data-icon="inline-start" />
		{m.offers_new()}
	</Button>
{/snippet}

<svelte:head><title>{m.offers_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.offers_title()} count={rows.length} description={m.offers_description()}>
	<Button size="sm" href={resolve('/(app)/offerte/nuova')} disabled={!canCreate}>
		<PlusIcon data-icon="inline-start" />
		{m.offers_new()}
	</Button>
</PageHeader>

<FilterBar {fields} quick={statusField} />

<DataTable
	{rows}
	key={(o) => o.id}
	label={m.offers_title()}
	{columns}
	{menu}
	empty={{ title: m.offers_none(), action: canCreate ? create : undefined }}
	{filtered}
	onclear={clearFilters}
/>
