<script lang="ts">
	import ExportLink from '#lib/components/app/export-link.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Table from '#lib/components/ui/table/index.js';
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
	function pick(change: Partial<{ entita: string; dal: string; al: string }>) {
		const q = new URLSearchParams({ entita: data.entity, dal: data.from, al: data.to, ...change });
		const url = resolve('/(app)/incassi-sezioni');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${url}?${q}`);
	}
</script>

<svelte:head><title>{m.section_revenue_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">
			{m.section_revenue_title()}
		</h1>
		<p class="max-w-2xl text-muted-foreground">{m.section_revenue_description()}</p>
	</div>
	<div class="flex flex-wrap items-end gap-2">
		{#if data.entities.length > 1}
			<Field.Field class="w-48">
				<Field.FieldLabel for="sr-entity">{m.ms_entity()}</Field.FieldLabel>
				<Choice
					id="sr-entity"
					items={data.entities.map((e) => ({ value: e.id, label: e.name }))}
					value={data.entity}
					onchange={(v) => pick({ entita: v })}
				/>
			</Field.Field>
		{/if}
		<Field.Field class="w-40">
			<Field.FieldLabel for="sr-from">{m.spaces_close_from()}</Field.FieldLabel>
			<Input
				id="sr-from"
				type="date"
				value={data.from}
				onchange={(e) => pick({ dal: e.currentTarget.value })}
			/>
		</Field.Field>
		<Field.Field class="w-40">
			<Field.FieldLabel for="sr-to">{m.spaces_close_to()}</Field.FieldLabel>
			<Input
				id="sr-to"
				type="date"
				value={data.to}
				onchange={(e) => pick({ al: e.currentTarget.value })}
			/>
		</Field.Field>
		<ExportLink
			list="section_revenue"
			params={{ legal_entity_id: data.entity, from: data.from, to: data.to }}
		/>
	</div>
</header>

{#if !o || o.sections.length === 0}
	<Empty.Root>
		<Empty.Header>
			<Empty.Title>{m.section_revenue_empty()}</Empty.Title>
		</Empty.Header>
	</Empty.Root>
{:else}
	<Card.Root class="max-w-4xl py-0">
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.spaces_section()}</Table.Head>
					<Table.Head class="text-right">{m.section_revenue_expected()}</Table.Head>
					<Table.Head class="text-right">{m.section_revenue_amount()}</Table.Head>
					<Table.Head class="text-right">{m.section_revenue_gap()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each o.sections as r (r.section ?? '')}
					<Table.Row>
						<Table.Cell>{r.name}</Table.Cell>
						<Table.Cell class="text-right tabular-nums">{money(r.expected_cents)}</Table.Cell>
						<Table.Cell class="text-right tabular-nums">{money(r.collected_cents)}</Table.Cell>
						<Table.Cell class="text-right text-muted-foreground tabular-nums">
							{money(r.collected_cents - r.expected_cents)}
						</Table.Cell>
					</Table.Row>
				{/each}
				<Table.Row>
					<Table.Cell class="font-medium">{m.section_revenue_total()}</Table.Cell>
					<Table.Cell class="text-right font-medium tabular-nums"
						>{money(o.expected_cents)}</Table.Cell
					>
					<Table.Cell class="text-right font-medium tabular-nums"
						>{money(o.collected_cents)}</Table.Cell
					>
					<Table.Cell class="text-right font-medium tabular-nums">
						{money(o.collected_cents - o.expected_cents)}
					</Table.Cell>
				</Table.Row>
			</Table.Body>
		</Table.Root>
	</Card.Root>
	<Card.Root class="max-w-4xl">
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
