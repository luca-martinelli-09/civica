<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import CircleAlertIcon from '@lucide/svelte/icons/circle-alert';
	import UserIcon from '@lucide/svelte/icons/user';
	import Chip from '#lib/components/app/chip.svelte';
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import * as Field from '#lib/components/ui/field/index.js';
	import { api, ApiError, type Schemas } from '#lib/api.js';
	import { toast } from '#lib/toast.svelte.js';
	import EmptyState from '#lib/components/app/empty-state.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import ChargesCard from '#lib/components/party/charges-card.svelte';
	import PartyTabs, { type PartyTab } from '#lib/components/party/party-tabs.svelte';
	import EnrollmentActivity from '#lib/components/enrollments/enrollment-activity.svelte';
	import EnrollmentActions from '#lib/components/enrollments/enrollment-actions.svelte';
	import {
		channelLabels,
		lessonText,
		missingLabels
	} from '#lib/components/enrollments/enrollments.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import { date, dateTime, dayOf, today } from '#lib/format.js';
	import { money } from '#lib/revenue.js';
	import { m } from '#lib/paraglide/messages.js';
	import { daysOf } from '#lib/weekdays.js';
	import AssignmentDialog from '../../offerte/[id]/assignment-dialog.svelte';
	import { enrollmentStatus } from '../../offerte/status.js';
	import AttendanceTab from './attendance-tab.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const d = $derived(data.detail);
	const e = $derived(d.enrollment);
	const f = $derived(d.facts);
	const name = $derived(`${e.first_name} ${e.last_name}`);
	const target = $derived({ ...e, choice_ids: d.choices.map((c) => c.id) });

	let act = $state<EnrollmentActions>();
	let assigning = $state<{ id: string; name: string } | null>(null);
	const assign = () => (assigning = { id: e.id, name });

	// si arriva da Iscritti (`?da=iscritti`) o dall'offerta: le briciole tornano lì
	const fromList = $derived(page.url.searchParams.get('da') === 'iscritti');
	const offerHref = $derived(resolve('/(app)/offerte/[id]', { id: e.offer_id }));
	const crumbs = $derived(
		fromList
			? [{ label: m.nav_enrolled(), href: resolve('/(app)/iscritti') }]
			: [
					{ label: m.offers_title(), href: resolve('/(app)/offerte') },
					{ label: e.offer_name, href: offerHref }
				]
	);
	const personHref = $derived(resolve('/(app)/persone/[id]', { id: e.person_id }));
	const section = (s: string) => `${personHref}?sezione=${s}`;
	const enrollmentHref = (id: string) => resolve('/(app)/iscrizioni/[id]', { id });
	const status = (s: string) => enrollmentStatus[s]?.() ?? s;
	const tone = (s: string) =>
		s === 'active' || s === 'trial'
			? 'accent'
			: s.startsWith('pending') || s === 'waitlisted' || s === 'place_offered'
				? 'warning'
				: 'muted';

	// il giorno dell'iscrizione, da correggere se registrata dopo
	let dateOpen = $state(false);
	let enrolledOn = $state('');
	const saveDate = () =>
		api(`/enrollments/${e.id}/date`, {
			method: 'PUT',
			body: { enrolled_on: enrolledOn } satisfies Schemas['EnrollmentDate']
		});

	// il riepilogo in PDF: un documento emesso dal modello «Riepilogo dell'iscrizione», scaricato subito
	async function summaryPdf() {
		try {
			const { id } = await api<Schemas['Saved']>(`/enrollments/${e.id}/summary-document`, {
				method: 'POST'
			});
			const link = document.createElement('a');
			link.href = `/api/issued-documents/${id}/pdf`;
			link.download = '';
			link.click();
			toast(m.enrolled_summary_done());
		} catch (err) {
			toast(err instanceof ApiError ? err.message : m.error_internal());
		}
	}

	const primary = $derived(act?.primaryOf(target) ?? null);
	const menu = $derived([
		{ label: m.enrolled_open_person(), href: personHref },
		{ label: m.enrolled_open_offer(), href: offerHref },
		...(page.data.me?.permissions.includes('enrollment.write')
			? [
					{ label: m.enrolled_summary_pdf(), onselect: summaryPdf },
					{
						label: m.enrolled_change_date(),
						onselect: () => {
							enrolledOn = dayOf(e.created_at);
							dateOpen = true;
						}
					}
				]
			: []),
		...(act?.actionsOf(target) ?? [])
	]);
	const canAssign = $derived(['active', 'trial'].includes(e.status));

	const channels = channelLabels();
	const missing = missingLabels();
	const ref = (r: { id: string; offer_name: string; status: string }) =>
		`${r.offer_name} (${status(r.status)})`;
	const dataItems = $derived([
		{ label: m.enrolled_col_person(), value: name, href: personHref },
		{ label: m.enrolled_offer(), value: e.offer_name, href: offerHref },
		{ label: m.enrolled_season(), value: f.season_code },
		{ label: m.offers_unit(), value: f.section_name },
		{ label: m.offers_type(), value: f.offer_type_name },
		{ label: m.enrolled_col_since(), value: date(e.created_at) },
		{ label: m.enrolled_channel(), value: channels[e.channel] ?? e.channel },
		{ label: m.enrolled_by(), value: f.enrolled_by },
		{ label: m.enrolled_category(), value: e.participant_category },
		{ label: m.enrollments_promo(), value: f.promo_code },
		...(f.activated_at ? [{ label: m.enrolled_activated(), value: date(f.activated_at) }] : []),
		...(f.place_offered_until
			? [{ label: m.enrollment_status_place_offered(), value: dateTime(f.place_offered_until) }]
			: []),
		...(f.withdrawn_at
			? [
					{ label: m.enrolled_withdrawn(), value: date(f.withdrawn_at) },
					{ label: m.enrollments_reason(), value: f.withdrawal_reason }
				]
			: []),
		...(f.ended_on ? [{ label: m.enrolled_ended(), value: date(f.ended_on) }] : []),
		...(d.parent
			? [{ label: m.enrolled_parent(), value: ref(d.parent), href: enrollmentHref(d.parent.id) }]
			: []),
		...(d.transferred_from
			? [
					{
						label: m.enrolled_transferred_from(),
						value: ref(d.transferred_from),
						href: enrollmentHref(d.transferred_from.id)
					}
				]
			: [])
	]);
	const current = $derived(data.assignments.find((a) => !a.valid_to) ?? null);
	const assignmentItems = $derived([
		{ label: m.enrolled_teacher(), value: e.teacher_name },
		{ label: m.enrolled_lessons(), value: lessonText(e) },
		...(current?.space_name ? [{ label: m.enrolled_space(), value: current.space_name }] : []),
		...(current ? [{ label: m.enrolled_assigned_from(), value: date(current.valid_from) }] : [])
	]);

	// i requisiti: le regole dell'offerta provate oggi, poi certificato, consensi, kit e firma
	type Check = { label: string; met: boolean; note?: string; href?: string; action?: () => void };
	const checks = $derived<Check[]>([
		...d.requirements.map((r) => ({ label: r.name, met: r.met })),
		{
			label: missing.certificate,
			met: !e.missing.includes('certificate'),
			href: section('documenti')
		},
		{ label: missing.consents, met: !e.missing.includes('consents'), href: section('documenti') },
		...(d.kit_missing.length || e.missing.includes('kit')
			? [
					{
						label: missing.kit,
						met: false,
						note: d.kit_missing.join(', '),
						href: section('inventario')
					}
				]
			: []),
		...(e.status === 'pending_signature'
			? [{ label: missing.signature, met: false, action: () => primary?.onselect() }]
			: [])
	]);
	// le lezioni e le presenze: la scheda Presenze le ricarica dopo ogni modifica
	let attendance = $derived(data.attendance);
	const presences = $derived(attendance.lessons.filter((l) => l.status).length);

	// le sezioni della pagina (`?sezione=`), come la scheda persona; una sconosciuta apre la panoramica
	const tabs = $derived<PartyTab[]>([
		{ id: 'panoramica', label: m.person_tab_overview() },
		{ id: 'pagamenti', label: m.person_tab_payments(), count: data.charges.length },
		{ id: 'presenze', label: m.enrolled_attendance_title(), count: presences },
		{ id: 'storico', label: m.person_tab_history(), count: data.activity.length }
	]);
	const tab = $derived(
		tabs.find((t) => t.id === page.url.searchParams.get('sezione'))?.id ?? 'panoramica'
	);
	// la sezione nell'URL, tenendo il resto della ricerca (`?da=iscritti` per le briciole)
	function tabHref(id: string) {
		const entries = [...page.url.searchParams].filter(([key]) => key !== 'sezione');
		const query = new URLSearchParams(
			id === 'panoramica' ? entries : [...entries, ['sezione', id]]
		).toString();
		return `${enrollmentHref(e.id)}${query ? `?${query}` : ''}`;
	}

	// storico dello stato: i cambi di stato dal registro e le sospensioni, dal più recente
	type Step = { key: string; at: string; title: string; note?: string };
	const history = $derived.by<Step[]>(() => {
		const steps: Step[] = data.activity
			.filter((a) => a.entity === 'enrollment')
			.flatMap((a) => {
				const c = a.changes.find((x) => x.field === 'status');
				if (!c?.after && a.action !== 'create') return [];
				return [
					{
						key: `a${a.id}`,
						at: a.at,
						title: status(String(c?.after ?? e.status)),
						note: a.by_operator ? m.activity_operator() : (a.author ?? m.activity_system())
					}
				];
			});
		for (const s of d.suspensions)
			steps.push({
				key: s.id,
				at: s.starts_on,
				title: m.enrollment_status_suspended(),
				note: [s.ends_on ? `→ ${date(s.ends_on)}` : '', s.reason].filter(Boolean).join(' · ')
			});
		return steps.sort((a, b) => b.at.localeCompare(a.at));
	});
</script>

<svelte:head><title>{name} · {e.offer_name} · {data.site.name}</title></svelte:head>

<PageHeader
	title={name}
	{crumbs}
	description={[e.offer_name, f.season_code].filter(Boolean).join(' · ')}
>
	<Chip tone={tone(e.status)}>{status(e.status)}</Chip>
	{#if e.overdue}<Chip tone="warning">{m.pay_status_overdue()}</Chip>{/if}
	<Button variant="outline" href={personHref}>
		<UserIcon data-icon="inline-start" />
		{m.enrolled_open_person()}
	</Button>
	{#if primary}
		<!-- nei Pagamenti il primario è «Registra pagamento»: uno solo per vista -->
		<Button variant={tab === 'pagamenti' ? 'outline' : 'default'} onclick={primary.onselect}
			>{primary.label}</Button
		>
	{/if}
	<RowMenu {name} actions={menu} />
</PageHeader>

<EnrollmentActions
	bind:this={act}
	offer={e.offer_id}
	options={data.offer.options}
	addons={data.addons}
	offers={data.offers}
	onassign={assign}
/>

<PartyTabs {tabs} current={tab} href={tabHref} />

<div class="grid gap-4">
	{#if tab === 'panoramica'}
		<div class="grid items-stretch gap-4 md:grid-cols-2">
			<PageSection title={m.enrolled_data_title()}>
				<DescList items={dataItems} />
			</PageSection>
			<PageSection title={m.enrolled_assignment_title()}>
				{#snippet action()}
					{#if canAssign}
						<Button size="sm" variant="outline" onclick={assign}>{m.assignment_action()}</Button>
					{/if}
				{/snippet}
				<DescList items={assignmentItems} />
				{#if data.assignments.length > 1}
					<ol class="flex flex-col gap-1 text-sm text-muted-foreground">
						{#each data.assignments.filter((a) => a.valid_to) as a (a.id)}
							<li>
								{date(a.valid_from)} – {date(a.valid_to!)} · {a.staff_name}
								{#if a.dtstart}· {daysOf(a.rrule).join(', ')}{/if}
							</li>
						{/each}
					</ol>
				{/if}
			</PageSection>
			<PageSection title={m.enrolled_choices_title()} count={d.choices.length + d.addons.length}>
				{#snippet action()}
					{#if data.offer.options.length && !['withdrawn', 'rejected', 'transferred', 'waitlisted'].includes(e.status)}
						<Button size="sm" variant="outline" onclick={() => act?.startChange(target)}
							>{m.choices_change()}</Button
						>
					{/if}
				{/snippet}
				{#if d.choices.length || d.addons.length}
					<dl class="grid grid-cols-[minmax(7rem,auto)_1fr_auto] gap-x-4 gap-y-2 text-sm">
						{#each d.choices as c (c.id)}
							<dt class="text-muted-foreground">{c.option}</dt>
							<dd>{c.choice}</dd>
							<dd class="text-right text-muted-foreground tabular-nums">
								{c.price_cents ? money(c.price_cents) : ''}
							</dd>
						{/each}
						{#each d.addons as a (a.id)}
							<dt class="text-muted-foreground">{m.addons_title()}</dt>
							<dd>
								<a class="underline-offset-4 hover:underline" href={enrollmentHref(a.id)}
									>{a.offer_name}</a
								>
							</dd>
							<dd class="text-right text-muted-foreground">{status(a.status)}</dd>
						{/each}
					</dl>
				{:else}
					<EmptyState title={m.enrolled_no_choices()} />
				{/if}
			</PageSection>
			<PageSection title={m.enrolled_requirements_title()}>
				<ul class="flex flex-col gap-2 text-sm">
					{#each checks as c, i (i)}
						<li class="flex items-start gap-2">
							{#if c.met}
								<CircleCheckIcon
									class="mt-0.5 size-4 shrink-0 text-primary"
									aria-label={m.enrolled_met()}
								/>
							{:else}
								<CircleAlertIcon
									class="mt-0.5 size-4 shrink-0 text-destructive"
									aria-label={m.enrolled_not_met()}
								/>
							{/if}
							<span class="flex min-w-0 flex-1 flex-col">
								<span>{c.label}</span>
								{#if c.note}<span class="text-xs text-muted-foreground">{c.note}</span>{/if}
							</span>
							{#if !c.met && c.action}
								<Button size="sm" variant="outline" onclick={c.action}>{m.signatures_sign()}</Button
								>
							{:else if !c.met && c.href}
								<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- l'indirizzo viene da resolve() -->
								<a class="shrink-0 underline underline-offset-4" href={c.href}
									>{m.enrolled_complete()}</a
								>
							{/if}
						</li>
					{/each}
				</ul>
			</PageSection>
		</div>
	{:else if tab === 'pagamenti'}
		<ChargesCard
			person={e.person_id}
			charges={data.charges}
			payments={data.payments}
			credit={data.credit}
			payers={[
				{ id: e.person_id, name },
				...data.family.guardians
					.filter((g) => g.can_pay && !g.valid_to)
					.map((g) => ({ id: g.person_id, name: `${g.first_name} ${g.last_name}` }))
			]}
		/>
	{:else if tab === 'presenze'}
		<AttendanceTab enrollment={e.id} bind:data={attendance} />
	{:else}
		<!-- 1/3 lo stato, 2/3 il registro delle modifiche -->
		<div class="grid items-start gap-4 lg:grid-cols-3">
			<PageSection title={m.enrolled_history_title()}>
				<ol class="flex flex-col gap-2 text-sm">
					{#each history as h (h.key)}
						<li class="flex flex-wrap items-baseline gap-x-2">
							<time class="text-muted-foreground tabular-nums" datetime={h.at}>{date(h.at)}</time>
							<span class="font-medium">{h.title}</span>
							{#if h.note}<span class="text-muted-foreground">{h.note}</span>{/if}
						</li>
					{/each}
				</ol>
			</PageSection>
			<div class="lg:col-span-2"><EnrollmentActivity items={data.activity} /></div>
		</div>
	{/if}
</div>

<AssignmentDialog bind:enrollment={assigning} spaces={data.spaces} />

<FormDialog
	bind:open={dateOpen}
	title={m.enrolled_change_date()}
	description={m.enrolled_change_date_hint()}
	onsubmit={saveDate}
>
	<Field.Field class="max-w-48">
		<Field.FieldLabel for="enrolled-on">{m.enrollments_enrolled_on()}</Field.FieldLabel>
		<DatePicker id="enrolled-on" max={today()} bind:value={enrolledOn} />
	</Field.Field>
</FormDialog>
