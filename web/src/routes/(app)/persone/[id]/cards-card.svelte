<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { date } from '#lib/format.js';

	/** Le tessere di affiliazione della persona, con correzione ed eliminazione. */
	let { cards }: { cards: Schemas['Card'][] } = $props();
	const today = new Date().toLocaleDateString('sv');

	let editing = $state<Schemas['Card'] | null>(null);
	let form = $state({ number: '', type: '', from: '', to: '', insurance: '' });
	function edit(c: Schemas['Card']) {
		form = {
			number: c.card_number ?? '',
			type: c.card_type ?? '',
			from: c.valid_from,
			to: c.valid_to,
			insurance: c.insurance ?? ''
		};
		editing = c;
	}
	const save = () =>
		api(`/cards/${editing!.id}`, {
			method: 'PUT',
			body: {
				card_number: form.number || null,
				card_type: form.type || null,
				valid_from: form.from,
				valid_to: form.to,
				insurance: form.insurance || null
			} satisfies Schemas['CardChange']
		}).then(() => invalidateAll());

	type C = Schemas['Card'];
	const columns: Column<C>[] = [
		{ label: m.cards_body(), cell: bodyCell, primary: true },
		{ label: m.cards_number(), cell: numberCell },
		{ label: m.cards_type(), cell: typeCell, from: 'lg' },
		{ label: m.cards_validity(), cell: validityCell },
		{ label: m.cards_insurance(), cell: insuranceCell, from: 'lg' }
	];
</script>

{#snippet bodyCell(c: C)}<span class="font-medium">{c.body_name}</span>{/snippet}
{#snippet numberCell(c: C)}<span class="font-mono">{c.card_number ?? '—'}</span>{/snippet}
{#snippet typeCell(c: C)}{c.card_type ?? '—'}{/snippet}
{#snippet validityCell(c: C)}
	<span class="tabular-nums">{date(c.valid_from)} – {date(c.valid_to)}</span>
	{#if c.valid_to < today}<Badge variant="outline" class="ml-1">{m.ms_expired()}</Badge>{/if}
{/snippet}
{#snippet insuranceCell(c: C)}{c.insurance ?? '—'}{/snippet}
{#snippet menu(c: C)}
	<RowMenu
		name={[c.body_name, c.card_number].filter(Boolean).join(' ')}
		actions={[{ label: m.edit(), onselect: () => edit(c) }]}
		remove={{ run: () => api(`/cards/${c.id}`, { method: 'DELETE' }), label: m.ms_delete() }}
	/>
{/snippet}

<PageSection bare title={m.person_cards_title()} class="col-span-full">
	<DataTable
		rows={cards}
		key={(c) => c.id}
		name={(c) => c.body_name}
		label={m.cards_title()}
		{columns}
		{menu}
		muted={(c) => c.valid_to < today}
		empty={{ title: m.person_cards_empty() }}
	/>
</PageSection>

<FormDialog
	bind:open={() => editing !== null, (o) => !o && (editing = null)}
	title={m.ms_card_edit()}
	description={editing?.body_name}
	onsubmit={save}
>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="card-number">{m.cards_number()}</Field.FieldLabel>
			<Input id="card-number" bind:value={form.number} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="card-type">{m.cards_type()}</Field.FieldLabel>
			<Input id="card-type" bind:value={form.type} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="card-from">{m.period_from()}</Field.FieldLabel>
			<DatePicker id="card-from" bind:value={form.from} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="card-to">{m.period_to()}</Field.FieldLabel>
			<DatePicker id="card-to" bind:value={form.to} />
		</Field.Field>
		<Field.Field class="sm:col-span-2">
			<Field.FieldLabel for="card-insurance">{m.cards_insurance()}</Field.FieldLabel>
			<Input id="card-insurance" bind:value={form.insurance} />
		</Field.Field>
	</div>
</FormDialog>
