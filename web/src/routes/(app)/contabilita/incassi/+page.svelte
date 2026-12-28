<script lang="ts">
	import { untrack } from 'svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CircleDotIcon from '@lucide/svelte/icons/circle-dot';
	import CreditCardIcon from '@lucide/svelte/icons/credit-card';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import ReceiptIcon from '@lucide/svelte/icons/receipt';
	import UserIcon from '@lucide/svelte/icons/user';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import type { Schemas } from '#lib/api.js';
	import { batch } from '#lib/batch.js';
	import { downloadCsv } from '#lib/csv.js';
	import { reload } from '#lib/reload.js';
	import DocumentsPdf from '#lib/components/app/documents-pdf.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import PaymentActions from '#lib/components/accounting/payment-actions.svelte';
	import PaymentMenu from '#lib/components/accounting/payment-menu.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { clearFilters, filtering, PAGE_SIZES, passes, type FilterField } from '#lib/filters.js';
	import { date } from '#lib/format.js';
	import { methodLabel, paymentState } from '#lib/movements.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	/** Gli incassi del periodo: elenco, filtri e le azioni del menu ⋯, eliminazione compresa. */
	let { data }: PageProps = $props();

	type Row = Schemas['PersonPayment'];
	const params = $derived(page.url.searchParams);
	const canDelete = $derived(data.me.permissions.includes('payment.void'));
	const year = new Date().getFullYear();

	const payers = $derived(
		[...new Map(data.payments.map((p) => [p.payer_party_id, p.payer_name]))]
			.flatMap(([value, label]) => (value ? [{ value, label: label ?? '—' }] : []))
			.sort((a, b) => a.label.localeCompare(b.label))
	);
	const methods = $derived([...new Set(data.payments.map((p) => p.method))]);
	const filterFields = $derived<FilterField[]>([
		{
			key: 'periodo',
			label: m.ledger_period(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al'],
			fixed: true,
			default: [`${year}-01-01`, `${year}-12-31`]
		},
		{
			key: 'stato',
			label: m.pay_col_status(),
			icon: CircleDotIcon,
			kind: 'select',
			options: [
				{ value: 'succeeded', label: m.pay_status_received() },
				{ value: 'cancelled', label: m.pay_status_cancelled() },
				{ value: 'pending', label: m.payment_status_pending() },
				{ value: 'failed', label: m.payment_status_failed() }
			]
		},
		{
			key: 'metodo',
			label: m.payments_method(),
			icon: CreditCardIcon,
			kind: 'select',
			options: methods.map((value) => ({ value, label: methodLabel(value) }))
		},
		{
			key: 'pagante',
			label: m.payments_payer(),
			icon: UserIcon,
			kind: 'select',
			nullable: true,
			options: payers
		},
		{ key: 'importo', label: m.lc_amount(), icon: EuroIcon, kind: 'amount-range' },
		{ key: 'ricevuta', label: m.payments_has_receipt(), icon: ReceiptIcon, kind: 'bool' }
	]);

	const matching = $derived.by(() => {
		const q = (params.get('cerca') ?? '').trim().toLowerCase();
		const [min, max, receipt] = ['importo_da', 'importo_a', 'ricevuta'].map((k) => params.get(k));
		return data.payments.filter(
			(p) =>
				passes(params.get('stato'), p.status) &&
				passes(params.get('metodo'), p.method) &&
				passes(params.get('pagante'), p.payer_party_id) &&
				(!min || p.amount_cents >= toCents(min)) &&
				(!max || p.amount_cents <= toCents(max)) &&
				(!receipt || !!p.receipt_id === (receipt === '1')) &&
				(!q || [p.payer_name, p.note, p.receipt_number].some((t) => t?.toLowerCase().includes(q)))
		);
	});
	// gli annullati si vedono ma non fanno totale
	const total = $derived(
		matching.reduce((sum, p) => sum + (p.status === 'succeeded' ? p.amount_cents : 0), 0)
	);

	// l'ordine si applica prima di tagliare la pagina, quindi qui e non nella tabella
	const SORTS: Record<string, (a: Row, b: Row) => number> = {
		data: (a, b) => (a.received_on ?? '').localeCompare(b.received_on ?? ''),
		pagante: (a, b) => (a.payer_name ?? '').localeCompare(b.payer_name ?? ''),
		importo: (a, b) => a.amount_cents - b.amount_cents
	};
	const rows = $derived.by(() => {
		const by = params.get('ordine') ?? '-data';
		const compare = SORTS[by.replace(/^-/, '')] ?? SORTS.data;
		return matching.toSorted((a, b) => (by.startsWith('-') ? compare(b, a) : compare(a, b)));
	});
	const perPage = $derived(
		PAGE_SIZES.find((n) => n === Number(params.get('righe'))) ?? PAGE_SIZES[0]
	);
	const at = $derived(Math.max(1, Number(params.get('pagina')) || 1));
	const shown = $derived(rows.slice((at - 1) * perPage, at * perPage));

	// in blocco: ricevute per chi non ce l'ha, zip delle ricevute, esportazione
	let selected = $state<string[]>([]);
	// cambiando i filtri la selezione si azzera: «tutti» vuol dire tutti i filtrati
	const filterKey = $derived(
		[...params].filter(([k]) => !['ordine', 'pagina', 'righe'].includes(k)).join('&')
	);
	$effect.pre(() => {
		void filterKey;
		untrack(() => (selected = []));
	});
	const picked = $derived(data.payments.filter((p) => selected.includes(p.id)));
	const receipts = $derived(picked.flatMap((p) => (p.receipt_id ? [p.receipt_id] : [])));
	let confirmation = $state<Confirmation | null>(null);
	function issueReceipts() {
		const without = picked.filter((p) => !p.receipt_id);
		confirmation = {
			title: m.payments_bulk_receipts(),
			detail: m.payments_bulk_receipts_detail({
				count: without.filter((p) => p.status === 'succeeded').length
			}),
			action: m.payments_bulk_receipts(),
			run: () =>
				batch(
					'/payments/receipts',
					{ payment_ids: without.map((p) => p.id) } satisfies Schemas['PaymentBulkReceipts'],
					async (ids) => {
						selected = ids;
						await reload();
					}
				)
		};
	}
	function exportPicked() {
		downloadCsv('incassi.csv', [
			[
				m.pay_col_date(),
				m.payments_payer(),
				m.payments_method(),
				m.lc_amount(),
				m.pay_col_receipt()
			],
			...picked.map((p) => [
				p.received_on ? date(p.received_on) : '',
				p.payer_name ?? '',
				methodLabel(p.method),
				(p.amount_cents / 100).toFixed(2).replace('.', ','),
				p.receipt_number ?? ''
			])
		]);
	}

	let actions = $state<PaymentActions>();
	const name = (p: Row) =>
		[p.received_on ? date(p.received_on) : null, p.payer_name, money(p.amount_cents)]
			.filter(Boolean)
			.join(' · ');
	const columns = $derived<Column<Row>[]>([
		{ label: m.payments_payer(), cell: payerCell, primary: true, sort: 'pagante' },
		{ label: m.pay_col_date(), cell: dateCell, sort: 'data' },
		{ label: m.payments_method(), cell: methodCell },
		{ label: m.pay_col_receipt(), cell: receiptCell, from: 'lg', has: (p) => !!p.receipt_id },
		{ label: m.pay_col_status(), cell: statusCell },
		{
			label: m.pay_col_amount(),
			cell: amountCell,
			right: true,
			end: true,
			sort: 'importo',
			total: money(total)
		}
	]);
</script>

<PageHeader title={m.nav_payments()} description={m.payments_page_description()} />

<PaymentActions bind:this={actions} />

{#snippet payerCell(p: Row)}
	<span class="font-medium">{p.payer_name ?? '—'}</span>
	{#if p.note}<span class="block text-xs text-muted-foreground">{p.note}</span>{/if}
{/snippet}
{#snippet dateCell(p: Row)}{p.received_on ? date(p.received_on) : '—'}{/snippet}
{#snippet methodCell(p: Row)}{methodLabel(p.method)}{/snippet}
{#snippet receiptCell(p: Row)}{p.receipt_number ?? '—'}{/snippet}
{#snippet statusCell(p: Row)}
	{@const state = paymentState(p)}
	<Badge variant={state.variant}>{state.label}</Badge>
{/snippet}
{#snippet amountCell(p: Row)}{money(p.amount_cents)}{/snippet}

{#snippet openItem(p: Row)}
	<DropdownMenu.Item>
		{#snippet child({ props })}
			<a
				{...props}
				href={resolve('/(app)/contabilita/movimento/[source]/[id]', {
					source: 'payment',
					id: p.id
				})}>{m.pay_open_in_ledger()}</a
			>
		{/snippet}
	</DropdownMenu.Item>
{/snippet}
{#snippet menu(p: Row)}
	{#if actions}
		<!-- annullati, falliti e pagati col credito non sono in prima nota -->
		{#if p.status === 'succeeded' && p.method !== 'credit'}
			<PaymentMenu payment={p} {actions} label={name(p)} removable={canDelete}
				>{@render openItem(p)}</PaymentMenu
			>
		{:else}
			<PaymentMenu payment={p} {actions} label={name(p)} removable={canDelete} />
		{/if}
	{/if}
{/snippet}

<section class="flex flex-col gap-4" aria-label={m.nav_payments()}>
	<FilterBar fields={filterFields} searchLabel={m.payments_search()} />
	<DataTable
		rows={shown}
		key={(p) => p.id}
		label={m.nav_payments()}
		{name}
		{columns}
		{menu}
		muted={(p) => p.status !== 'succeeded'}
		paged
		showTotals
		empty={{ title: m.payments_empty_title(), description: m.payments_empty_hint() }}
		filtered={filtering(params, filterFields, ['cerca'])}
		defaultSort="-data"
		onclear={() => clearFilters(filterFields, ['cerca'])}
		bind:selected
	/>
	<SelectionBar
		count={selected.length}
		label={m.payments_selected({ count: selected.length })}
		onclear={() => (selected = [])}
		total={rows.length}
		onall={() => {
			selected = rows.map((p) => p.id);
		}}
	>
		<Button
			size="sm"
			disabled={picked.every((p) => !!p.receipt_id || p.status !== 'succeeded')}
			onclick={issueReceipts}>{m.payments_bulk_receipts()}</Button
		>
		<Button
			size="sm"
			variant="outline"
			disabled={receipts.length === 0 || receipts.length > 100}
			href={`/api/fiscal-documents/archive?ids=${receipts.join(',')}`}
			>{m.payments_bulk_download()}</Button
		>
		<DocumentsPdf items={selected.map((id) => ({ kind: 'payment', id }))} />
		<Button size="sm" variant="outline" onclick={exportPicked}>{m.bulk_export()}</Button>
	</SelectionBar>
	<Pagination total={rows.length} {perPage} />
</section>

<ConfirmDialog bind:confirmation />
