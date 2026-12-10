<script lang="ts">
	import { page } from '$app/state';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Empty from '#lib/components/ui/empty/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as Table from '#lib/components/ui/table/index.js';
	import { categoryName } from '#lib/membership.js';
	import { m } from '#lib/paraglide/messages.js';
	import { getLocale } from '#lib/paraglide/runtime.js';

	/** Un'adesione della persona: riepilogo, quote pagate, storico e azioni del socio. */
	let { member, types }: { member: Schemas['Member']; types: Schemas['MembershipType'][] } =
		$props();
	// la scheda del socio: la persona o l'ente (soci enti, col rappresentante)
	const memberPage = $derived(
		member.organization_id
			? resolve('/(app)/organizzazioni/[id]', { id: member.organization_id })
			: resolve('/(app)/persone/[id]', { id: member.party_id })
	);
	const onMemberPage = $derived(page.params.id === member.party_id);
	const id = $derived(member.id);

	let detail = $state<Schemas['MemberDetail'] | null>(null);
	let rules = $state<Schemas['StatusRule'][]>([]);
	let manual = $state<Schemas['StatusRule'][]>([]);
	let error = $state<string | null>(null);

	const methods = [
		{ value: 'cash', label: m.fee_method_cash() },
		{ value: 'bank_transfer', label: m.fee_method_bank_transfer() },
		{ value: 'pos', label: m.fee_method_pos() },
		{ value: 'check', label: m.fee_method_check() },
		{ value: 'other', label: m.fee_method_other() }
	];
	const methodName = (code: string | null | undefined) =>
		methods.find((x) => x.value === code)?.label ?? code ?? '—';

	const date = (iso: string) =>
		new Date(`${iso.slice(0, 10)}T12:00:00`).toLocaleDateString(getLocale());
	const euros = (cents: number) =>
		new Intl.NumberFormat(getLocale(), { style: 'currency', currency: 'EUR' }).format(cents / 100);
	const today = new Date().toLocaleDateString('sv');
	const soon = new Date(Date.now() + 30 * 864e5).toLocaleDateString('sv');

	async function load(memberId: string) {
		error = null;
		try {
			detail = await api<Schemas['MemberDetail']>(`/memberships/${memberId}`);
			rules = await api<Schemas['StatusRule'][]>(
				`/membership-status-rules?legal_entity_id=${detail.member.legal_entity_id}`
			);
			manual = rules.filter(
				(r) =>
					r.is_manual &&
					(!r.membership_type_id || r.membership_type_id === detail!.member.membership_type_id)
			);
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	$effect(() => {
		load(id);
	});
	// dopo ogni modifica: la scheda (stato, copertura) e il dettaglio
	const refresh = async () => {
		await invalidateAll();
		await load(id);
	};

	const label = (code: string | null | undefined) =>
		rules.find((r) => r.code === code)?.label ?? code ?? '—';

	// registra quota
	let feeOpen = $state(false);
	let fee = $state({ on: today, euros: 0, method: 'cash', receipt: true });
	function openFee() {
		const type = types.find((t) => t.id === member.membership_type_id);
		fee = { on: today, euros: (type?.fee_cents ?? 0) / 100, method: 'cash', receipt: true };
		feeOpen = true;
	}
	const addFee = () =>
		api(`/memberships/${id}/fees`, {
			method: 'POST',
			body: {
				paid_on: fee.on,
				amount_cents: Math.round(Number(fee.euros || 0) * 100),
				method: fee.method,
				issue_receipt: fee.receipt
			} satisfies Schemas['FeeInput']
		}).then(refresh);

	// numero socio
	let numberOpen = $state(false);
	let number = $state<number | null>(null);
	const saveNumber = () =>
		api(`/memberships/${id}/number`, {
			method: 'PUT',
			body: { member_number: Number(number) } satisfies Schemas['NumberChange']
		}).then(refresh);

	// stato manuale
	let statusOpen = $state(false);
	let status = $state({ code: '', reason: '', ref: '' });
	const setStatus = (code: string | null) =>
		api(`/memberships/${id}/status`, {
			method: 'PUT',
			body: {
				code,
				reason: status.reason || m.members_back_to_auto(),
				ref: status.ref || null
			} satisfies Schemas['ManualStatus']
		}).then(refresh);

	// correzione e eliminazione di un periodo
	let editing = $state<Schemas['PaidPeriod'] | null>(null);
	let range = $state({ from: '', to: '' });
	const savePeriod = () =>
		api(`/memberships/${id}/periods/${editing!.id}`, {
			method: 'PUT',
			body: { starts_on: range.from, ends_on: range.to } satisfies Schemas['PeriodChange']
		}).then(refresh);
	let blocked = $state(false);
	let confirmation = $state<Confirmation | null>(null);
	const periodText = (p: Schemas['PaidPeriod']) =>
		m.members_period({ from: date(p.starts_on), to: date(p.ends_on) });
	function removePeriod(p: Schemas['PaidPeriod']) {
		if ((p.paid_cents ?? 0) > 0) {
			blocked = true;
			return;
		}
		confirmation = {
			title: m.ms_fee_delete({ period: periodText(p) }),
			detail: m.ms_fee_delete_detail(),
			run: () => api(`/memberships/${id}/periods/${p.id}`, { method: 'DELETE' }).then(refresh)
		};
	}

	const totalPaid = $derived((detail?.periods ?? []).reduce((s, p) => s + (p.paid_cents ?? 0), 0));

	type Event = {
		on: string;
		title: string;
		detail?: string;
		tone: 'start' | 'fee' | 'status' | 'end';
	};
	const events = $derived.by<Event[]>(() => {
		if (!detail) return [];
		const d = detail.member;
		const out: Event[] = [];
		if (d.admitted_on)
			out.push({
				on: d.admitted_on,
				title: m.ms_ev_admitted(),
				detail: d.admission_ref ?? undefined,
				tone: 'start'
			});
		for (const p of detail.periods)
			out.push({
				on: p.paid_on ?? p.starts_on,
				title: m.ms_ev_fee({ from: date(p.starts_on), to: date(p.ends_on) }),
				detail: p.paid_cents ? `${euros(p.paid_cents)} · ${methodName(p.method)}` : undefined,
				tone: 'fee'
			});
		for (const h of detail.history)
			out.push({
				on: h.changed_at,
				title: m.ms_ev_status({ to: label(h.to_code) }),
				detail: [
					h.from_code ? m.ms_ev_status_from({ from: label(h.from_code) }) : null,
					h.by_account_id ? h.reason : m.members_history_auto(),
					h.ref
				]
					.filter(Boolean)
					.join(' · '),
				tone: 'status'
			});
		if (d.ended_on)
			out.push({
				on: d.ended_on,
				title: m.ms_ev_ended(),
				detail: d.end_reason ?? undefined,
				tone: 'end'
			});
		return out.sort((a, b) => b.on.localeCompare(a.on));
	});
	const dot = {
		start: 'bg-primary',
		fee: 'bg-emerald-600',
		status: 'bg-amber-500',
		end: 'bg-destructive'
	};

	const ended = $derived(!!member.ended_on);
	const canStatus = $derived(manual.length > 0 && !ended);
</script>

{#snippet represent()}
	{#if member.organization_id && onMemberPage}
		{m.ms_representative({ name: member.representative_name ?? '' })}
	{:else if member.organization_id}
		{m.ms_represents()}
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- memberPage viene da resolve() -->
		<a class="text-primary underline-offset-4 hover:underline" href={memberPage}>{member.name}</a>
	{/if}
{/snippet}
<PageSection
	description={member.organization_id ? represent : undefined}
	title={`${member.type_name ?? m.members_title()} · ${m.members_number()} ${member.member_number}`}
>
	{#snippet action()}
		{#if !ended}
			<Button size="sm" onclick={openFee}>
				<PlusIcon data-icon="inline-start" />
				{m.members_add_period()}
			</Button>
		{/if}
		{#if detail?.can_edit_number || canStatus}
			<DropdownMenu.Root>
				<DropdownMenu.Trigger>
					{#snippet child({ props })}
						<Button {...props} variant="outline" size="icon-sm" aria-label={m.person_more()}>
							<EllipsisIcon />
						</Button>
					{/snippet}
				</DropdownMenu.Trigger>
				<DropdownMenu.Content align="end">
					{#if detail?.can_edit_number}
						<DropdownMenu.Item
							onSelect={() => {
								number = member.member_number;
								numberOpen = true;
							}}
						>
							{m.ms_change_number()}
						</DropdownMenu.Item>
					{/if}
					{#if canStatus}
						<DropdownMenu.Item
							onSelect={() => {
								status = { code: manual[0]?.code ?? '', reason: '', ref: '' };
								statusOpen = true;
							}}
						>
							{m.ms_change_status()}
						</DropdownMenu.Item>
					{/if}
				</DropdownMenu.Content>
			</DropdownMenu.Root>
		{/if}
	{/snippet}

	<dl class="grid grid-cols-2 gap-x-6 gap-y-3 text-sm sm:grid-cols-3 xl:grid-cols-5">
		<div class="flex flex-col gap-1">
			<dt class="text-muted-foreground">{m.members_status()}</dt>
			<dd class="flex flex-wrap items-center gap-1.5">
				{#if member.status_code}
					<Badge variant={member.counts_as_member ? 'secondary' : 'outline'}>
						{member.status_label ?? member.status_code}
					</Badge>
					{#if member.status_is_manual}<span class="text-xs text-muted-foreground"
							>{m.members_manual()}</span
						>{/if}
				{:else}—{/if}
			</dd>
		</div>
		<div class="flex flex-col gap-1">
			<dt class="text-muted-foreground">{m.members_category()}</dt>
			<dd>{categoryName(types, member.category, member.membership_type_id)}</dd>
		</div>
		<div class="flex flex-col gap-1">
			<dt class="text-muted-foreground">{m.members_covered()}</dt>
			<dd>
				{#if member.covered_until}
					{@const c = member.covered_until}
					<span
						class={[
							'tabular-nums',
							!ended && c < today && 'font-medium text-destructive',
							!ended && c >= today && c <= soon && 'font-medium text-amber-700 dark:text-amber-400'
						]}
					>
						{date(c)}
					</span>
					{#if !ended && c < today}
						<Badge variant="destructive" class="ml-1">{m.ms_expired()}</Badge>
					{:else if !ended && c <= soon}
						<Badge
							variant="outline"
							class="ml-1 border-amber-600/40 text-amber-700 dark:text-amber-400"
						>
							{m.ms_expiring()}
						</Badge>
					{/if}
				{:else}—{/if}
			</dd>
		</div>
		<div class="flex flex-col gap-1">
			<dt class="text-muted-foreground">{m.members_admitted_on()}</dt>
			<dd class="tabular-nums">{member.admitted_on ? date(member.admitted_on) : '—'}</dd>
		</div>
		{#if member.ended_on}
			<div class="flex flex-col gap-1">
				<dt class="text-muted-foreground">{m.ms_ev_ended()}</dt>
				<dd>{m.members_ended({ date: date(member.ended_on) })}</dd>
			</div>
		{/if}
	</dl>
	{#if error}<ErrorAlert message={error} />{/if}
</PageSection>

{#if detail}
	<div class="grid items-start gap-x-8 xl:grid-cols-[minmax(0,2fr)_minmax(0,1fr)]">
		<PageSection title={m.ms_fees()} class="xl:border-b-0">
			{#snippet description()}{m.ms_fees_hint()}{/snippet}
			{#if detail.periods.length === 0}
				<Empty.Root class="rounded-lg border">
					<Empty.Header>
						<Empty.Description>{m.ms_no_fees()}</Empty.Description>
					</Empty.Header>
					{#if !ended}
						<Empty.Content>
							<Button size="sm" variant="outline" onclick={openFee}>{m.members_add_period()}</Button
							>
						</Empty.Content>
					{/if}
				</Empty.Root>
			{:else}
				<div class="overflow-x-auto rounded-lg border">
					<Table.Root>
						<Table.Header>
							<Table.Row>
								<Table.Head>{m.ms_col_period()}</Table.Head>
								<Table.Head class="hidden sm:table-cell">{m.ms_col_paid_on()}</Table.Head>
								<Table.Head class="text-right">{m.ms_col_amount()}</Table.Head>
								<Table.Head class="hidden lg:table-cell">{m.ms_col_method()}</Table.Head>
								<Table.Head class="hidden lg:table-cell">{m.ms_col_payment()}</Table.Head>
								<Table.Head class="w-10"><span class="sr-only">{m.person_more()}</span></Table.Head>
							</Table.Row>
						</Table.Header>
						<Table.Body>
							{#each detail.periods as p (p.id)}
								<Table.Row>
									<Table.Cell class="tabular-nums"
										>{date(p.starts_on)} – {date(p.ends_on)}</Table.Cell
									>
									<Table.Cell class="hidden tabular-nums sm:table-cell"
										>{p.paid_on ? date(p.paid_on) : '—'}</Table.Cell
									>
									<Table.Cell class="text-right tabular-nums">
										{#if p.paid_cents}{euros(p.paid_cents)}
										{:else if p.amount_cents}<span class="text-muted-foreground"
												>{euros(p.amount_cents)}</span
											>
										{:else}—{/if}
									</Table.Cell>
									<Table.Cell class="hidden lg:table-cell"
										>{p.method ? methodName(p.method) : '—'}</Table.Cell
									>
									<Table.Cell class="hidden lg:table-cell">
										{#if p.payment_id}
											<!-- eslint-disable svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione -->
											<a
												class="text-primary underline-offset-4 hover:underline"
												href={`${memberPage}?sezione=pagamenti`}
											>
												{m.ms_see_payments()}
											</a>
										{:else if p.charge_id}
											<Badge variant="outline">{m.ms_fee_unpaid()}</Badge>
										{:else if p.source === 'import'}
											<span class="text-muted-foreground">{m.ms_fee_imported()}</span>
										{:else}
											<span class="text-muted-foreground">{m.ms_fee_free()}</span>
										{/if}
									</Table.Cell>
									<Table.Cell class="py-1">
										<DropdownMenu.Root>
											<DropdownMenu.Trigger>
												{#snippet child({ props })}
													<Button
														{...props}
														variant="ghost"
														size="icon-sm"
														aria-label={`${m.person_more()}: ${periodText(p)}`}
													>
														<EllipsisIcon />
													</Button>
												{/snippet}
											</DropdownMenu.Trigger>
											<DropdownMenu.Content align="end">
												<DropdownMenu.Item
													onSelect={() => {
														editing = p;
														range = { from: p.starts_on, to: p.ends_on };
													}}
												>
													{m.edit()}
												</DropdownMenu.Item>
												<DropdownMenu.Item variant="destructive" onSelect={() => removePeriod(p)}>
													{m.ms_delete()}
												</DropdownMenu.Item>
											</DropdownMenu.Content>
										</DropdownMenu.Root>
									</Table.Cell>
								</Table.Row>
							{/each}
						</Table.Body>
						<Table.Footer>
							<Table.Row>
								<Table.Cell>{m.ms_total_paid()}</Table.Cell>
								<Table.Cell class="hidden sm:table-cell"></Table.Cell>
								<Table.Cell class="text-right tabular-nums">{euros(totalPaid)}</Table.Cell>
								<Table.Cell colspan={2} class="hidden lg:table-cell"></Table.Cell>
								<Table.Cell></Table.Cell>
							</Table.Row>
						</Table.Footer>
					</Table.Root>
				</div>
			{/if}
		</PageSection>

		<PageSection title={m.ms_timeline()}>
			{#if events.length === 0}
				<p class="text-sm text-muted-foreground">—</p>
			{:else}
				<ol class="relative flex flex-col gap-4 border-l pl-5">
					{#each events as e, i (i)}
						<li class="relative">
							<span
								class={[
									'absolute top-1.5 -left-[1.5625rem] size-2.5 rounded-full ring-4 ring-background',
									dot[e.tone]
								]}
								aria-hidden="true"
							></span>
							<p class="text-xs text-muted-foreground tabular-nums">{date(e.on)}</p>
							<p class="text-sm font-medium">{e.title}</p>
							{#if e.detail}<p class="text-sm text-muted-foreground">{e.detail}</p>{/if}
						</li>
					{/each}
				</ol>
			{/if}
		</PageSection>
	</div>
{/if}

<FormDialog bind:open={feeOpen} title={m.members_add_period()} onsubmit={addFee}>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="member-paid-{id}">{m.members_paid_on()}</Field.FieldLabel>
			<DatePicker id="member-paid-{id}" bind:value={fee.on} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="member-fee-{id}">{m.fee_amount()}</Field.FieldLabel>
			<Input id="member-fee-{id}" type="number" min="0" step="0.01" bind:value={fee.euros} />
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
</FormDialog>

<FormDialog
	bind:open={numberOpen}
	title={m.ms_number_title()}
	submitLabel={m.members_number_save()}
	onsubmit={saveNumber}
>
	<Field.Field class="max-w-40">
		<Field.FieldLabel for="member-number-{id}">{m.members_number()}</Field.FieldLabel>
		<Input id="member-number-{id}" type="number" min="1" required bind:value={number} />
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={statusOpen}
	title={m.ms_status_title()}
	submitLabel={m.members_apply_status()}
	onsubmit={() => setStatus(status.code)}
>
	<Field.Field>
		<Field.FieldLabel for="member-status-{id}">{m.members_status()}</Field.FieldLabel>
		<Choice
			id="member-status-{id}"
			items={manual.map((r) => ({ value: r.code, label: r.label }))}
			bind:value={status.code}
		/>
	</Field.Field>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="member-reason-{id}">{m.members_reason()}</Field.FieldLabel>
			<Input id="member-reason-{id}" required bind:value={status.reason} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="member-ref-{id}">{m.members_ref()}</Field.FieldLabel>
			<Input id="member-ref-{id}" bind:value={status.ref} />
		</Field.Field>
	</div>
	{#if member.status_is_manual}
		<Button
			variant="link"
			class="self-start px-0"
			onclick={() => setStatus(null).then(() => (statusOpen = false))}
		>
			{m.members_back_to_auto()}
		</Button>
	{/if}
</FormDialog>

<FormDialog
	bind:open={() => editing !== null, (o) => !o && (editing = null)}
	title={m.ms_fee_edit()}
	description={m.ms_fee_edit_hint()}
	onsubmit={savePeriod}
>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="period-from-{id}">{m.period_from()}</Field.FieldLabel>
			<DatePicker id="period-from-{id}" bind:value={range.from} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="period-to-{id}">{m.period_to()}</Field.FieldLabel>
			<DatePicker id="period-to-{id}" bind:value={range.to} />
		</Field.Field>
	</div>
</FormDialog>

<FormDialog
	bind:open={blocked}
	title={m.ms_fee_paid_title()}
	description={m.ms_fee_paid_detail()}
	submitLabel={m.ms_go_payments()}
	onsubmit={() =>
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione
		goto(`${memberPage}?sezione=pagamenti`)}
/>

<ConfirmDialog bind:confirmation />
