<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import ExportLink from '#lib/components/app/export-link.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import { api, type Schemas } from '#lib/api.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import CardDialog from '#lib/components/person/card-dialog.svelte';
	import AdmitteeFields from '#lib/components/membership/admittee-fields.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { cleared, filtering, type FilterField } from '#lib/filters.js';
	import { getLocale } from '#lib/paraglide/runtime.js';
	import { m } from '#lib/paraglide/messages.js';
	import ApplicationsCard from './applications-card.svelte';
	import CouncilCard from './council-card.svelte';
	import { admitteeBody, categoryName, noAdmittee } from '#lib/membership.js';
	import type { PageProps } from './$types';

	type Member = Schemas['Member'];

	let { data }: PageProps = $props();

	const date = (iso: string | null | undefined) =>
		iso ? new Date(iso).toLocaleDateString(getLocale()) : '—';
	const entityName = (id: string) => data.entities.find((e) => e.id === id)?.name ?? '';

	const memberHref = (id: string) => resolve('/(app)/soci/[id]', { id });
	let open = $state(false);
	let who = $state(noAdmittee());
	let form = $state({ type: '', category: '', admitted_on: '', admission_ref: '' });
	const chosen = $derived(data.types.find((t) => t.id === form.type));

	function admit() {
		const first = data.types.find((t) => t.active);
		who = noAdmittee();
		form = {
			type: first?.id ?? '',
			category: first?.categories[0]?.code ?? '',
			admitted_on: new Date().toISOString().slice(0, 10),
			admission_ref: ''
		};
		open = true;
	}

	const save = () =>
		api('/memberships', {
			method: 'POST',
			body: {
				legal_entity_id: chosen?.legal_entity_id ?? '',
				...admitteeBody(who),
				membership_type_id: form.type,
				category: form.category,
				admitted_on: form.admitted_on,
				admission_ref: form.admission_ref || null
			} satisfies Schemas['AdmitInput']
		});

	// azioni in blocco sui soci spuntati
	let picked = $state<string[]>([]);
	const pickedMembers = $derived(data.members.filter((s) => picked.includes(s.id)));
	let notice = $state<string | null>(null);
	let renewOpen = $state(false);
	let paidOn = $state('');
	let cardOpen = $state(false);

	async function renew() {
		const outcome = await api<Schemas['RenewalOutcome']>('/memberships/renewal', {
			method: 'POST',
			body: { membership_ids: picked, paid_on: paidOn } satisfies Schemas['Renewal']
		});
		notice = m.bulk_renewed({ renewed: outcome.renewed, skipped: outcome.skipped.length });
		picked = [];
	}

	// i filtri sono nell'indirizzo: i soci già caricati si filtrano qui, i cessati li carica il server
	const param = (k: string) => page.url.searchParams.get(k) ?? '';
	const fields = $derived<FilterField[]>([
		{
			key: 'stato',
			label: m.members_status(),
			kind: 'select',
			options: [
				...new Map(
					data.members.flatMap((s) =>
						s.status_code ? [[s.status_code, s.status_label ?? s.status_code] as const] : []
					)
				).entries()
			].map(([value, label]) => ({ value, label }))
		},
		{
			key: 'categoria',
			label: m.members_category(),
			kind: 'select',
			options: [
				...new Map(
					data.members.map(
						(s) => [s.category, categoryName(data.types, s.category, s.membership_type_id)] as const
					)
				).entries()
			].map(([value, label]) => ({ value, label }))
		},
		...(data.entities.length > 1
			? [
					{
						key: 'entita',
						label: m.members_entity(),
						kind: 'select' as const,
						options: data.entities.map((e) => ({ value: e.id, label: e.name }))
					}
				]
			: []),
		{ key: 'cessati', label: m.members_show_ended(), kind: 'bool' }
	]);
	const NO_STATUS = '_nessuno';
	const rows = $derived(
		data.members.filter(
			(s) =>
				(!param('cerca') ||
					`${s.name} ${s.member_number}`.toLowerCase().includes(param('cerca').toLowerCase())) &&
				(!param('stato') ||
					(param('stato') === NO_STATUS ? !s.status_code : s.status_code === param('stato'))) &&
				(!param('categoria') || s.category === param('categoria')) &&
				(!param('entita') || s.legal_entity_id === param('entita'))
		)
	);
	// ciò che non si vede più non resta selezionato: le azioni in blocco agiscono solo su ciò che c'è
	$effect(() => {
		if (picked.some((id) => !rows.some((s) => s.id === id)))
			picked = picked.filter((id) => rows.some((s) => s.id === id));
	});
	function clearFilters() {
		const q = cleared(page.url.searchParams, fields, ['cerca']);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resta sulla pagina
		goto(`${page.url.pathname}?${q}`, { reset: false });
	}

	const columns = $derived<Column<Member>[]>([
		{ label: m.members_number(), cell: numberCell, noMobile: true },
		{ label: m.members_name(), cell: memberName, primary: true },
		{ label: m.members_category(), cell: categoryCell },
		{ label: m.members_status(), cell: state, end: true },
		{ label: m.members_covered(), cell: coveredCell, has: (s) => !!s.covered_until },
		...(data.entities.length > 1
			? [{ label: m.members_entity(), cell: entityCell, from: 'lg' as const }]
			: [])
	]);
</script>

<svelte:head><title>{m.members_title()} · {m.app_name()}</title></svelte:head>

<PageHeader title={m.members_title()} count={rows.length} description={m.members_description()}>
	<Button size="sm" onclick={admit} disabled={data.types.length === 0}>
		<PlusIcon data-icon="inline-start" />
		{m.members_admit()}
	</Button>
</PageHeader>

<div class="grid items-start gap-x-10 gap-y-6 xl:grid-cols-2">
	<ApplicationsCard applications={data.applications} types={data.types} />
	<CouncilCard
		toRatify={data.toRatify}
		lapsing={data.lapsing}
		comingOfAge={data.comingOfAge}
		types={data.types}
		onopen={(id) => goto(memberHref(id))}
	/>
</div>

<FilterBar {fields}>
	{#snippet actions()}
		{#each data.entities as e (e.id)}
			<ExportLink
				list="members_book"
				params={{ legal_entity_id: e.id }}
				label={`${m.members_book()}${data.entities.length > 1 ? ` · ${e.name}` : ''}`}
			/>
		{/each}
	{/snippet}
</FilterBar>

{#if notice}
	<Alert.Root>
		<CircleCheckIcon />
		<Alert.Title>{notice}</Alert.Title>
	</Alert.Root>
{/if}

<DataTable
	{rows}
	key={(s) => s.id}
	label={m.nav_members()}
	{columns}
	bind:selected={picked}
	name={(s) => s.name}
	{menu}
	empty={{
		title: m.members_none(),
		description: data.types.length === 0 ? m.members_no_types() : undefined,
		action: data.types.length > 0 ? create : undefined
	}}
	filtered={filtering(page.url.searchParams, fields, ['cerca'])}
	onclear={clearFilters}
/>

{#snippet numberCell(s: Member)}{s.member_number}{/snippet}
{#snippet categoryCell(s: Member)}{categoryName(
		data.types,
		s.category,
		s.membership_type_id
	)}{/snippet}
{#snippet coveredCell(s: Member)}{date(s.covered_until)}{/snippet}
{#snippet entityCell(s: Member)}{entityName(s.legal_entity_id)}{/snippet}
{#snippet menu(s: Member)}
	<RowMenu name={s.name} actions={[{ label: m.row_open(), href: memberHref(s.id) }]} />
{/snippet}
{#snippet create()}
	<Button size="sm" onclick={admit}>
		<PlusIcon data-icon="inline-start" />
		{m.members_admit()}
	</Button>
{/snippet}

{#snippet memberName(s: Member)}
	<a class="font-semibold underline-offset-4 hover:underline" href={memberHref(s.id)}>
		{s.organization_id ? s.name : `${s.last_name} ${s.first_name}`}
	</a>
	{#if s.representative_name}
		<span class="block text-xs text-muted-foreground">
			{m.ms_representative({ name: s.representative_name })}
		</span>
	{/if}
	{#if s.ended_on}
		<span class="block text-xs text-muted-foreground">
			{m.members_ended({ date: date(s.ended_on) })}
		</span>
	{/if}
{/snippet}

{#snippet state(s: Member)}
	{#if s.status_code}
		<Badge variant={s.counts_as_member ? 'secondary' : 'outline'}>
			{s.status_label ?? s.status_code}
		</Badge>
		{#if s.status_is_manual}
			<span class="text-xs text-muted-foreground">{m.members_manual()}</span>
		{/if}
	{:else}
		<span class="text-muted-foreground">{m.members_no_status()}</span>
	{/if}
{/snippet}

<SelectionBar
	count={picked.length}
	label={m.bulk_selected({ count: picked.length })}
	onclear={() => (picked = [])}
>
	<Button
		size="sm"
		onclick={() => ((paidOn = new Date().toISOString().slice(0, 10)), (renewOpen = true))}
	>
		{m.bulk_renew()}
	</Button>
	<Button
		size="sm"
		variant="outline"
		disabled={data.bodies.length === 0}
		onclick={() => (cardOpen = true)}
	>
		{m.bulk_card()}
	</Button>
</SelectionBar>

<FormDialog
	bind:open={renewOpen}
	title={m.bulk_renew_title({ count: picked.length })}
	onsubmit={renew}
>
	<Field.Field>
		<Field.FieldLabel for="renew-paid-on">{m.members_paid_on()}</Field.FieldLabel>
		<DatePicker id="renew-paid-on" required bind:value={paidOn} />
	</Field.Field>
</FormDialog>

<CardDialog
	bind:open={cardOpen}
	bodies={data.bodies}
	personIds={[...new Set(pickedMembers.flatMap((s) => (s.person_id ? [s.person_id] : [])))]}
	title={m.bulk_card_title({ count: pickedMembers.length })}
	ondone={(o) => (
		(notice = m.cards_created({ created: o.created, skipped: o.skipped.length })),
		(picked = [])
	)}
/>

<FormDialog bind:open title={m.members_admit()} onsubmit={save}>
	<Field.FieldGroup>
		<Field.Field>
			<Field.FieldLabel for="admit-type">{m.members_type()}</Field.FieldLabel>
			<Choice
				id="admit-type"
				items={data.types
					.filter((t) => t.active)
					.map((t) => ({
						value: t.id,
						label:
							data.entities.length > 1 ? `${t.name} · ${entityName(t.legal_entity_id)}` : t.name
					}))}
				bind:value={form.type}
				onchange={() => (form.category = chosen?.categories[0]?.code ?? '')}
			/>
		</Field.Field>
		<AdmitteeFields
			id="admit-person"
			admitsEntities={chosen?.admits_entity_members ?? false}
			bind:value={who}
		/>
		<div class="grid gap-4 sm:grid-cols-2">
			<Field.Field>
				<Field.FieldLabel for="admit-category">{m.members_category()}</Field.FieldLabel>
				{#if chosen?.categories.length}
					<Choice
						id="admit-category"
						items={chosen.categories.map((c) => ({ value: c.code, label: c.name }))}
						bind:value={form.category}
					/>
				{:else}
					<Input id="admit-category" required bind:value={form.category} />
				{/if}
			</Field.Field>
			<Field.Field>
				<Field.FieldLabel for="admit-date">{m.members_admitted_on()}</Field.FieldLabel>
				<DatePicker id="admit-date" required bind:value={form.admitted_on} />
			</Field.Field>
		</div>
		<Field.Field>
			<Field.FieldLabel for="admit-ref">{m.members_ref()}</Field.FieldLabel>
			<Input id="admit-ref" bind:value={form.admission_ref} />
		</Field.Field>
	</Field.FieldGroup>
</FormDialog>
