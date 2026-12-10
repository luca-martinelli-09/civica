<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import * as Card from '#lib/components/ui/card/index.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { categoryName } from '#lib/membership.js';

	/** Un'adesione della persona: periodi e quote, stato e numero socio, con la loro storia. */
	let { member, types }: { member: Schemas['Member']; types: Schemas['MembershipType'][] } =
		$props();
	const id = $derived(member.id);

	let detail = $state<Schemas['MemberDetail'] | null>(null);
	let rules = $state<Schemas['StatusRule'][]>([]);
	let manual = $state<Schemas['StatusRule'][]>([]);
	let error = $state<string | null>(null);
	// la quota pagata: periodo coperto, e con un importo l'incasso con la ricevuta
	let fee = $state({
		on: new Date().toLocaleDateString('sv'),
		euros: 0,
		method: 'cash',
		receipt: true
	});
	const methods = [
		{ value: 'cash', label: m.fee_method_cash() },
		{ value: 'bank_transfer', label: m.fee_method_bank_transfer() },
		{ value: 'pos', label: m.fee_method_pos() },
		{ value: 'check', label: m.fee_method_check() },
		{ value: 'other', label: m.fee_method_other() }
	];
	let status = $state({ code: '', reason: '', ref: '' });
	// numero socio: si cambia da chi gestisce la struttura (la numerazione di prima)
	let number = $state<number | null>(null);

	const date = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const fail = (e: unknown) => (error = e instanceof ApiError ? e.message : m.error_internal());

	async function load(memberId: string) {
		error = null;
		try {
			detail = await api<Schemas['MemberDetail']>(`/memberships/${memberId}`);
			number = detail.member.member_number;
			const type = types.find((t) => t.id === detail!.member.membership_type_id);
			fee = { ...fee, euros: (type?.fee_cents ?? 0) / 100 };
			rules = await api<Schemas['StatusRule'][]>(
				`/membership-status-rules?legal_entity_id=${detail.member.legal_entity_id}`
			);
			manual = rules.filter(
				(r) =>
					r.is_manual &&
					(!r.membership_type_id || r.membership_type_id === detail!.member.membership_type_id)
			);
			status = { code: manual[0]?.code ?? '', reason: '', ref: '' };
		} catch (e) {
			fail(e);
		}
	}

	$effect(() => {
		load(id);
	});

	async function act(run: () => Promise<unknown>) {
		error = null;
		try {
			await run();
			await invalidateAll();
			await load(id);
		} catch (e) {
			fail(e);
		}
	}

	const addFee = () =>
		act(() =>
			api(`/memberships/${id}/fees`, {
				method: 'POST',
				body: {
					paid_on: fee.on,
					amount_cents: Math.round(Number(fee.euros || 0) * 100),
					method: fee.method,
					issue_receipt: fee.receipt
				} satisfies Schemas['FeeInput']
			})
		);

	const saveNumber = () =>
		act(() =>
			api(`/memberships/${id}/number`, {
				method: 'PUT',
				body: { member_number: Number(number) } satisfies Schemas['NumberChange']
			})
		);

	const setStatus = (code: string | null) =>
		act(() =>
			api(`/memberships/${id}/status`, {
				method: 'PUT',
				body: {
					code,
					reason: status.reason || m.members_back_to_auto(),
					ref: status.ref || null
				} satisfies Schemas['ManualStatus']
			})
		);

	const label = (code: string | null | undefined) =>
		rules.find((r) => r.code === code)?.label ?? code ?? '—';
</script>

<Card.Root>
	<Card.Header>
		<Card.Title>
			<h2>
				{member.type_name ?? m.members_title()} · {m.members_number()}
				<span class="font-mono">{member.member_number}</span>
			</h2>
		</Card.Title>
		<Card.Description class="flex flex-wrap items-center gap-2">
			{#if member.status_code}
				<Badge variant={member.counts_as_member ? 'secondary' : 'outline'}>
					{member.status_label ?? member.status_code}
				</Badge>
				{#if member.status_is_manual}<span>{m.members_manual()}</span>{/if}
			{/if}
			<span>{categoryName(types, member.category, member.membership_type_id)}</span>
			{#if member.covered_until}
				<span>· {m.members_covered()} {date(member.covered_until)}</span>
			{/if}
			{#if member.ended_on}<span>· {m.members_ended({ date: date(member.ended_on) })}</span>{/if}
		</Card.Description>
	</Card.Header>

	{#if error}<Card.Content><ErrorAlert message={error} /></Card.Content>{/if}

	{#if detail}
		<Card.Content class="grid items-start gap-6 lg:grid-cols-3">
			<section class="flex flex-col gap-3">
				<h3 class="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
					{m.members_periods()}
				</h3>
				{#if detail.periods.length === 0}
					<p class="text-sm text-muted-foreground">{m.members_periods_empty()}</p>
				{:else}
					<ul class="flex flex-col gap-1 text-sm">
						{#each detail.periods as p (p.id)}
							<li>{m.members_period({ from: date(p.starts_on), to: date(p.ends_on) })}</li>
						{/each}
					</ul>
				{/if}
				{#if !detail.member.ended_on}
					<Field.FieldGroup class="gap-3 rounded-md border p-3">
						<div class="grid gap-3 sm:grid-cols-2">
							<Field.Field>
								<Field.FieldLabel for="member-paid-{id}">{m.members_paid_on()}</Field.FieldLabel>
								<Input id="member-paid-{id}" type="date" bind:value={fee.on} />
							</Field.Field>
							<Field.Field>
								<Field.FieldLabel for="member-fee-{id}">{m.fee_amount()}</Field.FieldLabel>
								<Input
									id="member-fee-{id}"
									type="number"
									min="0"
									step="0.01"
									bind:value={fee.euros}
								/>
							</Field.Field>
						</div>
						{#if Number(fee.euros) > 0}
							<Field.Field>
								<Field.FieldLabel for="member-method-{id}">{m.fee_method()}</Field.FieldLabel>
								<Choice id="member-method-{id}" items={methods} bind:value={fee.method} />
							</Field.Field>
							<Field.Field orientation="horizontal">
								<Checkbox id="member-receipt-{id}" bind:checked={fee.receipt} />
								<Field.FieldLabel for="member-receipt-{id}" class="font-normal"
									>{m.fee_receipt()}</Field.FieldLabel
								>
							</Field.Field>
						{:else}
							<Field.FieldDescription>{m.fee_free_hint()}</Field.FieldDescription>
						{/if}
						<Button variant="outline" class="self-start" onclick={addFee}
							>{m.members_add_period()}</Button
						>
					</Field.FieldGroup>
				{/if}
			</section>

			{#if detail.can_edit_number || (manual.length > 0 && !detail.member.ended_on)}
				<section class="flex flex-col gap-3">
					<h3 class="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
						{m.members_set_status()}
					</h3>
					{#if detail.can_edit_number}
						<div class="flex items-end gap-2">
							<Field.Field class="w-40">
								<Field.FieldLabel for="member-number-{id}">{m.members_number()}</Field.FieldLabel>
								<Input id="member-number-{id}" type="number" min="1" bind:value={number} />
							</Field.Field>
							<Button
								variant="outline"
								disabled={!number || number === detail.member.member_number}
								onclick={saveNumber}>{m.members_number_save()}</Button
							>
						</div>
					{/if}
					{#if manual.length > 0 && !detail.member.ended_on}
						<Choice
							id="member-status-{id}"
							aria-label={m.members_set_status()}
							items={manual.map((r) => ({ value: r.code, label: r.label }))}
							bind:value={status.code}
						/>
						<div class="grid gap-3 sm:grid-cols-2">
							<Field.Field>
								<Field.FieldLabel for="member-reason-{id}">{m.members_reason()}</Field.FieldLabel>
								<Input id="member-reason-{id}" bind:value={status.reason} />
							</Field.Field>
							<Field.Field>
								<Field.FieldLabel for="member-ref-{id}">{m.members_ref()}</Field.FieldLabel>
								<Input id="member-ref-{id}" bind:value={status.ref} />
							</Field.Field>
						</div>
						<div class="flex flex-wrap gap-2">
							<Button disabled={!status.reason} onclick={() => setStatus(status.code)}>
								{m.members_apply_status()}
							</Button>
							{#if detail.member.status_is_manual}
								<Button variant="ghost" onclick={() => setStatus(null)}>
									{m.members_back_to_auto()}
								</Button>
							{/if}
						</div>
					{/if}
				</section>
			{/if}

			<section class="flex flex-col gap-3">
				<h3 class="text-xs font-semibold tracking-wide text-muted-foreground uppercase">
					{m.members_history()}
				</h3>
				{#if detail.history.length === 0}<p class="text-sm text-muted-foreground">—</p>{/if}
				<ul class="flex flex-col gap-2 text-sm">
					{#each detail.history as h, i (i)}
						<li class="flex flex-col">
							<span>{label(h.from_code)} → {label(h.to_code)}</span>
							<span class="text-xs text-muted-foreground">
								{date(h.changed_at)} · {h.by_account_id ? h.reason : m.members_history_auto()}
								{#if h.ref}· {h.ref}{/if}
							</span>
						</li>
					{/each}
				</ul>
			</section>
		</Card.Content>
	{/if}
</Card.Root>
