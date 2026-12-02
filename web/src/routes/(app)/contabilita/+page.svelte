<script lang="ts">
	import ExportLink from '#lib/components/app/export-link.svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { Switch } from '#lib/components/ui/switch/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import { cn } from '#lib/utils.js';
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
	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'short' });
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

	const totals = $derived(
		data.movements.reduce(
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
	const sources: Record<string, () => string> = {
		payment: m.ledger_source_payment,
		payment_fee: m.ledger_source_fee,
		refund: m.ledger_source_refund,
		compensation: m.ledger_source_compensation,
		expense_claim: m.ledger_source_claim,
		expense: m.ledger_source_expense,
		cash_entry: m.ledger_source_entry,
		cash_transfer: m.ledger_source_transfer
	};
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
		const movements = [...new Set(selected)].map((k) => {
			const [source, source_id] = k.split(':');
			return { source, source_id };
		});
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

	// spesa con giustificativo
	let expenseOpen = $state(false);
	let expense = $state({
		account: '',
		supplier: '',
		description: '',
		euros: 0,
		on: '',
		center: '',
		tag: ''
	});
	let file = $state<FileList | undefined>();
	function startExpense() {
		expense = {
			account: active.find((a) => a.kind === 'bank')?.id ?? active[0]?.id ?? '',
			supplier: '',
			description: '',
			euros: 0,
			on: new Date().toISOString().slice(0, 10),
			center: '',
			tag: ''
		};
		file = undefined;
		expenseOpen = true;
	}
	async function saveExpense() {
		const saved = await api<Schemas['Saved']>('/expenses', {
			method: 'POST',
			body: {
				cash_account_id: expense.account,
				organization_id: null,
				supplier: expense.supplier || null,
				description: expense.description,
				amount_cents: Math.round(expense.euros * 100),
				paid_on: expense.on,
				cost_center_id: expense.center || null,
				tag_ids: expense.tag ? [expense.tag] : []
			} satisfies Schemas['ExpenseInput']
		});
		const f = file?.[0];
		if (f) {
			const res = await fetch(
				`/api/expenses/${saved.id}/attachment?${new URLSearchParams({ name: f.name })}`,
				{
					method: 'PUT',
					headers: { 'content-type': f.type || 'application/octet-stream' },
					body: f
				}
			);
			if (!res.ok) {
				const body = await res.json().catch(() => null);
				throw new ApiError(res.status, body?.code ?? 'internal', body?.detail);
			}
		}
	}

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

	// movimento a mano
	let entryOpen = $state(false);
	let entry = $state({ account: '', direction: 'out', euros: 0, on: '', description: '' });
	function startEntry() {
		entry = {
			account: active[0]?.id ?? '',
			direction: 'out',
			euros: 0,
			on: new Date().toISOString().slice(0, 10),
			description: ''
		};
		entryOpen = true;
	}
	const saveEntry = () =>
		api('/cash-entries', {
			method: 'POST',
			body: {
				cash_account_id: entry.account,
				entry_date: entry.on,
				amount_cents: Math.round(entry.euros * 100) * (entry.direction === 'out' ? -1 : 1),
				description: entry.description,
				cost_center_id: null,
				tag_ids: []
			} satisfies Schemas['CashEntryInput']
		});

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

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.ledger_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.ledger_description()}</p>
	</div>
	<div class="flex flex-wrap gap-2">
		<Button onclick={startExpense}>{m.ledger_new_expense()}</Button>
		{#if advanced}
			<Button variant="outline" onclick={startTransfer}>{m.ledger_new_transfer()}</Button>
		{/if}
		<Button variant="outline" onclick={startEntry}>{m.ledger_new_entry()}</Button>
	</div>
	<Field.Field orientation="horizontal" class="w-fit">
		<Switch id="ledger-advanced" checked={advanced} onCheckedChange={toggleAdvanced} />
		<Field.FieldLabel for="ledger-advanced">{m.ledger_advanced()}</Field.FieldLabel>
	</Field.Field>
</header>

{#if error}<ErrorAlert message={error} />{/if}

<AccountsCard accounts={data.accounts} entities={data.entities} />

<Card.Root>
	<Card.Header>
		<Card.Title><h2>{m.ledger_movements()}</h2></Card.Title>
		<Card.Description>
			{m.ledger_totals({ in: money(totals.in), out: money(totals.out) })}
		</Card.Description>
		<Card.Action>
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
			/>
		</Card.Action>
	</Card.Header>
	<Card.Content class="flex flex-col gap-4">
		<div class={cn('grid gap-3 sm:grid-cols-4', advanced ? 'lg:grid-cols-8' : 'lg:grid-cols-7')}>
			<Field.Field>
				<Field.FieldLabel for="f-from">{m.ledger_from()}</Field.FieldLabel>
				<Input
					id="f-from"
					type="date"
					value={data.filters.from}
					onchange={(e) => pick({ dal: e.currentTarget.value })}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="f-to">{m.ledger_to()}</Field.FieldLabel>
				<Input
					id="f-to"
					type="date"
					value={data.filters.to}
					onchange={(e) => pick({ al: e.currentTarget.value })}
				/>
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
			<Field.Field>
				<Field.FieldLabel for="f-search">{m.ledger_search()}</Field.FieldLabel>
				<Input
					id="f-search"
					type="search"
					value={data.filters.q}
					onchange={(e) => pick({ cerca: e.currentTarget.value.trim() })}
				/>
			</Field.Field>
		</div>

		<div class="flex flex-wrap items-end gap-2 rounded-md border p-3">
			<span class="flex-1 text-sm text-muted-foreground">
				{m.ledger_selected({ count: new Set(selected).size })}
			</span>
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
				disabled={!selected.length || !bulkTag}
				onclick={() => classify({ add_tag_ids: [bulkTag] })}
			>
				{m.ledger_add_tag()}
			</Button>
			<Button
				size="sm"
				variant="ghost"
				disabled={!selected.length || !bulkTag}
				onclick={() => classify({ remove_tag_ids: [bulkTag] })}
			>
				{m.ledger_remove_tag()}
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
					disabled={!selected.length}
					onclick={() =>
						classify(bulkCenter ? { cost_center_id: bulkCenter } : { clear_cost_center: true })}
				>
					{m.ledger_set_center()}
				</Button>
			{/if}
			<Button
				size="sm"
				variant="ghost"
				onclick={() => ((tag = { name: '', line: '' }), (tagOpen = true))}
			>
				{m.ledger_new_tag()}
			</Button>
			{#if advanced}
				<Button
					size="sm"
					variant="ghost"
					onclick={() => ((center = { kind: 'project', name: '' }), (centerOpen = true))}
				>
					{m.ledger_new_center()}
				</Button>
			{/if}
		</div>

		{#if data.movements.length === 0}
			<p class="text-sm text-muted-foreground">{m.ledger_no_movements()}</p>
		{:else}
			<Table.Root>
				<Table.Header>
					<Table.Row>
						<Table.Head class="w-10">
							<Checkbox
								aria-label={m.ledger_select_all()}
								checked={selected.length > 0 && selected.length >= data.movements.length}
								onCheckedChange={(on) => (selected = on ? data.movements.map(key) : [])}
							/>
						</Table.Head>
						<Table.Head>{m.ledger_date()}</Table.Head>
						<Table.Head>{m.ledger_account()}</Table.Head>
						<Table.Head>{m.ledger_what()}</Table.Head>
						<Table.Head>{m.ledger_classification()}</Table.Head>
						<Table.Head class="text-right">{m.ledger_amount()}</Table.Head>
					</Table.Row>
				</Table.Header>
				<Table.Body>
					{#each data.movements as mv, i (`${key(mv)}:${i}`)}
						<Table.Row>
							<Table.Cell>
								<Checkbox
									aria-label={m.ledger_select()}
									checked={selected.includes(key(mv))}
									onCheckedChange={(on) =>
										(selected = on
											? [...selected, key(mv)]
											: selected.filter((k) => k !== key(mv)))}
								/>
							</Table.Cell>
							<Table.Cell class="tabular-nums">{day(mv.day)}</Table.Cell>
							<Table.Cell>
								{#if mv.cash_account_name}{mv.cash_account_name}{:else}<Badge variant="outline"
										>{m.ledger_no_account()}</Badge
									>{/if}
								{#if mv.method}<span class="block text-xs text-muted-foreground"
										>{methods[mv.method]?.() ?? mv.method}</span
									>{/if}
							</Table.Cell>
							<Table.Cell>
								{#if mv.person_id}
									<a
										class="block underline-offset-4 hover:underline"
										href={resolve('/(app)/persone/[id]', { id: mv.person_id })}
										>{mv.counterpart ?? sources[mv.source]?.()}</a
									>
								{:else}
									<span class="block">{mv.counterpart ?? sources[mv.source]?.()}</span>
								{/if}
								<span class="text-muted-foreground">
									{[
										mv.counterpart ? sources[mv.source]?.() : null,
										mv.description,
										mv.nature,
										mv.sections
									]
										.filter(Boolean)
										.join(' · ')}
								</span>
								{#if attached.has(mv.source_id)}
									<Button
										size="sm"
										variant="link"
										class="h-auto px-1"
										href={`/api/expenses/${mv.source_id}/attachment`}
										download
									>
										{m.ledger_receipt()}
									</Button>
								{/if}
							</Table.Cell>
							<Table.Cell>
								<div class="flex flex-wrap gap-1">
									{#if mv.cost_center_name}<Badge variant="secondary">{mv.cost_center_name}</Badge
										>{/if}
									{#each mv.tags as t (t)}<Badge variant="outline">{t}</Badge>{/each}
								</div>
							</Table.Cell>
							<Table.Cell
								class={cn(
									'text-right tabular-nums',
									mv.transfer && 'text-muted-foreground',
									!mv.transfer && mv.amount_cents < 0 && 'text-destructive'
								)}
							>
								{money(mv.amount_cents)}
							</Table.Cell>
						</Table.Row>
					{/each}
				</Table.Body>
			</Table.Root>
		{/if}
	</Card.Content>
</Card.Root>

<FormDialog
	bind:open={expenseOpen}
	title={m.ledger_new_expense()}
	description={m.ledger_expense_hint()}
	onsubmit={saveExpense}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="ex-desc">{m.ledger_description_label()}</Field.FieldLabel>
			<Input id="ex-desc" required bind:value={expense.description} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-3">
			<Field.Field>
				<Field.FieldLabel for="ex-supplier">{m.ledger_supplier()}</Field.FieldLabel>
				<Input id="ex-supplier" bind:value={expense.supplier} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ex-amount">{m.ledger_amount()}</Field.FieldLabel>
				<Input
					id="ex-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={expense.euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ex-on">{m.ledger_paid_on()}</Field.FieldLabel>
				<Input id="ex-on" type="date" required bind:value={expense.on} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ex-account">{m.ledger_account()}</Field.FieldLabel>
				<Choice
					id="ex-account"
					required
					items={active.map((a) => ({ value: a.id, label: a.name }))}
					bind:value={expense.account}
				/>
			</Field.Field>
			<Field.Field hidden={!advanced}>
				<Field.FieldLabel for="ex-center">{m.ledger_cost_center()}</Field.FieldLabel>
				<Choice
					id="ex-center"
					items={[
						{ value: '', label: m.ledger_no_center() },
						...openCenters.map((c) => ({ value: c.id, label: c.name }))
					]}
					bind:value={expense.center}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ex-tag">{m.ledger_tag()}</Field.FieldLabel>
				<Choice
					id="ex-tag"
					items={[
						{ value: '', label: m.ledger_no_tag() },
						...data.tags.map((t) => ({ value: t.id, label: t.name }))
					]}
					bind:value={expense.tag}
				/>
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="ex-file">{m.ledger_receipt_file()}</Field.FieldLabel>
			<Input id="ex-file" type="file" accept="application/pdf,image/*" bind:files={file} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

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
			<Input id="tr-on" type="date" required bind:value={transfer.on} />
		</Field.Field>
	</div>
	<Field.Field>
		<Field.FieldLabel for="tr-note">{m.ledger_note()}</Field.FieldLabel>
		<Input id="tr-note" bind:value={transfer.note} />
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={entryOpen}
	title={m.ledger_new_entry()}
	description={m.ledger_entry_hint()}
	onsubmit={saveEntry}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="en-desc">{m.ledger_description_label()}</Field.FieldLabel>
			<Input id="en-desc" required bind:value={entry.description} />
		</Field.Field>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="en-account">{m.ledger_account()}</Field.FieldLabel>
				<Choice
					id="en-account"
					items={active.map((a) => ({ value: a.id, label: a.name }))}
					bind:value={entry.account}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="en-dir">{m.ledger_direction()}</Field.FieldLabel>
				<Choice
					id="en-dir"
					items={[
						{ value: 'out', label: m.ledger_out() },
						{ value: 'in', label: m.ledger_in() }
					]}
					bind:value={entry.direction}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="en-amount">{m.ledger_amount()}</Field.FieldLabel>
				<Input
					id="en-amount"
					type="number"
					min="0.01"
					step="0.01"
					required
					bind:value={entry.euros}
				/>
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="en-on">{m.ledger_date()}</Field.FieldLabel>
				<Input id="en-on" type="date" required bind:value={entry.on} />
			</Field.Field>
		</div>
	</Field.FieldGroup>
</FormDialog>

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
