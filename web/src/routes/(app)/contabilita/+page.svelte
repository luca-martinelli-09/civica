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

{#snippet rowMenu(mv: Schemas['Movement'])}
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
			<DropdownMenu.Item>
				{#snippet child({ props })}
					<a {...props} href={detail(mv)}>{m.ledger_open()}</a>
				{/snippet}
			</DropdownMenu.Item>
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
			{#if removable[mv.source]}
				<DropdownMenu.Separator />
				<DropdownMenu.Item
					variant="destructive"
					onSelect={() => ((removing = mv), (removeOpen = true))}
					>{m.ledger_delete()}</DropdownMenu.Item
				>
			{/if}
		</DropdownMenu.Content>
	</DropdownMenu.Root>
{/snippet}

<PageSection title={m.ledger_movements()}>
	{#snippet description()}{m.ledger_totals({
			in: money(totals.in),
			out: money(totals.out)
		})} · {m.ledger_balance({ amount: money(totals.in - totals.out) })}{/snippet}
	{#snippet action()}<ExportLink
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
		<div class={cn('grid gap-3 sm:grid-cols-4', advanced ? 'lg:grid-cols-8' : 'lg:grid-cols-7')}>
			<Field.Field>
				<Field.FieldLabel for="f-from">{m.ledger_from()}</Field.FieldLabel>
				<DatePicker id="f-from" value={data.filters.from} onValueChange={(v) => pick({ dal: v })} />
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

		<div class="flex flex-wrap items-center justify-end gap-2">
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
			<p class="text-sm text-muted-foreground">{m.ledger_no_movements()}</p>
		{:else}
			<div class="hidden overflow-hidden rounded-xl border bg-card md:block">
				<Table.Root>
					<Table.Header>
						<Table.Row>
							<Table.Head class="w-10">
								<Checkbox
									aria-label={m.ledger_select_all()}
									checked={selected.length > 0 && selected.length >= rows.length}
									onCheckedChange={(on) => (selected = on ? rows.map(key) : [])}
								/>
							</Table.Head>
							<Table.Head>{m.ledger_date()}</Table.Head>
							<Table.Head>{m.ledger_account()}</Table.Head>
							<Table.Head>{m.ledger_what()}</Table.Head>
							<Table.Head>{m.ledger_classification()}</Table.Head>
							<Table.Head class="text-right">{m.ledger_amount()}</Table.Head>
							<Table.Head class="w-10"><span class="sr-only">{m.person_more()}</span></Table.Head>
						</Table.Row>
					</Table.Header>
					<Table.Body>
						{#each rows as mv, i (`${key(mv)}:${i}`)}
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
										<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
										<a
											class="block underline-offset-4 hover:underline"
											href={`${resolve('/(app)/persone/[id]', { id: mv.person_id })}?sezione=pagamenti`}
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
								<Table.Cell>{@render rowMenu(mv)}</Table.Cell>
							</Table.Row>
						{/each}
					</Table.Body>
				</Table.Root>
			</div>
			<ul class="flex flex-col gap-2 md:hidden">
				{#each rows as mv, i (`${key(mv)}:${i}`)}
					<li class="flex items-start gap-2 rounded-xl border bg-card p-3 text-sm">
						<Checkbox
							class="mt-0.5"
							aria-label={m.ledger_select()}
							checked={selected.includes(key(mv))}
							onCheckedChange={(on) =>
								(selected = on ? [...selected, key(mv)] : selected.filter((k) => k !== key(mv)))}
						/>
						<a class="flex min-w-0 flex-1 flex-col gap-0.5" href={detail(mv)}>
							<span class="font-medium">{mv.counterpart ?? sources[mv.source]?.()}</span>
							<span class="text-muted-foreground">
								{[day(mv.day), mv.cash_account_name, mv.description].filter(Boolean).join(' · ')}
							</span>
							{#if mv.tags.length || mv.cost_center_name}
								<span class="flex flex-wrap gap-1">
									{#if mv.cost_center_name}<Badge variant="secondary">{mv.cost_center_name}</Badge
										>{/if}
									{#each mv.tags as t (t)}<Badge variant="outline">{t}</Badge>{/each}
								</span>
							{/if}
						</a>
						<span
							class={cn(
								'font-semibold tabular-nums',
								mv.transfer && 'text-muted-foreground',
								!mv.transfer && mv.amount_cents < 0 && 'text-destructive'
							)}>{money(mv.amount_cents)}</span
						>
						{@render rowMenu(mv)}
					</li>
				{/each}
			</ul>
		{/if}
		<SelectionBar
			count={new Set(selected).size}
			label={m.ledger_selected({ count: new Set(selected).size })}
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
