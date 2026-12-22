<script lang="ts">
	import { page } from '$app/state';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { goto } from '$app/navigation';
	import { reload } from '#lib/reload.js';
	import { resolve } from '$app/paths';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import Choice from '#lib/components/app/choice.svelte';
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import CustomFieldsCard from '#lib/components/party/custom-fields-card.svelte';
	import StatusChangeDialog from '#lib/components/party/status-change-dialog.svelte';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import * as RadioGroup from '#lib/components/ui/radio-group/index.js';
	import { Skeleton } from '#lib/components/ui/skeleton/index.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { date as day, today as todayIso } from '#lib/format.js';
	import { categoryName, channelName } from '#lib/membership.js';
	import { m } from '#lib/paraglide/messages.js';
	import { money, toCents } from '#lib/revenue.js';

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
	// i campi personalizzati dei soci: i gruppi con almeno un campo attivo
	let fieldGroups = $state<Schemas['FieldGroup'][]>([]);
	let lists = $state<Schemas['OptionList'][]>([]);
	const customGroups = $derived(fieldGroups.filter((g) => g.fields.some((f) => f.active)));

	const methods = [
		{ value: 'cash', label: m.fee_method_cash() },
		{ value: 'bank_transfer', label: m.fee_method_bank_transfer() },
		{ value: 'pos', label: m.fee_method_pos() },
		{ value: 'check', label: m.fee_method_check() },
		{ value: 'paypal', label: m.payment_method_paypal() },
		{ value: 'other', label: m.fee_method_other() }
	];
	const methodName = (code: string | null | undefined) =>
		methods.find((x) => x.value === code)?.label ?? code ?? '—';

	const date = (iso: string) => day(iso.slice(0, 10));
	const today = todayIso();
	const soon = todayIso(30);

	async function load(memberId: string) {
		error = null;
		try {
			detail = await api<Schemas['MemberDetail']>(`/memberships/${memberId}`);
			if (fieldGroups.length === 0) {
				fieldGroups = await api<Schemas['FieldGroup'][]>('/custom-fields?entity=membership');
				if (fieldGroups.length > 0) lists = await api<Schemas['OptionList'][]>('/option-lists');
			}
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
		await reload();
		await load(id);
	};

	const saveCustom = async (values: Record<string, unknown>) => {
		await api(`/memberships/${id}/custom`, { method: 'PUT', body: { values } });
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
				amount_cents: toCents(fee.euros),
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

	// correzione e eliminazione di un periodo, con l'iscrizione al corso che ne comprende la quota
	let editing = $state<Schemas['PaidPeriod'] | null>(null);
	let range = $state({ from: '', to: '', enrollment: '' });
	let enrollments = $state<Schemas['PersonEnrollment'][]>([]);
	async function startEdit(p: Schemas['PaidPeriod']) {
		range = { from: p.starts_on, to: p.ends_on, enrollment: p.enrollment_id ?? '' };
		editing = p;
		if (member.party_id && !member.organization_id)
			enrollments = (
				await api<Schemas['PersonEnrollment'][]>(`/persons/${member.party_id}/enrollments`)
			).filter((e) => e.status !== 'withdrawn');
	}
	const savePeriod = () =>
		api(`/memberships/${id}/periods/${editing!.id}`, {
			method: 'PUT',
			body: {
				starts_on: range.from,
				ends_on: range.to,
				enrollment_id: range.enrollment || null
			} satisfies Schemas['PeriodChange']
		}).then(refresh);

	// lo storico degli stati: una voce nuova o da correggere, o da togliere
	let historyOpen = $state(false);
	let historyEntry = $state<Schemas['HistoryItem'] | null>(null);
	const editHistory = (h: Schemas['HistoryItem'] | null) => {
		historyEntry = h;
		historyOpen = true;
	};
	const removeHistory = (h: Schemas['HistoryItem']) =>
		(confirmation = {
			title: m.ms_history_delete(),
			detail: m.ms_history_delete_detail(),
			run: () =>
				api(`/memberships/${id}/status-changes/${h.id}`, { method: 'DELETE' }).then(refresh)
		});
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

	// l'addebito della quota di un periodo: collegarne uno esistente, registrarlo, scollegarlo
	const periodPath = (p: Schemas['PaidPeriod']) => `/memberships/${id}/periods/${p.id}`;
	let linking = $state<Schemas['PaidPeriod'] | null>(null);
	let candidates = $state<Schemas['ChargeCandidate'][] | null>(null);
	let candidatesError = $state<string | null>(null);
	let chosen = $state('');
	async function startLink(p: Schemas['PaidPeriod']) {
		linking = p;
		candidates = null;
		candidatesError = null;
		chosen = '';
		try {
			candidates = await api<Schemas['ChargeCandidate'][]>(`${periodPath(p)}/charge-candidates`);
			chosen = candidates[0]?.id ?? '';
		} catch (e) {
			candidatesError = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const link = () =>
		api(`${periodPath(linking!)}/charge`, {
			method: 'PUT',
			body: { charge_id: chosen } satisfies Schemas['ChargeLink']
		}).then(refresh);
	const chargeState = (c: Schemas['ChargeCandidate']) =>
		c.paid_cents >= c.amount_cents
			? m.ms_charge_paid()
			: c.paid_cents > 0
				? m.ms_charge_partly_paid()
				: m.ms_fee_unpaid();
	const unlink = (p: Schemas['PaidPeriod']) =>
		(confirmation = {
			title: m.ms_unlink_title({ period: periodText(p) }),
			detail: m.ms_unlink_detail(),
			run: () => api(`${periodPath(p)}/charge`, { method: 'DELETE' }).then(refresh)
		});
	// l'esenzione dalla quota: distingue chi non paga da una quota che manca
	let exempting = $state<Schemas['PaidPeriod'] | null>(null);
	let exemption = $state({ reason: '', ref: '' });
	const saveExemption = () =>
		api(`${periodPath(exempting!)}/exemption`, {
			method: 'PUT',
			body: { reason: exemption.reason, ref: exemption.ref || null } satisfies Schemas['Exemption']
		}).then(refresh);
	const removeExemption = (p: Schemas['PaidPeriod']) =>
		(confirmation = {
			title: m.ms_exempt_remove(),
			detail: periodText(p),
			action: m.ms_exempt_remove(),
			run: () => api(`${periodPath(p)}/exemption`, { method: 'DELETE' }).then(refresh)
		});
	let charging = $state<Schemas['PaidPeriod'] | null>(null);
	let periodFee = $state({ euros: 0, pay: false, on: today, method: 'cash', receipt: true });
	function startCharge(p: Schemas['PaidPeriod']) {
		const type = types.find((t) => t.id === member.membership_type_id);
		periodFee = {
			euros: (type?.fee_cents ?? 0) / 100,
			pay: false,
			on: today,
			method: 'cash',
			receipt: true
		};
		charging = p;
	}
	const saveCharge = () =>
		api(`${periodPath(charging!)}/charge`, {
			method: 'POST',
			body: {
				amount_cents: toCents(periodFee.euros),
				paid_on: periodFee.pay ? periodFee.on : null,
				method: periodFee.pay ? periodFee.method : null,
				issue_receipt: periodFee.receipt
			} satisfies Schemas['PeriodFeeInput']
		}).then(refresh);

	const totalPaid = $derived((detail?.periods ?? []).reduce((s, p) => s + (p.paid_cents ?? 0), 0));

	type P = Schemas['PaidPeriod'];
	const columns: Column<P>[] = $derived([
		{ label: m.ms_col_period(), cell: periodCell, primary: true },
		{ label: m.ms_col_paid_on(), cell: paidOnCell, has: (p) => !!p.paid_on },
		{ label: m.ms_col_amount(), cell: amountCell, right: true, end: true, total: money(totalPaid) },
		{ label: m.ms_col_method(), cell: methodCell, from: 'lg', has: (p) => !!p.method },
		{ label: m.ms_col_payment(), cell: paymentCell, from: 'lg' }
	]);

	type Event = {
		on: string;
		title: string;
		detail?: string;
		tone: 'start' | 'fee' | 'status' | 'end';
		change?: Schemas['HistoryItem'];
	};
	const events = $derived.by<Event[]>(() => {
		if (!detail) return [];
		const d = detail.member;
		const out: Event[] = [];
		if (d.admitted_on)
			out.push({
				on: d.admitted_on,
				title: m.ms_ev_admitted(),
				detail:
					[d.admission_ref, channelName(d.application_channel)].filter(Boolean).join(' · ') ||
					undefined,
				tone: 'start'
			});
		for (const p of detail.periods)
			out.push({
				on: p.paid_on ?? p.starts_on,
				title: m.ms_ev_fee({ from: date(p.starts_on), to: date(p.ends_on) }),
				detail: p.paid_cents ? `${money(p.paid_cents)} · ${methodName(p.method)}` : undefined,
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
				tone: 'status',
				change: h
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
		fee: 'bg-success',
		status: 'bg-warning',
		end: 'bg-destructive'
	};

	const ended = $derived(!!member.ended_on);
	const canStatus = $derived(manual.length > 0 && !ended);
</script>

{#snippet periodCell(p: P)}<span class="tabular-nums">{date(p.starts_on)} – {date(p.ends_on)}</span
	>{/snippet}
{#snippet paidOnCell(p: P)}{p.paid_on ? date(p.paid_on) : '—'}{/snippet}
{#snippet amountCell(p: P)}
	{#if p.paid_cents}{money(p.paid_cents)}
	{:else if p.amount_cents}<span class="text-muted-foreground">{money(p.amount_cents)}</span>
	{:else}—{/if}
{/snippet}
{#snippet methodCell(p: P)}{p.method ? methodName(p.method) : '—'}{/snippet}
{#snippet paymentCell(p: P)}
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
	{:else if p.exempt_reason}
		<Badge variant="secondary">{m.ms_fee_exempt()}</Badge>
		<span class="text-muted-foreground"
			>· {[p.exempt_reason, p.exempt_ref].filter(Boolean).join(' · ')}</span
		>
	{:else if p.enrollment_id}
		<a
			class="text-primary underline-offset-4 hover:underline"
			href={resolve('/(app)/iscrizioni/[id]', { id: p.enrollment_id })}
		>
			{m.ms_fee_in_course()}
		</a>
		{#if p.enrollment_offer_name}
			<span class="text-muted-foreground">· {p.enrollment_offer_name}</span>
		{/if}
	{:else if p.source === 'import'}
		<span class="text-muted-foreground">{m.ms_fee_imported()}</span>
	{:else}
		<span class="text-muted-foreground">{m.ms_fee_free()}</span>
	{/if}
{/snippet}
{#snippet menu(p: P)}
	<RowMenu
		name={periodText(p)}
		actions={[
			...(p.charge_id
				? [{ label: m.ms_unlink(), onselect: () => unlink(p) }]
				: [
						{ label: m.ms_link_charge(), onselect: () => startLink(p) },
						// la quota compresa nel corso si apre dall'iscrizione; si può solo collegarne una
						p.enrollment_id
							? {
									label: m.ms_open_enrollment(),
									href: resolve('/(app)/iscrizioni/[id]', { id: p.enrollment_id })
								}
							: { label: m.ms_register_charge(), onselect: () => startCharge(p) },
						...(p.enrollment_id
							? []
							: p.exempt_reason
								? [{ label: m.ms_exempt_remove(), onselect: () => removeExemption(p) }]
								: [
										{
											label: m.ms_exempt(),
											onselect: () => {
												exemption = { reason: '', ref: '' };
												exempting = p;
											}
										}
									])
					]),
			{ label: m.edit(), onselect: () => startEdit(p) },
			// l'eliminazione passa da removePeriod: un periodo pagato si toglie dai pagamenti
			{ label: m.ms_delete(), onselect: () => removePeriod(p) }
		]}
	/>
{/snippet}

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
		{#if detail}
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
					<DropdownMenu.Item onSelect={() => editHistory(null)}>
						{m.ms_history_add()}
					</DropdownMenu.Item>
					{#if detail?.can_edit_number && detail.periods.length === 0}
						<DropdownMenu.Item
							variant="destructive"
							onSelect={() =>
								(confirmation = {
									title: m.ms_delete_member(),
									detail: m.ms_delete_member_detail(),
									run: () => api(`/memberships/${id}`, { method: 'DELETE' }).then(refresh)
								})}
						>
							{m.ms_delete_member()}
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
							!ended && c >= today && c <= soon && 'font-medium text-warning-foreground'
						]}
					>
						{date(c)}
					</span>
					{#if !ended && c < today}
						<Badge variant="destructive" class="ml-1">{m.ms_expired()}</Badge>
					{:else if !ended && c <= soon}
						<Badge variant="outline" class="ml-1 border-warning/40 text-warning-foreground">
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
	<!-- quote due terzi, storico un terzo, della stessa altezza -->
	<div class="grid items-stretch gap-4 lg:grid-cols-3">
		<PageSection bare title={m.ms_fees()} class="lg:col-span-2">
			{#snippet description()}{m.ms_fees_hint()}{/snippet}
			<DataTable
				rows={detail.periods}
				key={(p) => p.id}
				name={periodText}
				label={m.ms_fees()}
				{columns}
				{menu}
				showTotals
				totalLabel={m.ms_total_paid()}
				empty={{ title: m.ms_no_fees() }}
			/>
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
									'absolute top-1.5 -left-[1.5625rem] size-2.5 rounded-full ring-4 ring-card',
									dot[e.tone]
								]}
								aria-hidden="true"
							></span>
							<div class="flex items-start gap-2">
								<div class="min-w-0 flex-1">
									<p class="text-xs text-muted-foreground tabular-nums">{date(e.on)}</p>
									<p class="text-sm font-medium">{e.title}</p>
									{#if e.detail}<p class="text-sm text-muted-foreground">{e.detail}</p>{/if}
								</div>
								{#if e.change}
									{@const h = e.change}
									<RowMenu
										name={e.title}
										actions={[
											{ label: m.edit(), onselect: () => editHistory(h) },
											{ label: m.ms_delete(), onselect: () => removeHistory(h) }
										]}
									/>
								{/if}
							</div>
						</li>
					{/each}
				</ol>
			{/if}
		</PageSection>
	</div>
	{#each customGroups as group (group.id)}
		<CustomFieldsCard
			{group}
			values={detail.custom as Record<string, unknown>}
			{lists}
			save={saveCustom}
		/>
	{/each}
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
	bind:open={() => exempting !== null, (o) => !o && (exempting = null)}
	title={m.ms_exempt()}
	description={exempting ? periodText(exempting) : ''}
	onsubmit={saveExemption}
>
	<div class="grid gap-4 sm:grid-cols-2">
		<Field.Field>
			<Field.FieldLabel for="exempt-reason-{id}">{m.members_reason()}</Field.FieldLabel>
			<Input id="exempt-reason-{id}" required bind:value={exemption.reason} />
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="exempt-ref-{id}">{m.members_ref()}</Field.FieldLabel>
			<Input id="exempt-ref-{id}" bind:value={exemption.ref} />
		</Field.Field>
	</div>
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
	{#if editing && enrollments.length > 0}
		<Field.Field>
			<Field.FieldLabel for="period-enrollment-{id}">{m.ms_fee_in_enrollment()}</Field.FieldLabel>
			<Choice
				id="period-enrollment-{id}"
				items={[
					{ value: '', label: m.ms_fee_no_enrollment() },
					...enrollments.map((e) => ({
						value: e.id,
						label: `${e.offer_name} · ${date(e.created_at)}`
					}))
				]}
				bind:value={range.enrollment}
			/>
			<Field.FieldDescription>{m.ms_fee_in_enrollment_hint()}</Field.FieldDescription>
		</Field.Field>
	{/if}
</FormDialog>

<StatusChangeDialog
	bind:open={historyOpen}
	membershipId={id}
	entry={historyEntry}
	{rules}
	onsaved={refresh}
/>

<FormDialog
	bind:open={blocked}
	title={m.ms_fee_paid_title()}
	description={m.ms_fee_paid_detail()}
	submitLabel={m.ms_go_payments()}
	onsubmit={() =>
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- la scheda viene da resolve(), più la sezione
		goto(`${memberPage}?sezione=pagamenti`)}
/>

<FormDialog
	bind:open={() => linking !== null, (o) => !o && (linking = null)}
	title={m.ms_link_charge()}
	description={linking ? periodText(linking) : undefined}
	submitLabel={m.ms_link_submit()}
	onsubmit={link}
>
	{#if candidatesError}
		<ErrorAlert message={candidatesError} />
	{:else if candidates === null}
		<Skeleton class="h-24 w-full" />
	{:else if candidates.length === 0}
		<p class="text-sm text-muted-foreground">{m.ms_link_none()}</p>
	{:else}
		<RadioGroup.Root
			bind:value={chosen}
			required
			class="flex flex-col gap-1"
			aria-label={m.ms_link_charge()}
		>
			{#each candidates as c (c.id)}
				<label
					class="flex min-h-11 items-center gap-3 rounded-md border px-3 py-2 text-sm has-[[data-state=checked]]:border-primary"
				>
					<RadioGroup.Item value={c.id} />
					<span class="flex min-w-0 flex-1 flex-col">
						<span class="font-medium">{c.description}</span>
						<span class="text-muted-foreground"
							>{c.due_on ? date(c.due_on) : '—'} · {chargeState(c)}</span
						>
					</span>
					<span class="tabular-nums">{money(c.amount_cents)}</span>
				</label>
			{/each}
		</RadioGroup.Root>
	{/if}
</FormDialog>

<FormDialog
	bind:open={() => charging !== null, (o) => !o && (charging = null)}
	title={m.ms_register_charge()}
	description={charging ? periodText(charging) : undefined}
	onsubmit={saveCharge}
>
	<Field.Field class="max-w-48">
		<Field.FieldLabel for="period-fee-{id}">{m.fee_amount()}</Field.FieldLabel>
		<Input
			id="period-fee-{id}"
			type="number"
			min="0.01"
			step="0.01"
			required
			bind:value={periodFee.euros}
		/>
	</Field.Field>
	<Field.Field orientation="horizontal">
		<Checkbox id="period-pay-{id}" bind:checked={periodFee.pay} />
		<Field.FieldLabel for="period-pay-{id}" class="font-normal"
			>{m.ms_register_payment_now()}</Field.FieldLabel
		>
	</Field.Field>
	{#if periodFee.pay}
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="period-paid-{id}">{m.members_paid_on()}</Field.FieldLabel>
				<DatePicker id="period-paid-{id}" bind:value={periodFee.on} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="period-method-{id}">{m.fee_method()}</Field.FieldLabel>
				<Choice id="period-method-{id}" items={methods} bind:value={periodFee.method} />
			</Field.Field>
		</div>
		<Field.Field orientation="horizontal">
			<Checkbox id="period-receipt-{id}" bind:checked={periodFee.receipt} />
			<Field.FieldLabel for="period-receipt-{id}" class="font-normal"
				>{m.fee_receipt()}</Field.FieldLabel
			>
		</Field.Field>
	{:else}
		<Field.FieldDescription>{m.ms_register_charge_hint()}</Field.FieldDescription>
	{/if}
</FormDialog>

<ConfirmDialog bind:confirmation />
