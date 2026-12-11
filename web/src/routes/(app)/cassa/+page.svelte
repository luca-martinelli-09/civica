<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { goto, invalidateAll } from '$app/navigation';
	import { page } from '$app/state';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import ScaleIcon from '@lucide/svelte/icons/scale';
	import UserIcon from '@lucide/svelte/icons/user';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { date, dateTime as when } from '#lib/format.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const expected = $derived(data.open?.expected_cents ?? 0);
	let counted = $state<number | null>(null);
	let note = $state('');
	let error = $state<string | null>(null);
	let busy = $state(false);
	const difference = $derived(counted == null ? 0 : Math.round(counted * 100) - expected);

	// con più enti la cassa è di uno solo alla volta
	const filterFields = $derived<FilterField[]>(
		data.entities.length > 1
			? [
					{
						key: 'entita',
						label: m.ms_entity(),
						icon: Building2Icon,
						kind: 'select',
						fixed: true,
						default: [data.entity],
						options: data.entities.map((e) => ({ value: e.id, label: e.name }))
					}
				]
			: []
	);
	type Closing = (typeof data.closings)[number];
	const columns: Column<Closing>[] = [
		{
			label: m.cash_closed_at(),
			cell: closedAt,
			primary: true,
			sort: 'chiusura',
			value: (c) => c.closed_at
		},
		{ label: m.cash_operator(), cell: operator, sort: 'operatore', value: (c) => c.operator },
		{
			label: m.cash_expected_col(),
			cell: expectedCell,
			right: true,
			sort: 'atteso',
			value: (c) => c.expected_cents
		},
		{
			label: m.cash_counted(),
			cell: countedCell,
			right: true,
			end: true,
			sort: 'contato',
			value: (c) => c.counted_cents
		},
		{ label: m.payments_note(), cell: noteCell, has: (c) => !!c.note }
	];

	// lo storico delle chiusure: periodo, operatore e differenze, sui dati già caricati
	const params = $derived(page.url.searchParams);
	const closingFields = $derived<FilterField[]>([
		{
			key: 'periodo',
			label: m.lc_period(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al']
		},
		{
			key: 'operatore',
			label: m.cash_operator(),
			icon: UserIcon,
			kind: 'select',
			options: [...new Set(data.closings.map((c) => c.operator))]
				.sort()
				.map((o) => ({ value: o, label: o }))
		},
		{ key: 'differenza', label: m.lc_cash_difference(), icon: ScaleIcon, kind: 'bool' }
	]);
	const closings = $derived.by(() => {
		const p = (k: string) => params.get(k) ?? '';
		const day = (c: Closing) => c.closed_at.slice(0, 10);
		const text = p('cerca').toLowerCase();
		return data.closings.filter(
			(c) =>
				(!p('dal') || day(c) >= p('dal')) &&
				(!p('al') || day(c) <= p('al')) &&
				(!p('operatore') || c.operator === p('operatore')) &&
				(!p('differenza') || (c.difference_cents !== 0) === (p('differenza') === '1')) &&
				(!text || `${c.operator} ${c.note ?? ''}`.toLowerCase().includes(text))
		);
	});
	function clearClosings() {
		const next = cleared(params, closingFields, ['cerca']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	type Open = Schemas['CashPayment'];
	const openColumns: Column<Open>[] = [
		{
			label: m.payments_on(),
			cell: openDate,
			primary: true,
			sort: 'data',
			value: (p) => p.received_on
		},
		{ label: m.payments_payer(), cell: openPayer, sort: 'pagante', value: (p) => p.payer_name },
		{ label: m.tpl_kind_receipt(), cell: openReceipt, from: 'lg', has: (p) => !!p.receipt_number },
		{
			label: m.events_amount(),
			cell: openAmount,
			right: true,
			end: true,
			sort: 'importo',
			value: (p) => p.amount_cents
		}
	];

	async function close(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		error = null;
		try {
			await api('/cash/closings', {
				method: 'POST',
				body: {
					legal_entity_id: data.entity,
					counted_cents: Math.round((counted ?? 0) * 100),
					note: note || null
				} satisfies Schemas['ClosingInput']
			});
			counted = null;
			note = '';
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		} finally {
			busy = false;
		}
	}
</script>

{#snippet closedAt(c: Closing)}{when(c.closed_at)}{/snippet}
{#snippet operator(c: Closing)}{c.operator}{/snippet}
{#snippet expectedCell(c: Closing)}{money(c.expected_cents)}{/snippet}
{#snippet countedCell(c: Closing)}
	{money(c.counted_cents)}
	{#if c.difference_cents !== 0}
		<Badge variant="outline">{money(c.difference_cents)}</Badge>
	{/if}
{/snippet}
{#snippet openDate(p: Open)}{p.received_on ? date(p.received_on) : ''}{/snippet}
{#snippet openPayer(p: Open)}{p.payer_name ?? ''}{/snippet}
{#snippet openReceipt(p: Open)}{p.receipt_number ?? ''}{/snippet}
{#snippet openAmount(p: Open)}<span class="tabular-nums">{money(p.amount_cents)}</span>{/snippet}
{#snippet noteCell(c: Closing)}{c.note ?? ''}{/snippet}

<svelte:head><title>{m.cash_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.cash_title()} description={m.cash_description()} />

{#if filterFields.length}<FilterBar fields={filterFields} search={false} />{/if}

<div class="grid gap-4 lg:grid-cols-2">
	<PageSection bare title={m.cash_open()}>
		{#snippet description()}
			{data.open?.payments.length
				? m.cash_expected({ amount: money(expected), count: data.open.payments.length })
				: m.cash_empty()}
		{/snippet}
		{#if data.open?.payments.length}
			<DataTable
				rows={data.open.payments}
				key={(p) => p.id}
				name={(p) => p.payer_name ?? ''}
				label={m.cash_open()}
				columns={openColumns}
				sortParam="ordine_aperti"
			/>
		{/if}
	</PageSection>

	<PageSection title={m.cash_close()}>
		{#snippet description()}{m.cash_close_hint()}{/snippet}
		<form class="flex flex-col gap-4" onsubmit={close}>
			<Field.Field>
				<Field.FieldLabel for="cash-counted">{m.cash_counted()}</Field.FieldLabel>
				<Input id="cash-counted" type="number" min="0" step="0.01" required bind:value={counted} />
				{#if counted != null && difference !== 0}
					<Field.FieldDescription>
						{m.cash_difference({ amount: money(difference) })}
					</Field.FieldDescription>
				{/if}
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="cash-note">{m.payments_note()}</Field.FieldLabel>
				<Input id="cash-note" required={counted != null && difference !== 0} bind:value={note} />
			</Field.Field>
			{#if error}<ErrorAlert message={error} />{/if}
			<Button type="submit" class="self-start" disabled={busy || !data.entity}>
				{#if busy}<Spinner data-icon="inline-start" />{/if}
				{m.cash_close()}
			</Button>
		</form>
	</PageSection>
</div>

<PageSection bare title={m.cash_closings_title()} count={closings.length}>
	<FilterBar fields={closingFields} searchLabel={m.lc_cash_search()} />
	<DataTable
		rows={closings}
		key={(c) => c.id}
		label={m.cash_closings_title()}
		name={(c) => when(c.closed_at)}
		{columns}
		empty={{ title: m.cash_closings_empty() }}
		filtered={filtering(params, closingFields, ['cerca'])}
		onclear={clearClosings}
		defaultSort="-chiusura"
	/>
</PageSection>
