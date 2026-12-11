<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** I conti con il saldo a fine periodo, da confrontare con l'estratto della banca. */
	let {
		accounts,
		entities
	}: {
		accounts: Schemas['CashAccounts'];
		entities: { id: string; name: string }[];
	} = $props();

	const day = (d: string) => new Date(d).toLocaleDateString(getLocale(), { dateStyle: 'medium' });
	const methods: [string, () => string][] = [
		['cash', m.ledger_method_cash],
		['bank_transfer', m.ledger_method_bank_transfer],
		['card', m.ledger_method_card],
		['pos', m.ledger_method_pos],
		['check', m.ledger_method_check],
		['voucher', m.ledger_method_voucher],
		['other', m.ledger_method_other]
	];

	// saldo dell'estratto scritto a mano: la differenza si vede subito
	let statement = $state<Record<string, number | null>>({});

	let open = $state(false);
	let editing = $state<string | null>(null);
	let form = $state({ entity: '', kind: 'bank', name: '', methods: [] as string[], active: true });
	function start(a: Schemas['CashAccount'] | null) {
		editing = a?.id ?? null;
		form = a
			? {
					entity: a.legal_entity_id,
					kind: a.kind,
					name: a.name,
					methods: [...a.methods],
					active: a.active
				}
			: { entity: entities[0]?.id ?? '', kind: 'bank', name: '', methods: [], active: true };
		open = true;
	}
	const save = () => {
		const body = {
			legal_entity_id: form.entity,
			kind: form.kind,
			name: form.name,
			methods: form.methods,
			active: form.active
		} satisfies Schemas['CashAccountInput'];
		return editing
			? api(`/cash-accounts/${editing}`, { method: 'PUT', body })
			: api('/cash-accounts', { method: 'POST', body });
	};

	let openingOpen = $state(false);
	let opening = $state({ account: '', on: '', euros: 0 });
	function startOpening(a: Schemas['CashAccount']) {
		opening = {
			account: a.id,
			on: a.opening_on ?? `${accounts.on.slice(0, 4)}-01-01`,
			euros: a.opening_cents / 100
		};
		openingOpen = true;
	}
	const saveOpening = () =>
		api(`/cash-accounts/${opening.account}/opening`, {
			method: 'PUT',
			body: {
				opening_on: opening.on,
				opening_cents: Math.round(opening.euros * 100)
			} satisfies Schemas['OpeningInput']
		});
</script>

<PageSection title={m.ledger_accounts({ date: day(accounts.on) })}>
	{#snippet description()}{m.ledger_accounts_hint()}{/snippet}
	{#snippet action()}<Button size="sm" variant="outline" onclick={() => start(null)}
			>{m.ledger_new_account()}</Button
		>{/snippet}
	<div class="flex flex-col gap-3">
		{#if accounts.accounts.length === 0 || accounts.unassigned > 0}
			<!-- un solo avviso: senza conti, o con movimenti che nessun conto raccoglie -->
			<Alert.Root>
				<Alert.Title>
					{accounts.accounts.length === 0
						? m.ledger_no_accounts_title()
						: m.ledger_unassigned({ count: accounts.unassigned })}
				</Alert.Title>
				<Alert.Description class="flex flex-col items-start gap-2">
					<span>
						{accounts.accounts.length === 0 ? m.ledger_no_accounts() : m.ledger_unassigned_hint()}
					</span>
					<Button size="sm" onclick={() => start(null)}>{m.ledger_new_account()}</Button>
				</Alert.Description>
			</Alert.Root>
		{/if}
		<ul class="grid gap-3 sm:grid-cols-2 xl:grid-cols-3">
			{#each accounts.accounts as a (a.id)}
				{@const diff =
					statement[a.id] == null
						? null
						: Math.round((statement[a.id] ?? 0) * 100) - a.balance_cents}
				<li class="flex flex-col gap-2 rounded-md border p-3 text-sm">
					<div class="flex items-center gap-2">
						<span class="flex-1 font-medium">{a.name}</span>
						{#if !a.active}<Badge variant="outline">{m.ledger_inactive()}</Badge>{/if}
						<Button size="sm" variant="ghost" onclick={() => start(a)}>{m.edit()}</Button>
					</div>
					<span class="text-2xl font-[650] tabular-nums">{money(a.balance_cents)}</span>
					<button
						type="button"
						class="text-left text-muted-foreground underline-offset-4 hover:underline"
						onclick={() => startOpening(a)}
					>
						{a.opening_on
							? m.ledger_opening({ amount: money(a.opening_cents), date: day(a.opening_on) })
							: m.ledger_set_opening()}
					</button>
					<span class="text-muted-foreground">
						{a.methods.map((x) => methods.find(([k]) => k === x)?.[1]() ?? x).join(', ') ||
							m.ledger_no_methods()}
					</span>
					<Field.Field orientation="horizontal">
						<Field.FieldLabel for={`st-${a.id}`} class="flex-1 font-normal">
							{m.ledger_statement()}
						</Field.FieldLabel>
						<Input
							id={`st-${a.id}`}
							class="w-32"
							type="number"
							step="0.01"
							bind:value={statement[a.id]}
						/>
					</Field.Field>
					{#if diff !== null}
						<Badge variant={diff === 0 ? 'secondary' : 'destructive'}>
							{diff === 0
								? m.ledger_statement_ok()
								: m.ledger_statement_diff({ amount: money(diff) })}
						</Badge>
					{/if}
				</li>
			{/each}
		</ul>
	</div>
</PageSection>

<FormDialog
	bind:open
	title={editing ? m.ledger_edit_account() : m.ledger_new_account()}
	onsubmit={save}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="ac-name">{m.ledger_account_name()}</Field.FieldLabel>
				<Input id="ac-name" required bind:value={form.name} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="ac-kind">{m.ledger_account_kind()}</Field.FieldLabel>
				<Choice
					id="ac-kind"
					items={[
						{ value: 'bank', label: m.ledger_bank() },
						{ value: 'cash', label: m.ledger_cash() }
					]}
					bind:value={form.kind}
				/>
			</Field.Field>
			{#if entities.length > 1 && !editing}
				<Field.Field>
					<Field.FieldLabel for="ac-entity">{m.ms_entity()}</Field.FieldLabel>
					<Choice
						id="ac-entity"
						items={entities.map((e) => ({ value: e.id, label: e.name }))}
						bind:value={form.entity}
					/>
				</Field.Field>
			{/if}
		</div>
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{m.ledger_methods()}</Field.FieldLegend>
			<Field.FieldDescription>{m.ledger_methods_hint()}</Field.FieldDescription>
			<div class="grid grid-cols-2 gap-x-4">
				{#each methods as [code, label] (code)}
					<label class="flex min-h-11 items-center gap-2 text-sm">
						<Checkbox
							checked={form.methods.includes(code)}
							onCheckedChange={(on) =>
								(form.methods = on
									? [...form.methods, code]
									: form.methods.filter((x) => x !== code))}
						/>
						{label()}
					</label>
				{/each}
			</div>
		</Field.FieldSet>
		{#if editing}
			<label class="flex min-h-11 items-center gap-3 text-sm">
				<Checkbox bind:checked={form.active} />
				{m.ledger_active()}
			</label>
		{/if}
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={openingOpen}
	title={m.ledger_set_opening()}
	description={m.ledger_opening_hint()}
	onsubmit={saveOpening}
>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="op-on">{m.ledger_opening_on()}</Field.FieldLabel>
			<DatePicker id="op-on" required bind:value={opening.on} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="op-amount">{m.ledger_amount()}</Field.FieldLabel>
			<Input id="op-amount" type="number" step="0.01" required bind:value={opening.euros} />
		</Field.Field>
	</div>
</FormDialog>
