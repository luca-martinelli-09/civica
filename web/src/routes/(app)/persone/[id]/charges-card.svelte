<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import { invalidateAll } from '$app/navigation';
	import BanknoteIcon from '@lucide/svelte/icons/banknote';
	import ChevronRightIcon from '@lucide/svelte/icons/chevron-right';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { resolve } from '$app/paths';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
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

	type Open = Schemas['Installment'] & { label: string; left: number; charge: string };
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
						charge: c.id,
						left: i.amount_cents - i.paid_cents
					}))
			)
			.sort((a, b) => a.due_date.localeCompare(b.due_date))
	);
	const due = $derived(open.reduce((s, i) => s + i.left, 0));
	const overdue = $derived(open.filter((i) => i.due_date < today).reduce((s, i) => s + i.left, 0));

	type Status = 'due' | 'partial' | 'paid' | 'overdue' | 'cancelled';
	type Row = {
		charge: Schemas['Charge'];
		live: Schemas['Installment'][];
		amount: number;
		paid: number;
		left: number;
		due: string | null;
		status: Status;
		payments: (Schemas['PersonPayment'] & { share: number })[];
		year: string;
	};
	const rows = $derived(
		charges.map((c): Row => {
			const live = c.installments.filter((i) => !i.cancelled);
			const amount = live.reduce((s, i) => s + i.amount_cents, 0);
			const paid = live.reduce((s, i) => s + Math.min(i.paid_cents, i.amount_cents), 0);
			const pending = live.filter((i) => i.paid_cents < i.amount_cents);
			const ids = new Set(c.installments.map((i) => i.id));
			const related = payments
				.map((p) => ({
					...p,
					share: p.allocations
						.filter((a) => ids.has(a.installment_id))
						.reduce((s, a) => s + a.amount_cents, 0)
				}))
				.filter((p) => p.share > 0);
			const status: Status = c.cancelled
				? 'cancelled'
				: pending.length === 0
					? 'paid'
					: pending.some((i) => i.due_date < today)
						? 'overdue'
						: paid > 0
							? 'partial'
							: 'due';
			return {
				charge: c,
				live,
				amount,
				paid,
				left: c.cancelled ? 0 : amount - paid,
				due: (pending[0] ?? live.at(-1))?.due_date ?? null,
				status,
				payments: related,
				year: (live[0]?.due_date ?? c.created_at).slice(0, 4)
			};
		})
	);
	// gli incassi che non vanno su questi addebiti: erogazioni, pagamenti per altri, somme libere
	const otherPayments = $derived(
		payments.filter((p) => !rows.some((r) => r.payments.some((x) => x.id === p.id)))
	);
	const years = $derived([...new Set(rows.map((r) => r.year))].sort().reverse());
	const statusFilters: [string, () => string][] = [
		['all', m.pay_filter_all],
		['open', m.pay_status_due],
		['overdue', m.pay_status_overdue],
		['paid', m.pay_status_paid],
		['cancelled', m.pay_status_cancelled]
	];
	let filter = $state('all');
	let year = $state('');
	const shown = $derived(
		rows.filter(
			(r) =>
				(!year || r.year === year) &&
				(filter === 'all' ||
					(filter === 'open' && ['due', 'partial', 'overdue'].includes(r.status)) ||
					r.status === filter)
		)
	);
	const totals = $derived({
		amount: shown.filter((r) => r.status !== 'cancelled').reduce((s, r) => s + r.amount, 0),
		paid: shown.reduce((s, r) => s + r.paid, 0),
		left: shown.reduce((s, r) => s + r.left, 0)
	});
	const statusLabel: Record<Status, () => string> = {
		due: m.pay_status_due,
		partial: m.pay_status_partial,
		paid: m.pay_status_paid,
		overdue: m.pay_status_overdue,
		cancelled: m.pay_status_cancelled
	};
	const statusVariant = (s: Status) =>
		s === 'overdue' ? 'destructive' : s === 'paid' ? 'secondary' : 'outline';
	const sources: Record<string, () => string> = {
		enrollment: m.pay_source_enrollment,
		booking: m.pay_source_booking,
		loan: m.pay_source_loan,
		practice: m.pay_source_practice,
		manual: m.pay_source_manual,
		late_fee: m.pay_source_late_fee,
		import: m.pay_source_import,
		ticket: m.pay_source_ticket
	};
	const methodsOf = (r: Row) =>
		[...new Set(r.payments.map((p) => methodLabels[p.method]?.() ?? p.method))].join(', ');
	let expanded = $state<string[]>([]);
	const toggleRow = (id: string) =>
		(expanded = expanded.includes(id) ? expanded.filter((x) => x !== id) : [...expanded, id]);
	const expandable = (r: Row) => r.live.length > 1 || r.payments.length > 0;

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

	function start(charge?: string) {
		// proposte: le rate dell'addebito scelto, oppure le scadute e la prossima
		const next = open.find((i) => i.due_date >= today);
		picked = charge
			? open.filter((i) => i.charge === charge).map((i) => i.id)
			: open.filter((i) => i.due_date < today || i.id === next?.id).map((i) => i.id);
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

{#snippet paymentMenu(p: Schemas['PersonPayment'])}
	<DropdownMenu.Root>
		<DropdownMenu.Trigger>
			{#snippet child({ props })}
				<Button
					{...props}
					variant="ghost"
					size="icon-sm"
					aria-label={m.pay_actions({
						name: m.pay_payment_row({ date: p.received_on ? date(p.received_on) : '' })
					})}
				>
					<EllipsisIcon />
				</Button>
			{/snippet}
		</DropdownMenu.Trigger>
		<DropdownMenu.Content align="end">
			{#if p.receipt_id}
				<DropdownMenu.Item>
					{#snippet child({ props })}
						<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- PDF dell'API -->
						<a {...props} href="/api/fiscal-documents/{p.receipt_id}/pdf" download>
							<FileDownIcon />{m.pay_receipt_download({ number: p.receipt_number ?? '' })}
						</a>
					{/snippet}
				</DropdownMenu.Item>
			{:else if p.status === 'succeeded' && p.method !== 'credit'}
				<DropdownMenu.Item onSelect={() => issueReceipt(p.id)}
					>{m.receipts_issue()}</DropdownMenu.Item
				>
			{/if}
			{#if p.credit_note_id}
				<DropdownMenu.Item>
					{#snippet child({ props })}
						<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- PDF dell'API -->
						<a {...props} href="/api/fiscal-documents/{p.credit_note_id}/pdf" download>
							<FileDownIcon />{m.credit_note_number({ number: p.credit_note_number ?? '' })}
						</a>
					{/snippet}
				</DropdownMenu.Item>
			{/if}
			{#if p.available_cents > 0}
				<DropdownMenu.Item
					onSelect={() => (
						(refunding = p),
						(refundForm = { euros: p.available_cents / 100, method: 'credit', reason: '' }),
						(refundOpen = true)
					)}
				>
					{m.refund_action({ amount: money(p.available_cents) })}
				</DropdownMenu.Item>
			{/if}
			{#if p.receipt_id && p.reversed_cents === 0}
				<DropdownMenu.Item
					onSelect={() => (
						(reissuing = p),
						(reissueReason = m.reissue_reason_default()),
						(reissueOpen = true)
					)}
				>
					{m.reissue_action()}
				</DropdownMenu.Item>
			{/if}
			{#if (p.receipt_id && p.reversed_cents < p.amount_cents) || p.can_void}
				<DropdownMenu.Separator />
			{/if}
			{#if p.receipt_id && p.reversed_cents < p.amount_cents}
				<DropdownMenu.Item
					variant="destructive"
					onSelect={() => (
						(reversing = p),
						(reverseReason = ''),
						(reverseEuros = null),
						(reverseOpen = true)
					)}
				>
					{m.credit_note_action()}
				</DropdownMenu.Item>
			{/if}
			{#if p.can_void}
				<DropdownMenu.Item
					variant="destructive"
					onSelect={() => ((voiding = p), (voidReason = ''), (voidOpen = true))}
				>
					{m.void_action()}
				</DropdownMenu.Item>
			{/if}
		</DropdownMenu.Content>
	</DropdownMenu.Root>
{/snippet}

{#snippet chargeMenu(r: Row)}
	{#if r.left > 0}
		<DropdownMenu.Root>
			<DropdownMenu.Trigger>
				{#snippet child({ props })}
					<Button
						{...props}
						variant="ghost"
						size="icon-sm"
						aria-label={m.pay_actions({ name: r.charge.description })}
					>
						<EllipsisIcon />
					</Button>
				{/snippet}
			</DropdownMenu.Trigger>
			<DropdownMenu.Content align="end">
				<DropdownMenu.Item onSelect={() => start(r.charge.id)}>
					<BanknoteIcon />{m.pay_record_for()}
				</DropdownMenu.Item>
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	{/if}
{/snippet}

{#snippet description(r: Row)}
	<span class="flex min-w-0 flex-col">
		<span class="font-medium">{r.charge.description}</span>
		<span class="text-xs text-muted-foreground">
			{#if r.charge.offer_id && r.charge.offer_name}
				<a
					class="underline-offset-4 hover:underline"
					href={resolve('/(app)/offerte/[id]', { id: r.charge.offer_id })}>{r.charge.offer_name}</a
				>
			{:else}
				{sources[r.charge.source]?.() ?? r.charge.source}
			{/if}
			{#if r.charge.revenue_name}· {r.charge.revenue_name}{/if}
			{#if r.charge.adjustments_cents !== 0}
				· {m.charges_adjusted({
					list: money(r.charge.list_amount_cents),
					adjustments: money(r.charge.adjustments_cents)
				})}
			{/if}
		</span>
	</span>
{/snippet}

{#snippet receipts(r: Row)}
	{#each r.payments.filter((p) => p.receipt_id) as p (p.id)}
		<Button
			variant="link"
			class="block h-auto p-0 text-xs whitespace-nowrap"
			href="/api/fiscal-documents/{p.receipt_id}/pdf"
			download
			aria-label={m.pay_receipt_download({ number: p.receipt_number ?? '' })}
			>{p.receipt_number}</Button
		>
	{/each}
{/snippet}

{#snippet paymentLine(p: Schemas['PersonPayment'])}
	{p.received_on ? date(p.received_on) : ''} · {methodLabels[p.method]?.() ?? p.method}
	{#if p.provider}· {providers[p.provider] ?? p.provider}{/if}
	{#if p.payer_name}· {p.payer_name}{/if}
	{#if p.status !== 'succeeded'}
		<Badge variant="outline">{statuses[p.status]?.() ?? p.status}</Badge>
	{/if}
	{#if p.void_reason}<Badge variant="outline">{m.pay_status_cancelled()}</Badge>
		{p.void_reason}{/if}
	{#if p.reversed_cents > 0}<Badge variant="outline">{m.pay_status_refunded()}</Badge>{/if}
	{#if p.fee_cents}· {m.payments_fee({ amount: money(p.fee_cents) })}{/if}
{/snippet}

<section class="flex flex-col gap-4" aria-labelledby="pay-title">
	<div class="flex flex-wrap items-start justify-between gap-3">
		<h2 id="pay-title" class="text-lg font-semibold">{m.charges_title()}</h2>
		<div class="flex items-center gap-2">
			{#if open.length > 0}
				<Button size="sm" onclick={() => start()}>
					<BanknoteIcon data-icon="inline-start" />
					{m.payments_new()}
				</Button>
			{/if}
			<Button size="sm" variant="outline" onclick={startCharge}>
				<PlusIcon data-icon="inline-start" />
				{m.charge_manual_new()}
			</Button>
			<DropdownMenu.Root>
				<DropdownMenu.Trigger>
					{#snippet child({ props })}
						<Button {...props} size="icon-sm" variant="outline" aria-label={m.pay_more()}>
							<EllipsisIcon />
						</Button>
					{/snippet}
				</DropdownMenu.Trigger>
				<DropdownMenu.Content align="end">
					<DropdownMenu.Item onSelect={startDonation}>{m.donation_new()}</DropdownMenu.Item>
				</DropdownMenu.Content>
			</DropdownMenu.Root>
		</div>
	</div>

	{#if charges.length > 0}
		<dl class="grid grid-cols-2 gap-3 sm:grid-cols-4">
			<div class="rounded-xl border bg-card p-3">
				<dt class="text-xs text-muted-foreground">{m.pay_sum_total()}</dt>
				<dd class="text-lg font-semibold tabular-nums">{money(totals.amount)}</dd>
			</div>
			<div class="rounded-xl border bg-card p-3">
				<dt class="text-xs text-muted-foreground">{m.pay_sum_paid()}</dt>
				<dd class="text-lg font-semibold tabular-nums">{money(totals.paid)}</dd>
			</div>
			<div
				class={[
					'rounded-xl border p-3',
					overdue > 0 ? 'border-destructive/40 bg-destructive/5' : 'bg-card'
				]}
			>
				<dt class="text-xs text-muted-foreground">{m.pay_sum_open()}</dt>
				<dd class="text-lg font-semibold tabular-nums">{money(due)}</dd>
				{#if overdue > 0}
					<dd class="text-xs font-medium text-destructive tabular-nums">
						{m.pay_sum_overdue()}
						{money(overdue)}
					</dd>
				{/if}
			</div>
			<div class="rounded-xl border bg-card p-3">
				<dt class="text-xs text-muted-foreground">{m.pay_sum_credit()}</dt>
				<dd class="text-lg font-semibold tabular-nums">{money(creditTotal)}</dd>
			</div>
		</dl>
	{/if}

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

	{#if charges.length === 0}
		<Empty.Root class="rounded-2xl border bg-card">
			<Empty.Header>
				<Empty.Title>{m.pay_empty_title()}</Empty.Title>
				<Empty.Description>{m.pay_empty_description()}</Empty.Description>
			</Empty.Header>
			<Empty.Content>
				<Button size="sm" onclick={startCharge}>
					<PlusIcon data-icon="inline-start" />
					{m.charge_manual_new()}
				</Button>
			</Empty.Content>
		</Empty.Root>
	{:else}
		<div class="flex flex-wrap items-center justify-between gap-2">
			<div role="group" aria-label={m.pay_filter()} class="tabs-scroll flex flex-wrap gap-1">
				{#each statusFilters as [value, label] (value)}
					<Button
						size="sm"
						variant={filter === value ? 'secondary' : 'ghost'}
						aria-pressed={filter === value}
						onclick={() => (filter = value)}>{label()}</Button
					>
				{/each}
			</div>
			{#if years.length > 1}
				<div class="w-40">
					<Choice
						id="pay-year"
						aria-label={m.pay_filter_year()}
						items={[
							{ value: '', label: m.pay_filter_all_years() },
							...years.map((y) => ({ value: y, label: y }))
						]}
						bind:value={year}
					/>
				</div>
			{/if}
		</div>

		{#if shown.length === 0}
			<p class="rounded-xl border bg-card p-6 text-center text-sm text-muted-foreground">
				{m.pay_none_filtered()}
			</p>
		{:else}
			<!-- da tablet in su la tabella; sul telefono un elenco a schede -->
			<div class="hidden overflow-hidden rounded-xl border bg-card md:block">
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head class="w-8"><span class="sr-only">{m.pay_details()}</span></Table.Head>
							<Table.Head class="hidden xl:table-cell">{m.pay_col_date()}</Table.Head>
							<Table.Head>{m.pay_col_description()}</Table.Head>
							<Table.Head>{m.pay_col_due()}</Table.Head>
							<Table.Head class="text-right">{m.pay_col_amount()}</Table.Head>
							<Table.Head class="hidden text-right lg:table-cell">{m.pay_col_paid()}</Table.Head>
							<Table.Head class="text-right">{m.pay_col_left()}</Table.Head>
							<Table.Head>{m.pay_col_status()}</Table.Head>
							<Table.Head class="hidden xl:table-cell">{m.pay_col_method()}</Table.Head>
							<Table.Head class="hidden lg:table-cell">{m.pay_col_receipt()}</Table.Head>
							<Table.Head class="w-10"><span class="sr-only">{m.person_more()}</span></Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each shown as r (r.charge.id)}
							{@const isOpen = expanded.includes(r.charge.id)}
							<Table.Row class={[r.status === 'cancelled' && 'text-muted-foreground']}>
								<Table.Cell class="pr-0">
									{#if expandable(r)}
										<Button
											variant="ghost"
											size="icon-sm"
											aria-expanded={isOpen}
											aria-label={m.pay_expand({ name: r.charge.description })}
											onclick={() => toggleRow(r.charge.id)}
										>
											<ChevronRightIcon class={['transition-transform', isOpen && 'rotate-90']} />
										</Button>
									{/if}
								</Table.Cell>
								<Table.Cell class="hidden tabular-nums xl:table-cell"
									>{date(r.charge.created_at)}</Table.Cell
								>
								<Table.Cell class="whitespace-normal">{@render description(r)}</Table.Cell>
								<Table.Cell class="tabular-nums">{r.due ? date(r.due) : '—'}</Table.Cell>
								<Table.Cell class="text-right tabular-nums">{money(r.amount)}</Table.Cell>
								<Table.Cell class="hidden text-right tabular-nums lg:table-cell"
									>{money(r.paid)}</Table.Cell
								>
								<Table.Cell class="text-right font-medium tabular-nums">{money(r.left)}</Table.Cell>
								<Table.Cell>
									<Badge variant={statusVariant(r.status)}>{statusLabel[r.status]()}</Badge>
								</Table.Cell>
								<Table.Cell class="hidden xl:table-cell">{methodsOf(r)}</Table.Cell>
								<Table.Cell class="hidden lg:table-cell">{@render receipts(r)}</Table.Cell>
								<Table.Cell>{@render chargeMenu(r)}</Table.Cell>
							</Table.Row>
							{#if isOpen}
								{#if r.live.length > 1}
									{#each r.live as i, n (i.id)}
										<Table.Row class="bg-muted/40 text-xs">
											<Table.Cell></Table.Cell>
											<Table.Cell class="hidden xl:table-cell"></Table.Cell>
											<Table.Cell class="pl-4">{m.pay_installment({ seq: n + 1 })}</Table.Cell>
											<Table.Cell class="tabular-nums">{date(i.due_date)}</Table.Cell>
											<Table.Cell class="text-right tabular-nums"
												>{money(i.amount_cents)}</Table.Cell
											>
											<Table.Cell class="hidden text-right tabular-nums lg:table-cell"
												>{money(Math.min(i.paid_cents, i.amount_cents))}</Table.Cell
											>
											<Table.Cell class="text-right tabular-nums"
												>{money(Math.max(i.amount_cents - i.paid_cents, 0))}</Table.Cell
											>
											<Table.Cell colspan={4}></Table.Cell>
										</Table.Row>
									{/each}
								{/if}
								{#each r.payments as p (p.id)}
									<Table.Row class="bg-muted/40 text-xs">
										<Table.Cell></Table.Cell>
										<Table.Cell class="hidden xl:table-cell"></Table.Cell>
										<Table.Cell class="pl-4 whitespace-normal" colspan={3}>
											<span class="text-muted-foreground">{@render paymentLine(p)}</span>
										</Table.Cell>
										<Table.Cell class="hidden text-right tabular-nums lg:table-cell"
											>{money(p.share)}</Table.Cell
										>
										<Table.Cell colspan={2}></Table.Cell>
										<Table.Cell class="hidden xl:table-cell"></Table.Cell>
										<Table.Cell class="hidden lg:table-cell">
											{#if p.receipt_number}{p.receipt_number}{/if}
										</Table.Cell>
										<Table.Cell>{@render paymentMenu(p)}</Table.Cell>
									</Table.Row>
								{/each}
							{/if}
						{/each}
					</Table.Body>
					<Table.Footer>
						<Table.Row>
							<Table.Cell></Table.Cell>
							<Table.Cell class="hidden xl:table-cell"></Table.Cell>
							<Table.Cell colspan={2} class="font-medium">{m.pay_total_row()}</Table.Cell>
							<Table.Cell class="text-right font-medium tabular-nums"
								>{money(totals.amount)}</Table.Cell
							>
							<Table.Cell class="hidden text-right font-medium tabular-nums lg:table-cell"
								>{money(totals.paid)}</Table.Cell
							>
							<Table.Cell class="text-right font-medium tabular-nums"
								>{money(totals.left)}</Table.Cell
							>
							<Table.Cell colspan={2} class="hidden xl:table-cell"></Table.Cell>
							<Table.Cell class="xl:hidden"></Table.Cell>
							<Table.Cell class="hidden lg:table-cell"></Table.Cell>
							<Table.Cell></Table.Cell>
						</Table.Row>
					</Table.Footer>
				</Table.Root>
			</div>

			<ul class="flex flex-col gap-2 md:hidden">
				{#each shown as r (r.charge.id)}
					{@const isOpen = expanded.includes(r.charge.id)}
					<li class="flex flex-col gap-2 rounded-xl border bg-card p-3 text-sm">
						<div class="flex items-start gap-2">
							<div class="min-w-0 flex-1">{@render description(r)}</div>
							{@render chargeMenu(r)}
						</div>
						<div class="flex flex-wrap items-center gap-x-3 gap-y-1">
							<Badge variant={statusVariant(r.status)}>{statusLabel[r.status]()}</Badge>
							{#if r.due}<span class="text-muted-foreground">{m.pay_col_due()} {date(r.due)}</span
								>{/if}
							<span class="ml-auto text-right tabular-nums">
								<span class="font-semibold">{money(r.left > 0 ? r.left : r.amount)}</span>
								{#if r.left > 0 && r.left !== r.amount}
									<span class="text-xs text-muted-foreground">/ {money(r.amount)}</span>
								{/if}
							</span>
						</div>
						{#if expandable(r)}
							<Button
								variant="ghost"
								size="sm"
								class="-mx-2 self-start"
								aria-expanded={isOpen}
								onclick={() => toggleRow(r.charge.id)}
							>
								<ChevronRightIcon class={['transition-transform', isOpen && 'rotate-90']} />
								{m.pay_details()}
							</Button>
							{#if isOpen}
								<ul class="flex flex-col divide-y rounded-md border text-xs">
									{#if r.live.length > 1}
										{#each r.live as i, n (i.id)}
											<li class="flex items-center justify-between gap-2 px-2 py-1.5">
												<span>{m.pay_installment({ seq: n + 1 })} · {date(i.due_date)}</span>
												<span class="tabular-nums"
													>{money(Math.min(i.paid_cents, i.amount_cents))} / {money(
														i.amount_cents
													)}</span
												>
											</li>
										{/each}
									{/if}
									{#each r.payments as p (p.id)}
										<li class="flex items-center gap-2 px-2 py-1">
											<span class="min-w-0 flex-1 text-muted-foreground"
												>{@render paymentLine(p)}</span
											>
											<span class="tabular-nums">{money(p.share)}</span>
											{@render paymentMenu(p)}
										</li>
									{/each}
								</ul>
							{/if}
						{/if}
					</li>
				{/each}
				<li class="flex justify-between px-3 text-sm font-medium">
					<span>{m.pay_total_row()} · {m.pay_col_left()}</span>
					<span class="tabular-nums">{money(totals.left)}</span>
				</li>
			</ul>
		{/if}
	{/if}

	{#if otherPayments.length > 0}
		<div class="flex flex-col gap-2">
			<h3 class="text-sm font-semibold">{m.pay_other_payments()}</h3>
			<p class="text-xs text-muted-foreground">{m.pay_other_payments_hint()}</p>
			<ul class="flex flex-col divide-y rounded-xl border bg-card text-sm">
				{#each otherPayments as p (p.id)}
					<li class="flex items-center gap-2 px-3 py-2">
						<span class="min-w-0 flex-1 text-muted-foreground">{@render paymentLine(p)}</span>
						{#if p.receipt_number}<span class="hidden text-xs sm:inline">{p.receipt_number}</span
							>{/if}
						<span class="tabular-nums">{money(p.amount_cents)}</span>
						{@render paymentMenu(p)}
					</li>
				{/each}
			</ul>
		</div>
	{/if}
</section>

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
