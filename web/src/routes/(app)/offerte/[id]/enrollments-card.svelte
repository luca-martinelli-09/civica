<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { filtering, clearFilters } from '#lib/filters.js';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PersonPicker from '#lib/components/person/person-picker.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import DocumentsPdf from '#lib/components/app/documents-pdf.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import ChoicePicker from '#lib/components/enrollments/choice-picker.svelte';
	import EnrollmentActions, {
		type ActionTarget
	} from '#lib/components/enrollments/enrollment-actions.svelte';
	import {
		alive,
		channelLabels,
		distinct,
		enrollmentFields,
		lessonText,
		matches,
		missingLabels,
		optionFields,
		statusVariant,
		teacherOptions
	} from '#lib/components/enrollments/enrollments.js';
	import { date as day, dateTime, today } from '#lib/format.js';
	import { money } from '#lib/revenue.js';
	import { m } from '#lib/paraglide/messages.js';
	import { enrollmentStatus } from '../status.js';

	type Row = Schemas['Enrollment'];
	let {
		offer,
		options,
		enrollments,
		addons = [],
		offers = [],
		teachers = [],
		onassign
	}: {
		offer: string;
		options: Schemas['OfferOption'][];
		enrollments: Row[];
		addons?: Schemas['Addon'][];
		/** Offerte verso cui si può trasferire. */
		offers?: Schemas['Offer'][];
		/** Gli insegnanti del corso, per il filtro. */
		teachers?: Schemas['Teacher'][];
		/** Lezioni individuali: insegnante e orario fisso dell'iscrizione. */
		onassign?: (e: ActionTarget) => void;
	} = $props();

	const can = (permission: string) => !!page.data.me?.permissions.includes(permission);
	// chi vede solo le attività non apre schede né pagamenti e non tocca le iscrizioni
	// senza «Vedere le persone» il server non manda questi dati: filtrarli non darebbe nulla
	const PRIVATE_FIELDS = ['pagamento', 'residuo', 'socio', 'manca'];
	const reads = $derived(can('person.read'));
	const writes = $derived(can('enrollment.write'));

	let act = $state<EnrollmentActions>();

	// iscrizione allo sportello
	let open = $state(false);
	let person = $state<Schemas['PersonRow'] | null>(null);
	let chosen = $state<string[]>([]);
	let promo = $state('');
	// il giorno dell'iscrizione: oggi, o prima per una registrata dopo (le rate lo seguono)
	let enrolledOn = $state(today());
	let outcome = $state<Schemas['EnrollOutcome'] | null>(null);
	function start() {
		person = null;
		chosen = [];
		promo = '';
		enrolledOn = today();
		open = true;
	}
	async function enroll() {
		outcome = await api<Schemas['EnrollOutcome']>(`/offers/${offer}/enrollments`, {
			method: 'POST',
			body: {
				person_id: person?.id ?? '',
				choices: chosen,
				channel: 'desk',
				promo_code: promo || null,
				enrolled_on: enrolledOn && enrolledOn !== today() ? enrolledOn : null
			} satisfies Schemas['EnrollInput']
		});
	}

	// operazioni in blocco sulle iscrizioni spuntate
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
	let confirmation = $state<Confirmation | null>(null);
	const bulkApprove = () =>
		(confirmation = {
			title: m.enrollments_approve(),
			detail: m.enrollments_selected({ count: inView.length }),
			action: m.enrollments_approve(),
			run: () => bulk('approve')
		});

	// filtri: le righe sono già tutte caricate, si filtrano qui; lo stato resta nell'indirizzo
	const fields = $derived([
		...enrollmentFields({
			teachers: teacherOptions(enrollments, teachers),
			categories: distinct(enrollments.map((e) => e.participant_category)),
			cities: distinct(enrollments.map((e) => e.city))
		}).filter((f) => reads || !PRIVATE_FIELDS.includes(f.key)),
		...optionFields(
			options,
			addons.map((a) => ({ addon_offer_id: a.offer_id, name: a.name }))
		)
	]);
	const q = $derived(page.url.searchParams);
	const listed = $derived.by(() => {
		const words = (q.get('cerca') ?? '').toLowerCase().split(/\s+/).filter(Boolean);
		return enrollments.filter((e) => {
			const name = `${e.first_name} ${e.last_name}`.toLowerCase();
			return matches(e, q, addons, options) && words.every((w) => name.includes(w));
		});
	});

	const channels = channelLabels();
	const missing = missingLabels();
	const detailHref = (e: Row) => resolve('/(app)/iscrizioni/[id]', { id: e.id });
	const personHref = (e: Row) => resolve('/(app)/persone/[id]', { id: e.person_id });
	const payments = (e: Row) => `${personHref(e)}?sezione=pagamenti`;
	const fullName = (e: Row) => `${e.last_name} ${e.first_name}`;
	const assignOnly = (e: Row) =>
		onassign && ['active', 'trial'].includes(e.status)
			? [{ label: m.assignment_action(), onselect: () => onassign(e) }]
			: [];
	const statusLabel = (s: string) => enrollmentStatus[s]?.() ?? s;

	const columns = $derived<Column<Row>[]>([
		{ label: m.people_name(), cell: who, primary: true, sort: 'nome', value: fullName },
		{
			label: m.enrolled_teacher(),
			cell: teacherCell,
			from: 'lg',
			has: (e) => !!e.teacher_name,
			sort: 'insegnante',
			value: (e) => e.teacher_name
		},
		{
			label: m.enrollments_choices(),
			cell: choiceList,
			from: 'xl',
			has: (e) => !!e.choices.length
		},
		{
			label: m.offers_status(),
			cell: statusCell,
			end: true,
			sort: 'stato',
			value: (e) => statusLabel(e.status)
		},
		...(reads
			? [
					{
						label: m.pay_sum_open(),
						cell: openCell,
						right: true,
						sort: 'residuo',
						value: (e: Row) => e.open_cents
					}
				]
			: [])
	]);
</script>

{#snippet who(e: Row)}
	<span class="flex flex-col">
		{#if reads}
			<a class="font-medium underline-offset-2 hover:underline" href={detailHref(e)}>
				{fullName(e)}
			</a>
		{:else}
			<span class="font-medium">{fullName(e)}</span>
		{/if}
		{#if e.status === 'place_offered' && e.place_offered_until}
			<span class="text-xs text-muted-foreground">
				{m.enrollments_offered_until({ date: dateTime(e.place_offered_until) })}
			</span>
		{/if}
	</span>
{/snippet}

{#snippet teacherCell(e: Row)}
	{#if e.teacher_name}
		<span class="flex flex-col">
			<span>{e.teacher_name}</span>
			{#if lessonText(e)}<span class="text-xs text-muted-foreground">{lessonText(e)}</span>{/if}
		</span>
	{:else}
		<span class="text-muted-foreground">—</span>
	{/if}
{/snippet}

{#snippet choiceList(e: Row)}
	<span class="text-sm">{e.choices.join(' · ')}</span>
{/snippet}

{#snippet statusCell(e: Row)}
	<Badge variant={statusVariant(e.status)}>{statusLabel(e.status)}</Badge>
{/snippet}

{#snippet openCell(e: Row)}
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

{#snippet details(e: Row)}
	<div class="flex flex-col gap-3 text-sm">
		<dl class="grid gap-x-6 gap-y-2 sm:grid-cols-3 lg:grid-cols-4">
			{@render item(m.pay_sum_total(), money(e.due_cents), 'tabular-nums')}
			{@render item(m.pay_sum_paid(), money(e.paid_cents), 'tabular-nums')}
			{@render item(
				m.pay_sum_open(),
				e.overdue ? `${money(e.open_cents)} · ${m.pay_status_overdue()}` : money(e.open_cents),
				e.overdue ? 'font-medium text-destructive tabular-nums' : 'tabular-nums'
			)}
			{#if e.teacher_name}{@render item(m.enrolled_teacher(), e.teacher_name)}{/if}
			{#if lessonText(e)}{@render item(m.enrolled_lessons(), lessonText(e))}{/if}
			{#if e.choices.length}{@render item(m.enrollments_choices(), e.choices.join(' · '))}{/if}
			{#if e.addons.length}{@render item(m.addons_title(), e.addons.join(' · '))}{/if}
			{@render item(m.activity_f_channel(), channels[e.channel] ?? e.channel)}
			{#if e.participant_category}
				{@render item(m.enrollments_category(), e.participant_category)}
			{/if}
			{@render item(m.enrollments_enrolled_on(), day(e.created_at))}
			{#if e.missing.length}
				{@render item(
					m.enrolled_missing(),
					e.missing.map((k) => missing[k] ?? k).join(' · '),
					'text-destructive'
				)}
			{/if}
		</dl>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
		<a class="self-start underline underline-offset-2" href={detailHref(e)}>
			{m.enrolled_open_detail()}
		</a>
	</div>
{/snippet}

{#snippet rowMenu(e: Row)}
	{@const primary = writes ? act?.primaryOf(e) : null}
	<span class="flex items-center justify-end gap-1">
		{#if primary}
			<Button size="sm" onclick={primary.onselect}>{primary.label}</Button>
		{/if}
		<RowMenu
			name={`${e.first_name} ${e.last_name}`}
			actions={[
				...(reads
					? [
							{ label: m.enrolled_open_detail(), href: detailHref(e) },
							{ label: m.enrolled_open_person(), href: personHref(e) },
							{ label: m.person_tab_payments(), href: payments(e) }
						]
					: []),
				...(writes ? (act?.actionsOf(e) ?? []) : assignOnly(e))
			]}
		/>
	</span>
{/snippet}

<PageSection bare title={m.enrollments_title()} count={enrollments.length}>
	<FilterBar {fields} searchLabel={m.enrollments_search()}>
		{#snippet actions()}
			{#if writes}
				<Button size="sm" onclick={start}>
					<PlusIcon data-icon="inline-start" />
					{m.enrollments_new()}
				</Button>
			{/if}
		{/snippet}
	</FilterBar>
	{#if outcome}
		<Alert.Root>
			<CircleCheckIcon />
			<Alert.Title>
				{m.enrollments_done({ status: statusLabel(outcome.status) })}
				{m.enrollments_amount({ amount: money(outcome.amount_cents) })}
			</Alert.Title>
			{#if outcome.warnings.length}
				<Alert.Description
					>{m.enrollments_warnings({ items: outcome.warnings.join(', ') })}</Alert.Description
				>
			{/if}
		</Alert.Root>
	{/if}
	{#if bulkNotice}
		<Alert.Root>
			<CircleCheckIcon />
			<Alert.Title>{bulkNotice}</Alert.Title>
		</Alert.Root>
	{/if}
	<EnrollmentActions bind:this={act} {offer} {options} {addons} {offers} {onassign} />
	<DataTable
		rows={listed}
		key={(e) => e.id}
		href={reads ? detailHref : undefined}
		label={m.enrollments_title()}
		{columns}
		bind:selected={() => (writes ? picked : undefined), (keys) => (picked = keys ?? [])}
		menu={reads || writes || onassign ? rowMenu : undefined}
		details={reads ? details : undefined}
		detailsLabel={m.pay_details()}
		muted={(e) => !alive(e.status)}
		name={(e) => `${e.first_name} ${e.last_name}`}
		empty={{ title: m.enrollments_empty() }}
		filtered={filtering(q, fields, ['cerca'])}
		onclear={() => clearFilters(fields, ['cerca'])}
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
		<DocumentsPdf items={inView.map((id) => ({ kind: 'enrollment', id }))} />
	</SelectionBar>
</PageSection>

<FormDialog
	bind:open
	title={m.enrollments_new()}
	submitLabel={m.enrollments_new()}
	onsubmit={enroll}
>
	<Field.FieldGroup>
		<PersonPicker id="enroll-person" label={m.members_person()} bind:person />
		<ChoicePicker prefix="enroll" {options} bind:chosen />
		<Field.Field>
			<Field.FieldLabel for="enroll-promo">{m.enrollments_promo()}</Field.FieldLabel>
			<Input id="enroll-promo" class="w-48 font-mono uppercase" bind:value={promo} />
		</Field.Field>
		<Field.Field class="max-w-48">
			<Field.FieldLabel for="enroll-on">{m.enrollments_enrolled_on()}</Field.FieldLabel>
			<DatePicker id="enroll-on" max={today()} bind:value={enrolledOn} />
			<Field.FieldDescription>{m.enrollments_enrolled_on_hint()}</Field.FieldDescription>
		</Field.Field>
	</Field.FieldGroup>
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

<ConfirmDialog bind:confirmation />
