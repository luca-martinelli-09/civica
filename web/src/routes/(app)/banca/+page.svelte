<script lang="ts">
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import UploadIcon from '@lucide/svelte/icons/upload';
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import Choice from '#lib/components/app/choice.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Card from '#lib/components/ui/card/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';
	import AssignDialog from './assign-dialog.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const open = $derived(data.transactions.filter((t) => !t.assigned));
	// con più entità il nome del conto dice anche di chi è
	const bankLabel = (a: Schemas['BankAccount']) =>
		data.entities.length > 1
			? `${a.name} · ${data.entities.find((e) => e.id === a.legal_entity_id)?.name ?? ''}`
			: a.name;
	let report = $state<Schemas['BankImport'] | null>(null);
	let error = $state<string | null>(null);

	let importing = $state(false);
	let target = $state('');
	let file = $state<FileList | undefined>();

	let assigning = $state(false);
	let current = $state<Schemas['BankTransaction'] | null>(null);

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

	function assign(t: Schemas['BankTransaction']) {
		current = t;
		assigning = true;
	}
</script>

<svelte:head><title>{m.bank_title()} · {m.app_name()}</title></svelte:head>

<header class="flex flex-wrap items-end justify-between gap-3">
	<div class="flex flex-col gap-1">
		<h1 class="text-[28px] leading-tight font-[650] tracking-[-0.02em]">{m.bank_title()}</h1>
		<p class="max-w-2xl text-muted-foreground">{m.bank_description()}</p>
	</div>
	<div class="flex flex-wrap items-end gap-3">
		{#if data.banks.length > 1 && data.account}
			<Field.Field class="w-64">
				<Field.FieldLabel for="bank-account">{m.bank_account()}</Field.FieldLabel>
				<Choice
					id="bank-account"
					items={data.banks.map((a) => ({ value: a.id, label: bankLabel(a) }))}
					value={data.account.id}
					onchange={(v) => show(v)}
				/>
			</Field.Field>
		{/if}
		<Button disabled={!data.account} onclick={startImport}>
			<UploadIcon data-icon="inline-start" />
			{m.bank_upload()}
		</Button>
	</div>
</header>

{#if report}
	<Alert.Root class="max-w-4xl">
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

{#if !data.account}
	<Empty.Root>
		<Empty.Header>
			<Empty.Title>{m.bank_no_account()}</Empty.Title>
			<Empty.Description>{m.bank_no_account_hint()}</Empty.Description>
		</Empty.Header>
		<Empty.Content>
			<Button variant="outline" href={resolve('/(app)/contabilita')}>{m.nav_ledger()}</Button>
		</Empty.Content>
	</Empty.Root>
{:else if data.transactions.length === 0}
	<Empty.Root>
		<Empty.Header>
			<Empty.Title>{m.bank_empty()}</Empty.Title>
			<Empty.Description>{m.bank_empty_hint()}</Empty.Description>
		</Empty.Header>
	</Empty.Root>
{:else}
	<p class="text-sm text-muted-foreground">{m.bank_open({ count: open.length })}</p>
	<Card.Root class="max-w-6xl py-0">
		<Table.Root>
			<Table.Header>
				<Table.Row>
					<Table.Head>{m.bank_date()}</Table.Head>
					<Table.Head>{m.bank_movement()}</Table.Head>
					<Table.Head class="text-right">{m.prices_amount()}</Table.Head>
					<Table.Head>{m.bank_match()}</Table.Head>
				</Table.Row>
			</Table.Header>
			<Table.Body>
				{#each data.transactions as t (t.id)}
					<Table.Row>
						<Table.Cell class="whitespace-nowrap">{date(t.booked_on)}</Table.Cell>
						<Table.Cell class="max-w-md whitespace-normal">
							<span class="block truncate">{t.description}</span>
							{#if t.counterparty}
								<span class="block truncate text-xs text-muted-foreground">{t.counterparty}</span>
							{/if}
						</Table.Cell>
						<Table.Cell class="text-right tabular-nums">{money(t.amount_cents)}</Table.Cell>
						<Table.Cell class="whitespace-normal">
							{#if t.assigned}
								<span class="text-xs">✓ {t.matched_label || m.bank_matched()}</span>
							{:else}
								<div class="flex flex-col items-start gap-1">
									{#each t.suggestions as s (s.installment_id)}
										<Button size="sm" variant="outline" onclick={() => match(t, [s])}>
											{m.bank_match_with({
												name: s.person_name,
												item: `${s.description} · ${date(s.due_date)}`
											})}
										</Button>
									{/each}
									{#if t.combined.length}
										<Button size="sm" variant="outline" onclick={() => match(t, t.combined)}>
											{m.bank_match_combined({
												count: t.combined.length,
												names: [...new Set(t.combined.map((s) => s.person_name))].join(', ')
											})}
										</Button>
									{/if}
									<Button size="sm" variant="ghost" onclick={() => assign(t)}>
										{m.bank_assign()}
									</Button>
								</div>
							{/if}
						</Table.Cell>
					</Table.Row>
				{/each}
			</Table.Body>
		</Table.Root>
	</Card.Root>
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

{#if data.account}
	<AssignDialog
		bind:open={assigning}
		transaction={current}
		account={data.account}
		accounts={data.accounts}
		units={data.units}
		tags={data.tags}
		categories={data.categories}
	/>
{/if}
