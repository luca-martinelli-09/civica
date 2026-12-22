<script lang="ts">
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import type { Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { clearFilters, filtering, type FilterField } from '#lib/filters.js';
	import { page } from '$app/state';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Il riepilogo per il commercialista: totali per serie e controllo dei numeri. */
	let { data }: PageProps = $props();

	type Series = Schemas['FiscalSeries'];
	const kinds: Record<string, () => string> = {
		receipt: m.fr_receipt,
		donation_receipt: m.fr_donation,
		invoice: m.fr_invoice,
		credit_note: m.fr_credit_note
	};
	const filterFields = $derived<FilterField[]>([
		...(data.entities.length > 1
			? [
					{
						key: 'entita',
						label: m.ms_entity(),
						icon: Building2Icon,
						kind: 'select' as const,
						options: data.entities.map((e) => ({ value: e.id, label: e.name }))
					}
				]
			: []),
		{
			key: 'periodo',
			label: m.ledger_period(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al'],
			fixed: true,
			default: [data.from, data.to]
		}
	]);
	const period = $derived({
		legal_entity_id: data.entity,
		from: data.from,
		to: data.to
	});
	const total = $derived(data.series.reduce((sum, s) => sum + s.total_cents, 0));
	const gaps = $derived(data.series.filter((s) => s.missing.length).length);
	const ranges = (s: Series) =>
		s.missing.map((r) => (r.from === r.to ? r.from : `${r.from}-${r.to}`)).join(', ');
	// le note di credito elettroniche hanno una serie interna che non si scrive nel numero
	const prefix = (s: Series) => (s.series === 'fe' ? m.fr_electronic() : s.series);
</script>

{#snippet kindCell(s: Series)}
	<span class="font-medium">{kinds[s.kind]?.() ?? s.kind}</span>
	<span class="block text-xs text-muted-foreground"
		>{[prefix(s), s.year].filter(Boolean).join(' · ')}</span
	>
{/snippet}
{#snippet entityCell(s: Series)}{s.legal_entity}{/snippet}
{#snippet numbersCell(s: Series)}
	<span class="tabular-nums">{m.fr_from_to({ from: s.first, to: s.last })}</span>
{/snippet}
{#snippet countCell(s: Series)}{s.count}{/snippet}
{#snippet checkCell(s: Series)}
	{#if s.missing.length}
		<Badge variant="destructive">{m.fr_missing()}</Badge>
		<span class="block text-xs text-muted-foreground">{ranges(s)}</span>
	{:else}
		<Badge variant="secondary">{m.fr_complete()}</Badge>
	{/if}
	{#if s.starts_at > 1}
		<span class="block text-xs text-muted-foreground"
			>{m.fr_starts_at({ number: s.starts_at })}</span
		>
	{/if}
	{#if s.out_of_order}
		<span class="block text-xs text-muted-foreground"
			>{m.fr_out_of_order({ count: s.out_of_order })}</span
		>
	{/if}
{/snippet}
{#snippet totalCell(s: Series)}{money(s.total_cents)}{/snippet}

<svelte:head><title>{m.nav_accountant()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.nav_accountant()} description={m.fr_description()} />

<FilterBar fields={filterFields} search={false}>
	{#snippet actions()}
		<ExportLink list="fiscal_documents" params={period} label={m.fr_export_documents()} />
		<ExportLink list="fiscal_series" params={period} label={m.fr_export_series()} />
	{/snippet}
</FilterBar>

{#if gaps}<p class="text-sm text-muted-foreground">{m.fr_missing_hint()}</p>{/if}

<DataTable
	rows={data.series}
	key={(s) => `${s.legal_entity_id} ${s.kind} ${s.series} ${s.year}`}
	name={(s) => `${kinds[s.kind]?.() ?? s.kind} ${prefix(s)} ${s.year}`}
	label={m.nav_accountant()}
	showTotals
	columns={[
		{ label: m.fr_series(), cell: kindCell, primary: true, total: m.section_revenue_total() },
		...(data.entities.length > 1 ? [{ label: m.ms_entity(), cell: entityCell }] : []),
		{ label: m.fr_numbers(), cell: numbersCell },
		{ label: m.fr_count(), cell: countCell, right: true },
		{ label: m.fr_check(), cell: checkCell },
		{
			label: m.fr_total(),
			cell: totalCell,
			right: true,
			end: true,
			total: money(total)
		}
	] satisfies Column<Series>[]}
	empty={{ title: m.fr_empty() }}
	filtered={filtering(page.url.searchParams, filterFields)}
	onclear={() => clearFilters(filterFields)}
/>
