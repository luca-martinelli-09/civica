<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { api, type Schemas } from '#lib/api.js';
	import { number } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';
	import { failed, lastMonth } from './staff.js';

	/**
	 * Il compenso di un periodo: nuovo per un incarico (`engagement`) o la modifica di uno registrato
	 * (`compensation`), con lo stesso modulo e l'anteprima dal registro.
	 */
	let {
		open = $bindable(false),
		engagement = null,
		compensation = null
	}: {
		open?: boolean;
		engagement?: Schemas['Engagement'] | null;
		compensation?: Schemas['Compensation'] | null;
	} = $props();

	const target = $derived(compensation?.engagement_id ?? engagement?.id ?? null);
	let period = $state({ from: '', to: '', euros: null as number | null });
	let preview = $state<Schemas['CompensationPreview'] | null>(null);
	let previewError = $state<string | null>(null);
	// a ogni apertura il modulo riparte: dal mese scorso o dal compenso da modificare
	$effect(() => {
		if (!open) return;
		period = compensation
			? {
					from: compensation.period_start,
					to: compensation.period_end,
					euros: compensation.amount_cents / 100
				}
			: { ...lastMonth(), euros: null };
		preview = null;
		previewError = null;
	});
	$effect(() => {
		if (!open || !target || !period.from || !period.to) return;
		previewError = null;
		// cambiando periodo, l'anteprima del periodo di prima non scrive più
		let stale = false;
		api<Schemas['CompensationPreview']>(
			`/engagements/${target}/compensation-preview?${new URLSearchParams({ from: period.from, to: period.to })}`
		)
			.then((p) => !stale && (preview = p))
			.catch((e) => !stale && ((preview = null), (previewError = failed(e))));
		return () => (stale = true);
	});
	const save = () => {
		const body = {
			period_start: period.from,
			period_end: period.to,
			amount_cents: period.euros != null && `${period.euros}` !== '' ? toCents(period.euros) : null
		} satisfies Schemas['CompensationInput'];
		return compensation
			? api(`/compensations/${compensation.id}`, { method: 'PUT', body })
			: api(`/engagements/${target}/compensations`, { method: 'POST', body });
	};
</script>

<FormDialog
	bind:open
	title={compensation ? m.staff_compensation_edit() : m.staff_compensate()}
	description={compensation?.person_name ?? engagement?.person_name}
	onsubmit={save}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="cp-from">{m.gov_from()}</Field.FieldLabel>
				<DatePicker id="cp-from" required bind:value={period.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="cp-to">{m.staff_until()}</Field.FieldLabel>
				<DatePicker id="cp-to" required bind:value={period.to} />
			</Field.Field>
		</div>
		{#if previewError}<ErrorAlert message={previewError} />{/if}
		{#if preview}
			<p class="text-sm" role="status">
				{m.staff_preview({
					lessons: preview.lessons,
					hours: number(preview.minutes / 60, 1),
					amount: money(preview.amount_cents)
				})}
			</p>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="cp-amount"
				>{compensation ? m.staff_amount_edit() : m.staff_amount_override()}</Field.FieldLabel
			>
			<Input id="cp-amount" type="number" min="0" step="0.01" bind:value={period.euros} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
