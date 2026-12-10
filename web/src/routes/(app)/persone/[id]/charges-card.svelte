<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { invalidateAll } from '$app/navigation';
	import BanknoteIcon from '@lucide/svelte/icons/banknote';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import { searchOrganizations } from '#lib/search.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Addebiti della persona con le rate, quanto è pagato, e gli incassi registrati. */
	let {
		person,
		charges,
		payments,
		credit,
		payers
	}: {
		person: string;
		charges: Schemas['Charge'][];
		payments: Schemas['PersonPayment'][];
		credit: Schemas['Credit'][];
		/** Chi può pagare: la persona e i suoi tutori. */
		payers: { id: string; name: string }[];
	} = $props();

	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const today = new Date().toISOString().slice(0, 10);
	const methods: Record<string, () => string> = {
		cash: m.payment_method_cash,
		bank_transfer: m.payment_method_bank_transfer,
		pos: m.payment_method_pos,
		check: m.payment_method_check,
		credit: m.payment_method_credit,
		voucher: m.payment_method_voucher,
		other: m.payment_method_other
	};
	// in elenco anche i metodi dei provider, che non si registrano a mano
	// la piattaforma dell'incasso online (`payment.provider`)
	const providers: Record<string, string> = { stripe: 'Stripe', fake: m.payments_provider_fake() };
	const methodLabels: Record<string, () => string> = {
		...methods,
		card: m.payment_method_card,
		sepa_debit: m.payment_method_sepa
	};
	const statuses: Record<string, () => string> = {
		pending: m.payment_status_pending,
		failed: m.payment_status_failed,
		cancelled: m.payment_status_cancelled
	};
	const creditTotal = $derived(credit.reduce((s, c) => s + c.balance_cents, 0));

	// rimborso della parte libera di un incasso: contanti, bonifico o credito
	let refunding = $state<Schemas['PersonPayment'] | null>(null);
	let refundOpen = $state(false);
	let refundForm = $state({ euros: 0, method: 'credit', reason: '' });
	const refund = () =>
		api(`/payments/${refunding!.id}/refund`, {
			method: 'POST',
			body: {
				amount_cents: Math.round(refundForm.euros * 100),
				method: refundForm.method,
				reason: refundForm.reason
			} satisfies Schemas['RefundInput']
		});

	type Open = Schemas['Installment'] & { label: string; left: number };
	// rate ancora da pagare, dalla più vecchia
	const open = $derived(
		charges
			.filter((c) => !c.cancelled)
			.flatMap((c) =>
				c.installments
					.filter((i) => !i.cancelled && i.paid_cents < i.amount_cents)
					.map((i): Open => ({
						...i,
						label: c.installments.length > 1 ? `${c.description} · ${i.seq}` : c.description,
						left: i.amount_cents - i.paid_cents
					}))
			)
			.sort((a, b) => a.due_date.localeCompare(b.due_date))
	);
	const due = $derived(open.reduce((s, i) => s + i.left, 0));

	let dialog = $state(false);
	let picked = $state<string[]>([]);
	let form = $state({ payer: '', method: 'cash', euros: 0, on: today, note: '', receipt: true });
	let error = $state<string | null>(null);

	// storno di una ricevuta: nota di credito numerata, il denaro si rimborsa a parte
	// erogazione liberale della persona: ricevuta a parte, detraibile se tracciabile
	let donateOpen = $state(false);
	let entities = $state<{ id: string; name: string }[]>([]);
	let gift = $state({
		entity: '',
		euros: null as number | null,
		method: 'bank_transfer',
		on: today
	});
	async function startDonation() {
		const branding = await api<Schemas['Branding'][]>('/branding');
		entities = branding.map((b) => ({ id: b.legal_entity_id, name: b.name }));
		gift = { entity: entities[0]?.id ?? '', euros: null, method: 'bank_transfer', on: today };
		donateOpen = true;
	}
	const donate = () =>
		api('/donations', {
			method: 'POST',
			body: {
				legal_entity_id: gift.entity,
				donor_person_id: person,
				amount_cents: Math.round((gift.euros ?? 0) * 100),
				method: gift.method,
				received_on: gift.on
			} satisfies Schemas['DonationInput']
		});

	// addebito a mano, fuori da un'offerta (un libro, un rimborso spese): poi si incassa come gli altri
	let chargeOpen = $state(false);
	let revenueItems = $state<{ value: string; label: string; group: string }[]>([]);
	let manual = $state({
		entity: '',
		description: '',
		euros: null as number | null,
		revenue: '',
		due: today
	});
	async function startCharge() {
		const [branding, categories, natures] = await Promise.all([
			api<Schemas['Branding'][]>('/branding'),
			api<Schemas['RevenueCategory'][]>('/revenue-categories'),
			api<Schemas['RevenueNature'][]>('/revenue-natures')
		]);
		entities = branding.map((b) => ({ id: b.legal_entity_id, name: b.name }));
		revenueItems = [
			...categories
				.filter((c) => c.active)
				.map((c) => ({ value: `c:${c.code}`, label: c.name, group: m.revenue_categories() })),
			...natures.map((n) => ({ value: `n:${n.code}`, label: n.name, group: m.revenue_natures() }))
		];
		manual = {
			entity: entities[0]?.id ?? '',
			description: '',
			euros: null,
			revenue:
				revenueItems.find((r) => r.value === 'n:specific_consideration')?.value ??
				revenueItems[0]?.value ??
				'',
			due: today
		};
		chargeOpen = true;
	}
	const addCharge = () =>
		api(`/persons/${person}/charges`, {
			method: 'POST',
			body: {
				legal_entity_id: manual.entity,
				description: manual.description,
				amount_cents: Math.round((manual.euros ?? 0) * 100),
				revenue_category: manual.revenue.startsWith('c:') ? manual.revenue.slice(2) : null,
				revenue_nature: manual.revenue.startsWith('n:') ? manual.revenue.slice(2) : null,
				due_on: manual.due
			} satisfies Schemas['ManualCharge']
		});

	// annullo di un incasso registrato per errore: le rate tornano da pagare, la ricevuta si storna
	let voiding = $state<Schemas['PersonPayment'] | null>(null);
	let voidOpen = $state(false);
	let voidReason = $state('');
	let voidWarning = $state<string | null>(null);
	const voidPayment = () =>
		api<Schemas['Voided']>(`/payments/${voiding!.id}/void`, {
			method: 'POST',
			body: { reason: voidReason } satisfies Schemas['VoidInput']
		}).then((v) => (voidWarning = v.warning ?? null));

	let reversing = $state<Schemas['PersonPayment'] | null>(null);
	let reverseOpen = $state(false);
	let reverseReason = $state('');
	let reverseEuros = $state<number | null>(null);
	const reverse = () =>
		api(`/fiscal-documents/${reversing!.receipt_id}/credit-note`, {
			method: 'POST',
			body: {
				reason: reverseReason,
				amount_cents: reverseEuros ? Math.round(reverseEuros * 100) : null
			} satisfies Schemas['CreditNoteInput']
		});

	// riemissione: storna la ricevuta e ne emette una ricalcolata (es. con la detrazione)
	let reissuing = $state<Schemas['PersonPayment'] | null>(null);
	let reissueOpen = $state(false);
	let reissueReason = $state('');
	const reissue = () =>
		api(`/fiscal-documents/${reissuing!.receipt_id}/reissue`, {
			method: 'POST',
			body: { reason: reissueReason } satisfies Schemas['ReissueInput']
		});

	async function issueReceipt(payment: string) {
		error = null;
		try {
			await api(`/payments/${payment}/receipt`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const pickedLeft = $derived(
		open.filter((i) => picked.includes(i.id)).reduce((s, i) => s + i.left, 0)
	);

	function start() {
		// proposte: le scadute e la prossima
		const next = open.find((i) => i.due_date >= today);
		picked = open.filter((i) => i.due_date < today || i.id === next?.id).map((i) => i.id);
		form = {
			payer: payers[0]?.id ?? person,
			method: 'cash',
			euros: 0,
			on: today,
			note: '',
			receipt: true
		};
		form.euros = pickedLeft / 100;
		dialog = true;
	}

	function toggle(id: string, on: boolean) {
		picked = on ? [...picked, id] : picked.filter((x) => x !== id);
		form.euros = pickedLeft / 100;
	}

	// voucher: la quota la paga un'organizzazione (Comune, Regione), senza ricevuta alla famiglia
	let voucherOrg = $state<ComboItem | null>(null);

	// pagamento online: nasce in attesa, il link va a chi paga
	let link = $state<Schemas['Checkout'] | null>(null);
	const save = () =>
		form.method === 'online'
			? api<Schemas['Checkout']>('/payments/online', {
					method: 'POST',
					body: {
						payer_person_id: form.payer,
						installment_ids: picked,
						provider: 'auto'
					} satisfies Schemas['CheckoutInput']
				}).then((c) => (link = c))
			: api('/payments', {
					method: 'POST',
					body: {
						payer_person_id: form.method === 'voucher' ? null : form.payer,
						payer_organization_id: form.method === 'voucher' ? (voucherOrg?.value ?? null) : null,
						method: form.method,
						amount_cents: Math.round(form.euros * 100),
						received_on: form.on,
						note: form.note || null,
						installment_ids: picked,
						issue_receipt: form.receipt
					} satisfies Schemas['PaymentInput']
				});
</script>

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.charges_title()}</h2></Card.Title>
		<Card.Description>
			{charges.length === 0
				? m.charges_empty()
				: due > 0
					? m.charges_left({ amount: money(due) })
					: m.charges_all_paid()}
			{#if creditTotal > 0}{m.credit_available({ amount: money(creditTotal) })}{/if}
		</Card.Description>
	</Card.Header>
	{#if charges.length > 0}
		<Card.Content class="flex flex-col gap-4">
			<ul class="flex flex-col gap-4 text-sm">
				{#each charges as c (c.id)}
					<li class={['flex flex-col gap-1', c.cancelled && 'opacity-60']}>
						<div class="flex flex-wrap items-baseline justify-between gap-2">
							<span class="font-medium">
								{c.description}
								{#if c.offer_name}
									<span class="font-normal text-muted-foreground">· {c.offer_name}</span>
								{/if}
							</span>
							<span class="tabular-nums">{money(c.list_amount_cents + c.adjustments_cents)}</span>
						</div>
						{#if c.revenue_name}
							<span class="text-xs text-muted-foreground">{c.revenue_name}</span>
						{/if}
						{#if c.adjustments_cents !== 0}
							<span class="text-xs text-muted-foreground">
								{m.charges_adjusted({
									list: money(c.list_amount_cents),
									adjustments: money(c.adjustments_cents)
								})}
							</span>
						{/if}
						<ul class="flex flex-col gap-0.5 text-xs">
							{#each c.installments.filter((i) => !i.cancelled) as i, n (i.id)}
								<li class="flex items-center justify-between gap-2">
									<span class="flex items-center gap-1">
										<!-- numerate fra le rate vive: un ritiro o un trasferimento le rifà -->
										{c.installments.filter((x) => !x.cancelled).length > 1
											? m.charges_installment({ seq: n + 1, date: date(i.due_date) })
											: m.charges_due_on({ date: date(i.due_date) })}
										{#if i.paid_cents >= i.amount_cents}
											<Badge variant="secondary">{m.charges_paid()}</Badge>
										{:else if i.paid_cents > 0}
											<Badge variant="outline">
												{m.charges_partial({ amount: money(i.paid_cents) })}
											</Badge>
										{:else if i.due_date < today}
											<Badge variant="outline">{m.charges_due()}</Badge>
										{/if}
									</span>
									<span class="tabular-nums">{money(i.amount_cents)}</span>
								</li>
							{/each}
						</ul>
					</li>
				{/each}
			</ul>
			{#if error}<ErrorAlert message={error} />{/if}
			{#if voidWarning}
				<p class="text-xs text-muted-foreground">{m.void_done({ warning: voidWarning })}</p>
			{/if}
			{#if link}
				<Alert.Root>
					<Alert.Title>{m.online_link({ amount: money(link.amount_cents) })}</Alert.Title>
					<Alert.Description>
						<Button
							variant="link"
							class="h-auto p-0 break-all whitespace-normal"
							href={link.checkout_url}
							target="_blank"
							rel="noreferrer"
						>
							{link.checkout_url}
						</Button>
					</Alert.Description>
				</Alert.Root>
			{/if}
			{#if payments.length > 0}
				<div class="flex flex-col gap-1 text-xs">
					<span class="font-medium text-foreground">{m.payments_title()}</span>
					{#each payments as p (p.id)}
						<!-- sul telefono la descrizione su una riga, le azioni sotto -->
						<div class="flex flex-wrap items-center gap-x-2 text-muted-foreground">
							<span class="min-w-0 flex-1 basis-full lg:basis-0">
								{p.received_on ? date(p.received_on) : ''} · {methodLabels[p.method]?.() ??
									p.method}
								{#if p.provider}· {providers[p.provider] ?? p.provider}{/if}
								{#if p.payer_name}· {p.payer_name}{/if}
								{#if p.status !== 'succeeded'}
									<Badge variant="outline">{statuses[p.status]?.() ?? p.status}</Badge>
								{/if}
								{#if p.void_reason}· {p.void_reason}{/if}
								{#if p.fee_cents}· {m.payments_fee({ amount: money(p.fee_cents) })}{/if}
							</span>
							{#if p.credit_note_id}
								<Button
									variant="ghost"
									size="sm"
									href="/api/fiscal-documents/{p.credit_note_id}/pdf"
									download
								>
									<FileDownIcon data-icon="inline-start" />
									{m.credit_note_number({ number: p.credit_note_number ?? '' })}
								</Button>
							{/if}
							{#if p.can_void}
								<Button
									variant="ghost"
									size="sm"
									onclick={() => ((voiding = p), (voidReason = ''), (voidOpen = true))}
								>
									{m.void_action()}
								</Button>
							{/if}
							{#if p.receipt_id && p.reversed_cents < p.amount_cents}
								<Button
									variant="ghost"
									size="sm"
									onclick={() => (
										(reversing = p),
										(reverseReason = ''),
										(reverseEuros = null),
										(reverseOpen = true)
									)}
								>
									{m.credit_note_action()}
								</Button>
							{/if}
							{#if p.receipt_id && p.reversed_cents === 0}
								<Button
									variant="ghost"
									size="sm"
									onclick={() => (
										(reissuing = p),
										(reissueReason = m.reissue_reason_default()),
										(reissueOpen = true)
									)}
								>
									{m.reissue_action()}
								</Button>
							{/if}
							{#if p.receipt_id}
								<Button
									variant="ghost"
									size="sm"
									href="/api/fiscal-documents/{p.receipt_id}/pdf"
									download
									aria-label={m.receipts_download({ number: p.receipt_number ?? '' })}
								>
									<FileDownIcon data-icon="inline-start" />
									{m.receipts_number({ number: p.receipt_number ?? '' })}
								</Button>
							{:else if p.status === 'succeeded' && p.method !== 'credit'}
								<Button variant="ghost" size="sm" onclick={() => issueReceipt(p.id)}>
									{m.receipts_issue()}
								</Button>
							{/if}
							{#if p.available_cents > 0}
								<Button
									variant="outline"
									size="sm"
									onclick={() => (
										(refunding = p),
										(refundForm = {
											euros: p.available_cents / 100,
											method: 'credit',
											reason: ''
										}),
										(refundOpen = true)
									)}
								>
									{m.refund_action({ amount: money(p.available_cents) })}
								</Button>
							{/if}
							<span class="ml-auto tabular-nums">{money(p.amount_cents)}</span>
						</div>
					{/each}
				</div>
			{/if}
		</Card.Content>
	{/if}
	<Card.Footer class="flex flex-wrap gap-2">
		{#if open.length > 0}
			<Button variant="outline" onclick={start}>
				<BanknoteIcon data-icon="inline-start" />
				{m.payments_new()}
			</Button>
		{/if}
		<Button variant="ghost" onclick={startCharge}>{m.charge_manual_new()}</Button>
		<Button variant="ghost" onclick={startDonation}>{m.donation_new()}</Button>
	</Card.Footer>
</Card.Root>

<FormDialog
	bind:open={chargeOpen}
	title={m.charge_manual_new()}
	description={m.charge_manual_hint()}
	onsubmit={addCharge}
>
	<Field.FieldGroup>
		{#if entities.length > 1}
			<Field.Field>
				<Field.FieldLabel for="manual-entity">{m.ms_entity()}</Field.FieldLabel>
				<Choice
					id="manual-entity"
					items={entities.map((e) => ({ value: e.id, label: e.name }))}
					bind:value={manual.entity}
				/>
			</Field.Field>
		{/if}
		<Field.Field>
			<Field.FieldLabel for="manual-what">{m.charge_manual_description()}</Field.FieldLabel>
			<Input id="manual-what" required maxlength={200} bind:value={manual.description} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="manual-amount">{m.prices_amount()}</Field.FieldLabel>
				<Input
					id="manual-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={manual.euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="manual-due">{m.charge_manual_due()}</Field.FieldLabel>
				<DatePicker id="manual-due" required bind:value={manual.due} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="manual-revenue">{m.revenue_nature()}</Field.FieldLabel>
			<Choice id="manual-revenue" items={revenueItems} bind:value={manual.revenue} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog bind:open={donateOpen} title={m.donation_new()} onsubmit={donate}>
	<Field.FieldGroup>
		{#if entities.length > 1}
			<Field.Field>
				<Field.FieldLabel for="gift-entity">{m.ms_entity()}</Field.FieldLabel>
				<Choice
					id="gift-entity"
					items={entities.map((e) => ({ value: e.id, label: e.name }))}
					bind:value={gift.entity}
				/>
			</Field.Field>
		{/if}
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="gift-amount">{m.prices_amount()}</Field.FieldLabel>
				<Input
					id="gift-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={gift.euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="gift-method">{m.payments_method()}</Field.FieldLabel>
				<Choice
					id="gift-method"
					items={['bank_transfer', 'pos', 'check', 'cash'].map((method) => ({
						value: method,
						label: methodLabels[method]?.() ?? method
					}))}
					bind:value={gift.method}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="gift-on">{m.payments_on()}</Field.FieldLabel>
				<DatePicker id="gift-on" required bind:value={gift.on} />
			</Field.Field>
		</div>
		<Field.FieldDescription>{m.donation_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>

<FormDialog bind:open={dialog} title={m.payments_new()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.payments_installments()}</Field.FieldLegend>
			{#each open as i (i.id)}
				<Field.Field orientation="horizontal">
					<Checkbox
						id="pay-{i.id}"
						checked={picked.includes(i.id)}
						onCheckedChange={(v) => toggle(i.id, v)}
					/>
					<Field.FieldLabel for="pay-{i.id}" class="flex-1 font-normal">
						<span class="flex-1">{i.label} · {date(i.due_date)}</span>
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
					items={[
						...Object.entries(methods).map(([code, label]) => ({ value: code, label: label() })),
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
		<Field.Field orientation="horizontal">
			<Checkbox id="pay-receipt" disabled={form.method === 'voucher'} bind:checked={form.receipt} />
			<Field.FieldLabel for="pay-receipt" class="font-normal"
				>{m.receipts_with_payment()}</Field.FieldLabel
			>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={voidOpen}
	title={voiding ? m.void_title({ amount: money(voiding.amount_cents) }) : ''}
	submitLabel={m.void_action()}
	destructive
	onsubmit={voidPayment}
>
	<Field.Field>
		<Field.FieldLabel for="void-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="void-reason" required bind:value={voidReason} />
		<Field.FieldDescription>{m.void_hint()}</Field.FieldDescription>
	</Field.Field>
</FormDialog>

<FormDialog bind:open={refundOpen} title={m.refund_title()} onsubmit={refund}>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="refund-amount">{m.prices_amount()}</Field.FieldLabel>
				<Input
					id="refund-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={refundForm.euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="refund-method">{m.payments_method()}</Field.FieldLabel>
				<Choice
					id="refund-method"
					items={[
						{ value: 'credit', label: m.refund_to_credit() },
						...(refunding?.method !== 'credit'
							? [
									{ value: 'bank_transfer', label: m.payment_method_bank_transfer() },
									{ value: 'cash', label: m.payment_method_cash() }
								]
							: [])
					]}
					bind:value={refundForm.method}
				/>
				{#if refundForm.method !== 'credit' && refunding?.receipt_id}
					<Field.FieldDescription>{m.refund_credit_note_hint()}</Field.FieldDescription>
				{/if}
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="refund-reason">{m.enrollments_reason()}</Field.FieldLabel>
			<Input id="refund-reason" required bind:value={refundForm.reason} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={reverseOpen}
	title={reversing ? m.credit_note_title({ number: reversing.receipt_number ?? '' }) : ''}
	submitLabel={m.credit_note_action()}
	destructive
	onsubmit={reverse}
>
	<Field.Field>
		<Field.FieldLabel for="reverse-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="reverse-reason" required bind:value={reverseReason} />
	</Field.Field>
	<Field.Field>
		<Field.FieldLabel for="reverse-amount">{m.credit_note_amount()}</Field.FieldLabel>
		<Input
			id="reverse-amount"
			type="number"
			min="0.01"
			step="0.01"
			max={reversing ? (reversing.amount_cents - reversing.reversed_cents) / 100 : undefined}
			placeholder={reversing ? money(reversing.amount_cents - reversing.reversed_cents) : ''}
			bind:value={reverseEuros}
		/>
		<Field.FieldDescription>{m.credit_note_hint()}</Field.FieldDescription>
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={reissueOpen}
	title={reissuing ? m.reissue_title({ number: reissuing.receipt_number ?? '' }) : ''}
	description={m.reissue_hint()}
	submitLabel={m.reissue_action()}
	onsubmit={reissue}
>
	<Field.Field>
		<Field.FieldLabel for="reissue-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="reissue-reason" required bind:value={reissueReason} />
	</Field.Field>
</FormDialog>
