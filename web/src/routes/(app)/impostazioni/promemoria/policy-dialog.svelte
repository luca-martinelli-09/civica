<script lang="ts">
	import { api } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import SwitchField from '#lib/components/app/switch-field.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { NumberField } from '#lib/components/ui/number-field/index.js';
	import { m } from '#lib/paraglide/messages.js';
	import { parseDays, type DunningPolicy } from '#lib/reminders.js';
	import { toCents } from '#lib/revenue.js';
	import DraftPreview from './draft-preview.svelte';

	/** Promemoria e solleciti delle rate di un'entità: spenti vuol dire nessun giorno. */
	let open = $state(false);
	let entity = $state({ id: '', name: '' });
	// segnalazione al responsabile e mora: nascoste finché non servono
	let advanced = $state(false);
	let form = $state(blank());

	function blank() {
		return {
			on: false,
			reminders: '7',
			notices: '7, 30',
			escalate: '',
			feeAfter: '',
			feeValue: '',
			feeUnit: 'eur'
		};
	}

	export function edit(e: { id: string; name: string; policy: DunningPolicy | null }) {
		const p = e.policy ?? {};
		const reminders = p.reminders?.map((r) => r.days_before).join(', ') ?? '';
		const notices = p.notices?.map((n) => n.days_after).join(', ') ?? '';
		const on = !!(reminders || notices);
		entity = { id: e.id, name: e.name };
		form = {
			...blank(),
			on,
			...(on ? { reminders, notices } : {}),
			escalate: p.escalate_after_days?.toString() ?? '',
			feeAfter: p.late_fee?.after_days.toString() ?? '',
			feeValue:
				p.late_fee?.percent != null
					? String(p.late_fee.percent)
					: p.late_fee?.amount_cents != null
						? String(p.late_fee.amount_cents / 100)
						: '',
			feeUnit: p.late_fee?.percent != null ? 'pct' : 'eur'
		};
		advanced = !!(form.escalate || form.feeAfter);
		open = true;
	}

	const policy = (): DunningPolicy => ({
		reminders: form.on ? parseDays(form.reminders).map((d) => ({ days_before: d })) : [],
		notices: form.on ? parseDays(form.notices).map((d) => ({ days_after: d })) : [],
		escalate_after_days: form.escalate ? Number(form.escalate) : null,
		late_fee:
			form.feeAfter && form.feeValue
				? form.feeUnit === 'pct'
					? { after_days: Number(form.feeAfter), percent: Number(form.feeValue) }
					: { after_days: Number(form.feeAfter), amount_cents: toCents(form.feeValue) }
				: null
	});

	const save = () =>
		api(`/legal-entities/${entity.id}/dunning-policy`, {
			method: 'PUT',
			body: { policy: policy() }
		});
</script>

<FormDialog bind:open title={m.rem_installments()} description={entity.name} onsubmit={save}>
	<Field.FieldGroup>
		<SwitchField
			id="policy-on"
			label={m.rem_on()}
			description={m.rem_installments_to()}
			bind:checked={form.on}
		/>
		{#if form.on}
			<Field.Field>
				<Field.FieldLabel for="policy-reminders">{m.due_reminders()}</Field.FieldLabel>
				<Input id="policy-reminders" placeholder="7, 1" bind:value={form.reminders} />
				<Field.FieldDescription>{m.due_reminders_hint()}</Field.FieldDescription>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="policy-notices">{m.due_notices()}</Field.FieldLabel>
				<Input id="policy-notices" placeholder="7, 30" bind:value={form.notices} />
				<Field.FieldDescription>{m.due_notices_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}
		<SwitchField id="policy-advanced" label={m.due_advanced()} bind:checked={advanced} />
		<Field.Field hidden={!advanced}>
			<Field.FieldLabel for="policy-escalate">{m.due_escalate()}</Field.FieldLabel>
			<NumberField id="policy-escalate" min={1} bind:value={form.escalate} />
			<Field.FieldDescription>{m.due_escalate_hint()}</Field.FieldDescription>
		</Field.Field>
		<div class="grid grid-cols-3 gap-3" hidden={!advanced}>
			<Field.Field>
				<Field.FieldLabel for="policy-fee-after">{m.due_late_fee_after()}</Field.FieldLabel>
				<NumberField class="w-full" id="policy-fee-after" min={1} bind:value={form.feeAfter} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="policy-fee-amount">{m.due_late_fee_amount()}</Field.FieldLabel>
				<Input
					id="policy-fee-amount"
					type="number"
					min="0.01"
					step="0.01"
					required={!!form.feeAfter}
					bind:value={form.feeValue}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="policy-fee-unit">{m.due_late_fee_unit()}</Field.FieldLabel>
				<Choice
					id="policy-fee-unit"
					items={[
						{ value: 'eur', label: '€' },
						{ value: 'pct', label: m.due_late_fee_percent() }
					]}
					bind:value={form.feeUnit}
				/>
			</Field.Field>
		</div>
		{#if form.on}
			{#key open}
				<DraftPreview draft={() => ({ legal_entity_id: entity.id, policy: policy() })} />
			{/key}
		{/if}
	</Field.FieldGroup>
</FormDialog>
