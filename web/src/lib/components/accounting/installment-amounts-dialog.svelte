<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { day } from '#lib/movements.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';

	/** Gli importi delle rate di un addebito, con lo stesso totale: salva solo quando la somma torna. */
	let { open = $bindable(false), charge }: { open?: boolean; charge: Schemas['Charge'] | null } =
		$props();

	const live = $derived((charge?.installments ?? []).filter((i) => !i.cancelled && !i.late_fee));
	const total = $derived(live.reduce((s, i) => s + i.amount_cents, 0));
	let euros = $state<Record<string, number>>({});
	$effect(() => {
		if (open) euros = Object.fromEntries(live.map((i) => [i.id, i.amount_cents / 100]));
	});
	const cents = (id: string) => toCents(euros[id]);
	const diff = $derived(total - live.reduce((s, i) => s + cents(i.id), 0));
	const save = () =>
		api(`/charges/${charge?.id}/installments`, {
			method: 'PUT',
			body: {
				installments: live.map((i) => ({ id: i.id, amount_cents: cents(i.id) }))
			} satisfies Schemas['InstallmentAmountsInput']
		});
</script>

<FormDialog
	bind:open
	title={`${m.charge_installment_amounts()}: ${charge?.description ?? ''}`}
	description={m.charge_installment_amounts_hint()}
	disabled={diff !== 0 || live.some((i) => cents(i.id) < Math.max(i.paid_cents, 1))}
	onsubmit={save}
>
	<Field.FieldGroup>
		{#each live as i, n (i.id)}
			<Field.Field orientation="horizontal">
				<Field.FieldLabel for="amount-{i.id}" class="min-w-48 font-normal">
					{m.pay_installment({ seq: n + 1 })} · {day(i.due_date)}
					{#if i.paid_cents > 0}
						<span class="text-muted-foreground">
							· {m.charge_installment_paid({ amount: money(i.paid_cents) })}
						</span>
					{/if}
				</Field.FieldLabel>
				<Input
					id="amount-{i.id}"
					type="number"
					min={Math.max(i.paid_cents, 1) / 100}
					step="0.01"
					required
					class="w-32 tabular-nums"
					bind:value={euros[i.id]}
				/>
			</Field.Field>
		{/each}
		<p class="text-sm tabular-nums" class:text-destructive={diff !== 0}>
			{m.charge_installment_total({ total: money(total) })}
			{#if diff !== 0}
				· {m.charge_installment_diff({ amount: money(diff) })}
			{/if}
		</p>
	</Field.FieldGroup>
</FormDialog>
