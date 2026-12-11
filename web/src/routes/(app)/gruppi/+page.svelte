<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { Schemas } from '#lib/api.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	type Group = Schemas['StandingGroup'];
	const unitName = (id: string) => data.units.find((u) => u.id === id)?.name ?? '';

	const stateField: FilterField = {
		key: 'stato',
		label: m.members_status(),
		kind: 'select',
		options: [
			{ value: 'attivi', label: m.groups_state_active() },
			{ value: 'chiusi', label: m.groups_state_inactive() }
		]
	};
	const fields = $derived<FilterField[]>([
		{
			key: 'unita',
			label: m.offers_unit(),
			kind: 'select',
			options: data.units.map((u) => ({ value: u.id, label: u.name }))
		}
	]);

	const param = (k: string) => page.url.searchParams.get(k) ?? '';
	const rows = $derived(
		data.groups.filter(
			(g) =>
				(!param('cerca') || g.name.toLowerCase().includes(param('cerca').toLowerCase())) &&
				(!param('unita') || g.section_id === param('unita')) &&
				(!param('stato') || g.active === (param('stato') === 'attivi'))
		)
	);
	function clearFilters() {
		const q = cleared(page.url.searchParams, fields, ['cerca', 'stato']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${q}`, { reset: false });
	}

	const columns: Column<Group>[] = [
		{ label: m.org_name(), cell: nameCell, primary: true },
		{ label: m.offers_unit(), cell: unitCell },
		{ label: m.groups_members(), cell: membersCell, right: true }
	];
	const canCreate = $derived(data.units.length > 0);
</script>

{#snippet nameCell(g: Group)}
	<a
		class="font-semibold underline-offset-4 hover:underline"
		href={resolve('/(app)/gruppi/[id]', { id: g.id })}>{g.name}</a
	>
{/snippet}
{#snippet unitCell(g: Group)}{unitName(g.section_id)}{/snippet}
{#snippet membersCell(g: Group)}{g.members}{/snippet}
{#snippet menu(g: Group)}
	<RowMenu
		name={g.name}
		actions={[{ label: m.row_open(), href: resolve('/(app)/gruppi/[id]', { id: g.id }) }]}
	/>
{/snippet}
{#snippet create()}
	<Button size="sm" href={resolve('/(app)/gruppi/nuovo')}>
		<PlusIcon data-icon="inline-start" />
		{m.groups_new()}
	</Button>
{/snippet}

<svelte:head><title>{m.groups_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.groups_title()} count={rows.length} description={m.groups_description()}>
	<Button size="sm" href={resolve('/(app)/gruppi/nuovo')} disabled={!canCreate}>
		<PlusIcon data-icon="inline-start" />
		{m.groups_new()}
	</Button>
</PageHeader>

<FilterBar {fields} quick={stateField} />

<DataTable
	{rows}
	key={(g) => g.id}
	label={m.groups_title()}
	{columns}
	{menu}
	muted={(g) => !g.active}
	empty={{
		title: m.groups_none(),
		action: canCreate ? create : undefined
	}}
	filtered={filtering(page.url.searchParams, fields, ['cerca', 'stato'])}
	onclear={clearFilters}
/>
