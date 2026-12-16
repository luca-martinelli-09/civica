<script lang="ts">
	import { SvelteMap } from 'svelte/reactivity';
	import { api, UserError, type Schemas } from '#lib/api.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Spinner } from '#lib/components/ui/spinner/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { number } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { reload } from '#lib/reload.js';
	import { money } from '#lib/revenue.js';
	import { eachOne, failed as errorText, lastMonth } from './staff.js';

	/**
	 * I compensi di più incarichi per lo stesso periodo, calcolati dal registro. Chi nel periodo ha
	 * importo zero si salta: un compenso registrato non si toglie, e bloccherebbe quello vero.
	 */
	let {
		open = $bindable(false),
		engagements = $bindable(),
		ondone
	}: {
		open?: boolean;
		engagements: Schemas['Engagement'][];
		/** Gli incarichi trattati e, fra questi, quelli non riusciti. */
		ondone: (handled: string[], failed: string[]) => void;
	} = $props();

	let period = $state(lastMonth());
	$effect(() => {
		if (open) period = lastMonth();
	});

	type Row = { preview?: Schemas['CompensationPreview']; error?: string };
	const rows = new SvelteMap<string, Row>();
	$effect(() => {
		if (!open || !period.from || !period.to) return;
		const query = new URLSearchParams({ from: period.from, to: period.to });
		// cambiando periodo, le risposte del periodo di prima non scrivono più
		let stale = false;
		rows.clear();
		for (const { id } of engagements)
			api<Schemas['CompensationPreview']>(`/engagements/${id}/compensation-preview?${query}`)
				.then((preview) => !stale && rows.set(id, { preview }))
				.catch((e) => !stale && rows.set(id, { error: errorText(e) }));
		return () => (stale = true);
	});
	const ready = $derived(!!period.from && !!period.to && engagements.every((e) => rows.has(e.id)));
	const todo = $derived(engagements.filter((e) => rows.get(e.id)?.preview?.amount_cents));
	const total = $derived(
		todo.reduce((sum, e) => sum + (rows.get(e.id)?.preview?.amount_cents ?? 0), 0)
	);

	async function pay() {
		const handled = engagements.map((e) => e.id);
		const unread = engagements.filter((e) => rows.get(e.id)?.error);
		const outcome = await eachOne(todo, (e) =>
			api(`/engagements/${e.id}/compensations`, {
				method: 'POST',
				body: {
					period_start: period.from,
					period_end: period.to,
					amount_cents: null
				} satisfies Schemas['CompensationInput']
			})
		);
		const failed = [...unread, ...outcome.failed];
		const last = outcome.last || (unread.length ? rows.get(unread[0].id)!.error! : '');
		ondone(
			handled,
			failed.map((e) => e.id)
		);
		if (!failed.length) return;
		engagements = failed;
		await reload();
		throw new UserError(m.staff_pays_failed({ count: failed.length, error: last }));
	}
</script>

<FormDialog
	bind:open
	title={m.staff_compensate()}
	description={m.staff_selected({ count: engagements.length })}
	submitLabel={m.staff_pays_submit({ count: todo.length })}
	doneMessage={m.staff_pays_done({ count: todo.length })}
	disabled={!ready || !todo.length}
	onsubmit={pay}
>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="bp-from">{m.gov_from()}</Field.FieldLabel>
			<DatePicker id="bp-from" required bind:value={period.from} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="bp-to">{m.staff_until()}</Field.FieldLabel>
			<DatePicker id="bp-to" required bind:value={period.to} />
		</Field.Field>
	</div>
	<div class="max-h-[45svh] overflow-y-auto rounded-md border">
		<Table.Root aria-label={m.staff_compensate()}>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.gov_person()}</Table.Head>
					<Table.Head class="text-right">{m.staff_lessons()}</Table.Head>
					<Table.Head class="text-right">{m.staff_hours()}</Table.Head>
					<Table.Head class="text-right">{m.staff_amount()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each engagements as e (e.id)}
					{@const row = rows.get(e.id)}
					<Table.Row class={row?.preview?.amount_cents === 0 ? 'text-muted-foreground' : ''}>
						<Table.Cell class="whitespace-normal">
							<span class="block font-medium">{e.person_name}</span>
							<span class="block text-xs text-muted-foreground"
								>{e.role_label} · {e.section_name}</span
							>
						</Table.Cell>
						{#if row?.preview}
							<Table.Cell class="text-right tabular-nums">{row.preview.lessons}</Table.Cell>
							<Table.Cell class="text-right tabular-nums"
								>{number(row.preview.minutes / 60, 1)}</Table.Cell
							>
							<Table.Cell class="text-right tabular-nums"
								>{money(row.preview.amount_cents)}</Table.Cell
							>
						{:else if row?.error}
							<Table.Cell colspan={3} class="whitespace-normal text-destructive"
								>{row.error}</Table.Cell
							>
						{:else}
							<Table.Cell colspan={3} class="text-right"><Spinner class="ml-auto" /></Table.Cell>
						{/if}
					</Table.Row>
				{/each}
			</Table.Body>
			<Table.Footer>
				<Table.Row>
					<Table.Cell colspan={3}>{m.pay_total_row()}</Table.Cell>
					<Table.Cell class="text-right tabular-nums">{money(total)}</Table.Cell>
				</Table.Row>
			</Table.Footer>
		</Table.Root>
	</div>
	{#if ready && todo.length < engagements.length}
		<p class="text-sm text-muted-foreground">{m.staff_pays_zero_hint()}</p>
	{/if}
</FormDialog>
