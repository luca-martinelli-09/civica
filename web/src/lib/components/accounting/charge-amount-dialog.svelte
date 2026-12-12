<script lang="ts" module>
	/** Come cambia il dovuto: importo nuovo, sconto o gratis (le rettifiche dell'API). */
	export type AmountKind = 'modification' | 'discount' | 'write_off';
</script>

<script lang="ts">
	import { api, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/**
	 * Cambia il dovuto di un addebito col motivo: un importo nuovo, uno sconto (in euro o in
	 * percentuale) o gratis. L'API lo rifiuta se un incasso ha già la ricevuta (si passa dalla nota
	 * di credito) o se il nuovo importo è sotto il pagato.
	 */
	let {
		open = $bindable(false),
		charge,
		amount,
		kind
	}: {
		open?: boolean;
		charge: Schemas['Charge'] | null;
		/** Il dovuto di adesso, in centesimi. */
		amount: number;
		kind: AmountKind;
	} = $props();

	let euros = $state(0);
	let by = $state<'euros' | 'percent'>('percent');
	let off = $state(0);
	let reason = $state('');
	$effect(() => {
		if (open) {
			euros = amount / 100;
			by = 'percent';
			off = 0;
			reason = '';
		}
	});

	const total = $derived(
		kind === 'write_off'
			? 0
			: kind === 'discount'
				? Math.max(
						0,
						by === 'percent' ? Math.round(amount * (1 - off / 100)) : amount - Math.round(off * 100)
					)
				: Math.round(euros * 100)
	);
	const titles: Record<AmountKind, () => string> = {
		modification: m.charge_amount_change,
		discount: m.charge_amount_discount,
		write_off: m.charge_amount_free
	};

	const save = () =>
		api(`/charges/${charge?.id}/amount`, {
			method: 'PUT',
			body: { amount_cents: total, kind, reason } satisfies Schemas['ChargeAmountInput']
		});
</script>

<FormDialog
	bind:open
	title={`${titles[kind]()}: ${charge?.description ?? ''}`}
	description={kind === 'write_off' ? m.charge_amount_free_hint() : m.charge_amount_hint()}
	submitLabel={titles[kind]()}
	onsubmit={save}
>
	<Field.FieldGroup>
		{#if kind === 'modification'}
			<Field.Field>
				<Field.FieldLabel for="ca-euros">{m.charge_amount_new()}</Field.FieldLabel>
				<Input id="ca-euros" type="number" min="0" step="0.01" required bind:value={euros} />
			</Field.Field>
		{:else if kind === 'discount'}
			<div class="grid gap-4 sm:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="ca-by">{m.charge_amount_discount_by()}</Field.FieldLabel>
					<Choice
						id="ca-by"
						items={[
							{ value: 'percent', label: m.charge_amount_percent() },
							{ value: 'euros', label: m.charge_amount_euros() }
						]}
						bind:value={by}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="ca-off">{m.charge_amount_discount()}</Field.FieldLabel>
					<Input
						id="ca-off"
						type="number"
						min="0.01"
						max={by === 'percent' ? 100 : amount / 100}
						step="0.01"
						required
						bind:value={off}
					/>
				</Field.Field>
			</div>
		{/if}
		<Field.FieldDescription>
			{m.charge_amount_from_to({ from: money(amount), to: money(total) })}
		</Field.FieldDescription>
		<Field.Field>
			<Field.FieldLabel for="ca-reason">{m.members_reason()}</Field.FieldLabel>
			<Input id="ca-reason" required maxlength={200} bind:value={reason} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
