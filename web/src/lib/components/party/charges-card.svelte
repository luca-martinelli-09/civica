<script lang="ts">
	import { today as localDay } from '#lib/format.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import BanknoteIcon from '@lucide/svelte/icons/banknote';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import { resolve } from '$app/paths';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import ChargeDialog from '#lib/components/accounting/charge-dialog.svelte';
	import ChargeAmountDialog, {
		type AmountKind
	} from '#lib/components/accounting/charge-amount-dialog.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import { type FilterField, clearFilters, writeFilter } from '#lib/filters.js';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import BlockedItem from '#lib/components/app/blocked-item.svelte';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import MoneyTable, { type MoneyRow } from '#lib/components/accounting/money-table.svelte';
	import PaymentActions from '#lib/components/accounting/payment-actions.svelte';
	import PaymentMenu from '#lib/components/accounting/payment-menu.svelte';
	import BulkDialog, { type BulkItem } from '#lib/components/accounting/bulk-dialog.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { day, methodLabel, paymentState, type State } from '#lib/movements.js';
	import { downloadCsv, euros } from '#lib/csv.js';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import Combobox, { type ComboItem } from '#lib/components/app/combobox.svelte';
	import { searchOrganizations } from '#lib/search.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** Addebiti della persona (o dell'organizzazione) con le rate, quanto è pagato, e gli incassi
	 * registrati. */
	let {
		person,
		organization = false,
		charges,
		payments,
		credit,
		payers
	}: {
		/** L'id del soggetto: la persona, o l'organizzazione con `organization`. */
		person: string;
		/** Un ente (socio, cliente): paga da sé, senza credito, pagamento online né erogazioni. */
		organization?: boolean;
		charges: Schemas['Charge'][];
		payments: Schemas['PersonPayment'][];
		credit: Schemas['Credit'][];
		/** Chi può pagare: la persona e i suoi tutori. */
		payers: { id: string; name: string }[];
	} = $props();

	const today = localDay();
	const methods: Record<string, () => string> = {
		cash: m.payment_method_cash,
		bank_transfer: m.payment_method_bank_transfer,
		pos: m.payment_method_pos,
		check: m.payment_method_check,
		credit: m.payment_method_credit,
		voucher: m.payment_method_voucher,
		other: m.payment_method_other
	};
	// la piattaforma dell'incasso online (`payment.provider`)
	const providers: Record<string, string> = { stripe: 'Stripe', fake: m.payments_provider_fake() };
	const creditTotal = $derived(credit.reduce((s, c) => s + c.balance_cents, 0));

	let actions = $state<PaymentActions>();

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

	type Status = 'due' | 'partial' | 'paid' | 'overdue' | 'cancelled' | 'free';
	type Row = {
		charge: Schemas['Charge'];
		live: Schemas['Installment'][];
		amount: number;
		paid: number;
		left: number;
		due: string | null;
		status: Status;
		payments: (Schemas['PersonPayment'] & { share: number })[];
		/** Gli incassi non annullati: metodo, ricevute e «Vedi gli incassi» guardano solo questi. */
		valid: (Schemas['PersonPayment'] & { share: number })[];
		year: string;
	};
	const voided = (p: Schemas['PersonPayment']) => !!p.void_reason || p.status === 'cancelled';
	const rows = $derived(
		charges.map((c): Row => {
			// di un addebito annullato si mostra quanto valeva
			const live = c.cancelled ? c.installments : c.installments.filter((i) => !i.cancelled);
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
				: c.free
					? 'free'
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
				valid: related.filter((p) => !voided(p)),
				year: (live[0]?.due_date ?? c.created_at).slice(0, 4)
			};
		})
	);
	const years = $derived([...new Set(rows.map((r) => r.year))].sort().reverse());
	// filtri nell'indirizzo, come in ogni lista
	// lo stato è un campo del Filtro come l'anno (niente segmenti)
	const statusField: FilterField = {
		key: 'addebiti',
		label: m.pay_filter(),
		icon: CircleDotIcon,
		kind: 'select',
		options: [
			{ value: 'open', label: m.pay_status_due() },
			{ value: 'overdue', label: m.pay_status_overdue() },
			{ value: 'paid', label: m.pay_status_paid() },
			{ value: 'cancelled', label: m.pay_status_cancelled() }
		]
	};
	const yearFields = $derived<FilterField[]>([
		statusField,
		...(years.length > 1
			? [
					{
						key: 'anno',
						label: m.pay_filter_year(),
						icon: CalendarIcon,
						kind: 'select' as const,
						options: years.map((y) => ({ value: y, label: y }))
					}
				]
			: [])
	]);
	const filter = $derived(page.url.searchParams.get('addebiti') || 'all');
	const year = $derived(page.url.searchParams.get('anno') ?? '');
	// gli annullati restano nascosti finché non si chiedono (o si filtra proprio su di loro)
	const showCancelled = $derived(
		page.url.searchParams.get('annullati') === '1' || filter === 'cancelled'
	);
	const showVoided = $derived(page.url.searchParams.get('incassi_annullati') === '1');
	function toggleParam(key: string, on: boolean) {
		const next = writeFilter(
			page.url.searchParams,
			{ key, label: '', kind: 'bool' },
			on ? ['1'] : []
		);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		return goto(`${page.url.pathname}?${next}`, { reset: false, replace: true });
	}
	const shown = $derived(
		rows.filter(
			(r) =>
				(!year || r.year === year) &&
				(showCancelled || r.status !== 'cancelled') &&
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
		cancelled: m.pay_status_cancelled,
		free: m.booking_free
	};
	const statusVariant = (s: Status): State['variant'] =>
		s === 'overdue' ? 'destructive' : s === 'paid' || s === 'free' ? 'secondary' : 'outline';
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
	const methodsOf = (r: Row) => [...new Set(r.valid.map((p) => methodLabel(p.method)))].join(', ');
	const sourceOf = (c: Schemas['Charge']) =>
		[
			c.offer_name ?? sources[c.source]?.() ?? c.source,
			c.revenue_name,
			c.adjustments_cents !== 0
				? m.charges_adjusted({
						list: money(c.list_amount_cents),
						adjustments: money(c.adjustments_cents)
					})
				: null
		]
			.filter(Boolean)
			.join(' · ');

	// le due tabelle, nella forma comune: addebiti (cosa si deve) e incassi (cosa è arrivato)
	const chargeRows = $derived(
		shown.map((r): MoneyRow<Row> => ({
			key: r.charge.id,
			item: r,
			date: r.due,
			title: r.charge.description,
			subtitle: sourceOf(r.charge),
			method: methodsOf(r),
			state: { label: statusLabel[r.status](), variant: statusVariant(r.status) },
			amount: r.amount,
			muted: r.status === 'cancelled'
		}))
	);
	const chargeName = $derived(
		new Map(charges.flatMap((c) => c.installments.map((i) => [i.id, c.description] as const)))
	);
	const paymentTitle = (p: Schemas['PersonPayment']) =>
		[...new Set(p.allocations.map((a) => chargeName.get(a.installment_id)).filter(Boolean))].join(
			', '
		) || (p.available_cents > 0 ? m.pay_free_amount() : m.ledger_source_payment());
	const paymentRows = $derived(
		payments
			.filter((p) => showVoided || !voided(p))
			.map((p): MoneyRow<Schemas['PersonPayment']> => ({
				key: p.id,
				item: p,
				date: p.received_on ?? p.created_at,
				title: paymentTitle(p),
				subtitle: [
					p.payer_name,
					p.provider ? (providers[p.provider] ?? p.provider) : null,
					p.fee_cents ? m.payments_fee({ amount: money(p.fee_cents) }) : null,
					p.void_reason,
					p.note
				]
					.filter(Boolean)
					.join(' · '),
				method: methodLabel(p.method),
				state: paymentState(p),
				receipt: p.receipt_id
					? { number: p.receipt_number ?? '', href: `/api/fiscal-documents/${p.receipt_id}/pdf` }
					: null,
				amount: p.amount_cents,
				muted: !!p.void_reason || p.status !== 'succeeded'
			}))
	);

	// azioni massive: sulle righe spuntate, con il riepilogo prima e l'esito per riga dopo
	let pickedCharges = $state<string[]>([]);
	let pickedPayments = $state<string[]>([]);
	type Bulk = {
		title: string;
		action: string;
		destructive?: boolean;
		reason?: boolean;
		items: BulkItem[];
		run: (key: string, reason: string) => Promise<unknown>;
	};
	let bulk = $state<Bulk | null>(null);
	let bulkOpen = $state(false);
	const startBulk = (b: Bulk) => ((bulk = b), (bulkOpen = true));
	const chosenPayments = $derived(payments.filter((p) => pickedPayments.includes(p.id)));
	const paymentLabel = (p: Schemas['PersonPayment']) =>
		`${p.received_on ? day(p.received_on) : ''} · ${paymentTitle(p)} · ${money(p.amount_cents)}`;
	function bulkVoid() {
		startBulk({
			title: m.bulk_void_title(),
			action: m.void_action(),
			destructive: true,
			reason: true,
			items: chosenPayments.map((p) => ({
				key: p.id,
				label: paymentLabel(p),
				skip: p.can_void ? undefined : m.money_void_blocked()
			})),
			run: (id, reason) =>
				api(`/payments/${id}/void`, {
					method: 'POST',
					body: { reason } satisfies Schemas['VoidInput']
				})
		});
	}
	function bulkReverse() {
		startBulk({
			title: m.bulk_reverse_title(),
			action: m.credit_note_action(),
			destructive: true,
			reason: true,
			items: chosenPayments.map((p) => ({
				key: p.receipt_id ?? p.id,
				label: paymentLabel(p),
				skip: !p.receipt_id
					? m.bulk_no_receipt()
					: p.reversed_cents >= p.amount_cents
						? m.pay_status_reversed()
						: undefined
			})),
			run: (receipt, reason) =>
				api(`/fiscal-documents/${receipt}/credit-note`, {
					method: 'POST',
					body: { reason, amount_cents: null } satisfies Schemas['CreditNoteInput']
				})
		});
	}
	const receiptIds = $derived(chosenPayments.flatMap((p) => (p.receipt_id ? [p.receipt_id] : [])));
	function exportPayments() {
		downloadCsv('incassi.csv', [
			[
				m.pay_col_date(),
				m.pay_col_description(),
				m.payments_payer(),
				m.pay_col_method(),
				m.pay_col_status(),
				m.pay_col_receipt(),
				m.pay_col_amount()
			],
			...chosenPayments.map((p) => [
				p.received_on ?? '',
				paymentTitle(p),
				p.payer_name ?? '',
				methodLabel(p.method),
				paymentState(p).label,
				p.receipt_number ?? '',
				euros(p.amount_cents)
			])
		]);
	}
	const chosenCharges = $derived(rows.filter((r) => pickedCharges.includes(r.charge.id)));
	function bulkCancelCharges() {
		startBulk({
			title: m.bulk_cancel_charges_title(),
			action: m.charge_cancel(),
			destructive: true,
			reason: true,
			items: chosenCharges.map((r) => ({
				key: r.charge.id,
				label: `${r.charge.description} · ${money(r.amount)}`,
				skip: cancelBlocked(r)
			})),
			run: (id, reason) =>
				api(`/charges/${id}/cancellation`, {
					method: 'POST',
					body: { reason } satisfies Schemas['ChargeCancellationInput']
				})
		});
	}
	function exportCharges() {
		downloadCsv('addebiti.csv', [
			[
				m.pay_col_due(),
				m.pay_col_description(),
				m.pay_col_status(),
				m.pay_col_amount(),
				m.pay_col_paid(),
				m.pay_col_left()
			],
			...chosenCharges.map((r) => [
				r.due ?? '',
				r.charge.description,
				statusLabel[r.status](),
				euros(r.amount),
				euros(r.paid),
				euros(r.left)
			])
		]);
	}

	let dialog = $state(false);
	let picked = $state<string[]>([]);
	let form = $state({
		payer: '',
		method: 'cash',
		euros: 0,
		on: today,
		note: '',
		receipt: true,
		email: true
	});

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
	const startCharge = () => (chargeOpen = true);

	// il dovuto cambiato a mano: importo nuovo, sconto o gratis, col motivo
	let amountOf = $state<Row | null>(null);
	let amountKind = $state<AmountKind>('modification');
	let amountOpen = $state(false);
	const changeAmount = (r: Row, kind: AmountKind) => (
		(amountOf = r),
		(amountKind = kind),
		(amountOpen = true)
	);

	// annullo di un addebito a mano senza incassi
	let cancelling = $state<Schemas['Charge'] | null>(null);
	let cancelOpen = $state(false);
	let cancelReason = $state('');
	const cancelCharge = () =>
		api(`/charges/${cancelling?.id}/cancellation`, {
			method: 'POST',
			body: { reason: cancelReason } satisfies Schemas['ChargeCancellationInput']
		});
	// da dove viene un addebito: dove si apre e da dove si chiude. L'API dà l'offerta ma non l'id
	// dell'origine, perciò si apre la sezione della scheda che la elenca.
	type Origin = { href?: string; open: string; reason: string };
	const tabOf = (section: string) =>
		organization
			? undefined
			: `${resolve('/(app)/persone/[id]', { id: person })}?sezione=${section}`;
	function origin(c: Schemas['Charge']): Origin | null {
		switch (c.source) {
			case 'enrollment':
				return {
					href: tabOf('attivita'),
					open: m.charge_open_enrollments(),
					reason: m.charge_cancel_from_enrollment()
				};
			case 'booking':
			case 'ticket':
				return {
					href: tabOf('prenotazioni'),
					open: m.charge_open_bookings(),
					reason: m.charge_cancel_from_booking()
				};
			case 'loan':
				return {
					href: tabOf('inventario'),
					open: m.charge_open_loans(),
					reason: m.charge_cancel_from_loan()
				};
			case 'practice':
				return {
					href: resolve('/(app)/pratiche'),
					open: m.charge_open_practices(),
					reason: m.charge_cancel_from_practice()
				};
			default:
				return null;
		}
	}
	/** Perché l'addebito non si annulla da qui; niente se si annulla (a mano, mora, importato, senza incassi). */
	function cancelBlocked(r: Row): string | undefined {
		if (r.status === 'cancelled') return m.pay_status_cancelled();
		const o = origin(r.charge);
		if (o) return o.reason;
		if (r.paid > 0) return m.charge_cancel_paid();
		return undefined;
	}
	const receiptsOf = (r: Row) => r.valid.filter((p) => p.receipt_id);
	// gli incassi annullati si vedono solo con «Mostra annullati» degli incassi
	const seen = (r: Row) => (showVoided ? r.payments : r.valid);
	const seePayments = () =>
		document.getElementById('incassi')?.scrollIntoView({ behavior: 'smooth', block: 'start' });

	const pickedLeft = $derived(
		open.filter((i) => picked.includes(i.id)).reduce((s, i) => s + i.left, 0)
	);

	function start(chosen?: string[]) {
		// proposte: le rate degli addebiti scelti, oppure le scadute e la prossima
		const next = open.find((i) => i.due_date >= today);
		picked = chosen?.length
			? open.filter((i) => chosen.includes(i.charge)).map((i) => i.id)
			: open.filter((i) => i.due_date < today || i.id === next?.id).map((i) => i.id);
		form = {
			payer: payers[0]?.id ?? person,
			method: 'cash',
			euros: 0,
			on: today,
			note: '',
			receipt: true,
			email: true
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

	// l'ente paga da sé (ma può pagare anche una persona per lui)
	const entityPays = $derived(organization && form.payer === person);

	// pagamento online: nasce in attesa, il link va a chi paga
	let link = $state<(Schemas['Checkout'] & { emailed: boolean }) | null>(null);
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
				}).then((c) => (link = { ...c, emailed: form.email }))
			: api('/payments', {
					method: 'POST',
					body: {
						payer_person_id: form.method === 'voucher' || entityPays ? null : form.payer,
						payer_organization_id:
							form.method === 'voucher' ? (voucherOrg?.value ?? null) : entityPays ? person : null,
						method: form.method,
						amount_cents: Math.round(form.euros * 100),
						received_on: form.on,
						note: form.note || null,
						installment_ids: picked,
						issue_receipt: form.receipt
					} satisfies Schemas['PaymentInput']
				});
</script>

{#snippet chargeMenu(row: MoneyRow<Row>)}
	{@const r = row.item}
	{@const o = origin(r.charge)}
	{@const blocked = cancelBlocked(r)}
	<!-- un menu senza voci non si mostra (es. addebito a mano annullato) -->
	{#if o?.href || r.charge.offer_id || r.left > 0 || seen(r).length > 0 || r.status !== 'cancelled'}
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
				{#if o?.href}
					<DropdownMenu.Item>
						{#snippet child({ props })}
							<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
							<a {...props} href={o.href}>{o.open}</a>
						{/snippet}
					</DropdownMenu.Item>
				{/if}
				{#if r.charge.offer_id}
					<DropdownMenu.Item>
						{#snippet child({ props })}
							<a {...props} href={resolve('/(app)/offerte/[id]', { id: r.charge.offer_id! })}
								>{m.money_open_offer({ name: r.charge.offer_name ?? '' })}</a
							>
						{/snippet}
					</DropdownMenu.Item>
				{/if}
				{#if r.left > 0}
					<DropdownMenu.Item onSelect={() => start([r.charge.id])}>
						<BanknoteIcon />{m.pay_record_for()}
					</DropdownMenu.Item>
				{/if}
				{#each receiptsOf(r) as p (p.id)}
					<DropdownMenu.Item>
						{#snippet child({ props })}
							<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- PDF dell'API -->
							<a {...props} href="/api/fiscal-documents/{p.receipt_id}/pdf" download>
								<FileDownIcon />{m.pay_receipt_download({ number: p.receipt_number ?? '' })}
							</a>
						{/snippet}
					</DropdownMenu.Item>
				{/each}
				{#if seen(r).length > 0}
					<DropdownMenu.Item onSelect={seePayments}>{m.charge_see_payments()}</DropdownMenu.Item>
				{/if}
				{#if r.status !== 'cancelled'}
					<DropdownMenu.Separator />
					<DropdownMenu.Item onSelect={() => changeAmount(r, 'modification')}>
						{m.charge_amount_change()}
					</DropdownMenu.Item>
					{#if r.amount > 0}
						<DropdownMenu.Item onSelect={() => changeAmount(r, 'discount')}>
							{m.charge_amount_discount()}
						</DropdownMenu.Item>
						<DropdownMenu.Item onSelect={() => changeAmount(r, 'write_off')}>
							{m.charge_amount_free()}
						</DropdownMenu.Item>
					{/if}
					{#if blocked}
						<BlockedItem label={m.charge_cancel()} reason={blocked} />
					{:else}
						<DropdownMenu.Item
							variant="destructive"
							onSelect={() => ((cancelling = r.charge), (cancelReason = ''), (cancelOpen = true))}
						>
							{m.charge_cancel()}
						</DropdownMenu.Item>
					{/if}
				{/if}
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	{/if}
{/snippet}

{#snippet chargeDetails(row: MoneyRow<Row>)}
	{@const r = row.item}
	<ul class="flex flex-col divide-y rounded-md border bg-card">
		{#if r.live.length > 1}
			{#each r.live as i, n (i.id)}
				<li class="flex items-center justify-between gap-2 px-3 py-1.5">
					<span>{m.pay_installment({ seq: n + 1 })} · {day(i.due_date)}</span>
					<span class="tabular-nums"
						>{money(Math.min(i.paid_cents, i.amount_cents))} / {money(i.amount_cents)}</span
					>
				</li>
			{/each}
		{/if}
		{#each seen(r) as p (p.id)}
			<li class="flex items-center gap-2 px-3 py-1">
				<span class="min-w-0 flex-1 text-muted-foreground">
					{p.received_on ? day(p.received_on) : ''} · {methodLabel(p.method)}
					{#if p.payer_name}· {p.payer_name}{/if}
					{#if p.receipt_number}· {p.receipt_number}{/if}
				</span>
				<span class="tabular-nums">{money(p.share)}</span>
				{#if actions}<PaymentMenu payment={p} {actions} label={paymentLabel(p)} />{/if}
			</li>
		{/each}
	</ul>
{/snippet}

{#snippet cancelledToggle(id: string, key: string, on: boolean)}
	<div class="flex items-center gap-2">
		<Switch {id} checked={on} onCheckedChange={(v) => toggleParam(key, v)} />
		<Label for={id} class="font-normal whitespace-nowrap">{m.charges_show_cancelled()}</Label>
	</div>
{/snippet}

{#snippet paid(row: MoneyRow<Row>)}{money(row.item.paid)}{/snippet}
{#snippet left(row: MoneyRow<Row>)}<span class="font-medium">{money(row.item.left)}</span>{/snippet}

{#snippet paymentMenu(row: MoneyRow<Schemas['PersonPayment']>)}
	{#if actions}<PaymentMenu payment={row.item} {actions} label={paymentLabel(row.item)} />{/if}
{/snippet}

<!-- i totali in cima, poi addebiti e incassi in due card: le azioni del denaro nell'intestazione degli addebiti -->
<div class="flex flex-col gap-4">
	{#if charges.length > 0}
		<dl class={['grid grid-cols-2 gap-3', organization ? 'sm:grid-cols-3' : 'sm:grid-cols-4']}>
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
			{#if !organization}
				<div class="rounded-xl border bg-card p-3">
					<dt class="text-xs text-muted-foreground">{m.pay_sum_credit()}</dt>
					<dd class="text-lg font-semibold tabular-nums">{money(creditTotal)}</dd>
				</div>
			{/if}
		</dl>
	{/if}

	{#if link}
		<Alert.Root>
			<Alert.Title
				>{link.emailed
					? m.online_link_emailed({ amount: money(link.amount_cents) })
					: m.online_link({ amount: money(link.amount_cents) })}</Alert.Title
			>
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

	<PageSection bare title={m.money_charges()}>
		{#snippet action()}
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
			{#if !organization}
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
			{/if}
		{/snippet}
		{#if charges.length === 0 && payments.length === 0}
			<EmptyState title={m.pay_empty_title()} />
		{:else}
			<FilterBar fields={yearFields} search={false}>
				{#snippet actions()}
					{@render cancelledToggle('charges-cancelled', 'annullati', showCancelled)}
				{/snippet}
			</FilterBar>
			<MoneyTable
				rows={chargeRows}
				label={m.money_charges()}
				bind:selected={pickedCharges}
				extras={[
					{
						label: m.pay_col_paid(),
						cell: paid,
						right: true,
						from: 'lg',
						total: money(totals.paid)
					},
					{ label: m.pay_col_left(), cell: left, right: true, total: money(totals.left) }
				]}
				menu={chargeMenu}
				details={chargeDetails}
				detailsLabel={m.pay_details()}
				hasDetails={(r) => r.item.live.length > 1 || seen(r.item).length > 0}
				total={totals.amount}
				empty={{ title: m.money_no_charges() }}
				filtered={charges.length > 0}
				onclear={() => clearFilters(yearFields, ['annullati'])}
			/>
		{/if}
	</PageSection>

	{#if charges.length > 0 || payments.length > 0}
		<!-- «Vedi gli incassi» di un addebito porta qui, sotto l'intestazione fissa -->
		<div id="incassi" class="scroll-mt-28">
			<PageSection bare title={m.money_payments()}>
				{#snippet description()}{m.money_payments_hint()}{/snippet}
				{#snippet action()}
					{@render cancelledToggle('payments-cancelled', 'incassi_annullati', showVoided)}
				{/snippet}
				<MoneyTable
					rows={paymentRows}
					label={m.money_payments()}
					receipt
					bind:selected={pickedPayments}
					menu={paymentMenu}
					empty={{ title: m.money_no_payments() }}
				/>
			</PageSection>
		</div>
	{/if}
</div>

<SelectionBar
	count={pickedCharges.length}
	label={m.money_selected({ count: pickedCharges.length })}
	onclear={() => (pickedCharges = [])}
>
	{#if chosenCharges.some((r) => r.left > 0)}
		<Button size="sm" onclick={() => start(pickedCharges)}>{m.pay_record_for()}</Button>
	{/if}
	<Button size="sm" variant="outline" onclick={exportCharges}>{m.money_export()}</Button>
	<Button size="sm" variant="destructive" onclick={bulkCancelCharges}>{m.charge_cancel()}</Button>
</SelectionBar>

<SelectionBar
	count={pickedPayments.length}
	label={m.money_selected({ count: pickedPayments.length })}
	onclear={() => (pickedPayments = [])}
>
	{#if receiptIds.length}
		<Button
			size="sm"
			variant="outline"
			href="/api/fiscal-documents/archive?ids={receiptIds.join(',')}"
			download>{m.money_download_receipts({ count: receiptIds.length })}</Button
		>
	{/if}
	<Button size="sm" variant="outline" onclick={exportPayments}>{m.money_export()}</Button>
	<DropdownMenu.Root>
		<DropdownMenu.Trigger>
			{#snippet child({ props })}
				<Button {...props} size="sm" variant="outline">{m.bulk_more()}</Button>
			{/snippet}
		</DropdownMenu.Trigger>
		<DropdownMenu.Content align="end">
			<DropdownMenu.Item variant="destructive" onSelect={bulkReverse}
				>{m.credit_note_action()}</DropdownMenu.Item
			>
			<DropdownMenu.Item variant="destructive" onSelect={bulkVoid}
				>{m.void_action()}</DropdownMenu.Item
			>
		</DropdownMenu.Content>
	</DropdownMenu.Root>
</SelectionBar>

<PaymentActions bind:this={actions} />
{#if bulk}
	<BulkDialog
		bind:open={bulkOpen}
		title={bulk.title}
		actionLabel={bulk.action}
		destructive={bulk.destructive}
		reason={bulk.reason}
		items={bulk.items}
		run={bulk.run}
		ondone={() => ((pickedCharges = []), (pickedPayments = []))}
	/>
{/if}

<ChargeDialog bind:open={chargeOpen} {person} {organization} />
<ChargeAmountDialog
	bind:open={amountOpen}
	charge={amountOf?.charge ?? null}
	amount={amountOf?.amount ?? 0}
	kind={amountKind}
/>

<FormDialog
	bind:open={cancelOpen}
	destructive
	title={m.charge_cancel_title({ name: cancelling?.description ?? '' })}
	description={m.charge_cancel_hint()}
	submitLabel={m.charge_cancel()}
	onsubmit={cancelCharge}
>
	<Field.Field>
		<Field.FieldLabel for="cancel-reason">{m.members_reason()}</Field.FieldLabel>
		<Input id="cancel-reason" required maxlength={200} bind:value={cancelReason} />
	</Field.Field>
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
						label: methodLabel(method)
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
