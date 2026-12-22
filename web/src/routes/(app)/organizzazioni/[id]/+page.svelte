<script lang="ts">
	import ConfirmDialog, { type Confirmation } from '#lib/components/app/confirm-dialog.svelte';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import CopyIcon from '@lucide/svelte/icons/copy';
	import EllipsisIcon from '@lucide/svelte/icons/ellipsis';
	import MergeIcon from '@lucide/svelte/icons/merge';
	import PencilIcon from '@lucide/svelte/icons/pencil';
	import Trash2Icon from '@lucide/svelte/icons/trash-2';
	import { api, type Schemas } from '#lib/api.js';
	import FormDialog from '#lib/components/app/form-dialog.svelte';
	import ErrorAlert from '#lib/components/auth/error-alert.svelte';
	import * as Alert from '#lib/components/ui/alert/index.js';
	import * as DropdownMenu from '#lib/components/ui/dropdown-menu/index.js';
	import Chip from '#lib/components/app/chip.svelte';
	import DataTable, { type Column } from '#lib/components/app/data-table.svelte';
	import PageSection from '#lib/components/app/page-section.svelte';
	import DescList from '#lib/components/app/desc-list.svelte';
	import PartySummary, {
		chargeTotals,
		moneyTile,
		type SummaryTile
	} from '#lib/components/party/party-summary.svelte';
	import { date, today as todayIso } from '#lib/format.js';
	import { Badge } from '#lib/components/ui/badge/index.js';
	import { Button } from '#lib/components/ui/button/index.js';
	import ContactPointsCard from '#lib/components/contacts/contact-points-card.svelte';
	import { m } from '#lib/paraglide/messages.js';
	import ContactsCard from '#lib/components/party/contacts-card.svelte';
	import NotesCard from '#lib/components/party/notes-card.svelte';
	import ActivityCard from '#lib/components/party/activity-card.svelte';
	import CustomFieldsCard from '#lib/components/party/custom-fields-card.svelte';
	import DocumentsHistory from '#lib/components/party/documents-history.svelte';
	import PartyHeader from '#lib/components/party/party-header.svelte';
	import PartyTabs, { type PartyTab } from '#lib/components/party/party-tabs.svelte';
	import RelationsCard from './relations-card.svelte';
	import ChargesCard from '#lib/components/party/charges-card.svelte';
	import MembershipCard from '#lib/components/party/membership-card.svelte';
	import { stateLabel } from '../../pratiche/practice.js';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	const o = $derived(data.organization);
	const id = $derived(o.id ?? '');
	const customGroups = $derived(data.fieldGroups.filter((g) => g.fields.some((f) => f.active)));
	// stesse sezioni e stesso ordine della scheda della persona, dove il contenuto è lo stesso;
	// tesseramento solo per un ente socio (o che lo è stato)
	const tabs = $derived<PartyTab[]>([
		{ id: 'panoramica', label: m.person_tab_overview() },
		...(data.members.length > 0
			? [{ id: 'tesseramento', label: m.person_tab_membership(), count: data.members.length }]
			: []),
		{ id: 'pagamenti', label: m.person_tab_payments(), count: data.charges.length },
		{ id: 'relazioni', label: m.relations_title(), count: data.relations.length },
		{
			id: 'storico',
			label: m.person_tab_history(),
			count: data.logs.length + data.practices.length + data.tasks.length
		},
		{ id: 'registro', label: m.party_tab_changes() }
	]);
	const tab = $derived(
		tabs.find((t) => t.id === page.url.searchParams.get('sezione'))?.id ?? 'panoramica'
	);
	const tabHref = (t: string) =>
		`${resolve('/(app)/organizzazioni/[id]', { id })}${t === 'panoramica' ? '' : `?sezione=${t}`}`;
	const identity = $derived([
		{ label: m.orgs_kind(), value: o.kind },
		{ label: m.people_tax_code(), value: o.tax_code },
		{ label: m.org_vat_number(), value: o.vat_number },
		{ label: m.orgs_sdi(), value: o.sdi_code },
		{ label: m.orgs_pec(), value: o.pec }
	]);
	// il riassunto della panoramica, come nella scheda della persona
	const summary = $derived.by<SummaryTile[]>(() => {
		const active = data.members.find((x) => !x.ended_on);
		const related = data.relations.filter((r) => r.active).map((r) => r.other_name);
		return [
			...(data.members.length > 0
				? [
						{
							label: m.person_tab_membership(),
							value: active
								? (active.status_label ?? active.type_name ?? m.members_title())
								: m.person_overview_not_member(),
							sub: active?.covered_until
								? `${m.members_covered()} ${date(active.covered_until)}`
								: undefined,
							alert: !!active?.covered_until && active.covered_until < todayIso(),
							href: tabHref('tesseramento')
						}
					]
				: []),
			moneyTile(chargeTotals(data.charges), tabHref('pagamenti')),
			{
				label: m.relations_title(),
				value: related.length > 0 ? related.join(', ') : m.orgs_relations_empty(),
				empty: related.length === 0,
				href: tabHref('relazioni')
			}
		];
	});
	// nel cestino o unita in un'altra: si legge soltanto
	const readOnly = $derived(!!o.deleted_at || !!o.merged_into_organization_id);
	let confirmDelete = $state(false);
	let restoreError = $state<string | null>(null);

	async function moveToTrash() {
		await api(`/organizations/${id}`, { method: 'DELETE' });
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- parte da resolve(), con il tipo
		await goto(`${resolve('/(app)/anagrafica')}?tipo=organizzazioni`);
	}

	let confirmation = $state<Confirmation | null>(null);
	const restore = () =>
		(confirmation = {
			title: m.trash_restore(),
			detail: o.name,
			action: m.trash_restore(),
			run: () => api(`/organizations/${id}/restoration`, { method: 'POST' })
		});

	/** Salva i campi personalizzati: l'organizzazione si aggiorna tutta, con solo i campi cambiati. */
	const saveCustom = (custom: Record<string, unknown>) =>
		api(`/organizations/${id}`, { method: 'PUT', body: { ...o, custom } });

	type P = Schemas['Practice'];
	type T = Schemas['TaskSummary'];
	const practiceColumns: Column<P>[] = [
		{ label: m.orgs_practices(), cell: practiceTitle, primary: true },
		{ label: m.practice_type(), cell: practiceType },
		{ label: m.pay_col_status(), cell: practiceState, end: true }
	];
	const taskColumns: Column<T>[] = [
		{ label: m.orgs_tasks(), cell: taskTitle, primary: true },
		{ label: m.tasks_project(), cell: taskProject, has: (t) => !!t.project_name },
		{ label: m.pay_col_status(), cell: taskStatus, end: true }
	];
</script>

{#snippet practiceTitle(p: P)}<span class="font-medium">{p.title}</span>{/snippet}
{#snippet practiceType(p: P)}<Badge variant="secondary">{p.type_name}</Badge>{/snippet}
{#snippet practiceState(p: P)}<Badge variant="outline">{stateLabel(p.state)}</Badge>{/snippet}
{#snippet taskTitle(t: T)}<span class="font-medium">{t.title}</span>{/snippet}
{#snippet taskProject(t: T)}{t.project_name ?? '—'}{/snippet}
{#snippet taskStatus(t: T)}
	<Badge variant={t.overdue ? 'destructive' : 'outline'}>{t.status_name}</Badge>
{/snippet}

<svelte:head>
	<title>{o.name} · {data.site.name}</title>
</svelte:head>

<PartyHeader
	crumbs={[{ label: m.nav_parties(), href: `${resolve('/(app)/anagrafica')}?tipo=organizzazioni` }]}
	name={o.name}
	subject={o}
	photoPath={`/organizations/${id}/photo`}
>
	{#snippet chips()}
		{#if o.kind}<Chip tone="muted">{o.kind}</Chip>{/if}
		{#if o.deleted_at && !o.merged_into_organization_id}<Chip tone="danger"
				><Trash2Icon />{m.person_in_trash()}</Chip
			>{/if}
		{#if o.email}<a
				class="truncate text-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
				href="mailto:{o.email}">{o.email}</a
			>{/if}
		{#if o.phone}<a
				class="text-sm text-muted-foreground tabular-nums underline-offset-4 hover:text-foreground hover:underline"
				href="tel:{o.phone}">{o.phone}</a
			>{/if}
	{/snippet}
	{#if !readOnly}
		<Button variant="outline" href={resolve('/(app)/organizzazioni/[id]/modifica', { id })}>
			<PencilIcon data-icon="inline-start" />
			{m.edit()}
		</Button>
		<DropdownMenu.Root>
			<DropdownMenu.Trigger>
				{#snippet child({ props })}
					<Button {...props} variant="outline" size="icon" aria-label={m.person_more()}>
						<EllipsisIcon />
					</Button>
				{/snippet}
			</DropdownMenu.Trigger>
			<DropdownMenu.Content align="end">
				<DropdownMenu.Group>
					<DropdownMenu.Item
						onSelect={() =>
							// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolve() più l'ancora della sezione
							goto(`${resolve('/(app)/persone/doppioni')}#organizzazioni`)}
					>
						<CopyIcon />
						{m.dup_title()}
					</DropdownMenu.Item>
					<DropdownMenu.Item variant="destructive" onSelect={() => (confirmDelete = true)}>
						<Trash2Icon />
						{m.person_trash()}
					</DropdownMenu.Item>
				</DropdownMenu.Group>
			</DropdownMenu.Content>
		</DropdownMenu.Root>
	{/if}
</PartyHeader>

<div class="flex w-full flex-col gap-4 [&_[data-slot=card]]:[--card-spacing:--spacing(4)]">
	{#if o.merged_into_organization_id}
		<Alert.Root>
			<MergeIcon />
			<Alert.Title>{m.merge_merged_banner()}</Alert.Title>
			<Alert.Description>
				<a
					class="underline underline-offset-4"
					href={resolve('/(app)/organizzazioni/[id]', { id: o.merged_into_organization_id })}
					>{m.merge_open_kept()}</a
				>
			</Alert.Description>
		</Alert.Root>
	{:else if o.deleted_at}
		<Alert.Root>
			<Trash2Icon />
			<Alert.Title>{m.person_in_trash()}</Alert.Title>
			<Alert.Description class="flex flex-col items-start gap-2">
				{m.org_in_trash_description()}
				{#if restoreError}<ErrorAlert message={restoreError} />{/if}
				<Button size="sm" onclick={restore}>{m.trash_restore()}</Button>
			</Alert.Description>
		</Alert.Root>
	{/if}

	<FormDialog
		bind:open={confirmDelete}
		title={m.person_trash_confirm({ name: o.name })}
		description={m.org_trash_description()}
		submitLabel={m.person_trash()}
		destructive
		onsubmit={moveToTrash}
	/>

	<PartyTabs {tabs} current={tab} href={tabHref} />

	<!-- una colonna: ogni sezione dispone le sue card in righe di pari altezza -->
	<div class="grid gap-4">
		{#if tab === 'panoramica'}
			<!-- i dati di testa in tre card, poi il riassunto delle altre sezioni -->
			<div class="grid items-stretch gap-4 md:grid-cols-2 xl:grid-cols-3">
				<PageSection title={m.person_section_identity()}>
					<DescList items={identity} />
				</PageSection>
				<ContactPointsCard
					class="md:order-last md:col-span-2 xl:order-none xl:col-span-1"
					owner={{ organization_id: id }}
					points={data.points}
					primary={{ email: o.email, phone: o.phone }}
				/>
				<PageSection title={m.org_address()}>
					<p class={['text-sm whitespace-pre-line', !o.address && 'text-muted-foreground']}>
						{o.address || '—'}
					</p>
				</PageSection>
				{#each customGroups as group (group.id)}
					<CustomFieldsCard
						{group}
						values={(o.custom ?? {}) as Record<string, unknown>}
						lists={data.lists}
						save={saveCustom}
					/>
				{/each}
			</div>
			<PartySummary party={id} tiles={summary} changesHref={tabHref('registro')} />
		{:else if tab === 'tesseramento'}
			{#each data.members as member (member.id)}
				<MembershipCard {member} types={data.types} />
			{/each}
		{:else if tab === 'pagamenti'}
			<ChargesCard
				person={id}
				organization
				charges={data.charges}
				payments={data.payments}
				credit={[]}
				payers={[{ id, name: o.name }]}
			/>
			<DocumentsHistory party={id} />
		{:else if tab === 'relazioni'}
			<RelationsCard organization={o} relations={data.relations} />
		{:else if tab === 'storico'}
			{#if data.tasks.length > 0}
				<PageSection bare title={m.orgs_tasks()} count={data.tasks.length}>
					<DataTable
						rows={data.tasks}
						key={(t) => t.id}
						name={(t) => t.title}
						label={m.orgs_tasks()}
						columns={taskColumns}
						muted={(t) => t.category === 'closed'}
					/>
				</PageSection>
			{/if}
			<div class="grid items-stretch gap-4 lg:grid-cols-3">
				<div class="grid lg:col-span-2">
					<ContactsCard party={{ kind: 'organization', id, name: o.name }} logs={data.logs} />
				</div>
				<NotesCard path={`/parties/${id}/notes`} notes={data.notes} />
			</div>
			{#if data.practices.length > 0}
				<PageSection bare title={m.orgs_practices()} count={data.practices.length}>
					<DataTable
						rows={data.practices}
						key={(p) => p.id}
						name={(p) => p.title}
						label={m.orgs_practices()}
						columns={practiceColumns}
					/>
				</PageSection>
			{/if}
		{:else if tab === 'registro'}
			<ActivityCard party={id} />
		{/if}
	</div>
</div>

<ConfirmDialog bind:confirmation />
