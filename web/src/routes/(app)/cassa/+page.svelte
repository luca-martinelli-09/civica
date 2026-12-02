<script lang="ts">
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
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

	function pick(id: string) {
		const url = resolve('/(app)/cassa');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?entita=${id}`, { reset: false });
	}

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

<svelte:head><title>{m.cash_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.cash_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.cash_description()}</p>
	</div>
	{#if data.entities.length > 1}
		<Field.Field class="w-64">
			<Field.FieldLabel for="cash-entity">{m.ms_entity()}</Field.FieldLabel>
			<Choice
				id="cash-entity"
				class="w-fit"
				items={data.entities.map((e) => ({ value: e.id, label: e.name }))}
				value={data.entity}
				onchange={(v) => pick(v)}
			/>
		</Field.Field>
	{/if}
</header>

<div class="grid max-w-5xl gap-4 lg:grid-cols-2">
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

{#if data.closings.length}
	<Card.Root class="max-w-5xl py-0">
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.cash_closed_at()}</Table.Head>
					<Table.Head>{m.cash_operator()}</Table.Head>
					<Table.Head class="text-right">{m.cash_expected_col()}</Table.Head>
					<Table.Head class="text-right">{m.cash_counted()}</Table.Head>
					<Table.Head>{m.payments_note()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each data.closings as c (c.id)}
					<Table.Row>
						<Table.Cell>{when(c.closed_at)}</Table.Cell>
						<Table.Cell>{c.operator}</Table.Cell>
						<Table.Cell class="text-right tabular-nums">{money(c.expected_cents)}</Table.Cell>
						<Table.Cell class="text-right tabular-nums">
							{money(c.counted_cents)}
							{#if c.difference_cents !== 0}
								<Badge variant="outline">{money(c.difference_cents)}</Badge>
							{/if}
						</Table.Cell>
						<Table.Cell class="whitespace-normal">{c.note ?? ''}</Table.Cell>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	</Card.Root>
{/if}
