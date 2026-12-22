<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CalendarRangeIcon from '@lucide/svelte/icons/calendar-range';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import ShieldCheckIcon from '@lucide/svelte/icons/shield-check';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import InjuryTable from '#lib/components/injuries/injury-table.svelte';
	import { claimStatuses } from '#lib/components/injuries/labels.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { clearFilters, filtering, type FilterField } from '#lib/filters.js';
	import { m } from '#lib/paraglide/messages.js';
	import type { PageProps } from './$types';

	/** Il registro infortuni dell'associazione. */
	let { data }: PageProps = $props();
	const fields: FilterField[] = [
		{
			key: 'denuncia',
			label: m.inj_claim(),
			icon: ShieldCheckIcon,
			kind: 'select',
			options: claimStatuses.map(([value, label]) => ({ value, label: label() }))
		},
		{
			key: 'periodo',
			label: m.rasd_period(),
			icon: CalendarRangeIcon,
			kind: 'date-range',
			params: ['dal', 'al']
		}
	];
	const q = $derived(page.url.searchParams);
</script>

<svelte:head><title>{m.inj_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.inj_title()} count={data.injuries.length} description={m.inj_description()}>
	<Button size="sm" href={resolve('/(app)/infortuni/nuovo')}>
		<PlusIcon data-icon="inline-start" />{m.inj_new()}
	</Button>
</PageHeader>

<FilterBar {fields}>
	{#snippet actions()}
		<ExportLink list="injuries" params={{ from: q.get('dal'), to: q.get('al') }} />
	{/snippet}
</FilterBar>

<InjuryTable
	rows={data.injuries}
	filtered={filtering(q, fields, ['cerca'])}
	onclear={() => clearFilters(fields, ['cerca'])}
/>
