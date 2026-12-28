<script lang="ts">
	import DatePicker from '#lib/components/app/date-picker.svelte';
	import Pagination from '#lib/components/app/pagination.svelte';
	import FileDownIcon from '@lucide/svelte/icons/file-down';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import { SvelteMap } from 'svelte/reactivity';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CircleCheckIcon from '@lucide/svelte/icons/circle-check';
	import PlusIcon from '@lucide/svelte/icons/plus';
	import BadgeCheckIcon from '@lucide/svelte/icons/badge-check';
	import Building2Icon from '@lucide/svelte/icons/building-2';
	import CalendarClockIcon from '@lucide/svelte/icons/calendar-clock';
	import CalendarPlusIcon from '@lucide/svelte/icons/calendar-plus';
	import LayersIcon from '@lucide/svelte/icons/layers';
	import LinkIcon from '@lucide/svelte/icons/link';
	import WalletIcon from '@lucide/svelte/icons/wallet';
	import { api, apiRaw, downloadBlob, type Schemas } from '#lib/api.js';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import { memberQuery } from './members.js';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import FilterBar from '#lib/components/app/filter-bar.svelte';
	import RowMenu from '#lib/components/app/row-menu.svelte';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import PageHeader from '#lib/components/app/page-header.svelte';
	import DocumentsPdf from '#lib/components/app/documents-pdf.svelte';
	import SelectionBar from '#lib/components/app/selection-bar.svelte';
	import { downloadCsv } from '#lib/csv.js';
	import BulkEditDialog, { type BulkTarget } from '#lib/components/app/bulk-edit-dialog.svelte';
	import CardDialog from '#lib/components/person/card-dialog.svelte';
	import AdmitteeFields from '#lib/components/membership/admittee-fields.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import * as Field from '#lib/components/ui/field/index.js';
	import { Input } from '#lib/components/ui/input/index.js';
	import Choice from '#lib/components/app/choice.svelte';
	import { allPages, filtering, type FilterField, clearFilters } from '#lib/filters.js';
	import { date as day, today } from '#lib/format.js';
	import { m } from '#lib/paraglide/messages.js';
	import ApplicationsCard from './applications-card.svelte';
	import CouncilCard from './council-card.svelte';
	import { admitteeBody, categoryName, noAdmittee } from '#lib/membership.js';
	import type { PageProps } from './$types';

	type Member = Schemas['Member'];

	let { data }: PageProps = $props();

	const date = (iso: string | null | undefined) => (iso ? day(iso) : '—');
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
			admitted_on: today(),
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

	const rows = $derived(data.members.items);
	// i filtri nei nomi dell'API: cambiano → la selezione riparte
	const query = $derived(memberQuery(page.url).toString());

	// azioni in blocco sui soci spuntati, anche di altre pagine: le righe viste restano note
	let picked = $state<string[]>([]);
	const seen = new SvelteMap<string, Member>();
	$effect(() => {
		for (const s of rows) seen.set(s.id, s);
	});
	const pickedMembers = $derived(picked.flatMap((id) => seen.get(id) ?? []));
	/** «Seleziona tutti i N»: i soci dei filtri in tutte le pagine. */
	async function pickAll() {
		const all = await allPages<Member>(`/members?${query}`);
		for (const s of all) seen.set(s.id, s);
		picked = all.map((s) => s.id);
	}
	let notice = $state<string | null>(null);
	/** I soci spuntati in un CSV, con le colonne del libro. */
	function exportPicked() {
		downloadCsv('soci.csv', [
			[
				m.members_number(),
				m.people_name(),
				m.bulk_edit_category(),
				m.bulk_status(),
				m.bulk_export_admitted(),
				m.bulk_export_covered()
			],
			...pickedMembers.map((s) => [
				s.member_number,
				s.name,
				categories.find((c) => c.value === s.category)?.label ?? s.category,
				s.status_label ?? s.status_code ?? '',
				s.admitted_on ? day(s.admitted_on) : '',
				s.covered_until ? day(s.covered_until) : ''
			])
		]);
	}
	// modifica in massa: la categoria, lo stato manuale e i campi aggiuntivi dei soci
	let editOpen = $state(false);
	let editTargets = $state<BulkTarget[]>([]);
	let editLists = $state<Schemas['OptionList'][]>([]);
	async function edit() {
		const groups = await api<Schemas['FieldGroup'][]>('/custom-fields?entity=membership');
		const fields = groups.flatMap((g) => g.fields.filter((f) => f.active));
		editLists = fields.some((f) => f.option_list_id)
			? await api<Schemas['OptionList'][]>('/option-lists')
			: [];
		editTargets = [
			{ kind: 'category', label: m.bulk_edit_category(), choices: categories },
			...(data.manual.length && data.me.permissions.includes('membership.status_set')
				? [{ kind: 'status' as const, label: m.bulk_status(), choices: data.manual }]
				: []),
			...fields.map((field) => ({ kind: 'custom' as const, label: field.label, field }))
		];
		editOpen = true;
	}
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

	const categories = $derived(
		[
			...new Map<string, string>(
				data.types.flatMap((t) => t.categories.map((c) => [c.code, c.name] as const))
			).entries()
		].map(([value, label]) => ({ value, label }))
	);
	// i filtri sono nell'indirizzo e li applica l'API (`/members`)
	const fields = $derived<FilterField[]>([
		{
			key: 'rapporto',
			label: m.members_relation(),
			icon: LinkIcon,
			kind: 'select',
			options: [
				{ value: 'attivi', label: m.members_relation_active() },
				{ value: 'cessati', label: m.members_relation_ended() },
				{ value: 'tutti', label: m.members_relation_all() }
			]
		},
		{
			key: 'stato',
			label: m.members_status(),
			icon: BadgeCheckIcon,
			kind: 'select',
			nullable: true,
			options: data.statuses
		},
		{
			key: 'categoria',
			label: m.members_category(),
			icon: LayersIcon,
			kind: 'select',
			options: categories
		},
		{ key: 'quota', label: m.members_fee_paid(), icon: WalletIcon, kind: 'bool' },
		{
			key: 'ammissione',
			label: m.members_admitted_on(),
			icon: CalendarPlusIcon,
			kind: 'date-range',
			params: ['ammessi_dal', 'ammessi_al']
		},
		{
			key: 'scadenza',
			label: m.members_covered(),
			icon: CalendarClockIcon,
			kind: 'date-range',
			params: ['coperti_dal', 'coperti_al']
		},
		...(data.entities.length > 1
			? [
					{
						key: 'entita',
						label: m.members_entity(),
						icon: Building2Icon,
						kind: 'select' as const,
						options: data.entities.map((e) => ({ value: e.id, label: e.name }))
					}
				]
			: [])
	]);
	// i filtri cambiati valgono per altri soci: la selezione non resta su quelli di prima
	let lastQuery = '';
	$effect(() => {
		if (query === lastQuery) return;
		lastQuery = query;
		picked = [];
	});
	// il libro da stampare: con i filtri della pagina (tutte le pagine), intero senza
	const BOOK_FORMATS = [
		{ format: 'pdf', label: m.members_book_pdf },
		{ format: 'xlsx', label: m.members_book_xlsx },
		{ format: 'csv', label: m.members_book_csv }
	];
	const bookFiltered = $derived(filtering(page.url.searchParams, fields, ['cerca']));
	const bookEntities = $derived(
		data.entities.filter(
			(e) => !page.url.searchParams.get('entita') || e.id === page.url.searchParams.get('entita')
		)
	);
	let bookError = $state<string | null>(null);
	async function book(entity: string, format: string) {
		bookError = null;
		const q = memberQuery(page.url);
		q.set('legal_entity_id', entity);
		q.set('format', format);
		try {
			await downloadBlob(await apiRaw(`/memberships/book?${q}`), `libro-soci.${format}`);
		} catch (e) {
			bookError = e instanceof Error ? e.message : String(e);
		}
	}

	const columns = $derived<Column<Member>[]>([
		{
			label: m.members_number(),
			cell: numberCell,
			noMobile: true,
			sort: 'numero'
		},
		{
			label: m.members_name(),
			cell: memberName,
			primary: true,
			sort: 'nome'
		},
		{
			label: m.members_category(),
			cell: categoryCell,
			sort: 'categoria'
		},
		{
			label: m.members_status(),
			cell: state,
			end: true,
			sort: 'stato'
		},
		{
			label: m.members_admitted_on(),
			cell: admittedCell,
			from: 'xl',
			has: (s) => !!s.admitted_on,
			sort: 'ammissione'
		},
		{
			label: m.members_covered(),
			cell: coveredCell,
			has: (s) => !!s.covered_until,
			sort: 'scadenza'
		},
		...(data.entities.length > 1
			? [{ label: m.members_entity(), cell: entityCell, from: 'lg' as const }]
			: [])
	]);
</script>

<svelte:head><title>{m.members_title()} · {data.site.name}</title></svelte:head>

<PageHeader
	title={m.members_title()}
	count={data.members.total}
	description={m.members_description()}
>
	{#if data.types.length > 0}
		<Button size="sm" onclick={admit}>
			<PlusIcon data-icon="inline-start" />
			{m.members_admit()}
		</Button>
	{/if}
</PageHeader>

<div class="flex flex-col gap-6">
	<ApplicationsCard applications={data.applications} types={data.types} />
	<CouncilCard
		toRatify={data.toRatify}
		lapsing={data.lapsing}
		ending={data.ending}
		comingOfAge={data.comingOfAge}
		types={data.types}
		onopen={(id) => goto(memberHref(id))}
	/>
</div>

<FilterBar {fields}>
	{#snippet actions()}
		<DropdownMenu.Root>
			<DropdownMenu.Trigger>
				{#snippet child({ props })}
					<Button {...props} size="sm" variant="outline">
						<FileDownIcon data-icon="inline-start" />
						{m.members_book()}
					</Button>
				{/snippet}
			</DropdownMenu.Trigger>
			<DropdownMenu.Content align="end">
				<DropdownMenu.Label class="font-normal text-muted-foreground">
					{bookFiltered ? m.members_book_filtered() : m.members_book_whole()}
				</DropdownMenu.Label>
				{#each bookEntities as e (e.id)}
					{#if bookEntities.length > 1}
						<DropdownMenu.Separator />
						<DropdownMenu.Label>{e.name}</DropdownMenu.Label>
					{/if}
					{#each BOOK_FORMATS as f (f.format)}
						<DropdownMenu.Item onSelect={() => book(e.id, f.format)}>{f.label()}</DropdownMenu.Item>
					{/each}
				{/each}
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	{/snippet}
</FilterBar>

{#if bookError}<ErrorAlert message={bookError} />{/if}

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
	paged
	name={(s) => s.name}
	{menu}
	empty={{
		title: m.members_none(),
		description: data.types.length === 0 ? m.members_no_types() : undefined,
		action: data.types.length > 0 ? create : undefined
	}}
	filtered={filtering(page.url.searchParams, fields, ['cerca'])}
	onclear={() => clearFilters(fields, ['cerca'])}
	defaultSort="numero"
/>

<Pagination total={data.members.total} perPage={data.members.per_page} />

{#snippet numberCell(s: Member)}{s.member_number}{/snippet}
{#snippet categoryCell(s: Member)}{categoryName(
		data.types,
		s.category,
		s.membership_type_id
	)}{/snippet}
{#snippet coveredCell(s: Member)}{date(s.covered_until)}{/snippet}
{#snippet admittedCell(s: Member)}{date(s.admitted_on)}{/snippet}
{#snippet entityCell(s: Member)}{entityName(s.legal_entity_id)}{/snippet}
{#snippet menu(s: Member)}
	<RowMenu name={s.name} actions={[{ label: m.row_open(), href: memberHref(s.id) }]} />
{/snippet}
{#snippet create()}
	<Button size="sm" variant="outline" onclick={admit}>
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
	total={data.members.total}
	onall={pickAll}
>
	<Button size="sm" onclick={() => ((paidOn = today()), (renewOpen = true))}>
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
	<Button size="sm" variant="outline" onclick={edit}>{m.bulk_edit()}</Button>
	<DocumentsPdf items={picked.map((id) => ({ kind: 'membership', id }))} />
	<Button size="sm" variant="outline" onclick={exportPicked}>{m.bulk_export()}</Button>
</SelectionBar>

<BulkEditDialog
	bind:open={editOpen}
	entity="memberships"
	ids={picked}
	targets={editTargets}
	lists={editLists}
	onreselect={(ids) => (picked = ids)}
/>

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
