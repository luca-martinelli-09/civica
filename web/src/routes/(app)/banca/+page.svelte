<script lang="ts">
	import PageHeader from '#lib/components/app/page-header.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { goto, invalidateAll } from '$app/navigation';
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import ArrowDownUpIcon from '@lucide/svelte/icons/arrow-down-up';
	import CalendarIcon from '@lucide/svelte/icons/calendar';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import EuroIcon from '@lucide/svelte/icons/euro';
	import LandmarkIcon from '@lucide/svelte/icons/landmark';
	import LinkIcon from '@lucide/svelte/icons/link';
	import UploadIcon from '@lucide/svelte/icons/upload';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const open = $derived(data.transactions.filter((t) => !t.assigned));
	let unmatching = $state<Schemas['BankTransaction'] | null>(null);
	// con più entità il nome del conto dice anche di chi è
	const bankLabel = (a: Schemas['BankAccount']) =>
		data.entities.length > 1
			? `${a.name} · ${data.entities.find((e) => e.id === a.legal_entity_id)?.name ?? ''}`
			: a.name;
	const params = $derived(page.url.searchParams);
	const filterFields = $derived<FilterField[]>([
		...(data.banks.length > 1 && data.account
			? [
					{
						key: 'conto',
						label: m.bank_account(),
						icon: LandmarkIcon,
						kind: 'select' as const,
						fixed: true,
						default: [data.account.id],
						options: data.banks.map((a) => ({ value: a.id, label: bankLabel(a) }))
					}
				]
			: []),
		{
			key: 'periodo',
			label: m.lc_period(),
			icon: CalendarIcon,
			kind: 'date-range',
			params: ['dal', 'al']
		},
		{ key: 'importo', label: m.lc_amount(), icon: EuroIcon, kind: 'amount-range' },
		{
			key: 'verso',
			label: m.ledger_direction(),
			icon: ArrowDownUpIcon,
			kind: 'select',
			options: [
				{ value: 'in', label: m.ledger_in() },
				{ value: 'out', label: m.ledger_out() }
			]
		},
		{ key: 'abbinata', label: m.lc_bank_assigned(), icon: LinkIcon, kind: 'bool' }
	]);
	const shown = $derived.by(() => {
		const p = (k: string) => params.get(k) ?? '';
		const [from, to, min, max, dir, done] = [
			'dal',
			'al',
			'importo_da',
			'importo_a',
			'verso',
			'abbinata'
		].map(p);
		const text = p('cerca').toLowerCase();
		return data.transactions.filter(
			(t) =>
				(!from || t.booked_on >= from) &&
				(!to || t.booked_on <= to) &&
				(!min || Math.abs(t.amount_cents) >= Number(min) * 100) &&
				(!max || Math.abs(t.amount_cents) <= Number(max) * 100) &&
				(!dir || (dir === 'in') === t.amount_cents > 0) &&
				(!done || t.assigned === (done === '1')) &&
				(!text || `${t.description} ${t.counterparty ?? ''}`.toLowerCase().includes(text))
		);
	});
	function clearFilters() {
		const next = cleared(params, filterFields, ['cerca']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	let report = $state<Schemas['BankImport'] | null>(null);
	let error = $state<string | null>(null);

	let importing = $state(false);
	let target = $state('');
	let file = $state<FileList | undefined>();

	function show(id: string) {
		const url = resolve('/(app)/banca');
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- url viene da resolve()
		return goto(`${url}?conto=${id}`, { reset: false });
	}

	function startImport() {
		target = data.account?.id ?? '';
		file = undefined;
		importing = true;
	}

	async function upload() {
		const chosen = file?.[0];
		if (!target || !chosen) throw new UserError(m.bank_import_pick());
		report = await api<Schemas['BankImport']>(`/bank/import?cash_account_id=${target}`, {
			method: 'POST',
			body: chosen
		});
		if (target !== data.account?.id) await show(target);
	}

	async function match(t: Schemas['BankTransaction'], items: Schemas['Suggestion'][]) {
		error = null;
		try {
			await api(`/bank/transactions/${t.id}/match`, {
				method: 'POST',
				body: {
					installment_ids: items.map((s) => s.installment_id),
					payer_person_id: items[0].payer_person_id
				} satisfies Schemas['MatchInput']
			});
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
</script>

<svelte:head><title>{m.bank_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.bank_title()} description={m.bank_description()}>
	<Button disabled={!data.account} onclick={startImport}>
		<UploadIcon data-icon="inline-start" />
		{m.bank_upload()}
	</Button>
</PageHeader>

{#if report}
	<Alert.Root>
		<CircleCheckIcon />
		<Alert.Title>
			{m.bank_report({
				imported: report.imported,
				duplicates: report.duplicates,
				matched: report.matched
			})}
		</Alert.Title>
	</Alert.Root>
{/if}
{#if error}<ErrorAlert message={error} />{/if}

{#snippet dateCell(t: Schemas['BankTransaction'])}
	<span class="whitespace-nowrap">{date(t.booked_on)}</span>
{/snippet}
{#snippet movementCell(t: Schemas['BankTransaction'])}
	<span class="block max-w-md">{t.description}</span>
	{#if t.counterparty}
		<span class="block max-w-md text-xs text-muted-foreground">{t.counterparty}</span>
	{/if}
{/snippet}
{#snippet amountCell(t: Schemas['BankTransaction'])}{money(t.amount_cents)}{/snippet}
{#snippet matchCell(t: Schemas['BankTransaction'])}
	{#if t.assigned}
		<span class="text-xs">✓ {t.matched_label || m.bank_matched()}</span>
	{/if}
{/snippet}
{#snippet rowMenu(t: Schemas['BankTransaction'])}
	{#if t.assigned}
		<RowMenu
			name={t.description}
			actions={[
				{
					label: m.bank_open_row(),
					href: `${resolve('/(app)/banca/[id]', { id: t.id })}?conto=${data.account?.id}`
				},
				{ label: m.bank_unmatch(), onselect: () => (unmatching = t) }
			]}
		/>
	{:else}
		<RowMenu
			name={t.description}
			actions={[
				...t.suggestions.map((s) => ({
					label: m.bank_match_with({
						name: s.person_name,
						item: `${s.description} · ${date(s.due_date)}`
					}),
					onselect: () => match(t, [s])
				})),
				...(t.combined.length
					? [
							{
								label: m.bank_match_combined({
									count: t.combined.length,
									names: [...new Set(t.combined.map((s) => s.person_name))].join(', ')
								}),
								onselect: () => match(t, t.combined)
							}
						]
					: []),
				{
					label: m.bank_assign(),
					href: `${resolve('/(app)/banca/[id]', { id: t.id })}?conto=${data.account?.id}`
				}
			]}
		/>
	{/if}
{/snippet}
{#snippet toAccounts()}
	<Button size="sm" variant="outline" href={resolve('/(app)/contabilita')}>{m.nav_ledger()}</Button>
{/snippet}

{#if !data.account}
	<EmptyState
		title={m.bank_no_account()}
		description={m.bank_no_account_hint()}
		action={toAccounts}
	/>
{:else}
	<FilterBar fields={filterFields} searchLabel={m.bank_search()}></FilterBar>
	<p class="text-sm text-muted-foreground">{m.bank_open({ count: open.length })}</p>
	<DataTable
		rows={shown}
		key={(t) => t.id}
		label={m.bank_title()}
		name={(t) => t.description}
		menu={rowMenu}
		columns={[
			{ label: m.bank_date(), cell: dateCell, sort: 'data', value: (t) => t.booked_on },
			{
				label: m.bank_movement(),
				cell: movementCell,
				primary: true,
				sort: 'movimento',
				value: (t) => t.description
			},
			{
				label: m.prices_amount(),
				cell: amountCell,
				right: true,
				end: true,
				sort: 'importo',
				value: (t) => t.amount_cents
			},
			{
				label: m.bank_match(),
				cell: matchCell,
				sort: 'abbinamento',
				value: (t) => t.matched_label ?? ''
			}
		] satisfies Column<Schemas['BankTransaction']>[]}
		empty={{ title: m.bank_empty_title(), description: m.bank_empty_hint() }}
		filtered={filtering(params, filterFields, ['cerca'])}
		onclear={clearFilters}
		defaultSort="-data"
	/>
{/if}

<FormDialog
	bind:open={importing}
	title={m.bank_upload()}
	description={m.bank_empty_hint()}
	submitLabel={m.bank_import_submit()}
	onsubmit={upload}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="import-account">{m.bank_account()}</Field.FieldLabel>
			<Choice
				id="import-account"
				items={data.banks.map((a) => ({ value: a.id, label: bankLabel(a) }))}
				bind:value={target}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="import-file">{m.bank_import_file()}</Field.FieldLabel>
			<Input id="import-file" type="file" accept=".csv,.xlsx" required bind:files={file} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={() => !!unmatching, (v) => !v && (unmatching = null)}
	destructive
	title={m.bank_unmatch_title()}
	description={m.bank_unmatch_hint()}
	submitLabel={m.bank_unmatch()}
	onsubmit={() => api(`/bank/transactions/${unmatching?.id}/match`, { method: 'DELETE' })}
/>
