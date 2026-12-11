<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import { invalidateAll } from '$app/navigation';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import type { FilterField } from '#lib/filters.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const day = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const when = (iso: string) =>
		new Date(iso).toLocaleString(getLocale(), { dateStyle: 'short', timeStyle: 'short' });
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
		{ label: m.cash_closed_at(), cell: closedAt, primary: true },
		{ label: m.cash_operator(), cell: operator },
		{ label: m.cash_expected_col(), cell: expectedCell, right: true },
		{ label: m.cash_counted(), cell: countedCell, right: true, end: true },
		{ label: m.payments_note(), cell: noteCell, has: (c) => !!c.note }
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
{#snippet noteCell(c: Closing)}{c.note ?? ''}{/snippet}

<svelte:head><title>{m.cash_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.cash_title()} description={m.cash_description()} />

{#if filterFields.length}<FilterBar fields={filterFields} search={false} views={false} />{/if}

<div class="grid gap-4 lg:grid-cols-2">
	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.cash_open()}</h2></Card.Title>
			<Card.Description>
				{data.open?.payments.length
					? m.cash_expected({ amount: money(expected), count: data.open.payments.length })
					: m.cash_empty()}
			</Card.Description>
		</Card.Header>
		{#if data.open?.payments.length}
			<Card.Content>
				<ul class="flex flex-col gap-1 text-sm">
					{#each data.open.payments as p (p.id)}
						<li class="flex justify-between gap-2">
							<span>
								{p.received_on ? day(p.received_on) : ''} · {p.payer_name ?? ''}
								{#if p.receipt_number}<span class="text-xs text-muted-foreground">
										· {p.receipt_number}</span
									>{/if}
							</span>
							<span class="tabular-nums">{money(p.amount_cents)}</span>
						</li>
					{/each}
				</ul>
			</Card.Content>
		{/if}
	</Card.Root>

	<Card.Root>
		<Card.Header>
			<Card.Title><h2>{m.cash_close()}</h2></Card.Title>
			<Card.Description>{m.cash_close_hint()}</Card.Description>
		</Card.Header>
		<Card.Content>
			<form class="flex flex-col gap-4" onsubmit={close}>
				<Field.Field>
					<Field.FieldLabel for="cash-counted">{m.cash_counted()}</Field.FieldLabel>
					<Input
						id="cash-counted"
						type="number"
						min="0"
						step="0.01"
						required
						bind:value={counted}
					/>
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
					{m.cash_close()}
				</Button>
			</form>
		</Card.Content>
	</Card.Root>
</div>

<PageSection title={m.cash_closings_title()}>
	<DataTable
		rows={data.closings}
		key={(c) => c.id}
		label={m.cash_closings_title()}
		name={(c) => when(c.closed_at)}
		{columns}
		empty={{ title: m.cash_closings_empty() }}
	/>
</PageSection>
