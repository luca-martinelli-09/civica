<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import MoneyTable, { type MoneyRow } from '#lib/components/accounting/money-table.svelte';
	import PaymentActions from '#lib/components/accounting/payment-actions.svelte';
	import PaymentMenu from '#lib/components/accounting/payment-menu.svelte';
	import BulkDialog, { type BulkItem } from '#lib/components/accounting/bulk-dialog.svelte';
	import { day, elsewhere, methodLabel, paymentState, sources } from '#lib/movements.js';
	import { downloadCsv, euros } from '#lib/csv.js';
	import ListFilterIcon from '@lucide/svelte/icons/list-filter';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import ChargeDialog from '#lib/components/accounting/charge-dialog.svelte';
	import EntryDialog from '#lib/components/accounting/entry-dialog.svelte';
	import MovementDeleteDialog, {
		removable
	} from '#lib/components/accounting/movement-delete-dialog.svelte';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import ChevronDownIcon from '@lucide/svelte/icons/chevron-down';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import AccountsCard from './accounts-card.svelte';
	import type { PageProps } from './$types';

	/** Prima nota per cassa: saldi dei conti, movimenti con tag e centri di costo, Excel. */
	let { data }: PageProps = $props();

	let error = $state<string | null>(null);

	// centri di costo, giroconti e voci del rendiconto: nascosti finché non servono
	const ADVANCED = 'prima-nota-avanzate';
	let advanced = $state(false);
	$effect.pre(() => {
		let saved: string | null = null;
		try {
			saved = localStorage.getItem(ADVANCED);
		} catch {
			// senza storage resta la scelta predefinita
		}
		advanced = saved ? saved === '1' : data.centers.length > 0 || !!data.filters.center;
	});
	function toggleAdvanced(on: boolean) {
		advanced = on;
		try {
			localStorage.setItem(ADVANCED, on ? '1' : '0');
		} catch {
			// la scelta vale solo per questa pagina
		}
	}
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

	type Filters = {
		dal: string;
		al: string;
		conto: string;
		tag: string;
		centro: string;
		tipo: string;
		metodo: string;
		cerca: string;
	};
	function pick(change: Partial<Filters>) {
		const f = data.filters;
		const all: Filters = {
			dal: f.from,
			al: f.to,
			conto: f.account,
			tag: f.tag,
			centro: f.center,
			tipo: f.source,
			metodo: f.method,
			cerca: f.q,
			...change
		};
		const q = new URLSearchParams(Object.entries(all).filter(([, v]) => v));
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		goto(`${resolve('/(app)/contabilita')}?${q}`);
	}

	// entrate, uscite o giroconti: filtro sul posto, sui movimenti già caricati
	let direction = $state('');
	const directions: [string, () => string][] = [
		['', m.pay_filter_all],
		['in', m.ledger_in],
		['out', m.ledger_out],
		['transfer', m.ledger_source_transfer]
	];
	const rows = $derived(
		data.movements.filter(
			(mv) =>
				!direction ||
				(direction === 'transfer'
					? mv.transfer
					: !mv.transfer && (direction === 'in' ? mv.amount_cents > 0 : mv.amount_cents < 0))
		)
	);
	const totals = $derived(
		rows.reduce(
			(t, mv) =>
				mv.transfer
					? t
					: mv.amount_cents > 0
						? { ...t, in: t.in + mv.amount_cents }
						: { ...t, out: t.out - mv.amount_cents },
			{ in: 0, out: 0 }
		)
	);
	const key = (mv: Schemas['Movement']) => `${mv.source}:${mv.source_id}`;
	// come si è pagato: incassi e rimborsi (spese ed entrate stanno sul loro conto)
	const methods: Record<string, () => string> = {
		cash: m.ledger_method_cash,
		bank_transfer: m.ledger_method_bank_transfer,
		pos: m.ledger_method_pos,
		card: m.ledger_method_card,
		check: m.ledger_method_check,
		voucher: m.ledger_method_voucher,
		other: m.ledger_method_other
	};

	// classificazione in blocco
	let selected = $state<string[]>([]);
	let bulkTag = $state('');
	let bulkCenter = $state('');
	async function classify(body: Partial<Schemas['ClassifyInput']>) {
		error = null;
		const movements = [...new Set(selected.map((k) => k.split(':').slice(0, 2).join(':')))].map(
			(k) => {
				const [source, source_id] = k.split(':');
				return { source, source_id };
			}
		);
		try {
			await api('/movements/classify', {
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
			await invalidateAll();
		} catch (e) {
			failed(e);
		}
	}

	// le righe nella forma comune delle tabelle dei movimenti, con lo stato e la ricevuta dell'incasso
	const paymentOf = $derived(new Map(data.payments.map((p) => [p.id, p])));
	const subjectHref = (mv: Schemas['Movement']) =>
		mv.person_id
			? `${resolve('/(app)/persone/[id]', { id: mv.person_id })}?sezione=pagamenti`
			: undefined;
	const tableRows = $derived(
		rows.map((mv, i): MoneyRow<Schemas['Movement']> => {
			const p = mv.source === 'payment' ? paymentOf.get(mv.source_id) : undefined;
			return {
				// un giroconto ha due righe con la stessa origine
				key: `${key(mv)}:${i}`,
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
	const chosen = $derived(tableRows.filter((r) => selected.includes(r.key)).map((r) => r.item));
	const chosenPayments = $derived(
		chosen.flatMap((mv) => {
			const p = mv.source === 'payment' ? paymentOf.get(mv.source_id) : undefined;
			return p ? [p] : [];
		})
	);
	const receiptIds = $derived(chosenPayments.flatMap((p) => (p.receipt_id ? [p.receipt_id] : [])));
	const label = (mv: Schemas['Movement']) =>
		`${day(mv.day)} · ${mv.counterpart ?? mv.description ?? sources[mv.source]?.()} · ${money(mv.amount_cents)}`;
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
	const notPayment = m.bulk_only_payments();
	const asPayment = (mv: Schemas['Movement']) =>
		mv.source === 'payment' ? paymentOf.get(mv.source_id) : undefined;
	let bulkAccount = $state('');
	function bulkAssign() {
		startBulk({
			title: m.bulk_account_title({
				name: active.find((a) => a.id === bulkAccount)?.name ?? ''
			}),
			action: m.ledger_set_account(),
			items: chosen.map((mv) => ({
				key: mv.source_id,
				label: label(mv),
				skip: mv.source !== 'payment' ? notPayment : undefined
			})),
			run: (id) =>
				api('/movements/classify', {
					method: 'POST',
					body: {
						movements: [{ source: 'payment', source_id: id }],
						add_tag_ids: [],
						remove_tag_ids: [],
						cost_center_id: null,
						clear_cost_center: false,
						cash_account_id: bulkAccount
					} satisfies Schemas['ClassifyInput']
				})
		});
	}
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
	function bulkDelete() {
		startBulk({
			title: m.bulk_delete_title(),
			action: m.ledger_delete(),
			destructive: true,
			items: [...new Map(chosen.map((mv) => [key(mv), mv])).values()].map((mv) => ({
				key: key(mv),
				label: label(mv),
				skip: removable[mv.source] ? undefined : m.bulk_not_removable()
			})),
			run: (k) => {
				const [source, id] = k.split(':');
				return api(`${removable[source]}/${id}`, { method: 'DELETE' });
			}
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

	// filtri secondari, aperti se uno è già scelto
	let moreFilters = $state(false);
	const secondary = $derived(
		[data.filters.tag, data.filters.center, data.filters.source, data.filters.method].filter(
			Boolean
		).length
	);

	// giroconto
	let transferOpen = $state(false);
	let transfer = $state({ from: '', to: '', euros: 0, on: '', note: '' });
	function startTransfer() {
		transfer = {
			from: active.find((a) => a.kind === 'cash')?.id ?? active[0]?.id ?? '',
			to: active.find((a) => a.kind === 'bank')?.id ?? active[1]?.id ?? '',
			euros: 0,
			on: new Date().toISOString().slice(0, 10),
			note: ''
		};
		transferOpen = true;
	}
	const saveTransfer = () =>
		api('/cash-transfers', {
			method: 'POST',
			body: {
				from_cash_account_id: transfer.from,
				to_cash_account_id: transfer.to,
				amount_cents: Math.round(transfer.euros * 100),
				transferred_on: transfer.on,
				note: transfer.note || null
			} satisfies Schemas['CashTransferInput']
		});

	// movimento a mano, nuovo o da correggere
	let entryOpen = $state(false);
	let entryEditing = $state<Schemas['Movement'] | null>(null);
	function startEntry(mv: Schemas['Movement'] | null = null) {
		entryEditing = mv;
		entryOpen = true;
	}
	let chargeOpen = $state(false);
	let removing = $state<Schemas['Movement'] | null>(null);
	let removeOpen = $state(false);
	const detail = (mv: Schemas['Movement']) =>
		resolve('/(app)/contabilita/movimento/[source]/[id]', { source: mv.source, id: mv.source_id });

	// tag e centri di costo
	let tagOpen = $state(false);
	let tag = $state({ name: '', line: '' });
	const saveTag = () =>
		api('/tags', {
			method: 'POST',
			body: {
				name: tag.name,
				color: null,
				report_line: tag.line || null
			} satisfies Schemas['TagInput']
		});
	let centerOpen = $state(false);
	let center = $state({ kind: 'project', name: '' });
	const saveCenter = () =>
		api('/cost-centers', {
			method: 'POST',
			body: { kind: center.kind, name: center.name } satisfies Schemas['CostCenterInput']
		});
	const centerKinds: [string, () => string][] = [
		['section', m.ledger_center_section],
		['event', m.ledger_center_event],
		['project', m.ledger_center_project],
		['fundraising', m.ledger_center_fundraising]
	];
</script>

<svelte:head><title>{m.ledger_title()} · {m.app_name()}</title></svelte:head>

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
		</DropdownMenu.Content>
	</DropdownMenu.Root>
	<Field.Field orientation="horizontal" class="w-fit">
		<Switch id="ledger-advanced" checked={advanced} onCheckedChange={toggleAdvanced} />
		<Field.FieldLabel for="ledger-advanced">{m.ledger_advanced()}</Field.FieldLabel>
	</Field.Field>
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

{#snippet rowMenu(row: MoneyRow<Schemas['Movement']>)}
	{@const mv = row.item}
	{@const p = asPayment(mv)}
	{#if p && actions}
		<PaymentMenu payment={p} {actions} label={row.title}>{@render openItems(mv)}</PaymentMenu>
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
				{#if mv.source === 'expense'}
					<DropdownMenu.Item>
						{#snippet child({ props })}
							<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- pagina da resolve() più il parametro -->
							<a {...props} href={`${resolve('/(app)/contabilita/spesa')}?modifica=${mv.source_id}`}
								>{m.ledger_edit()}</a
							>
						{/snippet}
					</DropdownMenu.Item>
				{:else if mv.source === 'cash_entry'}
					<DropdownMenu.Item onSelect={() => startEntry(mv)}>{m.ledger_edit()}</DropdownMenu.Item>
				{/if}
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
				{#if removable[mv.source]}
					<DropdownMenu.Separator />
					<DropdownMenu.Item
						variant="destructive"
						onSelect={() => ((removing = mv), (removeOpen = true))}
						>{m.ledger_delete()}</DropdownMenu.Item
					>
				{:else if elsewhere[mv.source]}
					<DropdownMenu.Separator />
					<DropdownMenu.Item disabled>
						<span class="text-xs whitespace-normal">{elsewhere[mv.source]()}</span>
					</DropdownMenu.Item>
				{/if}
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

<PageSection title={m.ledger_movements()}>
	{#snippet description()}{m.ledger_totals({
			in: money(totals.in),
			out: money(totals.out)
		})} · {m.ledger_balance({ amount: money(totals.in - totals.out) })}{/snippet}
	{#snippet action()}<Button
			size="sm"
			variant="ghost"
			onclick={() => ((tag = { name: '', line: '' }), (tagOpen = true))}
		>
			<PlusIcon data-icon="inline-start" />{m.ledger_new_tag()}
		</Button>
		{#if advanced}
			<Button
				size="sm"
				variant="ghost"
				onclick={() => ((center = { kind: 'project', name: '' }), (centerOpen = true))}
			>
				<PlusIcon data-icon="inline-start" />{m.ledger_new_center()}
			</Button>
		{/if}
		<ExportLink
			list="movements"
			params={{
				from: data.filters.from,
				to: data.filters.to,
				cash_account_id: data.filters.account,
				tag_id: data.filters.tag,
				cost_center_id: data.filters.center,
				source: data.filters.source,
				q: data.filters.q
			}}
		/>{/snippet}
	<div class="flex flex-col gap-4">
		<div class="flex flex-col gap-3">
			<div
				class="grid gap-3 sm:grid-cols-2 lg:grid-cols-[repeat(4,minmax(0,1fr))_auto] lg:items-end"
			>
				<Field.Field>
					<Field.FieldLabel for="f-from">{m.ledger_from()}</Field.FieldLabel>
					<DatePicker
						id="f-from"
						value={data.filters.from}
						onValueChange={(v) => pick({ dal: v })}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="f-to">{m.ledger_to()}</Field.FieldLabel>
					<DatePicker id="f-to" value={data.filters.to} onValueChange={(v) => pick({ al: v })} />
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="f-account">{m.ledger_account()}</Field.FieldLabel>
					<Choice
						id="f-account"
						items={[
							{ value: '', label: m.ledger_all() },
							...data.accounts.accounts.map((a) => ({ value: a.id, label: a.name }))
						]}
						value={data.filters.account}
						onchange={(v) => pick({ conto: v })}
					/>
				</Field.Field>
				<Field.Field>
					<Field.FieldLabel for="f-search">{m.ledger_search()}</Field.FieldLabel>
					<Input
						id="f-search"
						type="search"
						value={data.filters.q}
						onchange={(e) => pick({ cerca: e.currentTarget.value.trim() })}
					/>
				</Field.Field>
				<Button
					variant="outline"
					aria-expanded={moreFilters || secondary > 0}
					aria-controls="more-filters"
					onclick={() => (moreFilters = !moreFilters)}
				>
					<ListFilterIcon data-icon="inline-start" />
					{m.ledger_more_filters()}
					{#if secondary}<Badge variant="secondary">{secondary}</Badge>{/if}
				</Button>
			</div>
			{#if moreFilters || secondary > 0}
				<div
					id="more-filters"
					class="grid gap-3 rounded-xl border bg-muted/30 p-3 sm:grid-cols-2 lg:grid-cols-4"
				>
					<Field.Field>
						<Field.FieldLabel for="f-tag">{m.ledger_tag()}</Field.FieldLabel>
						<Choice
							id="f-tag"
							items={[
								{ value: '', label: m.ledger_all() },
								...data.tags.map((t) => ({ value: t.id, label: t.name }))
							]}
							value={data.filters.tag}
							onchange={(v) => pick({ tag: v })}
						/>
					</Field.Field>
					<Field.Field hidden={!advanced}>
						<Field.FieldLabel for="f-center">{m.ledger_cost_center()}</Field.FieldLabel>
						<Choice
							id="f-center"
							items={[
								{ value: '', label: m.ledger_all() },
								...data.centers.map((c) => ({ value: c.id, label: c.name }))
							]}
							value={data.filters.center}
							onchange={(v) => pick({ centro: v })}
						/>
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="f-source">{m.ledger_source()}</Field.FieldLabel>
						<Choice
							id="f-source"
							items={[
								{ value: '', label: m.ledger_all() },
								...Object.entries(sources).map(([value, label]) => ({ value, label: label() }))
							]}
							value={data.filters.source}
							onchange={(v) => pick({ tipo: v })}
						/>
					</Field.Field>
					<Field.Field>
						<Field.FieldLabel for="f-method">{m.ledger_method()}</Field.FieldLabel>
						<Choice
							id="f-method"
							items={[
								{ value: '', label: m.ledger_all() },
								...Object.entries(methods).map(([value, label]) => ({ value, label: label() }))
							]}
							value={data.filters.method}
							onchange={(v) => pick({ metodo: v })}
						/>
					</Field.Field>
				</div>
			{/if}
		</div>

		<div role="group" aria-label={m.ledger_direction()} class="flex flex-wrap gap-1">
			{#each directions as [value, label] (value)}
				<Button
					size="sm"
					variant={direction === value ? 'secondary' : 'ghost'}
					aria-pressed={direction === value}
					onclick={() => (direction = value)}>{label()}</Button
				>
			{/each}
		</div>

		{#if rows.length === 0}
			<p class="rounded-xl border bg-card p-6 text-center text-sm text-muted-foreground">
				{m.ledger_no_movements()}
			</p>
		{:else}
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
			/>
		{/if}
		<SelectionBar
			count={chosen.length}
			label={m.ledger_selected({ count: chosen.length })}
			onclear={() => (selected = [])}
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
				onclick={() => classify({ add_tag_ids: [bulkTag] })}
			>
				{m.ledger_add_tag()}
			</Button>
			{#if advanced}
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
						classify(bulkCenter ? { cost_center_id: bulkCenter } : { clear_cost_center: true })}
				>
					{m.ledger_set_center()}
				</Button>
			{/if}
			{#if chosenPayments.length && active.length}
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
						onSelect={() => classify({ remove_tag_ids: [bulkTag] })}
						>{m.ledger_remove_tag()}</DropdownMenu.Item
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
						disabled={!chosen.some((mv) => removable[mv.source])}
						onSelect={bulkDelete}>{m.ledger_delete()}</DropdownMenu.Item
					>
				</DropdownMenu.Content>
			</DropdownMenu.Root>
		</SelectionBar>
	</div>
</PageSection>

<FormDialog
	bind:open={transferOpen}
	title={m.ledger_new_transfer()}
	description={m.ledger_transfer_hint()}
	onsubmit={saveTransfer}
>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="tr-from">{m.ledger_transfer_from()}</Field.FieldLabel>
			<Choice
				id="tr-from"
				items={active.map((a) => ({ value: a.id, label: a.name }))}
				bind:value={transfer.from}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="tr-to">{m.ledger_transfer_to()}</Field.FieldLabel>
			<Choice
				id="tr-to"
				items={active.map((a) => ({ value: a.id, label: a.name }))}
				bind:value={transfer.to}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="tr-amount">{m.ledger_amount()}</Field.FieldLabel>
			<Input
				id="tr-amount"
				type="number"
				min="0.01"
				step="0.01"
				required
				bind:value={transfer.euros}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="tr-on">{m.ledger_date()}</Field.FieldLabel>
			<DatePicker id="tr-on" required bind:value={transfer.on} />
		</Field.Field>
	</div>
	<Field.Field>
		<Field.FieldLabel for="tr-note">{m.ledger_note()}</Field.FieldLabel>
		<Input id="tr-note" bind:value={transfer.note} />
	</Field.Field>
</FormDialog>

<EntryDialog bind:open={entryOpen} accounts={active} editing={entryEditing} />
<ChargeDialog bind:open={chargeOpen} />
<MovementDeleteDialog bind:open={removeOpen} movement={removing} />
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
		ondone={() => (selected = [])}
	/>
{/if}

<FormDialog bind:open={tagOpen} title={m.ledger_new_tag()} onsubmit={saveTag}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="tg-name">{m.ledger_tag_name()}</Field.FieldLabel>
			<Input id="tg-name" required bind:value={tag.name} />
		</Field.Field>
		<Field.Field hidden={!advanced}>
			<Field.FieldLabel for="tg-line">{m.ledger_report_line()}</Field.FieldLabel>
			<Input id="tg-line" bind:value={tag.line} />
			<Field.FieldDescription>{m.ledger_report_line_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog bind:open={centerOpen} title={m.ledger_new_center()} onsubmit={saveCenter}>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="cc-name">{m.ledger_center_name()}</Field.FieldLabel>
			<Input id="cc-name" required bind:value={center.name} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="cc-kind">{m.ledger_center_kind()}</Field.FieldLabel>
			<Choice
				id="cc-kind"
				items={centerKinds.map(([code, label]) => ({ value: code, label: label() }))}
				bind:value={center.kind}
			/>
		</Field.Field>
	</div>
</FormDialog>
