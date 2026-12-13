<script lang="ts">
	import { api, ApiError, UserError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import FormPage from '#lib/components/app/form-page.svelte';
	import FormSection from '#lib/components/app/form-section.svelte';
	import SearchChoice from '#lib/components/app/search-choice.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import { date } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money } from '#lib/revenue.js';

	/** «Assegna come…»: la riga dell'estratto conto diventa il movimento che è davvero. */
	let {
		transaction,
		cancelHref,
		account,
		accounts,
		units,
		tags,
		categories
	}: {
		transaction: Schemas['BankTransaction'];
		/** Dove porta Annulla; assegnata, la riga resta aperta e mostra il movimento. */
		cancelHref: string;
		account: Schemas['BankAccount'];
		accounts: Schemas['BankAccount'][];
		units: Schemas['Unit'][];
		tags: Schemas['Tag'][];
		categories: Schemas['RevenueCategory'][];
	} = $props();

	type Kind = 'installments' | 'charge' | 'membership' | 'entry' | 'expense' | 'transfer';
	const incoming = $derived(transaction.amount_cents > 0);
	const kinds = $derived(
		(incoming
			? ['installments', 'charge', 'membership', 'entry', 'transfer']
			: ['expense', 'entry', 'transfer']) as Kind[]
	);
	const kindLabel: Record<Kind, () => string> = {
		installments: m.bank_assign_installments,
		charge: m.bank_assign_charge,
		membership: m.bank_assign_membership,
		entry: m.bank_assign_entry,
		expense: m.bank_assign_expense,
		transfer: m.bank_assign_transfer
	};

	let kind = $state<Kind>('installments');
	let person = $state<Schemas['PersonRow'] | null>(null);
	let charges = $state<Schemas['Charge'][]>([]);
	let picked = $state<string[]>([]);
	let members = $state<Schemas['Member'][]>([]);
	let membership = $state('');
	let description = $state('');
	let unit = $state('');
	let category = $state('');
	let tag = $state('');
	let supplier = $state('');
	let other = $state('');
	let loadError = $state<string | null>(null);
	const failed = (e: unknown) =>
		(loadError = e instanceof ApiError ? e.message : m.error_internal());

	$effect(() => {
		kind = kinds[0];
		description = transaction.description;
	});

	// le rate aperte della persona scelta
	$effect(() => {
		const id = person?.id;
		charges = [];
		picked = [];
		if (!id || kind !== 'installments') return;
		let stale = false;
		api<Schemas['Charge'][]>(`/persons/${id}/charges`)
			.then((c) => !stale && (charges = c))
			.catch(failed);
		return () => (stale = true);
	});

	// i soci dell'ente giuridico, chiesti una volta sola: un elenco vuoto non li richiede di nuovo
	let membersOf: string | null = null;
	$effect(() => {
		const entity = account.legal_entity_id;
		if (kind !== 'membership' || membersOf === entity) return;
		membersOf = entity;
		let stale = false;
		api<Schemas['Member'][]>(`/memberships?legal_entity_id=${entity}`)
			.then((list) => !stale && (members = list))
			.catch((e) => !stale && failed(e));
		return () => (stale = true);
	});

	const installments = $derived(
		charges
			.filter((c) => !c.cancelled)
			.flatMap((c) =>
				c.installments
					.filter((i) => !i.cancelled && i.amount_cents > i.paid_cents)
					.map((i) => ({ ...i, label: c.description, left: i.amount_cents - i.paid_cents }))
			)
	);
	const others = $derived(
		accounts.filter((a) => a.id !== account.id && a.legal_entity_id === account.legal_entity_id)
	);
	const optional = (v: string) => v || null;

	async function save() {
		if (kind === 'installments') {
			if (!person || picked.length === 0) throw new UserError(m.bank_assign_pick_installments());
			return api(`/bank/transactions/${transaction.id}/match`, {
				method: 'POST',
				body: {
					installment_ids: picked,
					payer_person_id: person.id
				} satisfies Schemas['MatchInput']
			});
		}
		if (kind === 'charge' && !person) throw new UserError(m.bank_assign_pick_person());
		return api(`/bank/transactions/${transaction.id}/assign`, {
			method: 'POST',
			body: {
				kind,
				person_id: person?.id ?? null,
				membership_id: optional(membership),
				description: optional(description.trim()),
				section_id: optional(unit),
				revenue_category: optional(category),
				tag_id: optional(tag),
				supplier: optional(supplier.trim()),
				other_account_id: optional(other)
			} satisfies Schemas['AssignInput']
		});
	}
</script>

<FormPage
	{cancelHref}
	onsubmit={save}
	value={{
		kind,
		person: person?.id,
		picked,
		membership,
		description,
		unit,
		category,
		tag,
		supplier,
		other
	}}
>
	<FormSection title={m.bank_assign()} columns={1}>
		{#if loadError}<ErrorAlert message={loadError} />{/if}
		<Field.Field>
			<Field.FieldLabel for="assign-kind">{m.bank_assign_as()}</Field.FieldLabel>
			<Choice
				id="assign-kind"
				items={kinds.map((k) => ({ value: k, label: kindLabel[k]() }))}
				bind:value={kind}
			/>
		</Field.Field>

		{#if kind === 'installments' || kind === 'charge'}
			<PersonPicker id="assign-person" label={m.bank_assign_person()} bind:person />
		{/if}

		{#if kind === 'installments' && person}
			<Field.FieldSet>
				<Field.FieldLegend variant="label">{m.payments_installments()}</Field.FieldLegend>
				<div data-slot="checkbox-group" class="flex flex-col gap-3">
					{#each installments as i (i.id)}
						<Field.Field orientation="horizontal">
							<Checkbox
								id="assign-{i.id}"
								checked={picked.includes(i.id)}
								onCheckedChange={(v) =>
									(picked = v ? [...picked, i.id] : picked.filter((p) => p !== i.id))}
							/>
							<Field.FieldLabel for="assign-{i.id}" class="flex-1 font-normal">
								<span class="flex-1">{i.label} · {date(i.due_date)}</span>
								<span class="tabular-nums">{money(i.left)}</span>
							</Field.FieldLabel>
						</Field.Field>
					{:else}
						<Field.FieldDescription>{m.bank_assign_no_installments()}</Field.FieldDescription>
					{/each}
				</div>
			</Field.FieldSet>
		{/if}

		{#if kind === 'membership'}
			<Field.Field>
				<Field.FieldLabel for="assign-member">{m.bank_assign_member()}</Field.FieldLabel>
				<SearchChoice
					id="assign-member"
					items={members
						.filter((x) => !x.ended_on)
						.map((x) => ({
							value: x.id,
							label: `${x.first_name} ${x.last_name} · n. ${x.member_number}${x.type_name ? ` · ${x.type_name}` : ''}`
						}))}
					bind:value={membership}
				/>
				<Field.FieldDescription>{m.bank_assign_member_hint()}</Field.FieldDescription>
			</Field.Field>
		{/if}

		{#if kind === 'charge' || kind === 'entry' || kind === 'expense'}
			<Field.Field>
				<Field.FieldLabel for="assign-description">{m.bank_assign_description()}</Field.FieldLabel>
				<Input id="assign-description" required maxlength={500} bind:value={description} />
				{#if kind === 'charge'}
					<Field.FieldDescription>{m.bank_assign_description_hint()}</Field.FieldDescription>
				{/if}
			</Field.Field>
		{/if}

		{#if kind === 'charge'}
			<div class="grid gap-4 md:grid-cols-2">
				<Field.Field>
					<Field.FieldLabel for="assign-unit">{m.bank_assign_unit()}</Field.FieldLabel>
					<Choice
						id="assign-unit"
						items={[
							{ value: '', label: '—' },
							...units
								.filter((u) => u.legal_entity_id === account.legal_entity_id)
								.map((u) => ({ value: u.id, label: u.name }))
						]}
						bind:value={unit}
					/>
				</Field.Field>
				{#if categories.length}
					<Field.Field>
						<Field.FieldLabel for="assign-category">{m.bank_assign_category()}</Field.FieldLabel>
						<Choice
							id="assign-category"
							items={[
								{ value: '', label: '—' },
								...categories.map((c) => ({ value: c.code, label: c.name }))
							]}
							bind:value={category}
						/>
					</Field.Field>
				{/if}
			</div>
		{/if}

		{#if kind === 'expense'}
			<Field.Field>
				<Field.FieldLabel for="assign-supplier">{m.bank_assign_supplier()}</Field.FieldLabel>
				<Input
					id="assign-supplier"
					maxlength={200}
					placeholder={transaction.counterparty ?? ''}
					bind:value={supplier}
				/>
			</Field.Field>
		{/if}

		{#if (kind === 'entry' || kind === 'expense') && tags.length}
			<Field.Field>
				<Field.FieldLabel for="assign-tag">{m.bank_assign_tag()}</Field.FieldLabel>
				<Choice
					id="assign-tag"
					items={[{ value: '', label: '—' }, ...tags.map((t) => ({ value: t.id, label: t.name }))]}
					bind:value={tag}
				/>
			</Field.Field>
		{/if}

		{#if kind === 'transfer'}
			<Field.Field>
				<Field.FieldLabel for="assign-other">
					{incoming ? m.bank_assign_transfer_from() : m.bank_assign_transfer_to()}
				</Field.FieldLabel>
				<Choice
					id="assign-other"
					items={others.map((a) => ({ value: a.id, label: a.name }))}
					bind:value={other}
				/>
			</Field.Field>
		{/if}
	</FormSection>
</FormPage>
