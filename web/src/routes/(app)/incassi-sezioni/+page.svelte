<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import { cleared, type FilterField } from '#lib/filters.js';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import ScaleIcon from '@lucide/svelte/icons/scale';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Incassi del periodo divisi per sezione, con i pacchetti ripartiti secondo il listino. */
	let { data }: PageProps = $props();

	const o = $derived(data.overview);
	// la quadratura sugli incassi del periodo: ricevute meno quanto è uscito o è libero, più gli incassi senza ricevuta
	const balanced = $derived(
		!!o &&
			o.receipts_cents -
				o.refunded_cents -
				o.to_credit_cents -
				o.free_cents +
				o.unreceipted_cents ===
				o.collected_cents
	);
	// l'ente e il periodo ci sono sempre: si cambiano dal chip, non si tolgono
	const filterFields = $derived<FilterField[]>([
		...(data.entities.length > 1
			? [
					{
						key: 'entita',
						label: m.ms_entity(),
						icon: Building2Icon,
						kind: 'select' as const,
						fixed: true,
						default: [data.entity],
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
		},
		{ key: 'scarto', label: m.lc_revenue_gap(), icon: ScaleIcon, kind: 'bool' }
	]);
	const gapOnly = $derived(page.url.searchParams.get('scarto') ?? '');
	const rows = $derived(
		(o?.sections ?? []).filter(
			(r) => !gapOnly || (r.collected_cents !== r.expected_cents) === (gapOnly === '1')
		)
	);
	function clearGap() {
		const next = cleared(page.url.searchParams, filterFields);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}
	type Section = NonNullable<typeof o>['sections'][number];
	const columns = $derived<Column<Section>[]>([
		{
			label: m.spaces_section(),
			cell: name,
			primary: true,
			total: m.section_revenue_total(),
			sort: 'sezione',
			value: (r) => r.name
		},
		{
			label: m.section_revenue_expected(),
			cell: expected,
			right: true,
			total: money(o?.expected_cents ?? 0),
			sort: 'previsto',
			value: (r) => r.expected_cents
		},
		{
			label: m.section_revenue_amount(),
			cell: collected,
			right: true,
			end: true,
			total: money(o?.collected_cents ?? 0),
			sort: 'incassato',
			value: (r) => r.collected_cents
		},
		{
			label: m.section_revenue_gap(),
			cell: gap,
			right: true,
			total: money((o?.collected_cents ?? 0) - (o?.expected_cents ?? 0)),
			sort: 'scarto',
			value: (r) => r.collected_cents - r.expected_cents
		}
	]);
</script>

{#snippet name(r: Section)}{r.name}{/snippet}
{#snippet expected(r: Section)}{money(r.expected_cents)}{/snippet}
{#snippet collected(r: Section)}{money(r.collected_cents)}{/snippet}
{#snippet gap(r: Section)}
	<span class="text-muted-foreground">{money(r.collected_cents - r.expected_cents)}</span>
{/snippet}

<svelte:head><title>{m.section_revenue_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.section_revenue_title()} description={m.section_revenue_description()} />

<FilterBar fields={filterFields} search={false}>
	{#snippet actions()}
		<ExportLink
			list="section_revenue"
			params={{ legal_entity_id: data.entity, from: data.from, to: data.to }}
		/>
	{/snippet}
</FilterBar>

<DataTable
	{rows}
	key={(r) => r.section ?? ''}
	label={m.section_revenue_title()}
	{columns}
	showTotals
	empty={{ title: m.section_revenue_empty_title(), description: m.section_revenue_empty() }}
	filtered={!!gapOnly}
	onclear={clearGap}
/>

{#if o && o.sections.length}
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.section_revenue_check()}</h2></Card.Title>
			<Card.Description>{m.section_revenue_check_hint()}</Card.Description>
			<Card.Action>
				<Badge variant={balanced ? 'secondary' : 'destructive'}>
					{balanced ? m.section_revenue_balanced() : m.section_revenue_unbalanced()}
				</Badge>
			</Card.Action>
		</Card.Header>
		<Card.Content>
			<dl class="grid grid-cols-[1fr_auto] gap-x-6 gap-y-1 text-sm">
				<dt>{m.section_revenue_receipts()}</dt>
				<dd class="text-right tabular-nums">{money(o.receipts_cents)}</dd>
				<dt>{m.section_revenue_refunded()}</dt>
				<dd class="text-right tabular-nums">{money(-o.refunded_cents)}</dd>
				<dt>{m.section_revenue_to_credit()}</dt>
				<dd class="text-right tabular-nums">{money(-o.to_credit_cents)}</dd>
				<dt>{m.section_revenue_free()}</dt>
				<dd class="text-right tabular-nums">{money(-o.free_cents)}</dd>
				<dt>{m.section_revenue_unreceipted()}</dt>
				<dd class="text-right tabular-nums">{money(o.unreceipted_cents)}</dd>
				<dt class="border-t pt-1 font-medium">{m.section_revenue_amount()}</dt>
				<dd class="border-t pt-1 text-right font-medium tabular-nums">
					{money(o.collected_cents)}
				</dd>
				<dt class="text-muted-foreground">{m.section_revenue_credit_notes()}</dt>
				<dd class="text-right text-muted-foreground tabular-nums">{money(o.credit_notes_cents)}</dd>
			</dl>
		</Card.Content>
	</Card.Root>
{/if}
