<script lang="ts" module>
	import type { Schemas } from '#lib/api.js';

	/** Una rata ancora da pagare, col nome dell'addebito e quanto manca. */
	export type OpenInstallment = Schemas['Installment'] & {
		label: string;
		left: number;
		charge: string;
	};
	/** Il link di un pagamento online appena creato, e se è partito per email. */
	export type CheckoutLink = Schemas['Checkout'] & { emailed: boolean };
</script>

<script lang="ts">
	import { untrack } from 'svelte';
	import { api } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { today } from '#lib/format.js';
	import { day } from '#lib/movements.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';
	import { searchOrganizations } from '#lib/search.js';

	/**
	 * «Registra incasso» sulle rate aperte: le rate scelte, l'importo (proposto dalle rate), il
	 * metodo e chi paga. Con «online» nasce un pagamento in attesa e il link va a chi paga.
	 */
	let {
		open = $bindable(false),
		person,
		organization = false,
		installments,
		payers,
		methods,
		chosen,
		onlink
	}: {
		open?: boolean;
		/** Il soggetto degli addebiti: la persona, o l'organizzazione con `organization`. */
		person: string;
		organization?: boolean;
		installments: OpenInstallment[];
		payers: { id: string; name: string }[];
		/** I metodi d'incasso con la loro etichetta (`credit` solo per le persone). */
		methods: Record<string, () => string>;
		/** Gli addebiti da proporre; senza, le rate scadute e la prossima. */
		chosen?: string[];
		onlink: (link: CheckoutLink) => void;
	} = $props();

	let picked = $state<string[]>([]);
	let form = $state({
		payer: '',
		method: 'cash',
		euros: 0,
		on: today(),
		note: '',
		receipt: true,
		email: true
	});
	// voucher: la quota la paga un'organizzazione (Comune, Regione), senza ricevuta alla famiglia
	let voucherOrg = $state<ComboItem | null>(null);

	const leftOf = (ids: string[]) =>
		installments.filter((i) => ids.includes(i.id)).reduce((s, i) => s + i.left, 0);

	// a ogni apertura si riparte dalle rate proposte; poi le rate cambiano solo con le spunte
	$effect(() => {
		if (!open) return;
		untrack(() => {
			const now = today();
			const next = installments.find((i) => i.due_date >= now);
			picked = chosen?.length
				? installments.filter((i) => chosen.includes(i.charge)).map((i) => i.id)
				: installments.filter((i) => i.due_date < now || i.id === next?.id).map((i) => i.id);
			form = {
				payer: payers[0]?.id ?? person,
				method: 'cash',
				euros: leftOf(picked) / 100,
				on: now,
				note: '',
				receipt: true,
				email: true
			};
			voucherOrg = null;
		});
	});

	function toggle(id: string, on: boolean) {
		picked = on ? [...picked, id] : picked.filter((x) => x !== id);
		form.euros = leftOf(picked) / 100;
	}

	// l'ente paga da sé (ma può pagare anche una persona per lui)
	const entityPays = $derived(organization && form.payer === person);

	const save = () =>
		form.method === 'online'
			? api<Schemas['Checkout']>('/payments/online', {
					method: 'POST',
					body: {
						payer_person_id: form.payer,
						installment_ids: picked,
						provider: 'auto',
						send_email: form.email
					} satisfies Schemas['CheckoutInput']
				}).then((c) => onlink({ ...c, emailed: form.email }))
			: api('/payments', {
					method: 'POST',
					body: {
						payer_person_id: form.method === 'voucher' || entityPays ? null : form.payer,
						payer_organization_id:
							form.method === 'voucher' ? (voucherOrg?.value ?? null) : entityPays ? person : null,
						method: form.method,
						amount_cents: toCents(form.euros),
						received_on: form.on,
						note: form.note || null,
						installment_ids: picked,
						issue_receipt: form.receipt
					} satisfies Schemas['PaymentInput']
				});
</script>

<FormDialog bind:open title={m.payments_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.payments_installments()}</Field.FieldLegend>
			{#each installments as i (i.id)}
				<Field.Field orientation="horizontal">
					<Checkbox
						id="pay-{i.id}"
						checked={picked.includes(i.id)}
						onCheckedChange={(v) => toggle(i.id, v)}
					/>
					<Field.FieldLabel for="pay-{i.id}" class="flex-1 font-normal">
						<span class="flex-1">{i.label} · {day(i.due_date)}</span>
						<span class="tabular-nums">{money(i.left)}</span>
					</Field.FieldLabel>
				</Field.Field>
			{/each}
		</Field.FieldSet>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="pay-amount">{m.prices_amount()}</Field.FieldLabel>
				<Input
					id="pay-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={form.euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pay-on">{m.payments_on()}</Field.FieldLabel>
				<DatePicker id="pay-on" required bind:value={form.on} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pay-method">{m.payments_method()}</Field.FieldLabel>
				<Choice
					id="pay-method"
					items={organization
						? Object.entries(methods)
								.filter(([code]) => code !== 'credit')
								.map(([code, label]) => ({ value: code, label: label() }))
						: [
								...Object.entries(methods).map(([code, label]) => ({
									value: code,
									label: label()
								})),
								{ value: 'online', label: m.payment_method_online() }
							]}
					bind:value={form.method}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pay-payer">{m.payments_payer()}</Field.FieldLabel>
				{#if form.method === 'voucher'}
					<Combobox id="pay-payer" search={searchOrganizations} bind:value={voucherOrg} />
				{:else}
					<Choice
						id="pay-payer"
						items={payers.map((p) => ({ value: p.id, label: p.name }))}
						bind:value={form.payer}
					/>
				{/if}
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="pay-note">{m.payments_note()}</Field.FieldLabel>
			<Input id="pay-note" bind:value={form.note} />
		</Field.Field>
		{#if form.method === 'voucher'}
			<Field.FieldDescription>{m.payments_voucher_hint()}</Field.FieldDescription>
		{/if}
		{#if form.method === 'online'}
			<Field.Field orientation="horizontal">
				<Checkbox id="pay-email" bind:checked={form.email} />
				<Field.FieldLabel for="pay-email" class="font-normal"
					>{m.online_link_email()}</Field.FieldLabel
				>
			</Field.Field>
		{/if}
		<Field.Field orientation="horizontal">
			<Checkbox id="pay-receipt" disabled={form.method === 'voucher'} bind:checked={form.receipt} />
			<Field.FieldLabel for="pay-receipt" class="font-normal"
				>{m.receipts_with_payment()}</Field.FieldLabel
			>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
