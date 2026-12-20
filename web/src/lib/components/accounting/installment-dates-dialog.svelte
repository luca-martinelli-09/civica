<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Le scadenze delle rate di un addebito, da correggere a mano: si salvano solo quelle cambiate. */
	let { open = $bindable(false), charge }: { open?: boolean; charge: Schemas['Charge'] | null } =
		$props();

	const live = $derived((charge?.installments ?? []).filter((i) => !i.cancelled));
	let dates = $state<Record<string, string>>({});
	$effect(() => {
		if (open) dates = Object.fromEntries(live.map((i) => [i.id, i.due_date]));
	});
	const save = async () => {
		for (const i of live.filter((i) => dates[i.id] && dates[i.id] !== i.due_date))
			await api(`/installments/${i.id}/due-date`, {
				method: 'PUT',
				body: { due_date: dates[i.id] } satisfies Schemas['DueDate']
			});
	};
</script>

<FormDialog
	bind:open
	title={`${m.charge_due_dates()}: ${charge?.description ?? ''}`}
	description={m.charge_due_dates_hint()}
	onsubmit={save}
>
	<Field.FieldGroup>
		{#each live as i, n (i.id)}
			<Field.Field orientation="horizontal">
				<Field.FieldLabel for="due-{i.id}" class="min-w-40 font-normal">
					{m.pay_installment({ seq: n + 1 })} · {money(i.amount_cents)}
				</Field.FieldLabel>
				<DatePicker
					id="due-{i.id}"
					bind:value={() => dates[i.id] ?? i.due_date, (v) => (dates[i.id] = v)}
				/>
			</Field.Field>
		{/each}
	</Field.FieldGroup>
</FormDialog>
