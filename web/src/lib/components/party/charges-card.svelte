<script lang="ts">
	import { today as localDay } from '#lib/format.js';
	import BanknoteIcon from '@lucide/svelte/icons/banknote';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import CreditCardIcon from '@lucide/svelte/icons/credit-card';
	import { resolve } from '$app/paths';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import ChargeDialog from '#lib/components/accounting/charge-dialog.svelte';
	import InstallmentAmountsDialog from '#lib/components/accounting/installment-amounts-dialog.svelte';
	import InstallmentDatesDialog from '#lib/components/accounting/installment-dates-dialog.svelte';
	import ChargeAmountDialog, {
		type AmountKind
	} from '#lib/components/accounting/charge-amount-dialog.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import { type FilterField, clearFilters, filtering, passes, writeFilter } from '#lib/filters.js';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import BlockedItem from '#lib/components/app/blocked-item.svelte';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import { Label } from '#lib/components/ui/label/index.js';
	import MoneyTable, { type MoneyRow } from '#lib/components/accounting/money-table.svelte';
	import PaymentActions from '#lib/components/accounting/payment-actions.svelte';
	import PaymentMenu from '#lib/components/accounting/payment-menu.svelte';
	import MovementEditDialog from '#lib/components/accounting/movement-edit-dialog.svelte';
	import { toast } from '#lib/toast.svelte.js';
	import BulkDialog, { type BulkItem } from '#lib/components/accounting/bulk-dialog.svelte';
	import DocumentsPdf from '#lib/components/app/documents-pdf.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { day, methodLabel, paymentState, type State } from '#lib/movements.js';
	import { downloadCsv, euros } from '#lib/csv.js';
	import { api, errorText, type Schemas } from '#lib/api.js';
	import ChargeCancelDialog from './charge-cancel-dialog.svelte';
	import DonationDialog from './donation-dialog.svelte';
	import PaymentDialog, { type CheckoutLink, type OpenInstallment } from './payment-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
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
		paypal: m.payment_method_paypal,
		credit: m.payment_method_credit,
		voucher: m.payment_method_voucher,
		other: m.payment_method_other
	};
	// la piattaforma dell'incasso online (`payment.provider`)
	const providers: Record<string, string> = {
		stripe: 'Stripe',
		paypal: 'PayPal',
		fake: m.payments_provider_fake()
	};
	const creditTotal = $derived(credit.reduce((s, c) => s + c.balance_cents, 0));

	let actions = $state<PaymentActions>();

	// correggere un incasso (data, importo, metodo, conto, chi paga, nota) come in prima nota
	let editing = $state<Schemas['Movement'] | null>(null);
	let editOpen = $state(false);
	let editAccounts = $state<Schemas['CashAccount'][]>([]);
	const editable = (p: Schemas['PersonPayment']) =>
		p.status === 'succeeded' && !p.void_reason && p.method !== 'credit';
	async function startEdit(p: Schemas['PersonPayment']) {
		try {
			const [movements, accounts] = await Promise.all([
				api<Schemas['MovementPage']>(`/movements?source=payment&source_id=${p.id}`).then(
					(r) => r.items
				),
				api<Schemas['CashAccounts']>('/cash-accounts')
			]);
			if (movements.length === 0) return;
			editAccounts = accounts.accounts.filter((a) => a.active);
			editing = movements[0];
			editOpen = true;
		} catch (err) {
			toast(errorText(err));
		}
	}
	const ledgerHref = (p: Schemas['PersonPayment']) =>
		resolve('/(app)/contabilita/movimento/[source]/[id]', { source: 'payment', id: p.id });

	// rate ancora da pagare, dalla più vecchia
	const open = $derived(
		charges
			.filter((c) => !c.cancelled)
			.flatMap((c) =>
				c.installments
					.filter((i) => !i.cancelled && i.paid_cents < i.amount_cents)
					.map((i): OpenInstallment => ({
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
	const yearField = (key: string, years: string[]): FilterField[] =>
		years.length > 1
			? [
					{
						key,
						label: m.pay_filter_year(),
						icon: CalendarIcon,
						kind: 'select',
						options: years.map((y) => ({ value: y, label: y }))
					}
				]
			: [];
	const chargeFields = $derived([statusField, ...yearField('anno', years)]);
	const filter = $derived(page.url.searchParams.get('addebiti') || 'all');
	const year = $derived(page.url.searchParams.get('anno') ?? '');
	// gli annullati restano nascosti finché non si chiedono (o si filtra proprio su di loro)
	const showCancelled = $derived(
		page.url.searchParams.get('annullati') === '1' || filter === 'cancelled'
	);
	const paymentStatus = $derived(page.url.searchParams.get('incassi_stato'));
	const showVoided = $derived(
		page.url.searchParams.get('incassi_annullati') === '1' || paymentStatus === 'cancelled'
	);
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
	const paymentDay = (p: Schemas['PersonPayment']) => p.received_on ?? p.created_at;
	const paymentFields = $derived<FilterField[]>([
		{
			key: 'incassi_stato',
			label: m.pay_col_status(),
			icon: CircleDotIcon,
			kind: 'select',
			options: [
				{ value: 'succeeded', label: m.pay_status_received() },
				{ value: 'pending', label: m.payment_status_pending() },
				{ value: 'failed', label: m.payment_status_failed() },
				{ value: 'cancelled', label: m.pay_status_cancelled() }
			]
		},
		{
			key: 'incassi_metodo',
			label: m.pay_col_method(),
			icon: CreditCardIcon,
			kind: 'select',
			options: [...new Set(payments.map((p) => p.method))].map((value) => ({
				value,
				label: methodLabel(value)
			}))
		},
		...yearField(
			'incassi_anno',
			[...new Set(payments.map((p) => paymentDay(p).slice(0, 4)))].sort().reverse()
		)
	]);
	const paymentRows = $derived(
		payments
			.filter(
				(p) =>
					(showVoided || !voided(p)) &&
					passes(paymentStatus, voided(p) ? 'cancelled' : p.status) &&
					passes(page.url.searchParams.get('incassi_metodo'), p.method) &&
					passes(page.url.searchParams.get('incassi_anno'), paymentDay(p).slice(0, 4))
			)
			.map((p): MoneyRow<Schemas['PersonPayment']> => ({
				key: p.id,
				item: p,
				date: paymentDay(p),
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
	// cambiando i filtri la selezione riparte: un'azione in blocco non tocca righe nascoste
	const chargeKeys = $derived(chargeRows.map((r) => r.key).join());
	const paymentKeys = $derived(paymentRows.map((r) => r.key).join());
	$effect.pre(() => {
		void chargeKeys;
		pickedCharges = [];
	});
	$effect.pre(() => {
		void paymentKeys;
		pickedPayments = [];
	});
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

	// «Registra incasso»: le rate proposte le sceglie il dialogo, dagli addebiti indicati
	let payOpen = $state(false);
	let payChosen = $state<string[] | undefined>();
	function start(chosen?: string[]) {
		payChosen = chosen;
		payOpen = true;
	}
	// erogazione liberale della persona
	let donateOpen = $state(false);
	const startDonation = () => (donateOpen = true);

	// addebito a mano, fuori da un'offerta (un libro, un rimborso spese): poi si incassa come gli altri
	let chargeOpen = $state(false);
	const startCharge = () => (chargeOpen = true);

	// il dovuto cambiato a mano: importo nuovo, sconto o gratis, col motivo
	let amountOf = $state<Row | null>(null);
	let amountKind = $state<AmountKind>('modification');
	let amountOpen = $state(false);
	let datesOf = $state<Schemas['Charge'] | null>(null);
	let datesOpen = $state(false);
	let amountsOf = $state<Schemas['Charge'] | null>(null);
	let amountsOpen = $state(false);
	const changeAmount = (r: Row, kind: AmountKind) => (
		(amountOf = r),
		(amountKind = kind),
		(amountOpen = true)
	);

	// annullo di un addebito a mano senza incassi
	let cancelling = $state<Schemas['Charge'] | null>(null);
	let cancelOpen = $state(false);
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

	// pagamento online: nasce in attesa, il link va a chi paga
	let link = $state<CheckoutLink | null>(null);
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
					<DropdownMenu.Item onSelect={() => ((datesOf = r.charge), (datesOpen = true))}>
						{m.charge_due_dates()}
					</DropdownMenu.Item>
					{#if r.charge.installments.filter((i) => !i.cancelled && !i.late_fee).length > 1}
						<DropdownMenu.Item onSelect={() => ((amountsOf = r.charge), (amountsOpen = true))}>
							{m.charge_installment_amounts()}
						</DropdownMenu.Item>
					{/if}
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
							onSelect={() => ((cancelling = r.charge), (cancelOpen = true))}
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
				{#if actions}<PaymentMenu payment={p} {actions} label={paymentLabel(p)}
						>{@render fixItems(p)}</PaymentMenu
					>{/if}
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
	{#if actions}<PaymentMenu payment={row.item} {actions} label={paymentLabel(row.item)}
			>{@render fixItems(row.item)}</PaymentMenu
		>{/if}
{/snippet}

<!-- in cima al menu ⋯ dell'incasso: correggerlo qui, o aprirlo in prima nota -->
{#snippet fixItems(p: Schemas['PersonPayment'])}
	{#if editable(p)}
		<DropdownMenu.Item onSelect={() => startEdit(p)}>{m.ledger_edit()}</DropdownMenu.Item>
	{/if}
	<DropdownMenu.Item>
		{#snippet child({ props })}
			<a {...props} href={ledgerHref(p)}>{m.pay_open_in_ledger()}</a>
		{/snippet}
	</DropdownMenu.Item>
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
			<FilterBar fields={chargeFields} search={false}>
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
				onclear={() => clearFilters(chargeFields, ['annullati'])}
				sorting="local"
				defaultSort="-data"
			/>
		{/if}
	</PageSection>

	{#if charges.length > 0 || payments.length > 0}
		<!-- «Vedi gli incassi» di un addebito porta qui, sotto l'intestazione fissa -->
		<div id="incassi" class="scroll-mt-28">
			<PageSection bare title={m.money_payments()}>
				{#snippet description()}{m.money_payments_hint()}{/snippet}
				<FilterBar fields={paymentFields} search={false}>
					{#snippet actions()}
						{@render cancelledToggle('payments-cancelled', 'incassi_annullati', showVoided)}
					{/snippet}
				</FilterBar>
				<MoneyTable
					rows={paymentRows}
					label={m.money_payments()}
					receipt
					bind:selected={pickedPayments}
					menu={paymentMenu}
					empty={{ title: m.money_no_payments() }}
					filtered={filtering(page.url.searchParams, paymentFields)}
					onclear={() => clearFilters(paymentFields)}
					sorting="local"
					sortParam="ordine_incassi"
					defaultSort="-data"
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
	<DocumentsPdf items={pickedPayments.map((id) => ({ kind: 'payment', id }))} />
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
<MovementEditDialog bind:open={editOpen} movement={editing} accounts={editAccounts} />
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

<ChargeCancelDialog bind:open={cancelOpen} charge={cancelling} />

<InstallmentDatesDialog bind:open={datesOpen} charge={datesOf} />
<InstallmentAmountsDialog bind:open={amountsOpen} charge={amountsOf} />

<DonationDialog bind:open={donateOpen} {person} />

<PaymentDialog
	bind:open={payOpen}
	{person}
	{organization}
	installments={open}
	{payers}
	{methods}
	chosen={payChosen}
	onlink={(l) => (link = l)}
/>
