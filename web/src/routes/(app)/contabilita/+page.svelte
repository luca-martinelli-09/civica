<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { untrack } from 'svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import { allPages, filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import Pagination from '#lib/components/app/pagination.svelte';
	import { page } from '$app/state';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import DocumentsPdf from '#lib/components/app/documents-pdf.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import CostCenterDialog from '#lib/components/accounting/cost-center-dialog.svelte';
	import TagDialog from '#lib/components/accounting/tag-dialog.svelte';
	import TransferDialog from '#lib/components/accounting/transfer-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import MoneyTable, { type MoneyRow } from '#lib/components/accounting/money-table.svelte';
	import PaymentActions from '#lib/components/accounting/payment-actions.svelte';
	import PaymentMenu from '#lib/components/accounting/payment-menu.svelte';
	import BulkDialog, { type BulkItem } from '#lib/components/accounting/bulk-dialog.svelte';
	import {
		editable,
		editableFields,
		elsewhere,
		methodLabel,
		paymentState,
		sources
	} from '#lib/movements.js';
	import { downloadCsv, euros } from '#lib/csv.js';
	import { date, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import ChargeDialog from '#lib/components/accounting/charge-dialog.svelte';
	import EntryDialog from '#lib/components/accounting/entry-dialog.svelte';
	import MovementDeleteDialog from '#lib/components/accounting/movement-delete-dialog.svelte';
	import MovementEditDialog from '#lib/components/accounting/movement-edit-dialog.svelte';
	import { impactOf } from '#lib/components/accounting/movement-impact.svelte';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import ArrowDownUpIcon from '@lucide/svelte/icons/arrow-down-up';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CreditCardIcon from '@lucide/svelte/icons/credit-card';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import FolderIcon from '@lucide/svelte/icons/folder';
	import LandmarkIcon from '@lucide/svelte/icons/landmark';
	import LinkIcon from '@lucide/svelte/icons/link';
	import ReceiptIcon from '@lucide/svelte/icons/receipt';
	import ShapesIcon from '@lucide/svelte/icons/shapes';
	import TagIcon from '@lucide/svelte/icons/tag';
	import TargetIcon from '@lucide/svelte/icons/target';
	import UserIcon from '@lucide/svelte/icons/user';
	import AccountsCard from './accounts-card.svelte';
	import type { PageProps } from './$types';

	/** Prima nota per cassa: saldi dei conti, movimenti con tag e centri di costo, Excel. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);

	const failed = (e: unknown) =>
		(error =
			e instanceof ApiError
				? [e.message, e.detail].filter(Boolean).join(' · ')
				: m.error_internal());
	const active = $derived(data.accounts.accounts.filter((a) => a.active));
	const openCenters = $derived(data.centers.filter((c) => !c.closed_on));
	const attached = $derived(
		new Set(data.expenses.filter((e) => e.has_attachment).map((e) => e.id))
	);

	// come si è pagato: incassi e rimborsi (spese ed entrate stanno sul loro conto)
	const methods: Record<string, () => string> = {
		cash: m.ledger_method_cash,
		bank_transfer: m.ledger_method_bank_transfer,
		pos: m.ledger_method_pos,
		card: m.ledger_method_card,
		paypal: m.payment_method_paypal,
		check: m.ledger_method_check,
		voucher: m.ledger_method_voucher,
		other: m.ledger_method_other
	};
	const year = new Date().getFullYear();
	const group = {
		movement: m.lc_group_movement(),
		classification: m.lc_group_classification(),
		subject: m.lc_group_subject(),
		links: m.lc_group_links()
	};
	// i soggetti di tutti i movimenti filtrati (l'API li dà con la pagina)
	const subjects = $derived(data.movements.subjects.map((s) => ({ value: s.id, label: s.name })));
	const filterFields = $derived<FilterField[]>([
		{
			key: 'periodo',
			label: m.ledger_period(),
			icon: CalendarIcon,
			group: group.movement,
			kind: 'date-range',
			params: ['dal', 'al'],
			fixed: true,
			default: [`${year}-01-01`, `${year}-12-31`]
		},
		{
			key: 'verso',
			label: m.ledger_direction(),
			icon: ArrowDownUpIcon,
			group: group.movement,
			kind: 'select',
			options: [
				{ value: 'in', label: m.ledger_in() },
				{ value: 'out', label: m.ledger_out() },
				{ value: 'transfer', label: m.ledger_source_transfer() }
			]
		},
		{
			key: 'tipo',
			label: m.ledger_source(),
			icon: ShapesIcon,
			group: group.movement,
			kind: 'select',
			options: Object.entries(sources).map(([value, label]) => ({ value, label: label() }))
		},
		{
			key: 'conto',
			label: m.ledger_account(),
			icon: LandmarkIcon,
			group: group.movement,
			kind: 'select',
			nullable: true,
			options: data.accounts.accounts.map((a) => ({ value: a.id, label: a.name }))
		},
		{
			key: 'metodo',
			label: m.ledger_method(),
			icon: CreditCardIcon,
			group: group.movement,
			kind: 'select',
			nullable: true,
			options: Object.entries(methods).map(([value, label]) => ({ value, label: label() }))
		},
		...(data.categories.length
			? [
					{
						key: 'categoria',
						label: m.bank_assign_category(),
						icon: FolderIcon,
						group: group.classification,
						kind: 'select' as const,
						nullable: true,
						options: data.categories.map((c) => ({ value: c.code, label: c.name }))
					}
				]
			: []),
		{
			key: 'tag',
			label: m.ledger_tag(),
			icon: TagIcon,
			group: group.classification,
			kind: 'select',
			nullable: true,
			options: data.tags.map((t) => ({ value: t.id, label: t.name }))
		},
		{
			key: 'centro',
			label: m.ledger_cost_center(),
			icon: TargetIcon,
			group: group.classification,
			kind: 'select' as const,
			nullable: true,
			options: data.centers.map((c) => ({ value: c.id, label: c.name }))
		},
		{
			key: 'soggetto',
			label: m.money_col_subject(),
			icon: UserIcon,
			group: group.subject,
			kind: 'select',
			nullable: true,
			options: subjects
		},
		{
			key: 'importo',
			label: m.lc_amount(),
			icon: EuroIcon,
			group: group.subject,
			kind: 'amount-range'
		},
		{
			key: 'abbinato',
			label: m.lc_bank_matched(),
			icon: LinkIcon,
			group: group.links,
			kind: 'bool'
		},
		{
			key: 'documento',
			label: m.lc_has_document(),
			icon: ReceiptIcon,
			group: group.links,
			kind: 'bool'
		}
	]);
	// entrate, uscite e giroconti li filtra l'API (`verso`); i totali sono di tutti i filtrati
	const rows = $derived(data.movements.items);
	const totals = $derived({ in: data.movements.in_cents, out: data.movements.out_cents });
	const key = (mv: Schemas['Movement']) => `${mv.source}:${mv.source_id}`;
	// una riga: un giroconto ha due righe con la stessa origine, su due conti e di segno opposto
	const rowKey = (mv: Schemas['Movement']) =>
		`${key(mv)}:${mv.cash_account_id ?? ''}:${mv.amount_cents}`;

	// classificazione in blocco; le righe scelte restano scelte cambiando pagina
	let selected = $state<string[]>([]);
	// le righe viste (pagine aperte o «Seleziona tutti»), per agire anche su quelle fuori pagina
	let seen = $state<Record<string, Schemas['Movement']>>({});
	$effect.pre(() => {
		const add = Object.fromEntries(rows.map((mv) => [rowKey(mv), mv]));
		seen = { ...untrack(() => seen), ...add };
	});
	// cambiando i filtri la selezione si azzera: «tutti» vuol dire tutti i filtrati
	const filterKey = $derived(data.query);
	$effect.pre(() => {
		void filterKey;
		untrack(() => (selected = []));
	});
	async function selectAll() {
		const all = await allPages<Schemas['Movement']>(`/movements?${data.query}`);
		seen = { ...seen, ...Object.fromEntries(all.map((mv) => [rowKey(mv), mv])) };
		selected = all.map(rowKey);
	}
	let bulkTag = $state('');
	let bulkCenter = $state('');
	const tagName = (id: string) => data.tags.find((t) => t.id === id)?.name ?? '';
	let confirmation = $state<Confirmation | null>(null);
	function classify(action: string, name: string, body: Partial<Schemas['ClassifyInput']>) {
		const movements = [...new Set(selected.map((k) => k.split(':').slice(0, 2).join(':')))].map(
			(k) => {
				const [source, source_id] = k.split(':');
				return { source, source_id };
			}
		);
		confirmation = {
			title: action,
			detail: `${name} · ${m.ledger_selected({ count: movements.length })}`,
			action,
			run: async () => {
				await api('/movements/classification', {
					method: 'POST',
					body: {
						movements,
						add_tag_ids: [],
						remove_tag_ids: [],
						cost_center_id: null,
						clear_cost_center: false,
						...body
					} satisfies Schemas['ClassifyInput']
				});
				selected = [];
			}
		};
	}

	// le righe nella forma comune delle tabelle dei movimenti, con lo stato e la ricevuta dell'incasso
	const paymentOf = $derived(new Map(data.payments.map((p) => [p.id, p])));
	const subjectHref = (mv: Schemas['Movement']) =>
		mv.person_id
			? `${resolve('/(app)/persone/[id]', { id: mv.person_id })}?sezione=pagamenti`
			: undefined;
	const tableRows = $derived(
		rows.map((mv): MoneyRow<Schemas['Movement']> => {
			const p = mv.source === 'payment' ? paymentOf.get(mv.source_id) : undefined;
			return {
				key: rowKey(mv),
				item: mv,
				date: mv.day,
				subject: mv.counterpart ? { name: mv.counterpart, href: subjectHref(mv) } : null,
				title: mv.description || sources[mv.source]?.() || mv.source,
				subtitle: [mv.description ? sources[mv.source]?.() : null, mv.nature, mv.sections]
					.filter(Boolean)
					.join(' · '),
				account: mv.cash_account_name,
				method: methodLabel(mv.method),
				state: p ? paymentState(p) : null,
				receipt: p?.receipt_id
					? { number: p.receipt_number ?? '', href: `/api/fiscal-documents/${p.receipt_id}/pdf` }
					: null,
				amount: mv.amount_cents,
				tone: mv.transfer ? 'muted' : mv.amount_cents < 0 ? 'out' : undefined
			};
		})
	);
	let actions = $state<PaymentActions>();

	// azioni massive: riepilogo prima, esito per riga dopo
	const chosen = $derived(selected.flatMap((k) => (seen[k] ? [seen[k]] : [])));
	const chosenPayments = $derived(
		chosen.flatMap((mv) => {
			const p = mv.source === 'payment' ? paymentOf.get(mv.source_id) : undefined;
			return p ? [p] : [];
		})
	);
	// gli incassi scelti, anche delle altre pagine: la ricevuta la trova il server
	const printable = $derived(
		chosen.flatMap((mv) =>
			mv.source === 'payment' ? [{ kind: 'payment' as const, id: mv.source_id }] : []
		)
	);
	const receiptIds = $derived(chosenPayments.flatMap((p) => (p.receipt_id ? [p.receipt_id] : [])));
	const label = (mv: Schemas['Movement']) =>
		`${date(mv.day)} · ${mv.counterpart ?? mv.description ?? sources[mv.source]?.()} · ${money(mv.amount_cents)}`;
	type Bulk = {
		title: string;
		action: string;
		destructive?: boolean;
		reason?: boolean;
		notes?: string[];
		input?: 'method' | 'day';
		items: BulkItem[];
		run: (key: string, reason: string) => Promise<unknown>;
	};
	let bulk = $state<Bulk | null>(null);
	let bulkOpen = $state(false);
	const startBulk = (b: Bulk) => ((bulk = b), (bulkOpen = true));
	const notPayment = m.bulk_only_payments();
	const asPayment = (mv: Schemas['Movement']) =>
		mv.source === 'payment' ? paymentOf.get(mv.source_id) : undefined;
	let bulkAccount = $state('');
	let bulkMethod = $state('');
	let bulkDay = $state('');
	// un giroconto ha due righe: una sola voce per movimento
	const chosenOnce = $derived([...new Map(chosen.map((mv) => [key(mv), mv])).values()]);
	const staffOnly = (mv: Schemas['Movement']) => elsewhere[mv.source]?.() ?? m.bulk_not_removable();
	/** Correzione in blocco: prima cosa tocca (banca, documenti, addebiti), poi riga per riga. */
	async function bulkEdit(
		b: Omit<Bulk, 'items' | 'run' | 'notes'>,
		skip: (mv: Schemas['Movement']) => string | undefined,
		body: () => Schemas['MovementEdit'] | null,
		removing = false
	) {
		const items = chosenOnce.map((mv) => ({
			key: key(mv),
			label: label(mv),
			skip: editable.has(mv.source) ? skip(mv) : staffOnly(mv)
		}));
		const todo = chosenOnce.filter((mv, i) => !items[i].skip);
		let notes: string[];
		try {
			const impacts = todo.length ? await impactOf(todo) : [];
			const bank = impacts.filter((i) => i.bank_booked_on).length;
			const docs = impacts.filter((i) => i.documents.length).length;
			const charges = impacts.filter((i) => i.charges > 0).length;
			notes = [
				...(bank ? [m.bulk_impact_bank({ count: bank })] : []),
				...(docs ? [m.bulk_impact_documents({ count: docs })] : []),
				...(removing && charges ? [m.bulk_impact_charges({ count: charges })] : [])
			];
		} catch (e) {
			failed(e);
			return;
		}
		startBulk({
			...b,
			notes,
			items,
			run: async (k) => {
				const [source, id] = k.split(':');
				const r = await api<Schemas['MovementImpact']>(`/movements/${source}/${id}`, {
					method: removing ? 'DELETE' : 'PATCH',
					...(removing ? {} : { body: body() })
				});
				return r.bank_booked_on
					? m.movement_unlinked_short({ day: date(r.bank_booked_on) })
					: undefined;
			}
		});
	}
	const bulkAssign = () =>
		bulkEdit(
			{
				title: m.bulk_account_title({
					name: active.find((a) => a.id === bulkAccount)?.name ?? ''
				}),
				action: m.ledger_set_account()
			},
			(mv) =>
				mv.cash_account_id === bulkAccount
					? m.bulk_same_value()
					: editableFields[mv.source].account
						? undefined
						: m.bulk_no_account(),
			() => ({ cash_account_id: bulkAccount })
		);
	const bulkMethodChange = () => (
		(bulkMethod = chosen.flatMap((mv) => editableFields[mv.source]?.methods ?? [])[0] ?? ''),
		bulkEdit(
			{ title: m.bulk_method_title(), action: m.bulk_method_action(), input: 'method' },
			(mv) => (editableFields[mv.source].methods.length ? undefined : m.bulk_no_method()),
			() => ({ method: bulkMethod })
		)
	);
	const bulkDayChange = () => (
		(bulkDay = today()),
		bulkEdit(
			{ title: m.bulk_day_title(), action: m.bulk_day_action(), input: 'day' },
			(mv) => (editableFields[mv.source].day ? undefined : m.bulk_fee_day()),
			() => ({ day: bulkDay })
		)
	);
	const bulkDelete = () =>
		bulkEdit(
			{ title: m.bulk_delete_title(), action: m.ledger_delete(), destructive: true },
			() => undefined,
			() => null,
			true
		);
	function bulkVoid() {
		startBulk({
			title: m.bulk_void_title(),
			action: m.void_action(),
			destructive: true,
			reason: true,
			items: chosen.map((mv) => {
				const p = asPayment(mv);
				return {
					key: mv.source_id,
					label: label(mv),
					skip: !p ? notPayment : p.can_void ? undefined : m.money_void_blocked()
				};
			}),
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
			items: chosen.map((mv) => {
				const p = asPayment(mv);
				return {
					key: p?.receipt_id ?? mv.source_id,
					label: label(mv),
					skip: !p
						? notPayment
						: !p.receipt_id
							? m.bulk_no_receipt()
							: p.reversed_cents >= p.amount_cents
								? m.pay_status_reversed()
								: undefined
				};
			}),
			run: (receipt, reason) =>
				api(`/fiscal-documents/${receipt}/credit-note`, {
					method: 'POST',
					body: { reason, amount_cents: null } satisfies Schemas['CreditNoteInput']
				})
		});
	}
	function exportSelection() {
		downloadCsv('prima-nota.csv', [
			[
				m.pay_col_date(),
				m.money_col_subject(),
				m.pay_col_description(),
				m.ledger_account(),
				m.pay_col_method(),
				m.pay_col_amount()
			],
			...chosen.map((mv) => [
				mv.day,
				mv.counterpart ?? '',
				mv.description || sources[mv.source]?.() || '',
				mv.cash_account_name ?? '',
				methodLabel(mv.method),
				euros(mv.amount_cents)
			])
		]);
	}

	// giroconto
	let transferOpen = $state(false);
	const startTransfer = () => (transferOpen = true);

	// movimento a mano, nuovo o da correggere
	let entryOpen = $state(false);
	let entryEditing = $state<Schemas['Movement'] | null>(null);
	function startEntry(mv: Schemas['Movement'] | null = null) {
		entryEditing = mv;
		entryOpen = true;
	}
	let chargeOpen = $state(false);
	let editing = $state<Schemas['Movement'] | null>(null);
	let editOpen = $state(false);
	function startEdit(mv: Schemas['Movement']) {
		if (mv.source === 'expense')
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- pagina da resolve() più il parametro
			return goto(`${resolve('/(app)/contabilita/spesa')}?modifica=${mv.source_id}`);
		if (mv.source === 'cash_entry') return startEntry(mv);
		editing = mv;
		editOpen = true;
	}
	let removing = $state<Schemas['Movement'] | null>(null);
	let removeOpen = $state(false);
	const detail = (mv: Schemas['Movement']) =>
		resolve('/(app)/contabilita/movimento/[source]/[id]', { source: mv.source, id: mv.source_id });

	// tag e centri di costo
	let tagOpen = $state(false);
	let centerOpen = $state(false);
</script>

<svelte:head><title>{m.ledger_title()} · {data.site.name}</title></svelte:head>

<PageHeader title={m.ledger_title()} description={m.ledger_description()}>
	<DropdownMenu.Root>
		<DropdownMenu.Trigger>
			{#snippet child({ props })}
				<Button {...props}>
					<PlusIcon data-icon="inline-start" />
					{m.ledger_new_record()}
					<ChevronDownIcon data-icon="inline-end" />
				</Button>
			{/snippet}
		</DropdownMenu.Trigger>
		<DropdownMenu.Content align="end" class="w-72">
			<DropdownMenu.Item>
				{#snippet child({ props })}
					<a {...props} href={resolve('/(app)/contabilita/spesa')}>
						<span class="flex flex-col">
							<span>{m.ledger_new_expense()}</span>
							<span class="text-xs text-muted-foreground">{m.ledger_kind_expense_hint()}</span>
						</span>
					</a>
				{/snippet}
			</DropdownMenu.Item>
			<DropdownMenu.Item onSelect={() => startEntry()}>
				<span class="flex flex-col">
					<span>{m.ledger_new_entry()}</span>
					<span class="text-xs text-muted-foreground">{m.ledger_kind_entry_hint()}</span>
				</span>
			</DropdownMenu.Item>
			<DropdownMenu.Item onSelect={() => (chargeOpen = true)}>
				<span class="flex flex-col">
					<span>{m.charge_manual_new()}</span>
					<span class="text-xs text-muted-foreground">{m.ledger_kind_charge_hint()}</span>
				</span>
			</DropdownMenu.Item>
			{#if active.length > 1}
				<DropdownMenu.Item onSelect={startTransfer}>
					<span class="flex flex-col">
						<span>{m.ledger_new_transfer()}</span>
						<span class="text-xs text-muted-foreground">{m.ledger_kind_transfer_hint()}</span>
					</span>
				</DropdownMenu.Item>
			{/if}
			<DropdownMenu.Separator />
			<DropdownMenu.Item onSelect={() => (tagOpen = true)}>{m.ledger_new_tag()}</DropdownMenu.Item>
			<DropdownMenu.Item onSelect={() => (centerOpen = true)}
				>{m.ledger_new_center()}</DropdownMenu.Item
			>
		</DropdownMenu.Content>
	</DropdownMenu.Root>
</PageHeader>

{#if error}<ErrorAlert message={error} />{/if}

<AccountsCard accounts={data.accounts} entities={data.entities} />

{#snippet openItems(mv: Schemas['Movement'])}
	<DropdownMenu.Item>
		{#snippet child({ props })}
			<a {...props} href={detail(mv)}>{m.ledger_open()}</a>
		{/snippet}
	</DropdownMenu.Item>
	{#if mv.person_id}
		<DropdownMenu.Item>
			{#snippet child({ props })}
				<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
				<a {...props} href={subjectHref(mv)}>{m.ledger_open_person()}</a>
			{/snippet}
		</DropdownMenu.Item>
	{/if}
{/snippet}

{#snippet fixItems(mv: Schemas['Movement'])}
	{#if editable.has(mv.source)}
		<DropdownMenu.Item onSelect={() => startEdit(mv)}>{m.ledger_edit()}</DropdownMenu.Item>
		<DropdownMenu.Item variant="destructive" onSelect={() => ((removing = mv), (removeOpen = true))}
			>{m.ledger_delete()}</DropdownMenu.Item
		>
	{:else if elsewhere[mv.source]}
		<DropdownMenu.Item disabled>
			<span class="text-xs whitespace-normal">{elsewhere[mv.source]()}</span>
		</DropdownMenu.Item>
	{/if}
{/snippet}

{#snippet rowMenu(row: MoneyRow<Schemas['Movement']>)}
	{@const mv = row.item}
	{@const p = asPayment(mv)}
	{#if p && actions}
		<PaymentMenu payment={p} {actions} label={row.title}
			>{@render openItems(mv)}{@render fixItems(mv)}</PaymentMenu
		>
	{:else}
		<DropdownMenu.Root>
			<DropdownMenu.Trigger>
				{#snippet child({ props })}
					<Button
						{...props}
						variant="ghost"
						size="icon-sm"
						aria-label={m.pay_actions({ name: mv.counterpart ?? mv.description })}
					>
						<EllipsisIcon />
					</Button>
				{/snippet}
			</DropdownMenu.Trigger>
			<DropdownMenu.Content align="end">
				{@render openItems(mv)}
				{#if attached.has(mv.source_id)}
					<DropdownMenu.Item>
						{#snippet child({ props })}
							<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- file dell'API -->
							<a {...props} href={`/api/expenses/${mv.source_id}/attachment`} download
								>{m.ledger_receipt_download()}</a
							>
						{/snippet}
					</DropdownMenu.Item>
				{/if}
				<DropdownMenu.Separator />
				{@render fixItems(mv)}
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	{/if}
{/snippet}

{#snippet classification(row: MoneyRow<Schemas['Movement']>)}
	{#if row.item.tags.length || row.item.cost_center_name}
		<span class="mt-1 flex flex-wrap gap-1">
			{#if row.item.cost_center_name}<Badge variant="secondary">{row.item.cost_center_name}</Badge
				>{/if}
			{#each row.item.tags as t (t)}<Badge variant="outline">{t}</Badge>{/each}
		</span>
	{/if}
{/snippet}

<PageSection bare title={m.ledger_movements()} count={data.movements.total}>
	{#snippet description()}{m.ledger_totals({
			in: money(totals.in),
			out: money(totals.out)
		})} · {m.ledger_balance({ amount: money(totals.in - totals.out) })}{/snippet}

	<div class="flex flex-col gap-4">
		<FilterBar fields={filterFields}>
			{#snippet actions()}
				<ExportLink
					list="movements"
					params={{
						from: data.filters.from,
						to: data.filters.to,
						cash_account_id: data.filters.account,
						tag_id: data.filters.tag,
						cost_center_id: data.filters.center,
						source: data.filters.source,
						direction: data.filters.direction,
						method: data.filters.method,
						party_id: data.filters.party,
						category: data.filters.category,
						amount_min: data.filters.min,
						amount_max: data.filters.max,
						matched: data.filters.matched,
						has_document: data.filters.document,
						q: data.filters.q,
						sort: data.filters.sort
					}}
				/>
			{/snippet}
		</FilterBar>

		<MoneyTable
			rows={tableRows}
			label={m.ledger_movements()}
			subject
			account
			receipt
			bind:selected
			menu={rowMenu}
			chip={classification}
			total={totals.in - totals.out}
			empty={{ title: m.ledger_no_movements_title(), description: m.ledger_no_movements() }}
			filtered={filtering(page.url.searchParams, filterFields, ['cerca'])}
			onclear={() => clearFilters(filterFields, ['cerca'])}
			sorting="server"
			defaultSort="-data"
			paged
		/>
		<Pagination total={data.movements.total} perPage={data.movements.per_page} />
		<SelectionBar
			count={chosen.length}
			label={m.ledger_selected({ count: chosen.length })}
			onclear={() => (selected = [])}
			total={data.movements.total}
			onall={selectAll}
		>
			<Choice
				class="w-fit"
				aria-label={m.ledger_tag()}
				items={[
					{ value: '', label: m.ledger_pick_tag() },
					...data.tags.map((t) => ({ value: t.id, label: t.name }))
				]}
				bind:value={bulkTag}
			/>
			<Button
				size="sm"
				variant="outline"
				disabled={!bulkTag}
				onclick={() => classify(m.ledger_add_tag(), tagName(bulkTag), { add_tag_ids: [bulkTag] })}
			>
				{m.ledger_add_tag()}
			</Button>
			<Choice
				class="w-fit"
				aria-label={m.ledger_cost_center()}
				items={[
					{ value: '', label: m.ledger_no_center() },
					...openCenters.map((c) => ({ value: c.id, label: c.name }))
				]}
				bind:value={bulkCenter}
			/>
			<Button
				size="sm"
				variant="outline"
				onclick={() =>
					classify(
						m.ledger_set_center(),
						openCenters.find((c) => c.id === bulkCenter)?.name ?? m.ledger_no_center(),
						bulkCenter ? { cost_center_id: bulkCenter } : { clear_cost_center: true }
					)}
			>
				{m.ledger_set_center()}
			</Button>
			{#if chosen.some((mv) => editableFields[mv.source]?.account) && active.length}
				<Choice
					class="w-fit"
					aria-label={m.ledger_account()}
					items={[
						{ value: '', label: m.ledger_pick_account() },
						...active.map((a) => ({ value: a.id, label: a.name }))
					]}
					bind:value={bulkAccount}
				/>
				<Button size="sm" variant="outline" disabled={!bulkAccount} onclick={bulkAssign}>
					{m.ledger_set_account()}
				</Button>
			{/if}
			{#if receiptIds.length}
				<Button
					size="sm"
					variant="outline"
					href="/api/fiscal-documents/archive?ids={receiptIds.join(',')}"
					download>{m.money_download_receipts({ count: receiptIds.length })}</Button
				>
			{/if}
			{#if printable.length}<DocumentsPdf items={printable} />{/if}
			<Button size="sm" variant="outline" onclick={exportSelection}>{m.money_export()}</Button>
			<DropdownMenu.Root>
				<DropdownMenu.Trigger>
					{#snippet child({ props })}
						<Button {...props} size="sm" variant="outline">
							{m.bulk_more()}<ChevronDownIcon data-icon="inline-end" />
						</Button>
					{/snippet}
				</DropdownMenu.Trigger>
				<DropdownMenu.Content align="end">
					<DropdownMenu.Item
						disabled={!bulkTag}
						onSelect={() =>
							classify(m.ledger_remove_tag(), tagName(bulkTag), { remove_tag_ids: [bulkTag] })}
						>{m.ledger_remove_tag()}</DropdownMenu.Item
					>
					<DropdownMenu.Item
						disabled={!chosen.some((mv) => editableFields[mv.source]?.methods.length)}
						onSelect={bulkMethodChange}>{m.bulk_method_action()}…</DropdownMenu.Item
					>
					<DropdownMenu.Item
						disabled={!chosen.some((mv) => editableFields[mv.source]?.day)}
						onSelect={bulkDayChange}>{m.bulk_day_action()}…</DropdownMenu.Item
					>
					<DropdownMenu.Separator />
					<DropdownMenu.Item
						variant="destructive"
						disabled={!chosenPayments.length}
						onSelect={bulkReverse}>{m.credit_note_action()}</DropdownMenu.Item
					>
					<DropdownMenu.Item
						variant="destructive"
						disabled={!chosenPayments.length}
						onSelect={bulkVoid}>{m.void_action()}</DropdownMenu.Item
					>
					<DropdownMenu.Item
						variant="destructive"
						disabled={!chosen.some((mv) => editable.has(mv.source))}
						onSelect={bulkDelete}>{m.ledger_delete()}</DropdownMenu.Item
					>
				</DropdownMenu.Content>
			</DropdownMenu.Root>
		</SelectionBar>
	</div>
</PageSection>

<TransferDialog bind:open={transferOpen} accounts={active} />

<EntryDialog bind:open={entryOpen} accounts={active} editing={entryEditing} />
<ChargeDialog bind:open={chargeOpen} />
<MovementDeleteDialog bind:open={removeOpen} movement={removing} />
<MovementEditDialog bind:open={editOpen} movement={editing} accounts={active} />
<PaymentActions bind:this={actions} />
{#if bulk}
	<BulkDialog
		bind:open={bulkOpen}
		title={bulk.title}
		actionLabel={bulk.action}
		destructive={bulk.destructive}
		reason={bulk.reason}
		notes={bulk.notes}
		items={bulk.items}
		run={bulk.run}
		ondone={() => (selected = [])}
	>
		{#snippet input()}
			{#if bulk?.input === 'method'}
				{@const methods = [
					...new Set(chosen.flatMap((mv) => editableFields[mv.source]?.methods ?? []))
				]}
				<Field.Field>
					<Field.FieldLabel for="bulk-method">{m.ledger_method()}</Field.FieldLabel>
					<Choice
						id="bulk-method"
						items={methods.map((c) => ({ value: c, label: methodLabel(c) }))}
						bind:value={bulkMethod}
					/>
				</Field.Field>
			{:else if bulk?.input === 'day'}
				<Field.Field>
					<Field.FieldLabel for="bulk-day">{m.ledger_date()}</Field.FieldLabel>
					<DatePicker id="bulk-day" required bind:value={bulkDay} />
				</Field.Field>
			{/if}
		{/snippet}
	</BulkDialog>
{/if}

<TagDialog bind:open={tagOpen} />

<CostCenterDialog bind:open={centerOpen} />

<ConfirmDialog bind:confirmation />
