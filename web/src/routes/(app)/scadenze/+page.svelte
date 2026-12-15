<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import { filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import CalendarClockIcon from '@lucide/svelte/icons/calendar-clock';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import SirenIcon from '@lucide/svelte/icons/siren';
	import type { Schemas } from '#lib/api.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { policyText } from '#lib/reminders.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	type Due = Schemas['DueInstallment'];

	const params = $derived(page.url.searchParams);
	const filterFields: FilterField[] = [
		{
			key: 'entro',
			label: m.lc_due_within(),
			icon: CalendarClockIcon,
			kind: 'select',
			fixed: true,
			default: ['30'],
			options: [30, 60, 90, 180, 365].map((d) => ({
				value: String(d),
				label: m.lc_due_days({ days: d })
			}))
		},
		{
			key: 'scadenza',
			label: m.due_date(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al']
		},
		{ key: 'importo', label: m.due_left(), icon: EuroIcon, kind: 'amount-range' },
		{ key: 'segnalata', label: m.lc_due_escalated(), icon: SirenIcon, kind: 'bool' }
	];
	const statusField: FilterField = {
		key: 'stato',
		label: m.pay_col_status(),
		kind: 'select',
		options: [
			{ value: 'late', label: m.due_filter_late() },
			{ value: 'upcoming', label: m.due_filter_upcoming() }
		]
	};
	// filtri e ordine li applica l'API, su tutte le pagine
</script>

{#snippet personCell(d: Due)}
	<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
	<a
		class="font-medium hover:underline"
		href={`${resolve('/(app)/persone/[id]', { id: d.person_id })}?sezione=pagamenti`}
	>
		{d.person_name}
	</a>
{/snippet}
{#snippet itemCell(d: Due)}{d.description}{/snippet}
{#snippet dateCell(d: Due)}
	{date(d.due_date)}
	{#if d.days_late > 0}
		<Badge variant={d.escalated ? 'default' : 'outline'}>
			{m.due_late({ days: d.days_late })}
		</Badge>
	{/if}
{/snippet}
{#snippet leftCell(d: Due)}{money(d.left_cents)}{/snippet}

<svelte:head><title>{m.due_title()} · {m.app_name()}</title></svelte:head>

<PageHeader
	title={m.due_title()}
	count={data.due.total}
	description={data.due.late_count
		? m.due_summary({ count: data.due.late_count, amount: money(data.due.late_cents) })
		: m.due_none()}
/>

<FilterBar fields={filterFields} quick={statusField} searchLabel={m.due_search()} />

<DataTable
	rows={data.due.items}
	key={(d) => d.id}
	label={m.due_title()}
	name={(d) => d.person_name}
	columns={[
		{
			label: m.members_name(),
			cell: personCell,
			primary: true,
			sort: 'persona'
		},
		{ label: m.due_item(), cell: itemCell, sort: 'voce' },
		{ label: m.due_date(), cell: dateCell, sort: 'scadenza' },
		{
			label: m.due_left(),
			cell: leftCell,
			right: true,
			end: true,
			sort: 'importo'
		}
	] satisfies Column<Due>[]}
	empty={{ title: m.due_empty_title(), description: m.due_empty() }}
	filtered={filtering(params, filterFields, ['cerca', 'stato'])}
	onclear={() => clearFilters(filterFields, ['cerca', 'stato'])}
	defaultSort="scadenza"
/>
<Pagination total={data.due.total} perPage={data.due.per_page} />

<PageSection title={m.due_policy()}>
	{#snippet description()}{policyText(data.policy) || m.due_policy_none()}{/snippet}
	{#snippet action()}
		<Button variant="outline" href={resolve('/(app)/impostazioni/promemoria')}>
			{m.due_policy_edit()}
		</Button>
	{/snippet}
</PageSection>
