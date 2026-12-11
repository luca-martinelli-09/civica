<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import RowMenu, { type RowAction } from '#lib/components/app/row-menu.svelte';
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import { Checkbox } from '#lib/components/ui/checkbox/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import { enrollmentStatus } from '../status.js';

	let {
		offer,
		options,
		enrollments,
		addons = [],
		offers = [],
		onassign
	}: {
		offer: string;
		options: Schemas['OfferOption'][];
		enrollments: Schemas['Enrollment'][];
		addons?: Schemas['Addon'][];
		/** Offerte verso cui si può trasferire. */
		offers?: Schemas['Offer'][];
		/** Lezioni individuali: insegnante e orario fisso dell'iscrizione. */
		onassign?: (e: Schemas['Enrollment']) => void;
	} = $props();

	const money = (cents: number) =>
		(cents / 100).toLocaleString('it-IT', { style: 'currency', currency: 'EUR' });

	// iscrizione
	let open = $state(false);
	let person = $state<Schemas['PersonRow'] | null>(null);
	let chosen = $state<string[]>([]);
	let promo = $state('');
	let outcome = $state<Schemas['EnrollOutcome'] | null>(null);
	const top = $derived(options.filter((o) => !o.per_choice_of));

	function start() {
		person = null;
		chosen = [];
		promo = '';
		open = true;
	}

	const toggle = (id: string, on: boolean) =>
		(chosen = on ? [...chosen, id] : chosen.filter((c) => c !== id));

	/** Scelta dipendente unica per una scelta madre: sostituisce la precedente. */
	function pickChild(o: Schemas['OfferOption'], parent: string, id: string) {
		const siblings = o.choices.filter((c) => c.parent === parent).map((c) => c.id);
		chosen = [...chosen.filter((c) => !siblings.includes(c)), ...(id ? [id] : [])];
	}

	// modifica delle scelte di un'iscrizione, anche pagata: supplementi ricalcolati
	let changing = $state<Schemas['Enrollment'] | null>(null);
	let changeOpen = $state(false);
	function startChange(e: Schemas['Enrollment']) {
		changing = e;
		chosen = [...e.choice_ids];
		changeOpen = true;
	}
	async function changeChoices() {
		const done = await api<Schemas['Modified']>(`/enrollments/${changing!.id}/choices`, {
			method: 'PUT',
			body: { choices: chosen } satisfies Schemas['ChoicesInput']
		});
		moved = m.choices_changed({
			added: money(done.added_cents),
			removed: money(done.removed_cents)
		});
		if (done.released_cents > 0) {
			moved += ` ${m.transfer_released({ amount: money(done.released_cents) })}`;
		}
	}

	async function enroll() {
		outcome = await api<Schemas['EnrollOutcome']>(`/offers/${offer}/enrollments`, {
			method: 'POST',
			body: {
				person_id: person?.id ?? '',
				choices: chosen,
				channel: 'desk',
				promo_code: promo || null
			} satisfies Schemas['EnrollInput']
		});
	}

	// ritiro e approvazione
	let withdrawing = $state<Schemas['Enrollment'] | null>(null);
	let withdrawOpen = $state(false);
	let reason = $state('');
	let effectiveOn = $state('');
	let released = $state<{ cents: number; person: string } | null>(null);
	let error = $state<string | null>(null);

	// cosa farebbe il ritiro alla data scelta, e la proposta pro-rata
	let withdrawPreview = $state<Schemas['WithdrawalPreview'] | null>(null);
	$effect(() => {
		const id = withdrawOpen ? withdrawing?.id : null;
		const on = effectiveOn;
		withdrawPreview = null;
		if (!id) return;
		api<Schemas['WithdrawalPreview']>(
			`/enrollments/${id}/withdrawal-preview${on ? `?effective_on=${on}` : ''}`
		)
			.then((p) => (withdrawPreview = p))
			.catch(() => (withdrawPreview = null));
	});

	// add-on dell'iscrizione ritirata, da ritirare insieme se la segreteria conferma
	let orphans = $state<{ ids: string[]; reason: string } | null>(null);
	async function withdraw() {
		const done = await api<Schemas['WithdrawOutcome']>(
			`/enrollments/${withdrawing!.id}/withdrawal`,
			{
				method: 'POST',
				body: { reason, effective_on: effectiveOn || null } satisfies Schemas['Withdrawal']
			}
		);
		orphans = done.addons.length ? { ids: done.addons, reason } : null;
		released = done.released_cents
			? { cents: done.released_cents, person: withdrawing!.person_id }
			: null;
	}
	async function withdrawOrphans() {
		error = null;
		try {
			for (const id of orphans!.ids) {
				await api(`/enrollments/${id}/withdrawal`, {
					method: 'POST',
					body: { reason: orphans!.reason } satisfies Schemas['Withdrawal']
				});
			}
			orphans = null;
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	// trasferimento a un'altra offerta: gli addebiti seguono, la differenza va sulle rate non pagate
	let moving = $state<Schemas['Enrollment'] | null>(null);
	let moveOpen = $state(false);
	let moveForm = $state({ offer: '', on: '' });
	let moved = $state<string | null>(null);
	const targets = $derived(offers.filter((o) => o.id !== offer && o.status === 'published'));
	async function move() {
		const done = await api<Schemas['TransferOutcome']>(`/enrollments/${moving!.id}/transfer`, {
			method: 'POST',
			body: {
				offer_id: moveForm.offer,
				effective_on: moveForm.on || null
			} satisfies Schemas['TransferInput']
		});
		moved = m.transfer_done({
			name: targets.find((o) => o.id === moveForm.offer)?.name ?? '',
			difference: money(done.difference_cents)
		});
		if (done.released_cents > 0) {
			moved += ` ${m.transfer_released({ amount: money(done.released_cents) })}`;
		}
	}

	// sospensione: rate spostate, ridotte o dovute secondo la politica; ripresa alla data di fine
	let pausing = $state<Schemas['Enrollment'] | null>(null);
	let pauseOpen = $state(false);
	let pauseForm = $state({ from: '', to: '', reason: '', effect: '' });
	const pause = () =>
		api(`/enrollments/${pausing!.id}/suspension`, {
			method: 'POST',
			body: {
				starts_on: pauseForm.from,
				ends_on: pauseForm.to || null,
				reason: pauseForm.reason,
				effect: pauseForm.effect || null
			} satisfies Schemas['SuspensionInput']
		});
	async function resume(id: string) {
		error = null;
		try {
			await api(`/enrollments/${id}/resume`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	function startPause(e: Schemas['Enrollment']) {
		const day = (d: Date) => d.toISOString().slice(0, 10);
		const now = new Date();
		pausing = e;
		pauseForm = {
			from: day(now),
			to: day(new Date(now.getTime() + 60 * 86_400_000)),
			reason: '',
			effect: ''
		};
		pauseOpen = true;
	}

	// add-on per un iscritto: stessa persona, iscrizione principale questa
	let addonFor = $state<Schemas['Enrollment'] | null>(null);
	let addonOpen = $state(false);
	let addonOffer = $state('');
	const addAddon = () =>
		api(`/offers/${addonOffer}/enrollments`, {
			method: 'POST',
			body: {
				person_id: addonFor!.person_id,
				parent_enrollment_id: addonFor!.id,
				channel: 'desk'
			} satisfies Schemas['EnrollInput']
		});

	// posto offerto dalla lista d'attesa: conferma, o assegnazione a mano a chi è in lista
	async function accept(id: string) {
		error = null;
		try {
			await api<Schemas['Accepted']>(`/enrollments/${id}/acceptance`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}
	const until = (iso: string) =>
		new Date(iso).toLocaleString(getLocale(), { dateStyle: 'short', timeStyle: 'short' });

	async function approve(id: string) {
		error = null;
		try {
			await api(`/enrollments/${id}/approval`, { method: 'POST' });
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	// firma di un tutore
	let signing = $state<Schemas['Enrollment'] | null>(null);
	let signOpen = $state(false);
	let guardians = $state<Schemas['FamilyLink'][]>([]);
	let signature = $state({ guardian: '', declaration: false });

	async function startSigning(e: Schemas['Enrollment']) {
		error = null;
		try {
			const family = await api<Schemas['Family']>(`/persons/${e.person_id}/family`);
			const today = new Date().toISOString().slice(0, 10);
			guardians = family.guardians.filter(
				(g) => g.can_sign && (!g.valid_to || g.valid_to >= today)
			);
		} catch (err) {
			error = err instanceof ApiError ? err.message : m.error_internal();
			return;
		}
		signing = e;
		signature = { guardian: guardians[0]?.person_id ?? '', declaration: false };
		signOpen = true;
	}

	const sign = () =>
		api(`/enrollments/${signing!.id}/signatures`, {
			method: 'POST',
			body: {
				guardian_id: signature.guardian,
				declaration: signature.declaration
			} satisfies Schemas['SignatureInput']
		});

	// operazioni in blocco sulle iscrizioni spuntate
	const alive = (e: Schemas['Enrollment']) =>
		!['withdrawn', 'rejected', 'transferred'].includes(e.status);
	let picked = $state<string[]>([]);
	// solo le spuntate ancora visibili: un filtro cambiato non agisce su righe nascoste
	const inView = $derived(picked.filter((id) => listed.some((e) => e.id === id)));
	let bulkNotice = $state<string | null>(null);
	let bulkWithdrawOpen = $state(false);
	let bulkReason = $state('');

	async function bulk(action: 'approve' | 'withdraw') {
		const done = await api<Schemas['BulkOutcome']>(`/offers/${offer}/enrollments/bulk`, {
			method: 'POST',
			body: {
				enrollment_ids: inView,
				action,
				reason: action === 'withdraw' ? bulkReason : ''
			} satisfies Schemas['BulkInput']
		});
		bulkNotice = m.enrollments_bulk_done({
			done: done.done,
			skipped: done.skipped.length,
			promoted: done.promoted.length
		});
		picked = [];
	}

	async function bulkApprove() {
		error = null;
		try {
			await bulk('approve');
			await invalidateAll();
		} catch (e) {
			error = e instanceof ApiError ? e.message : m.error_internal();
		}
	}

	// filtri: le righe sono già tutte caricate, si filtrano qui; lo stato resta nell'indirizzo
	const GROUPS: Record<string, string[]> = {
		active: ['active', 'trial', 'suspended'],
		pending: ['pending_approval', 'pending_payment', 'pending_signature'],
		waitlist: ['waitlisted', 'place_offered'],
		closed: ['withdrawn', 'rejected', 'transferred']
	};
	const statusField: FilterField = {
		key: 'stato',
		label: m.offers_status(),
		kind: 'select',
		options: [
			{ value: 'active', label: m.enrollments_seg_active() },
			{ value: 'pending', label: m.enrollments_seg_pending() },
			{ value: 'waitlist', label: m.offers_waitlist() },
			{ value: 'closed', label: m.enrollments_seg_closed() }
		]
	};
	const filterFields: FilterField[] = [
		{
			key: 'pagamento',
			label: m.enrollments_payment(),
			kind: 'select',
			options: [
				{ value: 'open', label: m.pay_sum_open() },
				{ value: 'overdue', label: m.pay_status_overdue() }
			]
		}
	];
	const q = $derived(page.url.searchParams);
	const listed = $derived.by(() => {
		const group = GROUPS[q.get('stato') ?? ''];
		const pay = q.get('pagamento');
		const words = (q.get('cerca') ?? '').toLowerCase().split(/\s+/).filter(Boolean);
		return enrollments.filter((e) => {
			const name = `${e.first_name} ${e.last_name}`.toLowerCase();
			return (
				(!group || group.includes(e.status)) &&
				(pay !== 'open' || e.open_cents > 0) &&
				(pay !== 'overdue' || e.overdue) &&
				words.every((w) => name.includes(w))
			);
		});
	});
	function clearFilters() {
		const next = cleared(q, filterFields, ['stato', 'cerca']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${next}`, { reset: false });
	}

	const channels: Record<string, () => string> = {
		online: m.enrollments_channel_online,
		desk: m.enrollments_channel_desk,
		import: m.enrollments_channel_import
	};
	const day = (iso: string) => new Date(iso).toLocaleDateString(getLocale());
	const payments = (e: Schemas['Enrollment']) =>
		`${resolve('/(app)/persone/[id]', { id: e.person_id })}?sezione=pagamenti`;

	const columns: Column<Schemas['Enrollment']>[] = [
		{ label: m.people_name(), cell: who, primary: true },
		{
			label: m.enrollments_choices(),
			cell: choiceList,
			from: 'lg',
			has: (e) => !!e.choices.length
		},
		{ label: m.offers_status(), cell: statusCell, end: true },
		{ label: m.pay_sum_open(), cell: openCell, right: true }
	];

	// azioni della riga: quella che sblocca la riga resta visibile, le altre vanno nel menu ⋯
	const when = (c: unknown, a: RowAction): RowAction[] => (c ? [a] : []);
	function actionsOf(e: Schemas['Enrollment']): RowAction[] {
		const s = e.status;
		const live = alive(e);
		return [
			...when(s === 'waitlisted', { label: m.enrollments_assign(), onselect: () => accept(e.id) }),
			...when(addons.length && live && s !== 'waitlisted', {
				label: m.addons_add(),
				onselect: () => ((addonFor = e), (addonOffer = addons[0].offer_id), (addonOpen = true))
			}),
			...when(targets.length && live && !['waitlisted', 'place_offered'].includes(s), {
				label: m.transfer_action(),
				onselect: () => (
					(moving = e),
					(moveForm = { offer: targets[0].id, on: new Date().toISOString().slice(0, 10) }),
					(moveOpen = true)
				)
			}),
			...when(options.length && live && s !== 'waitlisted', {
				label: m.choices_change(),
				onselect: () => startChange(e)
			}),
			...when(onassign && ['active', 'trial'].includes(s), {
				label: m.assignment_action(),
				onselect: () => onassign?.(e)
			}),
			...when(s === 'suspended', { label: m.suspension_resume(), onselect: () => resume(e.id) }),
			...when(
				['active', 'pending_approval', 'pending_signature', 'pending_payment', 'trial'].includes(s),
				{ label: m.suspension_action(), onselect: () => startPause(e) }
			),
			{ label: m.person_tab_payments(), href: payments(e) },
			...when(live, {
				label: m.enrollments_withdraw(),
				onselect: () => (
					(withdrawing = e),
					(reason = ''),
					(effectiveOn = new Date().toISOString().slice(0, 10)),
					(withdrawOpen = true)
				)
			})
		];
	}

	const variant = (s: string) =>
		s === 'active'
			? 'secondary'
			: s === 'waitlisted' || s.startsWith('pending')
				? 'default'
				: 'outline';
</script>

{#snippet who(e: Schemas['Enrollment'])}
	<span class="flex flex-col">
		<a
			class="font-medium underline-offset-2 hover:underline"
			href={resolve('/(app)/persone/[id]', { id: e.person_id })}
		>
			{e.last_name}
			{e.first_name}
		</a>
		{#if e.status === 'place_offered' && e.place_offered_until}
			<span class="text-xs text-muted-foreground">
				{m.enrollments_offered_until({ date: until(e.place_offered_until) })}
			</span>
		{/if}
	</span>
{/snippet}

{#snippet choiceList(e: Schemas['Enrollment'])}
	<span class="text-sm">{e.choices.join(' · ')}</span>
{/snippet}

{#snippet statusCell(e: Schemas['Enrollment'])}
	<Badge variant={variant(e.status)}>{enrollmentStatus[e.status]?.() ?? e.status}</Badge>
{/snippet}

{#snippet openCell(e: Schemas['Enrollment'])}
	{#if e.due_cents === 0}
		<span class="text-muted-foreground">—</span>
	{:else if e.open_cents === 0}
		<span class="text-muted-foreground">{m.pay_status_paid()}</span>
	{:else}
		<span class={e.overdue ? 'font-medium text-destructive' : ''}>{money(e.open_cents)}</span>
	{/if}
{/snippet}

{#snippet item(label: string, value: string, tone = '')}
	<div class="flex flex-col">
		<dt class="text-muted-foreground">{label}</dt>
		<dd class={tone}>{value}</dd>
	</div>
{/snippet}

{#snippet details(e: Schemas['Enrollment'])}
	<div class="flex flex-col gap-3 text-sm">
		<dl class="grid gap-x-6 gap-y-2 sm:grid-cols-3 lg:grid-cols-4">
			{@render item(m.pay_sum_total(), money(e.due_cents), 'tabular-nums')}
			{@render item(m.pay_sum_paid(), money(e.paid_cents), 'tabular-nums')}
			{@render item(
				m.pay_sum_open(),
				e.overdue ? `${money(e.open_cents)} · ${m.pay_status_overdue()}` : money(e.open_cents),
				e.overdue ? 'font-medium text-destructive tabular-nums' : 'tabular-nums'
			)}
			{#if e.choices.length}{@render item(m.enrollments_choices(), e.choices.join(' · '))}{/if}
			{#if e.addons.length}{@render item(m.addons_title(), e.addons.join(' · '))}{/if}
			{@render item(m.activity_f_channel(), channels[e.channel]?.() ?? e.channel)}
			{#if e.participant_category}
				{@render item(m.enrollments_category(), e.participant_category)}
			{/if}
			{@render item(m.enrollments_enrolled_on(), day(e.created_at))}
			{#if e.status === 'place_offered' && e.place_offered_until}
				{@render item(
					m.enrollment_status_place_offered(),
					m.enrollments_offered_until({ date: until(e.place_offered_until) })
				)}
			{/if}
		</dl>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
		<a class="self-start underline underline-offset-2" href={payments(e)}>
			{m.person_tab_payments()}
		</a>
	</div>
{/snippet}

{#snippet rowMenu(e: Schemas['Enrollment'])}
	<span class="flex items-center justify-end gap-1">
		{#if e.status === 'pending_signature'}
			<Button size="sm" onclick={() => startSigning(e)}>{m.signatures_sign()}</Button>
		{:else if e.status === 'place_offered'}
			<Button size="sm" onclick={() => accept(e.id)}>{m.enrollments_accept()}</Button>
		{:else if e.status === 'pending_approval'}
			<Button size="sm" onclick={() => approve(e.id)}>{m.enrollments_approve()}</Button>
		{/if}
		<RowMenu name={`${e.first_name} ${e.last_name}`} actions={actionsOf(e)} />
	</span>
{/snippet}

<PageSection title={m.enrollments_title()}>
	<div class="flex flex-col gap-3">
		<FilterBar
			fields={filterFields}
			quick={statusField}
			searchLabel={m.enrollments_search()}
			views={false}
		>
			{#snippet actions()}
				<Button size="sm" onclick={start}>
					<PlusIcon data-icon="inline-start" />
					{m.enrollments_new()}
				</Button>
			{/snippet}
		</FilterBar>
		{#if outcome}
			<Alert.Root>
				<CircleCheckIcon />
				<Alert.Title>
					{m.enrollments_done({ status: enrollmentStatus[outcome.status]?.() ?? outcome.status })}
					{m.enrollments_amount({ amount: money(outcome.amount_cents) })}
				</Alert.Title>
				{#if outcome.warnings.length}
					<Alert.Description
						>{m.enrollments_warnings({ items: outcome.warnings.join(', ') })}</Alert.Description
					>
				{/if}
			</Alert.Root>
		{/if}
		{#if error}<ErrorAlert message={error} />{/if}
		{#if released}
			<Alert.Root>
				<CircleCheckIcon />
				<Alert.Title>{m.enrollments_released({ amount: money(released.cents) })}</Alert.Title>
				<Alert.Description>
					<a class="underline" href={resolve('/(app)/persone/[id]', { id: released.person })}>
						{m.enrollments_released_link()}
					</a>
				</Alert.Description>
			</Alert.Root>
		{/if}
		{#if moved}
			<Alert.Root>
				<CircleCheckIcon />
				<Alert.Title>{moved}</Alert.Title>
			</Alert.Root>
		{/if}
		{#if orphans}
			<Alert.Root>
				<Alert.Title>{m.addons_orphans({ count: orphans.ids.length })}</Alert.Title>
				<Alert.Description>
					<div class="flex gap-2 pt-1">
						<Button size="sm" variant="destructive" onclick={withdrawOrphans}>
							{m.addons_withdraw_too()}
						</Button>
						<Button size="sm" variant="ghost" onclick={() => (orphans = null)}>
							{m.addons_keep()}
						</Button>
					</div>
				</Alert.Description>
			</Alert.Root>
		{/if}
		{#if bulkNotice}
			<Alert.Root>
				<CircleCheckIcon />
				<Alert.Title>{bulkNotice}</Alert.Title>
			</Alert.Root>
		{/if}
		<DataTable
			rows={listed}
			key={(e) => e.id}
			label={m.enrollments_title()}
			{columns}
			bind:selected={picked}
			menu={rowMenu}
			{details}
			muted={(e) => !alive(e)}
			name={(e) => `${e.first_name} ${e.last_name}`}
			empty={{ title: m.enrollments_empty() }}
			filtered={filtering(q, filterFields, ['stato', 'cerca'])}
			onclear={clearFilters}
		/>
		<SelectionBar
			count={inView.length}
			label={m.enrollments_selected({ count: inView.length })}
			onclear={() => (picked = [])}
		>
			<Button size="sm" onclick={bulkApprove}>{m.enrollments_approve()}</Button>
			<Button
				size="sm"
				variant="outline"
				onclick={() => ((bulkReason = ''), (bulkWithdrawOpen = true))}
			>
				{m.enrollments_withdraw()}
			</Button>
		</SelectionBar>
	</div>
</PageSection>

<FormDialog
	bind:open
	title={m.enrollments_new()}
	submitLabel={m.enrollments_new()}
	onsubmit={enroll}
>
	<Field.FieldGroup>
		<PersonPicker id="enroll-person" label={m.members_person()} bind:person />
		{@render choicePicker('enroll')}
		<Field.Field>
			<Field.FieldLabel for="enroll-promo">{m.enrollments_promo()}</Field.FieldLabel>
			<Input id="enroll-promo" class="w-48 font-mono uppercase" bind:value={promo} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

{#snippet choicePicker(prefix: string)}
	{#each top as o (o.code)}
		<Field.FieldSet>
			<Field.FieldLegend variant="label">{o.label}</Field.FieldLegend>
			{#each o.choices as c (c.code)}
				<Field.Field orientation="horizontal">
					<Checkbox
						id="{prefix}-{c.id}"
						checked={chosen.includes(c.id!)}
						onCheckedChange={(on) => toggle(c.id!, on)}
					/>
					<Field.FieldLabel for="{prefix}-{c.id}" class="font-normal">
						{c.label}
						{#if c.capacity}<span class="text-xs text-muted-foreground"
								>({c.taken}/{c.capacity})</span
							>{/if}
						{#if c.price_cents}<span class="text-xs text-muted-foreground"
								>+{money(c.price_cents)}</span
							>{/if}
					</Field.FieldLabel>
				</Field.Field>
				{#each options.filter((d) => d.per_choice_of === o.code) as d (d.code)}
					{#if chosen.includes(c.id!)}
						<Choice
							class="ml-6 w-auto"
							aria-label={`${d.label} · ${c.label}`}
							items={[
								{ value: '', label: `${d.label}…` },
								...d.choices
									.filter((k) => k.parent === c.code)
									.map((k) => ({
										value: k.id!,
										label: `${k.label}${k.capacity ? ` (${k.taken}/${k.capacity})` : ''}`
									}))
							]}
							value={chosen.find((x) => d.choices.some((k) => k.id === x && k.parent === c.code)) ??
								''}
							onchange={(v) => pickChild(d, c.code, v)}
						/>
					{/if}
				{/each}
			{/each}
		</Field.FieldSet>
	{/each}
{/snippet}

<FormDialog
	bind:open={changeOpen}
	title={changing
		? m.choices_change_title({ name: `${changing.first_name} ${changing.last_name}` })
		: ''}
	onsubmit={changeChoices}
>
	<Field.FieldGroup>
		{@render choicePicker('change')}
		<Field.FieldDescription>{m.choices_change_hint()}</Field.FieldDescription>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={withdrawOpen}
	title={withdrawing
		? m.enrollments_withdraw_title({ name: `${withdrawing.first_name} ${withdrawing.last_name}` })
		: ''}
	destructive
	onsubmit={withdraw}
>
	<Field.Field>
		<Field.FieldLabel for="withdraw-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="withdraw-reason" required bind:value={reason} />
	</Field.Field>
	<Field.Field>
		<Field.FieldLabel for="withdraw-on">{m.enrollments_effective_on()}</Field.FieldLabel>
		<DatePicker id="withdraw-on" required bind:value={effectiveOn} />
		<Field.FieldDescription>{m.enrollments_effective_hint()}</Field.FieldDescription>
	</Field.Field>
	{#if withdrawPreview && (withdrawPreview.paid_cents || withdrawPreview.cancelled_cents)}
		<p class="text-sm text-muted-foreground">
			{m.withdraw_preview({
				paid: money(withdrawPreview.paid_cents),
				released: money(withdrawPreview.released_cents),
				cancelled: money(withdrawPreview.cancelled_cents)
			})}
			{#if withdrawPreview.pro_rata_cents != null}
				{m.withdraw_pro_rata({ amount: money(withdrawPreview.pro_rata_cents) })}
			{/if}
		</p>
	{/if}
</FormDialog>

<FormDialog
	bind:open={pauseOpen}
	title={pausing ? m.suspension_title({ name: `${pausing.first_name} ${pausing.last_name}` }) : ''}
	submitLabel={m.suspension_action()}
	onsubmit={pause}
>
	<Field.FieldGroup>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="pause-from">{m.groups_from()}</Field.FieldLabel>
				<DatePicker id="pause-from" required bind:value={pauseForm.from} />
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="pause-to">{m.ms_rule_to()}</Field.FieldLabel>
				<DatePicker id="pause-to" bind:value={pauseForm.to} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="pause-reason">{m.enrollments_reason()}</Field.FieldLabel>
			<Input
				id="pause-reason"
				required
				placeholder={m.suspension_reason_hint()}
				bind:value={pauseForm.reason}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="pause-effect">{m.suspension_effect()}</Field.FieldLabel>
			<Choice
				id="pause-effect"
				items={[
					{ value: '', label: m.suspension_effect_policy() },
					{ value: 'shift', label: m.suspension_effect_shift() },
					{ value: 'reduce', label: m.suspension_effect_reduce() },
					{ value: 'due', label: m.suspension_effect_due() }
				]}
				bind:value={pauseForm.effect}
			/>
			<Field.FieldDescription>{m.suspension_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={moveOpen}
	title={moving ? m.transfer_title({ name: `${moving.first_name} ${moving.last_name}` }) : ''}
	submitLabel={m.transfer_action()}
	onsubmit={move}
>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="move-offer">{m.transfer_to()}</Field.FieldLabel>
			<Choice
				id="move-offer"
				items={targets.map((o) => ({ value: o.id, label: o.name }))}
				bind:value={moveForm.offer}
			/>
		</Field.Field>
		<Field.Field>
			<Field.FieldLabel for="move-on">{m.enrollments_effective_on()}</Field.FieldLabel>
			<DatePicker id="move-on" required bind:value={moveForm.on} />
			<Field.FieldDescription>{m.transfer_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>

<FormDialog
	bind:open={addonOpen}
	title={addonFor ? m.addons_for({ name: `${addonFor.first_name} ${addonFor.last_name}` }) : ''}
	submitLabel={m.enrollments_new()}
	onsubmit={addAddon}
>
	<Field.Field>
		<Field.FieldLabel for="addon-offer">{m.addons_title()}</Field.FieldLabel>
		<Choice
			id="addon-offer"
			items={addons.map((a) => ({ value: a.offer_id, label: a.name }))}
			bind:value={addonOffer}
		/>
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={bulkWithdrawOpen}
	title={m.enrollments_bulk_withdraw_title({ count: inView.length })}
	destructive
	onsubmit={() => bulk('withdraw')}
>
	<Field.Field>
		<Field.FieldLabel for="bulk-withdraw-reason">{m.enrollments_reason()}</Field.FieldLabel>
		<Input id="bulk-withdraw-reason" required bind:value={bulkReason} />
	</Field.Field>
</FormDialog>

<FormDialog
	bind:open={signOpen}
	title={signing ? m.signatures_title({ name: `${signing.first_name} ${signing.last_name}` }) : ''}
	submitLabel={m.signatures_sign()}
	onsubmit={sign}
>
	{#if guardians.length === 0}
		<p class="text-sm text-muted-foreground">{m.signatures_none()}</p>
	{:else}
		<Field.FieldGroup>
			<Field.Field>
				<Field.FieldLabel for="sign-guardian">{m.signatures_guardian()}</Field.FieldLabel>
				<Choice
					id="sign-guardian"
					items={guardians.map((g) => ({
						value: g.person_id,
						label: `${g.first_name} ${g.last_name}`
					}))}
					bind:value={signature.guardian}
				/>
			</Field.Field>
			<Field.Field orientation="horizontal">
				<Checkbox
					id="sign-declaration"
					checked={signature.declaration}
					onCheckedChange={(v) => (signature.declaration = v)}
				/>
				<Field.FieldLabel for="sign-declaration" class="font-normal">
					{m.signatures_declaration()}
				</Field.FieldLabel>
			</Field.Field>
		</Field.FieldGroup>
	{/if}
</FormDialog>
